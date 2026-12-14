# T-094: teach the first measured-modal student from the Salamander recordings and offline
# Reference-tier renders of the salamander-c5-physical teacher (T-087 D2 and D4).
#
#   julia --project=training -t 8 training/scripts/t094_teach_modal.jl render [--reuse]  # 996 teacher notes
#   julia --project=training -t 8 training/scripts/t094_teach_modal.jl fit               # E_rec + E_teach cache
#   julia --project=training -t 8 training/scripts/t094_teach_modal.jl select           # nested CV, selection.toml
#   julia --project=training -t 8 training/scripts/t094_teach_modal.jl export           # student + ablations
#   julia --project=training -t 8 training/scripts/t094_teach_modal.jl check           # validate the student
#
# `render` needs `cargo build --release -p instruments-demos` and the teacher model; `fit` the
# renders plus the committed Salamander fits (t038/t051/t062/t063); `select` additionally the
# Salamander samples (training/scripts/download.jl salamander); `export` the selection of
# `select`. Output: data/t094/, the student under models/piano/salamander-c5-student/<version>/,
# and training/results/salamander/t094_cv.csv + t094_selection.toml.
#
# Every script-level helper carries the t094_ prefix, so including t007_reference_piano.jl
# into Main causes no namespace collision.

include(joinpath(@__DIR__, "t007_reference_piano.jl"))

using InstrumentsTraining.Piano.ModalTeacher
using InstrumentsTraining.EvalProtocol: mrstft_distance, spectral_centroid
using InstrumentsTraining.NoteAnalysis: find_onset
using InstrumentsTraining.Piano.ReferencePiano: DB_FLOOR

# ---------------------------------------------------------------------------------------
# Paths, defaults, the frozen candidate grid (all t094_/T094_ prefixed)

const T094_DIR = joinpath(ROOT, "data", "t094")
const T094_RENDERS = joinpath(T094_DIR, "teacher_renders")
const T094_EXTRACTED = joinpath(T094_DIR, "extracted")
const T094_BASELINE = joinpath(T094_DIR, "baseline24")
const T094_TEACHER_ONLY = joinpath(T094_DIR, "teacher_only")
const T094_TEACHER = joinpath(ROOT, "models", "piano", "salamander-c5-physical", "2026-12-10")
const T094_BIN = joinpath(ROOT, "target", "release", "instruments-demos")
const T094_RESULTS = T006
const T094_MODEL_VERSION = "2026-12-14"
const T094_STUDENT = joinpath(ROOT, "models", "piano", "salamander-c5-student", T094_MODEL_VERSION)
const T094_SELECTION = joinpath(T094_RESULTS, "t094_selection.toml")
const T094_CV_CSV = "t094_cv.csv"
const T094_CLIP_S = 2.0                        # validation clips (s), like T-022's held-out notes
const T094_NS = round(Int, T094_CLIP_S * FS)
const T094_TIE_TOL = 0.02                      # select_best_candidate's teacher-influence tie band
const T094_CV_LAYERS = (4, 8, 12)               # interior recording layers of the velocity CV
const T094_LAMBDAS = (0.0, 0.25, 0.5, 0.75, 1.0)
const T094_STUDENT_TASKS = ["T-038", "T-051", "T-057", "T-062", "T-063", "T-064", "T-087", "T-093"]
const T094_BASELINE_TASKS = ["T-038", "T-051", "T-057", "T-062", "T-063", "T-064"]
const T094_GOLDEN = Dict{String,Any}("rate_hz" => FS, "seconds" => 2.0,
    "max_abs_error_rel_peak" => 1e-4, "block_sizes" => [1, 64, 513])

# ADR-0007: the recording source of t007's manifest, verbatim
const T094_SALAMANDER_SOURCE = Dict{String,Any}(
    "name" => "Salamander Grand Piano V3", "author" => "Alexander Holm", "license" => "CC-BY-3.0",
    "url" => "https://sfzinstruments.github.io/pianos/salamander",
    "sha256" => "ae30854d2cb686f81dbfae3c0475173838b0053454feb28df0ec425fdc64ad1e",
    "attribution" => "Salamander Grand Piano V3 by Alexander Holm (CC BY 3.0)")

# The teacher renders of the fitting cache: the physical teacher's own licence carries over
const T094_TEACHER_RENDERS_SOURCE = Dict{String,Any}(
    "name" => "salamander-c5-physical reference-tier renders",
    "author" => "Instruments (teacher model=physical, quality=reference, variant=fitted)",
    "license" => "CC-BY-4.0",
    "attribution" => "Offline reference-quality eval-notes renders of the salamander-c5-physical teacher (T-087/T-093)")

# The candidate lambdas of a mode: :direct never uses 0 (that would switch it to :delta's baseline)
t094_lambdas(mode) = mode === :delta ? T094_LAMBDAS : (0.25, 0.5, 0.75, 1.0)

t094_key_index(key) = key - FIRST_KEY + 1

function t094_train_index(layer)
    v = findfirst(==(layer), T094_TRAIN_LAYERS)
    v === nothing && error("layer $layer is not one of the T-094 training layers")
    return v
end

function t094_rec_index(layer)
    v = findfirst(==(layer), T094_RECORDING_LAYERS)
    v === nothing && error("layer $layer is not one of the T-094 recording layers")
    return v
end

# ---------------------------------------------------------------------------------------
# Audio helpers (the Salamander references and the teacher renders)

t094_mono(x) = vec(sum(x; dims = 2))

"Clip `n` samples from `first` (1-based), zero-padded outside the file (T-022's clip22)."
function t094_clip(x, first, n)
    last = first + n - 1
    1 <= first <= last <= size(x, 1) && return copy(view(x, first:last, :))
    out = zeros(n, size(x, 2))
    lo, hi = max(first, 1), min(last, size(x, 1))
    lo <= hi && (out[lo-first+1:hi-first+1, :] .= view(x, lo:hi, :))
    return out
end

function t094_read_note(path)
    isfile(path) || error("missing audio: $path")
    x, fs = read_wav(path)
    fs == FS || error("expected $(Int(FS)) Hz audio at $path, got $(Int(fs))")
    size(x, 2) == 2 || error("expected stereo audio at $path")
    return Float64.(x)
end

"The note from `first` on (the teacher renders are latency-trimmed: onset = sample 1)."
t094_head_clip(path, seconds) = t094_clip(t094_read_note(path), 1, round(Int, seconds * FS))

"The recording aligned at its measured onset (T-022's onset clip)."
function t094_onset_clip(path, seconds)
    x = t094_read_note(path)
    start = find_onset(t094_mono(view(x, 1:min(size(x, 1), FS), :)), FS)
    return t094_clip(x, start, round(Int, seconds * FS))
end

function t094_note_name(key)
    names = ("C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B")
    return names[mod(key, 12) + 1] * string(key ÷ 12 - 1)
end

t094_salamander_wav(key, layer) = joinpath(SAMPLES, "$(t094_note_name(key))v$(layer).wav")
t094_teacher_wav(renders, key, layer) = joinpath(renders, "k$(key)_v$(layer).wav")

# ---------------------------------------------------------------------------------------
# The clean 24-key leakage-free recording basis T_rec_24

"T-063's 4-layer attack table restricted to `keys`, optionally excluding `exclude_layers` from the 4 source layers, evaluated at `target_vels`."
function t094_attack_table(keys; target_vels = T094_LAYER_VELOCITIES[T094_RECORDING_LAYERS],
                           exclude_layers = Int[])
    has_attack() || error("T-063's attack table is missing ($ATTACK_TABLE); run t063_attack.jl fit")
    m = read_model(ATTACK_TABLE)
    keys_ = Int.(m.tensors["attack.keys"])
    sel = Int[j for (j, k) in enumerate(keys_) if k in keys]
    length(sel) == length(keys) ||
        error("T-063's attack table does not cover the keys $([k for k in keys if !(k in keys_)])")
    lsel = Int[j for (j, L) in enumerate(LAYERS) if !(L in exclude_layers)]
    isempty(lsel) && error("t094_attack_table: all source layers were excluded")
    P4 = Float64.(m.tensors["attack.power_db"])[lsel, sel, :, :, :]
    lv4 = LAYER_VEL[lsel]
    P = Array{Float64}(undef, length(target_vels), length(sel), size(P4, 3), size(P4, 4), size(P4, 5))
    for (v, vel) in enumerate(target_vels)
        if vel <= lv4[1]
            P[v, :, :, :, :] .= P4[1, :, :, :, :] .+
                ReferencePiano.BELOW_FIRST_DB_PER_VELOCITY * (max(vel, 0.0) - lv4[1])
        elseif vel >= lv4[end]
            P[v, :, :, :, :] .= P4[end, :, :, :, :]
        else
            j = findlast(<=(vel), lv4)
            w = (vel - lv4[j]) / (lv4[j+1] - lv4[j])
            P[v, :, :, :, :] .= (1 - w) .* P4[j, :, :, :, :] .+ w .* P4[j+1, :, :, :, :]
        end
    end
    return AttackTable(keys_[sel], Float64.(m.tensors["attack.band_hz"]), m.manifest["step_s"], P)
end

"T-039's damper law with held-out and excluded keys removed from its knot table (H1)."
function t094_damper_law(; exclude_keys = Int[])
    isfile(DAMPER_LAW) || return nothing
    d = TOML.parsefile(DAMPER_LAW)
    drop = Set(vcat(T094_HELD_OUT_KEYS, [108], Int.(exclude_keys)))
    ks = Int.(d["keys"])
    keep = Int[j for (j, k) in enumerate(ks) if !(k in drop)]
    filt = Dict{String,Any}(
        "keys" => ks[keep],
        "a" => Float64.(d["a"])[keep],
        "b" => Float64.(d["b"])[keep],
        "f_min_hz" => Float64.(d["f_min_hz"])[keep],
        "f_max_hz" => Float64.(d["f_max_hz"])[keep],
    )
    return DamperLaw(filt)
end

"Damper curves from the split-safe damper law."
function t094_damper_curves(; exclude_keys = Int[])
    law = t094_damper_law(; exclude_keys)
    law === nothing && return Dict{String,Any}()
    return Dict{String,Any}("damper_a" => k -> ReleaseFit.interp(law.keys, law.a, k),
                            "damper_b" => k -> ReleaseFit.interp(law.keys, law.b, k))
end

"T-062's fast-rate law with held-out and excluded keys removed from its knot table (H1)."
function t094_fast_law(; exclude_keys = Int[])
    raw = TOML.parsefile(FAST_TOML)
    drop = Set(vcat(T094_HELD_OUT_KEYS, [108], Int.(exclude_keys)))
    filt = Dict{String,Any}()
    for n in 1:FAST_PARTIALS
        d = raw["partial_$n"]
        kn = Int.(d["knots"])
        ls = Float64.(d["log_sigma"])
        keep = Int[j for (j, k) in enumerate(kn) if !(k in drop)]
        filt["partial_$n"] = Dict{String,Any}("knots" => kn[keep], "log_sigma" => ls[keep])
    end
    return fast_law(filt)
end

"The fitted samples of one partials CSV, strictly at the recording keys and layers."
function t094_filter_samples(samples)
    out = [s for s in samples if s.key in T094_RECORDING_KEYS && s.layer in T094_RECORDING_LAYERS]
    isempty(out) && error("no fitted Salamander samples at the T-094 recording keys and layers")
    return out
end

function t094_recording_samples()
    isfile(PARTIALS38) || error("T-038's partials are missing ($PARTIALS38)")
    isfile(SOFT_PARTIALS) || error("T-051's soft partials are missing ($SOFT_PARTIALS)")
    loud = t094_filter_samples(load_samples38(; fast = has_fast()))
    soft = t094_filter_samples(load_samples38(; fast = has_fast(), partials_path = SOFT_PARTIALS,
                                               fast_path = SOFT_FAST))
    return vcat(loud, soft)
end

"""
The recording basis `T_rec_24`: T-038's samples (with T-062's fast component) and T-051's soft
layers, strictly filtered to the 24 recording keys and 6 recording layers, expanded the way the
shipped model is (T-064: the soft layers carry excitation on the loud layers' modal basis),
with the damper law, the contact law and T-063's attack restricted to the recording keys.
Also returns the filtered samples (the cells that exist as recordings).
"""
function t094_recording_basis(; exclude_keys = Int[], exclude_layers = Int[])
    C = curves()
    samples = [s for s in t094_recording_samples()
               if !(s.key in exclude_keys) && !(s.layer in exclude_layers)]
    keep_keys = [k for k in T094_RECORDING_KEYS if !(k in exclude_keys)]
    keep_layers = [l for l in T094_RECORDING_LAYERS if !(l in exclude_layers)]
    keep_basis_layers = [l for l in LAYERS if !(l in exclude_layers)]
    rec_vel = T094_LAYER_VELOCITIES[keep_layers]
    law = t094_damper_law(; exclude_keys)
    fast = has_fast()
    T, _ = expand(samples, C; layers = keep_layers, layer_vel = rec_vel,
        basis_layers = keep_basis_layers, fs_ref = FS,
        damped_rate = law === nothing ? nothing : (k, f) -> damper_rate(law, k, f),
        fast_rate = fast ? t094_fast_law(; exclude_keys) : nothing)
    T = with_contact(T, contact_table(rec_vel))
    T = with_attack(T, t094_attack_table(keep_keys; target_vels = rec_vel, exclude_layers))
    # the leakage guard: the recording cells against the teacher fill cells of the training grid
    rec_cells = sort(unique([(s.key, s.layer) for s in samples]))
    held_all = sort(unique(vcat(T094_HELD_OUT_KEYS, Int.(exclude_keys))))
    held_layers_all = sort(unique(vcat(T094_HELD_OUT_LAYERS, Int.(exclude_layers))))
    train_all = setdiff(T094_TRAIN_KEYS, exclude_keys)
    train_layers_all = setdiff(T094_TRAIN_LAYERS, exclude_layers)
    part = partition_fitting_cells(rec_cells; train_keys = train_all, train_layers = train_layers_all,
        held_out_keys = held_all, held_out_layers = held_layers_all)
    assert_t094_no_leakage(part.recording_cells, part.teacher_fill_cells;
        held_out_keys = held_all, held_out_layers = held_layers_all)
    return T, samples
end

"`T_rec`'s attack evaluated at every training-layer velocity: the [12, K', C, B, T] table."
function t094_attack_layers(T_rec)
    A = T_rec.attack
    vels = T094_LAYER_VELOCITIES[T094_TRAIN_LAYERS]
    P = A.power_db
    power = Array{Float64}(undef, length(vels), length(A.keys), size(P, 3), size(P, 4), size(P, 5))
    for (v, vel) in enumerate(vels), (j, k) in enumerate(A.keys)
        power[v, j, :, :, :] .= attack_db(T_rec, k, vel)
    end
    return AttackTable(A.keys, A.bands, A.step, power)
end

"`A` without the columns of `keys` (a key-CV fold: the attack interpolates over the rest)."
function t094_attack_without(A, keys)
    sel = Int[j for (j, k) in enumerate(A.keys) if !(k in keys)]
    return AttackTable(A.keys[sel], A.bands, A.step, A.power_db[:, sel, :, :, :])
end

"The 12-training-layer tables around a combined excitation `E_out` [12, 88, S, P]."
function t094_tables12(T_rec, E_out, attack, contact)
    return PianoTables(FS, T094_LAYER_VELOCITIES[T094_TRAIN_LAYERS], T094_TRAIN_LAYERS,
        T_rec.npart, T_rec.has_damper, T_rec.freq, T_rec.decay, T_rec.damped, E_out,
        T_rec.out_gain, contact, attack, nothing)
end

"T-057's noises adapted to `T`: zero-sentinel breath entries from the 30-key table become DB_FLOOR on valid partials, and release_keys excludes held-out keys."
function t094_noises_table(T::PianoTables)
    has_noises() || error("T-057's noises table is missing ($NOISES_TABLE); run t057_noises.jl fit")
    N = noises_table()
    sel = Int[j for (j, k) in enumerate(N.release_keys) if k in T094_RECORDING_KEYS]
    pb = copy(N.pedal_breath_excite_db)
    S = size(pb, 2)
    P = size(pb, 4)
    for i in 1:NKEYS, s in 1:S
        m = ReferencePiano.npart_of(T, i, s)
        for n in 1:m
            pb[i, s, 1, n] >= -1e-6 && (pb[i, s, 1, n] = DB_FLOOR)
        end
        for n in (m + 1):P
            pb[i, s, 1, n] = 0.0
        end
    end
    # M3: do not carry direct held-out-key breath calibrations; interpolate from adjacent keys
    for k in T094_HELD_OUT_KEYS
        i = t094_key_index(k)
        ilo, ihi = i - 1, i + 1
        for s in 1:S
            m = ReferencePiano.npart_of(T, i, s)
            for n in 1:m
                lo_v = n <= ReferencePiano.npart_of(T, ilo, s) ? pb[ilo, s, 1, n] : DB_FLOOR
                hi_v = n <= ReferencePiano.npart_of(T, ihi, s) ? pb[ihi, s, 1, n] : DB_FLOOR
                pb[i, s, 1, n] = (lo_v > -199.0 && hi_v > -199.0) ? 0.5 * (lo_v + hi_v) : DB_FLOOR
            end
        end
    end
    return NoisesTable(
        N.bands, N.release_keys[sel], N.step,
        N.release_power_db[sel, :, :, :],
        N.pedal_down_power_db, N.pedal_up_power_db, pb,
        N.release_vel_track, N.release_hold_decay_db_per_s,
        N.release_max_hold_decay_db, N.pedal_breath_rise_s,
    )
end

t094_damper_manifest() = damper_law() === nothing ?
    Dict{String,Any}("placeholder" => true, "damped_t60_s" => DAMPED_T60) :
    Dict{String,Any}("placeholder" => false)

# ---------------------------------------------------------------------------------------
# The fitting cache of `fit` (loaded by `select` and `export`)

function t094_load_extracted(dir)
    isdir(dir) || error("the extracted cache is missing ($dir); run the fit subcommand")
    m = read_model(dir)
    for name in ("E_rec", "E_teach", "rec_mask", "npart", "layer_vel")
        haskey(m.tensors, name) || error("the extracted cache ($dir) has no tensor `$name`")
    end
    vel = Float64.(m.tensors["layer_vel"])
    vel == T094_LAYER_VELOCITIES[T094_TRAIN_LAYERS] ||
        error("the extracted cache's layer_vel is not the T-094 training grid")
    E_rec = Float64.(m.tensors["E_rec"])
    E_teach = Float64.(m.tensors["E_teach"])
    rec_mask = BitMatrix(m.tensors["rec_mask"] .!= UInt8(0))
    npart = Int.(m.tensors["npart"])
    (size(E_rec, 1) == size(E_teach, 1) == size(rec_mask, 1) == length(T094_TRAIN_LAYERS) &&
     size(E_rec, 2) == size(E_teach, 2) == size(rec_mask, 2) == length(npart) == NKEYS) ||
        error("the extracted cache ($dir) has unexpected tensor shapes")
    return E_rec, E_teach, rec_mask, npart, m.manifest
end

"Extract E_teach [12, 88, P] from teacher WAVs for `(keys x layers)` against modal basis `T_basis`."
function t094_extract_teacher(T_basis::PianoTables, renders, keys, layers; window = 0.5)
    V = length(T094_TRAIN_LAYERS)
    P = size(T_basis.excite_db, 4)
    E_teach = fill(NaN, V, NKEYS, P)
    cells = [(k, l) for k in keys for l in layers]
    Threads.@threads :greedy for j in eachindex(cells)
        k, l = cells[j]
        audio = t094_read_note(t094_teacher_wav(renders, k, l))
        ex = extract_partial_excitation_db(audio, FS, T_basis, k, T094_LAYER_VELOCITIES[l]; window_s = window)
        v, i = t094_train_index(l), t094_key_index(k)
        E_teach[v, i, 1:length(ex)] .= ex
        E_teach[v, i, length(ex)+1:P] .= DB_FLOOR
    end
    return E_teach
end

"Build E_rec [12, 88, S, P] and rec_mask [12, 88] from a recording basis and its filtered samples."
function t094_build_rec_arrays(T_basis::PianoTables, samples)
    S, P = size(T_basis.excite_db, 3), size(T_basis.excite_db, 4)
    V = length(T094_TRAIN_LAYERS)
    rec_mask = falses(V, NKEYS)
    E_rec = fill(NaN, V, NKEYS, S, P)
    for s in samples
        v = t094_train_index(s.layer)
        vr = findfirst(==(s.layer), T_basis.layers)
        vr === nothing && continue
        i = t094_key_index(s.key)
        rec_mask[v, i] = true
        E_rec[v, i, :, :] .= T_basis.excite_db[vr, i, :, :]
    end
    return E_rec, rec_mask
end

"Verified render metadata written alongside render.stamp (M1)."
function t094_render_meta(teacher, spec; quality = "reference", variant = "fitted")
    entry = teacher_source_entry(teacher; quality, variant)
    tman = TOML.parsefile(joinpath(teacher, "manifest.toml"))
    return Dict{String,Any}(
        "teacher_entry_name" => entry["name"],
        "teacher_model" => String(tman["model"]),
        "teacher_commit" => String(tman["fit"]["commit"]),
        "teacher_model_sha256" => entry["sha256"],
        "teacher_license" => entry["license"],
        "teacher_author" => entry["author"],
        "teacher_attribution" => entry["attribution"],
        "quality" => quality,
        "variant" => variant,
        "spec_sha256" => file_sha(spec),
    )
end

# ---------------------------------------------------------------------------------------
# render: the deterministic teacher grid through instruments-demos

function t094_render(opts)
    teacher = get(opts, "--teacher", T094_TEACHER)
    out = get(opts, "--out", T094_RENDERS)
    bin = get(opts, "--bin", T094_BIN)
    duration = parse(Float64, get(opts, "--duration", "2.5"))
    reuse = haskey(opts, "--reuse")
    isfile(bin) || error("instruments-demos not found at $bin; cargo build --release -p instruments-demos")
    teacher_source_entry(teacher)     # the teacher directory is complete and states its provenance
    grid = build_teacher_grid(; duration_s = duration)
    mkpath(out)
    spec = joinpath(out, "spec.csv")
    content = format_grid_csv(grid)
    write_grid_csv(spec, grid)
    read(spec, String) == content || error("spec.csv was not written correctly")
    stamp = join([file_sha(bin), file_sha(joinpath(teacher, "manifest.toml")),
                  file_sha(joinpath(teacher, "model.safetensors")), bytes2hex(open(sha256, spec)),
                  "quality=reference", "variant=fitted"], "\n") * "\n"
    meta = t094_render_meta(teacher, spec)
    meta_path = joinpath(out, "render_meta.toml")
    cache = joinpath(out, "render.stamp")
    if reuse && isfile(cache) && read(cache, String) == stamp &&
        isfile(joinpath(out, "manifest.csv")) && all(r -> isfile(joinpath(out, r.id * ".wav")), grid)
        t094_write_toml(meta_path, meta)
        println("render: reuse $(length(grid)) teacher notes in $out (the stamp matches)")
        return
    end
    isfile(cache) && rm(cache)
    t = @elapsed run(`$bin eval-notes $spec $out --model $teacher --variant fitted --quality reference --rate 48000`)
    write(cache, stamp)
    t094_write_toml(meta_path, meta)
    @printf("render: %d teacher notes (%.1f s each) in %.1f s -> %s\n", length(grid), duration, t, out)
end

# ---------------------------------------------------------------------------------------
# fit: E_rec from the recordings, E_teach from the teacher renders

function t094_fit(opts)
    renders = get(opts, "--renders", T094_RENDERS)
    out = get(opts, "--out", T094_EXTRACTED)
    window = parse(Float64, get(opts, "--window", "0.5"))
    (isfinite(window) && window > 0) || error("--window must be finite and positive")

    meta_path = joinpath(renders, "render_meta.toml")
    spec_path = joinpath(renders, "spec.csv")
    isfile(meta_path) || error("missing render metadata ($meta_path); re-run the render subcommand")
    isfile(spec_path) || error("missing render spec ($spec_path); re-run the render subcommand")
    rmeta = TOML.parsefile(meta_path)
    rmeta["spec_sha256"] == file_sha(spec_path) ||
        error("render_meta.toml spec_sha256 does not match $spec_path; re-run render")
    if haskey(opts, "--teacher")
        chk = teacher_source_entry(opts["--teacher"]; quality = rmeta["quality"], variant = rmeta["variant"])
        (chk["name"] == rmeta["teacher_entry_name"] && chk["sha256"] == rmeta["teacher_model_sha256"]) ||
            error("--teacher $(opts["--teacher"]) does not match render_meta.toml ($(rmeta["teacher_entry_name"]))")
    end

    t = @elapsed (T_rec, samples) = t094_recording_basis()
    @printf("recording basis: %d samples, %d keys x %d layers, %d components, up to %d partials (%.1f s)\n",
        length(samples), length(T094_RECORDING_KEYS), length(T094_RECORDING_LAYERS),
        ncomp(T_rec), size(T_rec.freq, 3), t)
    S, P = size(T_rec.excite_db, 3), size(T_rec.excite_db, 4)
    V = length(T094_TRAIN_LAYERS)

    E_rec, rec_mask = t094_build_rec_arrays(T_rec, samples)

    cells = [(k, l) for k in T094_TRAIN_KEYS for l in T094_TRAIN_LAYERS]
    missing_renders = [c for c in cells if !isfile(t094_teacher_wav(renders, c[1], c[2]))]
    isempty(missing_renders) ||
        error("$(length(missing_renders)) teacher renders are missing under $renders ",
            "(first: k$(missing_renders[1][1])_v$(missing_renders[1][2])); run the render subcommand")
    t0 = time()
    E_teach = t094_extract_teacher(T_rec, renders, T094_TRAIN_KEYS, T094_TRAIN_LAYERS; window)
    @printf("teacher extraction: %d notes, window %.2f s, in %.1f s\n", length(cells), window, time() - t0)

    for k in T094_HELD_OUT_KEYS
        all(isnan, @view E_teach[:, t094_key_index(k), :]) ||
            error("the held-out key $k was filled into E_teach: a split leak")
    end
    for k in T094_TRAIN_KEYS
        all(isfinite, @view E_teach[:, t094_key_index(k), :]) ||
            error("E_teach has non-finite values at the training key $k")
    end
    rec_vals = [E_rec[v, i, s, n] for v in 1:V for i in 1:NKEYS for s in 1:S for n in 1:P
                if rec_mask[v, i]]
    all(isfinite, rec_vals) || error("E_rec has non-finite values at recorded cells")
    missing_cells = [(k, l) for k in T094_RECORDING_KEYS for l in T094_RECORDING_LAYERS
                      if !rec_mask[t094_train_index(l), t094_key_index(k)]]
    @printf("recorded cells: %d of %d (missing: %s)\n", count(rec_mask),
        length(T094_RECORDING_KEYS) * length(T094_RECORDING_LAYERS),
        join(["$(t094_note_name(k)) v$l" for (k, l) in missing_cells], ", "))
    teach_vals = [E_teach[v, t094_key_index(k), n] for k in T094_TRAIN_KEYS for v in 1:V for n in 1:P]
    @printf("E_rec at recorded cells: [%.1f, %.1f] dB; E_teach at the %d training keys: [%.1f, %.1f] dB\n",
        minimum(rec_vals), maximum(rec_vals), length(T094_TRAIN_KEYS),
        minimum(teach_vals), maximum(teach_vals))

    cache_license = inherited_license([T094_SALAMANDER_SOURCE["license"], rmeta["teacher_license"]])
    teacher_src = Dict{String,Any}(
        "name" => rmeta["teacher_entry_name"],
        "author" => rmeta["teacher_author"],
        "license" => rmeta["teacher_license"],
        "sha256" => rmeta["teacher_model_sha256"],
        "attribution" => rmeta["teacher_attribution"],
    )
    manifest = Dict{String,Any}(
        "name" => "t094-fitting-cache", "model_version" => T094_MODEL_VERSION,
        "license" => cache_license,
        "sources" => Any[T094_SALAMANDER_SOURCE, teacher_src],
        "tasks" => ["T-094"], "window_s" => window,
        "teacher_entry_name" => rmeta["teacher_entry_name"],
        "teacher_model_sha256" => rmeta["teacher_model_sha256"],
        "teacher_commit" => rmeta["teacher_commit"],
        "teacher_license" => rmeta["teacher_license"],
        "quality" => rmeta["quality"],
        "variant" => rmeta["variant"],
        "missing_recording_cells" => ["$(t094_note_name(k)) v$l" for (k, l) in missing_cells],
        "note" => "T-094 fitting cache: E_rec from the Salamander recordings at the 24 recording " *
                  "keys, E_teach from the verified teacher renders; not a plugin model")
    write_model(out;
        tensors = Dict{String,Array}(
            "E_rec" => Float32.(E_rec), "E_teach" => Float32.(E_teach),
            "rec_mask" => UInt8.(rec_mask), "npart" => UInt16.(T_rec.npart),
            "layer_vel" => Float32.(T094_LAYER_VELOCITIES[T094_TRAIN_LAYERS])),
        manifest = manifest)
    println("wrote $out (E_rec, E_teach, rec_mask, npart, layer_vel; teacher $(rmeta["teacher_entry_name"]), license $cache_license)")
end

# ---------------------------------------------------------------------------------------
# select: nested velocity/key cross-validation, strictly inside the recording split

struct T094Note
    key::Int
    layer::Int
    vel::Float64
    ref::Matrix{Float64}      # the Salamander recording, onset-aligned
    teach::Matrix{Float64}   # the teacher render (diagnostic)
    cref::Float64            # the recording's spectral centroid
end

struct T094Score
    raw::Float64
    aligned::Float64
    teacher::Float64
    cents::Float64
end

t094_mean(v) = isempty(v) ? NaN : sum(v) / length(v)
t094_finite_mean(v) = t094_mean(filter(isfinite, v))

"Render every note through `T` (multithreaded) and score it against recording and teacher."
function t094_score_notes(T, notes)
    out = Vector{T094Score}(undef, length(notes))
    Threads.@threads :greedy for j in eachindex(notes)
        n = notes[j]
        y = render_events(T, [Event(0, ON, n.key, n.vel)], T094_NS)
        m = mrstft_distance(n.ref, y, FS)
        mt = mrstft_distance(n.teach, y, FS)
        c = spectral_centroid(y, FS)
        cents = n.cref > 0 && isfinite(c) && c > 0 ? abs(1200 * log2(c / n.cref)) : NaN
        out[j] = T094Score(m.raw_db, m.aligned_db, 0.5 * (mt.raw_db + mt.aligned_db), cents)
    end
    return out
end

function t094_row(stage, mode, lv, lk, per)
    return (; stage, mode, lambda_vel = lv, lambda_key = lk,
        val_score = t094_finite_mean([0.5 * (p.raw + p.aligned) for p in per]),
        raw_db = t094_finite_mean([p.raw for p in per]),
        aligned_db = t094_finite_mean([p.aligned for p in per]),
        centroid_mae_cents = t094_finite_mean([p.cents for p in per]),
        teacher_score = t094_finite_mean([p.teacher for p in per]),
        n_notes = length(per))
end

function t094_write_csv(path, rows)
    mkpath(dirname(path))
    open(path, "w") do io
        println(io, "stage,mode,lambda_vel,lambda_key,val_score,raw_db,aligned_db,",
                  "centroid_mae_cents,teacher_score,n_notes")
        for r in rows
            @printf(io, "%s,%s,%.2f,%.2f,%.4f,%.4f,%.4f,%.2f,%.4f,%d\n", r.stage, r.mode,
                r.lambda_vel, r.lambda_key, r.val_score, r.raw_db, r.aligned_db,
                r.centroid_mae_cents, r.teacher_score, r.n_notes)
        end
    end
    println(path)
end

function t094_write_toml(path, content)
    mkpath(dirname(path))
    open(io -> TOML.print(io, content; sorted = true), path, "w")
    println(path)
end

function t094_select(opts)
    renders = get(opts, "--renders", T094_RENDERS)
    extracted = get(opts, "--extracted", T094_EXTRACTED)
    results = get(opts, "--results", T094_RESULTS)
    _, _, rec_mask, npart, cache_man = t094_load_extracted(extracted)
    window = Float64(get(cache_man, "window_s", 0.5))
    T_rec, _ = t094_recording_basis()
    npart == T_rec.npart ||
        error("the extracted cache's npart differs from the recording basis; re-run the fit subcommand")
    vel12 = T094_LAYER_VELOCITIES[T094_TRAIN_LAYERS]
    contact12 = contact_table(vel12)
    for k in T094_RECORDING_KEYS, l in T094_RECORDING_LAYERS
        isfile(t094_salamander_wav(k, l)) ||
            error("the Salamander sample $(t094_note_name(k))v$l is missing under $SAMPLES; ",
                  "run training/scripts/download.jl salamander")
        isfile(t094_teacher_wav(renders, k, l)) ||
            error("the teacher render k$(k)_v$(l) is missing under $renders; run the render subcommand")
    end
    cache = Dict{Tuple{Int,Int},T094Note}()
    note(k, l) = get!(cache, (k, l)) do
        ref = t094_onset_clip(t094_salamander_wav(k, l), T094_CLIP_S)
        T094Note(k, l, T094_LAYER_VELOCITIES[l], ref,
            t094_head_clip(t094_teacher_wav(renders, k, l), T094_CLIP_S), spectral_centroid(ref, FS))
    end
    fold_keys(f) = T094_RECORDING_KEYS[1+f : 4 : end-1]     # the 22 interior keys, 4 folds,
    #                                              endpoints 21 and 105 anchored (never held out)
    rows = NamedTuple[]

    # Helper: leak-free velocity CV on `active_rec_keys` (rebuilding basis, attack, and E_teach
    # with each held-out layer L completely excluded — fixes H3!)
    run_vel_cv(exclude_keys) = begin
        active_rec = setdiff(T094_RECORDING_KEYS, exclude_keys)
        active_train = setdiff(T094_TRAIN_KEYS, exclude_keys)
        held_k = sort(vcat(T094_HELD_OUT_KEYS, exclude_keys))
        vfolds = Dict{Int,Any}()
        for L in T094_CV_LAYERS
            Tv, sv = t094_recording_basis(; exclude_keys, exclude_layers = [L])
            Er_v, rm_v = t094_build_rec_arrays(Tv, sv)
            Et_v = t094_extract_teacher(Tv, renders, active_rec, T094_TRAIN_LAYERS; window)
            av = t094_attack_layers(Tv)
            notes_v = [note(k, L) for k in active_rec
                       if rec_mask[t094_train_index(L), t094_key_index(k)]]
            vfolds[L] = (Tv, Er_v, rm_v, Et_v, av, notes_v)
        end
        vrows = NamedTuple[]
        for mode in (:delta, :direct), lv in t094_lambdas(mode)
            per = T094Score[]
            for L in T094_CV_LAYERS
                Tv, Er_v, rm_v, Et_v, av, notes_v = vfolds[L]
                E_out = combine_excitations(Er_v, Et_v, rm_v, vel12; mode = mode,
                    lambda_vel = lv, lambda_key = 0.0, train_keys = active_train,
                    rec_keys = active_rec, held_out_keys = held_k, npart = Tv.npart)
                T = t094_tables12(Tv, E_out, av, contact12)
                append!(per, t094_score_notes(T, notes_v))
            end
            push!(vrows, t094_row("velocity_cv", mode, lv, 0.0, per))
        end
        return vrows
    end

    # ---- velocity CV (leak-free per-layer rebuild on all 24 recording keys) -----------------
    vel_rows = run_vel_cv(Int[])
    for row in vel_rows
        push!(rows, row)
        @printf("velocity CV: mode %-6s lambda_vel %.2f -> val %.3f (teacher %.3f, %d notes)\n",
            row.mode, row.lambda_vel, row.val_score, row.teacher_score, row.n_notes)
    end
    best_vel = Dict{Symbol,NamedTuple}()
    for mode in (:delta, :direct)
        best_vel[mode] = select_best_candidate([r for r in vel_rows if r.mode == mode];
                                               tie_tol = T094_TIE_TOL)
    end
    baseline_vel_row = only([r for r in vel_rows if r.mode === :delta && r.lambda_vel == 0.0])

    # ---- key CV: 4-fold nested over interior recording keys (fixes H2 + H3) -----------------
    # Each fold rebuilds Tf (excluding fk from samples, attack, fast_law, damper_law),
    # re-extracts E_teach_f against Tf on allowed keys, and picks inner lambda_vel_f strictly
    # on that fold's training keys (never touching fk!).
    fold_data = Dict{Int,Any}()
    for f in 1:4
        fk = fold_keys(f)
        Tf, sf = t094_recording_basis(; exclude_keys = fk)
        Er_f, rm_f = t094_build_rec_arrays(Tf, sf)
        Et_f = t094_extract_teacher(Tf, renders, setdiff(T094_TRAIN_KEYS, fk), T094_TRAIN_LAYERS; window)
        af = t094_attack_layers(Tf)
        inner_v = run_vel_cv(fk)
        inner_lv = Dict(m => select_best_candidate([r for r in inner_v if r.mode == m];
                                                   tie_tol = T094_TIE_TOL).lambda_vel
                        for m in (:delta, :direct))
        notes_f = [note(k, l) for k in fk for l in T094_RECORDING_LAYERS
                   if rec_mask[t094_train_index(l), t094_key_index(k)]]
        fold_data[f] = (fk, Tf, Er_f, rm_f, Et_f, af, inner_lv, notes_f)
    end
    key_eval(mode, lk; force_lv = nothing) = begin
        per = T094Score[]
        for f in 1:4
            fk, Tf, Er_f, rm_f, Et_f, af, inner_lv, notes_f = fold_data[f]
            lv = force_lv === nothing ? inner_lv[mode] : force_lv
            E_out = combine_excitations(Er_f, Et_f, rm_f, vel12; mode = mode,
                lambda_vel = lv, lambda_key = lk, train_keys = setdiff(T094_TRAIN_KEYS, fk),
                rec_keys = setdiff(T094_RECORDING_KEYS, fk),
                held_out_keys = sort(vcat(T094_HELD_OUT_KEYS, fk)), npart = Tf.npart)
            T = t094_tables12(Tf, E_out, af, contact12)
            append!(per, t094_score_notes(T, notes_f))
        end
        return per
    end
    key_rows = NamedTuple[]
    best_key_by_mode = Dict{Symbol,NamedTuple}()
    for mode in (:delta, :direct)
        lv = best_vel[mode].lambda_vel
        mode_rows = NamedTuple[]
        for lk in t094_lambdas(mode)
            row = t094_row("key_cv", mode, lv, lk, key_eval(mode, lk))
            push!(mode_rows, row)
            push!(key_rows, row)
            push!(rows, row)
            @printf("key CV: mode %-6s lambda_vel %.2f lambda_key %.2f -> val %.3f (teacher %.3f, %d notes)\n",
                mode, lv, lk, row.val_score, row.teacher_score, row.n_notes)
        end
        best_key_by_mode[mode] = select_best_candidate(mode_rows; tie_tol = T094_TIE_TOL)
    end
    # the recording-only baseline: :delta with both lambdas forced to 0 (the teacher fully off)
    baseline_key_row = t094_row("baseline", :delta, 0.0, 0.0, key_eval(:delta, 0.0; force_lv = 0.0))
    push!(rows, baseline_key_row)

    # ---- the selection: the best (mode, lambda_vel, lambda_key) by combined CV scores --------
    combined_cands = [
        (; mode, lambda_vel = best_vel[mode].lambda_vel, lambda_key = best_key_by_mode[mode].lambda_key,
         val_score = 0.5 * (best_vel[mode].val_score + best_key_by_mode[mode].val_score),
         teacher_score = 0.5 * (best_vel[mode].teacher_score + best_key_by_mode[mode].teacher_score))
        for mode in (:delta, :direct)
    ]
    winner = select_best_candidate(combined_cands; tie_tol = T094_TIE_TOL)
    best_key = best_key_by_mode[winner.mode]
    sel_vel = best_vel[winner.mode]
    t094_write_csv(joinpath(results, T094_CV_CSV), rows)
    t094_write_toml(joinpath(results, "t094_selection.toml"), Dict{String,Any}(
        "mode" => string(best_key.mode),
        "lambda_vel" => best_key.lambda_vel,
        "lambda_key" => best_key.lambda_key,
        "vel_cv_score" => sel_vel.val_score,
        "key_cv_score" => best_key.val_score,
        "baseline_vel_cv_score" => baseline_vel_row.val_score,
        "baseline_key_cv_score" => baseline_key_row.val_score,
        "teacher_score" => best_key.teacher_score,
        "tie_tol" => T094_TIE_TOL,
        "best_lambda_vel" => Dict{String,Any}("delta" => best_vel[:delta].lambda_vel,
                                             "direct" => best_vel[:direct].lambda_vel),
        "split" => Dict{String,Any}(
            "recording_keys" => T094_RECORDING_KEYS, "recording_layers" => T094_RECORDING_LAYERS,
            "train_layers" => T094_TRAIN_LAYERS, "n_train_keys" => length(T094_TRAIN_KEYS),
            "held_out_keys" => T094_HELD_OUT_KEYS, "held_out_layers" => T094_HELD_OUT_LAYERS,
            "cv_layers" => collect(T094_CV_LAYERS), "n_folds" => 4),
        "scoring" => Dict{String,Any}(
            "val_score" => "mean over notes of 0.5 * (mrstft raw_db + aligned_db) against the Salamander recording",
            "teacher_score" => "the same distance against the teacher render (diagnostic only)",
            "clip_s" => T094_CLIP_S)))
    @printf("selected: mode %s, lambda_vel %.2f, lambda_key %.2f (vel CV %.3f, key CV %.3f; ",
        best_key.mode, best_key.lambda_vel, best_key.lambda_key, sel_vel.val_score, best_key.val_score)
    @printf("baselines: vel %.3f, key %.3f)\n", baseline_vel_row.val_score, baseline_key_row.val_score)
end

# ---------------------------------------------------------------------------------------
# export: the student, the 24-key baseline and the teacher-only ablation

"Write, validate and golden-check one format-v8 model directory (t007's build pattern)."
function t094_write_model(dir, T, C, man, golden)
    rm(dir; recursive = true, force = true)
    write_piano_model(dir; tensors = piano_tensors(T, C; extra_curves = t094_damper_curves()),
        manifest = man, golden)
    r = validate_piano_model(dir)
    r.golden["output"] == golden["output"] ||
        error("the golden vectors of $dir changed on the way through the model file")
    return r
end

function t094_export(opts)
    teacher = get(opts, "--teacher", T094_TEACHER)
    extracted = get(opts, "--extracted", T094_EXTRACTED)
    selection = get(opts, "--selection", T094_SELECTION)
    student_dir = get(opts, "--student-dir", T094_STUDENT)
    baseline_dir = get(opts, "--baseline-dir", T094_BASELINE)
    teacher_only_dir = get(opts, "--teacher-only-dir", T094_TEACHER_ONLY)
    model_version = get(opts, "--model-version", T094_MODEL_VERSION)
    isfile(selection) || error("the selection is missing ($selection); run the select subcommand")
    sel = TOML.parsefile(selection)
    mode = Symbol(sel["mode"])
    mode in (:delta, :direct) || error("the selection's mode $(sel["mode"]) is not :delta or :direct")
    lv = Float64(sel["lambda_vel"])
    lk = Float64(sel["lambda_key"])
    E_rec, E_teach, rec_mask, npart, cache_man = t094_load_extracted(extracted)
    # M1: verify --teacher matches the exact teacher recorded in the extracted cache
    quality = String(get(cache_man, "quality", "reference"))
    variant = String(get(cache_man, "variant", "fitted"))
    tentry = teacher_source_entry(teacher; quality, variant)
    cache_name = get(cache_man, "teacher_entry_name", nothing)
    cache_sha = get(cache_man, "teacher_model_sha256", nothing)
    cache_lic = get(cache_man, "teacher_license", nothing)
    (cache_name == tentry["name"] && cache_sha == tentry["sha256"] && cache_lic == tentry["license"]) ||
        error("--teacher $teacher ($(tentry["name"]), sha256=$(tentry["sha256"][1:12]), $(tentry["license"])) " *
              "does not match extracted cache ($cache_name, sha256=$(string(cache_sha)[1:min(12,end)]), $cache_lic)")
    T_rec, _ = t094_recording_basis()
    vel12 = T094_LAYER_VELOCITIES[T094_TRAIN_LAYERS]
    attack12 = t094_attack_layers(T_rec)
    contact12 = contact_table(vel12)
    has_noises() || error("T-057's noises table is missing ($NOISES_TABLE); run t057_noises.jl fit")
    C = curves()
    commit = git_commit()
    julia_sha = file_sha(joinpath(ROOT, "training", "Manifest.toml"))
    @printf("export: selected mode %s, lambda_vel %.2f, lambda_key %.2f (from %s)\n", mode, lv, lk, selection)

    # 1. the student: recordings + teacher on the 12 training layers
    E_out = combine_excitations(E_rec, E_teach, rec_mask, vel12;
        mode = mode, lambda_vel = lv, lambda_key = lk, npart = npart)
    T0 = t094_tables12(T_rec, E_out, attack12, contact12)
    T = with_noises(T0, t094_noises_table(T0))
    golden, _ = golden_set(T)
    man = student_manifest(T, Any[T094_SALAMANDER_SOURCE], teacher;
        name = "salamander-c5-student", model_version = model_version, commit = commit,
        julia_manifest_sha256 = julia_sha, tasks = vcat(T094_STUDENT_TASKS, ["T-094"]),
        quality = quality, variant = variant,
        golden = T094_GOLDEN, damper = t094_damper_manifest())
    t094_write_model(student_dir, T, C, man, golden)
    @printf("student: %s (%d velocity layers, license %s)\n", student_dir, length(T.layer_vel), man["license"])

    # 2. the 24-key leakage-free baseline: the recordings alone, zero teacher data
    T_b = with_noises(T_rec, t094_noises_table(T_rec))
    golden_b, _ = golden_set(T_b)
    man_b = piano_manifest(T_b; name = "salamander-c5-baseline24", model_version = model_version,
        channel_names = ["Salamander mic 1", "Salamander mic 2"], license = "CC-BY-4.0",
        sources = Any[T094_SALAMANDER_SOURCE],
        fit = Dict{String,Any}("commit" => commit, "julia_manifest_sha256" => julia_sha,
            "tasks" => vcat(T094_BASELINE_TASKS, ["T-094"])),
        golden = T094_GOLDEN, damper = t094_damper_manifest())
    t094_write_model(baseline_dir, T_b, C, man_b, golden_b)
    @printf("baseline: %s (%d velocity layers, recordings only)\n", baseline_dir, length(T_b.layer_vel))

    # 3. the teacher-only ablation: no recordings at all, the teacher everywhere
    E_t = combine_excitations(E_rec, E_teach, rec_mask, vel12; mode = :teacher_only, npart = npart)
    T_t0 = t094_tables12(T_rec, E_t, attack12, contact12)
    T_t = with_noises(T_t0, t094_noises_table(T_t0))
    golden_t, _ = golden_set(T_t)
    man_t = student_manifest(T_t, Any[], teacher; name = "salamander-c5-teacher-only",
        model_version = model_version, commit = commit, julia_manifest_sha256 = julia_sha,
        quality = quality, variant = variant,
        tasks = ["T-094"], golden = T094_GOLDEN, damper = t094_damper_manifest())
    t094_write_model(teacher_only_dir, T_t, C, man_t, golden_t)
    @printf("teacher-only ablation: %s (license %s)\n", teacher_only_dir, man_t["license"])
end

# ---------------------------------------------------------------------------------------
# check: the exported student model

function t094_check(opts)
    dir = get(opts, "--student-dir", T094_STUDENT)
    r = validate_piano_model(dir)
    man = r.manifest
    man["format_version"] == 8 ||
        error("format_version is $(man["format_version"]), expected 8")
    man["model"] == "measured-modal" || error("model is $(man["model"]), expected measured-modal")
    tasks = String.(man["fit"]["tasks"])
    "T-094" in tasks || error("T-094 is not in fit.tasks")
    entry = [s for s in man["sources"] if s isa AbstractDict && haskey(s, "sha256") &&
             occursin("quality=reference", string(get(s, "author", ""))) &&
             occursin("commit=", string(get(s, "author", "")))]
    isempty(entry) && error("the teacher's provenance entry (sha256, quality=reference, commit) is missing from sources")
    occursin(r"\A[0-9a-f]{64}\z", String(entry[1]["sha256"])) ||
        error("teacher source sha256 is not a 64-char hex digest")
    if haskey(opts, "--teacher")
        want_t = teacher_source_entry(opts["--teacher"])
        (entry[1]["name"] == want_t["name"] && entry[1]["sha256"] == want_t["sha256"] &&
         entry[1]["license"] == want_t["license"] && entry[1]["author"] == want_t["author"]) ||
            error("student teacher source $(entry[1]["name"]) does not match --teacher $(opts["--teacher"])")
    end
    license = man["license"]
    want_license = inherited_license(String[s["license"] for s in man["sources"]])
    license == want_license ||
        error("the licence $license does not match the sources' inherited licence $want_license")
    attack_keys = Int.(r.tensors["attack.keys"])
    leak = intersect(attack_keys, T094_HELD_OUT_KEYS)
    isempty(leak) || error("the attack table covers the held-out keys $(collect(leak))")
    if haskey(r.tensors, "noise.release_keys")
        rkeys = Int.(r.tensors["noise.release_keys"])
        rleak = intersect(rkeys, T094_HELD_OUT_KEYS)
        isempty(rleak) || error("noise.release_keys covers the held-out keys $(collect(rleak))")
    end
    if haskey(r.tensors, "noise.pedal_breath_excite_db")
        pb = r.tensors["noise.pedal_breath_excite_db"]
        np = r.tensors["string.n_partials"]
        for i in 1:NKEYS, s in axes(pb, 2), n in 1:np[i, s]
            pb[i, s, 1, n] < -20.0 ||
                error("suspicious pedal_breath_excite_db=$(pb[i, s, 1, n]) dB at key $(i + 20) s=$s n=$n")
        end
    end
    @printf("OK %s/%s: format %s v%d, model %s, %d velocity layers, license %s\n",
        man["name"], man["model_version"], man["format"], man["format_version"], man["model"],
        man["velocity_layers"], license)
    @printf("   teacher source: %s (sha256 %s...)\n", entry[1]["name"], entry[1]["sha256"][1:16])
    @printf("   tasks: %s; attack keys: %d (none held out); sources: %d\n",
        join(tasks, ", "), length(attack_keys), length(man["sources"]))
end

# ---------------------------------------------------------------------------------------
# The CLI

function t094_usage()
    println(join([
        "Usage: julia --project=training -t 8 training/scripts/t094_teach_modal.jl <command> [options]",
        "",
        "T-094: teach the first measured-modal student from the Salamander recordings and offline",
        "Reference-tier renders of the salamander-c5-physical teacher (T-087 D2/D4, ADR-0007/0010).",
        "",
        "Commands:",
        "  render [--teacher DIR] [--out DIR] [--bin PATH] [--duration S] [--reuse]",
        "      Render the 83-key x 12-layer teacher grid (996 notes) with",
        "      instruments-demos eval-notes --quality reference --variant fitted.",
        "      Defaults: --teacher models/piano/salamander-c5-physical/2026-12-10,",
        "      --out data/t094/teacher_renders, --bin target/release/instruments-demos,",
        "      --duration 2.5. --reuse skips the render when the stamp and all WAVs match.",
        "  fit [--renders DIR] [--out DIR] [--window S]",
        "      Extract E_rec (the 24-key leakage-free recording basis) and E_teach (the per-partial",
        "      teacher excitation of all 996 renders) into the fitting cache.",
        "      Defaults: --renders data/t094/teacher_renders, --out data/t094/extracted,",
        "      --window 0.5.",
        "  select [--renders DIR] [--extracted DIR] [--results DIR]",
        "      Nested velocity/key cross-validation strictly on the 24 recording keys x 6 recording",
        "      layers; writes t094_cv.csv and t094_selection.toml. Defaults: --renders",
        "      data/t094/teacher_renders, --extracted data/t094/extracted,",
        "      --results training/results/salamander.",
        "  export [--teacher DIR] [--extracted DIR] [--selection TOML] [--student-dir DIR]",
        "         [--baseline-dir DIR] [--teacher-only-dir DIR] [--model-version V]",
        "      Build and validate the student, the 24-key recording-only baseline and the",
        "      teacher-only ablation (format-v8 measured-modal models with golden vectors).",
        "      Defaults: --selection training/results/salamander/t094_selection.toml, --student-dir",
        "      models/piano/salamander-c5-student/2026-12-14, --baseline-dir data/t094/baseline24,",
        "      --teacher-only-dir data/t094/teacher_only, --model-version 2026-12-14.",
        "  check [--student-dir DIR]",
        "      Validate the exported student model and its manifest provenance.",
        "  --help | -h | help",
        "      Show this usage.",
        "",
    ], "\n"))
end

"t022's option parser: options take a value, flags do not, duplicates are refused."
function t094_arguments(args; options = (), flags = ())
    values = Dict{String,String}()
    i = 1
    while i <= length(args)
        a = args[i]
        if a in flags
            haskey(values, a) && error("duplicate option $a")
            values[a] = "true"
        elseif a in options
            haskey(values, a) && error("duplicate option $a")
            i += 1
            (i <= length(args) && !startswith(args[i], "--")) || error("$a requires a value")
            values[a] = args[i]
        else
            error("unexpected argument $a")
        end
        i += 1
    end
    return values
end

function t094_main(args)
    isempty(args) && (t094_usage(); return)
    cmd = args[1]
    cmd in ("--help", "-h", "help") && (t094_usage(); return)
    rest = args[2:end]
    if cmd == "render"
        t094_render(t094_arguments(rest; options = ("--teacher", "--out", "--bin", "--duration"),
            flags = ("--reuse",)))
    elseif cmd == "fit"
        t094_fit(t094_arguments(rest; options = ("--teacher", "--renders", "--out", "--window")))
    elseif cmd == "select"
        t094_select(t094_arguments(rest; options = ("--renders", "--extracted", "--results")))
    elseif cmd == "export"
        t094_export(t094_arguments(rest; options = ("--teacher", "--extracted", "--selection",
            "--student-dir", "--baseline-dir", "--teacher-only-dir", "--model-version")))
    elseif cmd == "check"
        t094_check(t094_arguments(rest; options = ("--student-dir", "--teacher")))
    else
        t094_usage()
        error("unknown command $cmd (render, fit, select, export, check)")
    end
    return
end

if abspath(PROGRAM_FILE) == @__FILE__
    t094_main(ARGS)
end
