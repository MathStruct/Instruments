# T-051: fit, build and compare Salamander's two soft excitation layers.
# julia --project=training -t 8 training/scripts/t051_soft_layers.jl fit|model|compare|smoke

include(joinpath(@__DIR__, "t062_fast.jl"))  # includes the T-007, T-038 and T-037 drivers

# T-035 also includes T-007 via T-050 and T-048. Keep that chain in its own namespace.
module SoftLayerMeasures51
include(joinpath(@__DIR__, "t035_tilt.jl"))
end
using .SoftLayerMeasures51: partials48, bands48, hw48, POST48, band_power, tilt35, NMAX35
using InstrumentsTraining.ReferencePiano: ON, attack_db

const OUT51 = joinpath(ROOT, "data", "t051")
const SOFT_LAYERS51 = (1, 2)
const SOFT_VEL51 = (13.5, 30.5)
const LAYERS51 = [SOFT_LAYERS51..., LAYERS...]
const LAYER_VEL51 = [SOFT_VEL51..., LAYER_VEL...]
const LAW_NAMES51 = ("log_alpha_s", "log_beta_s", "log_alpha_d", "log_beta_d")
const RENDER_KEYS51 = ["C2", "C4", "A4", "F#5"]
const SMOKE_KEYS51 = ["C4", "F#1"]

function law_coeffs51(table)
    θ = zeros(NCURVE)
    for (l, name) in enumerate(LAW_NAMES51), (s, segment) in enumerate(table[name]["segments"])
        for (i, coefficient) in enumerate(segment["coeffs"])
            θ[coef_index(l, s, i-1)] = coefficient
        end
    end
    return θ
end

load_curves37_51(path = joinpath(T006, "t037_curves.toml")) = law_coeffs51(TOML.parsefile(path))

function load_curves38_51(path = joinpath(T006, "t038_curves.toml"))
    table = TOML.parsefile(path)
    θ = vcat(law_coeffs51(table), zeros(ndevcoef(NDEV)))
    for (w, name) in enumerate(("dev_slow", "dev_prompt"))
        for (n, segments) in zip(table[name]["partials"], table[name]["segments"]), (s, segment) in enumerate(segments)
            for (i, coefficient) in enumerate(segment["coeffs"])
                θ[dev_index(n, w, s, i-1)] = coefficient
            end
        end
    end
    return θ
end

function eb0_51(s, Θ; iters)
    P = s.P   # onsets held at B0's, as T-038 holds them (tail_mask)
    θ = copy(s.θB)
    θ[3:6] .= curve_laws(Θ, s.key)
    d = curve_devs(Θ, s.key, NDEV)
    for (i, n) in enumerate(P.cfg.ns)
        n <= NDEV || continue
        θ[joint_index(P.cfg, i, :ds)] = d[n, 1]
        θ[joint_index(P.cfg, i, :dp)] = d[n, 2]
    end
    # Initialise the level against the held rates before the EB0 fit.
    s.key >= LEVEL_START_FROM && (θ = level_start(P, θ))
    keep = copy(P.mask)
    P.mask[3:6] .= 0
    P.mask[dev_indices(P.cfg, NDEV)] .= 0
    fit!(θ, P; iters, lr = 0.02)
    P.mask .= keep
    return θ
end

function fast_sample51(s, θ, C, σf; refine_iters)
    # B0 may put a soft sample's onset a few samples before the window (A0 v1, F#7 v1: ~0.25 ms);
    # the fast refit starts at the window then.
    x, fs, t0 = sample_window(s.note, s.vel, max(onset_s(θ), 0.0))
    v = SOFT_VEL51[s.vel]
    L = Float64(Float32(contact_law(s.key, v))) * fs
    hw = min(f0_of(C, s.key) / 2, HALFWIDTH_MAX)
    d3 = d3_starts(s.note, s.vel)
    fits = map(Iterators.product(1:2, 1:min(FAST_PARTIALS, nparts(θ)))) do (c, n)
        f, _, _ = KeyboardFit.joint_partial(θ, 2, n, n, c)
        b = exp(θ[joint_index(s.P.cfg, n, :fb)])
        f, _ = start_of(Dict("f_hz" => repr(f), "beat_hz" => repr(b)), d3, c)
        σp, σs = rates(C, s.key, n)
        maxdf = min(max(MAXDF_MIN, f * (exp2(MAXDF_CENTS / 1200) - 1)), hw / 2)
        q = fast_refit(view(x, :, c), fs, t0, L, f, b, σp, σs;
                       halfwidth = hw, maxdf, beat_free = false, σf = σf(s.key, n), refine_iters)
        (; n, c, σp, σs, q...)
    end
    return (; s.note, s.vel, s.key, fits = vec(fits))
end

function fit_sample51(parent, note, vel, Θ37, Θ38, C, σf; iters37, iters38, refine_iters)
    checkpoint = joinpath(parent, "$(note)v$(vel)")
    isdir(checkpoint) && return false
    started = time()
    s = prepare(note, vel)
    s === nothing && error("T-037 could not track either mic for $(note)v$(vel)")
    # Identical A and B starts let T-037 apply its usual B0 mask and optimizer from θ0.
    θs, _ = stage_b0([s], [s.θ0], Θ37; iters = iters37)
    b0_elapsed = time() - started
    tail = prepare_tail(note, vel, only(θs))
    θ = eb0_51(tail, Θ38; iters = iters38)
    eb0_elapsed = time() - started - b0_elapsed
    fast = fast_sample51(tail, θ, C, σf; refine_iters)
    fast_elapsed = time() - started - b0_elapsed - eb0_elapsed
    # Publish both files together after the entire sample finishes.
    mktempdir(parent) do tmp
        export_partials(Dict((note, vel) => θ), joinpath(tmp, "partials.csv"))
        write_fits(joinpath(tmp, "fast.csv"), [fast])
        mv(tmp, checkpoint)
    end
    @printf("Fit %sv%d in %.2f s (B0 %.2f, EB0 %.2f, fast %.2f)\n",
            note, vel, time() - started, b0_elapsed, eb0_elapsed, fast_elapsed)
    flush(stdout)
    return true
end

function merge_checkpoints51(path, files)
    header = readline(first(files))
    mktemp(dirname(path)) do tmp, io
        println(io, header)
        for file in files
            open(file) do input
                readline(input) == header || error("Unexpected CSV header in $file")
                foreach(line -> println(io, line), eachline(input))
            end
        end
        close(io)
        Base.Filesystem.rename(tmp, path)
    end
end

function fit51(out, results, notes; iters37 = ITERS_B0, iters38 = ITERS_EB0, refine_iters = 200)
    parent = mkpath(joinpath(out, "checkpoints"))
    mkpath(results)
    cases = [(note, vel) for note in sort(notes; by = note_midi) for vel in SOFT_LAYERS51]
    Θ37, Θ38, C, σf = load_curves37_51(), load_curves38_51(), curves(), fast_law()
    todo = [(note, vel) for (note, vel) in cases if !isdir(joinpath(parent, "$(note)v$(vel)"))]
    println("Fitting $(length(todo)) / $(length(cases)) samples ($(length(cases) - length(todo)) checkpointed)")
    isempty(todo) || tables()  # load T-006 once, before the threaded prepare calls
    Threads.@threads :greedy for (note, vel) in todo
        fit_sample51(parent, note, vel, Θ37, Θ38, C, σf; iters37, iters38, refine_iters)
    end
    for name in ("partials", "fast")
        path = joinpath(results, "t051_$name.csv")
        merge_checkpoints51(path, [joinpath(parent, "$(note)v$(vel)", "$name.csv") for (note, vel) in cases])
        println("Wrote $path")
    end
end

function soft_tables51(shipped_samples, soft_samples, C, shipped)
    T, _ = build_tables(vcat(shipped_samples, soft_samples), C;
                        layers = LAYERS51, layer_vel = LAYER_VEL51, basis_layers = LAYERS)
    A = shipped.attack
    power = Array{Float64}(undef, length(LAYERS51), size(A.power_db)[2:end]...)
    for (v, vel) in enumerate(SOFT_VEL51), (j, key) in enumerate(A.keys)
        power[v, j, :, :, :] .= attack_db(shipped, key, vel)
    end
    power[3:end, :, :, :, :] .= A.power_db
    return with_attack(T, AttackTable(A.keys, A.bands, A.step, power))
end

function print_sizes51(model_dir)
    @printf("Safetensors size (model.safetensors): shipped %d bytes, six-layer %d bytes\n",
            filesize(joinpath(MODEL_DIR, "model.safetensors")), filesize(joinpath(model_dir, "model.safetensors")))
end

function model51(out, results; smoke = false)
    C = curves()
    shipped_samples = load_samples38(; fast = true)
    shipped, _ = build_tables(shipped_samples, C; attack = true)
    soft = load_samples38(; fast = true, partials_path = joinpath(results, "t051_partials.csv"),
                          fast_path = joinpath(results, "t051_fast.csv"))
    T = soft_tables51(shipped_samples, soft, C, shipped)
    model_dir = joinpath(out, "model")
    meta = manifest(T)
    meta["model_version"] *= smoke ? "-t051-smoke" : "-t051"
    push!(meta["fit"]["tasks"], "T-051")
    golden, _ = golden_set(T)
    write_piano_model(model_dir; tensors = piano_tensors(T, C; extra_curves = damper_curves()), manifest = meta, golden)
    validate_piano_model(model_dir)
    println("Wrote $model_dir")
    print_sizes51(model_dir)
end

"Read the two actual artifacts for comparison, with the on-disk Float32 precision."
function read_tables51(dir, layers)
    m = read_model(dir)
    t = m.tensors
    f = Float64.(dropdims(t["partial.freq_hz"]; dims = 3))
    σ = Float64.(dropdims(t["partial.decay"]; dims = 3))
    E = Float64.(dropdims(t["partial.excite_db"]; dims = 4))
    G = dropdims(t["partial.out_gain"]; dims = 4)
    gain = complex.(Float64.(G[:, :, :, :, 1]), Float64.(G[:, :, :, :, 2]))
    A = AttackTable(Int.(t["attack.keys"]), Float64.(t["attack.band_hz"]),
                    m.manifest["attack"]["step_s"], Float64.(t["attack.power_db"]))
    return PianoTables(Float64(m.manifest["reference_rate_hz"]), Float64.(t["velocity.layers"]), layers,
                       Int.(t["string.n_partials"][:, 1]), Bool.(t["key.has_damper"]), f, σ,
                       Float64.(t["partial.damped_decay"]), E, gain, Float64.(t["key.contact_s"]), A)
end

function recording_levels51(rows)
    levels = Dict{Tuple{String,Int,Int},Dict{Int,Float64}}()
    for r in rows
        vel = parse(Int, r["velocity"])
        vel in (SOFT_LAYERS51..., 4) || continue
        a = sum(exp10(num(r, name) / 20) for name in ("a_p_db", "a_s_db") if !isempty(r[name]); init = 0.0)
        a > 0 || continue
        case = (r["note"], vel, parse(Int, r["channel"]))
        get!(levels, case, Dict{Int,Float64}())[parse(Int, r["n"])] = 20log10(a)
    end
    return levels
end

function model_levels51(T, key, vel, c)
    i = key - FIRST_KEY + 1
    E = excitation_db(T, key, vel)
    return [20log10(sum(abs(T.out_gain[c, i, s, n]) * exp10(E[s, n] / 20) for s in 1:2))
            for n in 1:T.npart[i]]
end

function onset_errors51(T, key, vel, c, rec, ref)
    levels = model_levels51(T, key, vel, c)
    baseline = model_levels51(T, key, LAYER_VEL[1], c)
    # Only partials both models have (they share the modal basis): a recorded partial above the
    # model's partial count would add the same floor term to both and measure the count, not the excitation.
    ns = sort([n for n in keys(rec) if n <= length(levels)])
    diffs = [levels[n] - rec[n] for n in ns]
    rms = isempty(diffs) ? NaN : sqrt(sum(abs2, diffs) / length(diffs))
    common = [n for n in ns if haskey(ref, n) && n <= length(levels) && n <= length(baseline)]
    rec_tilt = tilt35(Dict(n => rec[n] - ref[n] for n in common), NMAX35)[1]
    model_tilt = tilt35(Dict(n => levels[n] - baseline[n] for n in common), NMAX35)[1]
    return rms, model_tilt - rec_tilt, length(ns)
end

read_recording51(note, layer) = read_wav(joinpath(SAMPLES, "$(note)v$(layer).wav"))
event51(key, vel) = [Event(0, ON, key, Float64(vel))]

function band_levels51(x, fs, on, bands)
    return [10log10(sum(band_power(view(x, :, c), fs, (on .+ POST48)..., bands, hw48(first(bands)))))
            for c in axes(x, 2)]
end

function compare_note51(models, note, levels, bands)
    key = note_midi(note)
    rows = NamedTuple[]
    blank = Dict{Int,Float64}()
    for (layer, vel) in zip(SOFT_LAYERS51, SOFT_VEL51)
        x, fs = read_recording51(note, layer)
        on = (find_onset(vec(sum(x; dims = 2)), fs) - 1) / fs
        recband = band_levels51(x, fs, on, bands)
        for (name, T) in models
            y = render_events(T, event51(key, vel), round(Int, (POST48[2] + 0.01) * T.fs_ref))
            modelband = band_levels51(y, T.fs_ref, 0.0, bands)
            for c in axes(y, 2)
                rec = get(levels, (note, layer, c), blank)
                ref = get(levels, (note, 4, c), blank)
                rms, tilt, npart = onset_errors51(T, key, vel, c, rec, ref)
                push!(rows, (; note, key, layer, midi_velocity = vel, channel = c, model = name,
                              partials = npart, rms_db = rms, tilt_error_db_per_octave = tilt,
                              band_error_db = modelband[c] - recband[c]))
            end
        end
    end
    return rows
end

function report_compare51(rows)
    println("| Key | Layer | Mic | Model | RMS dB | Tilt error dB/oct | Band error dB |")
    println("| --- | --- | --- | --- | ---: | ---: | ---: |")
    for r in rows
        @printf("| %s | v%d | %d | %s | %.2f | %.2f | %.2f |\n",
                r.note, r.layer, r.channel, r.model, r.rms_db, r.tilt_error_db_per_octave, r.band_error_db)
    end
    println("\n| Register | Layer | Model | Key/mic rows | Median RMS dB | Median tilt error dB/oct | Median band error dB |")
    println("| --- | --- | --- | ---: | ---: | ---: | ---: |")
    for (register, lo, hi) in REGISTERS, layer in SOFT_LAYERS51, model in ("shipped", "six")
        rs = [r for r in rows if lo <= r.key <= hi && r.layer == layer && r.model == model]
        med(field) = let vals = filter(isfinite, getproperty.(rs, field))
            isempty(vals) ? NaN : median(vals)
        end
        @printf("| %s | v%d | %s | %d | %.2f | %.2f | %.2f |\n", register, layer, model, length(rs),
                med(:rms_db), med(:tilt_error_db_per_octave), med(:band_error_db))
    end
end

function render51(out, models, notes)
    dir = mkpath(joinpath(out, "renders"))
    for note in notes, (layer, vel) in zip(SOFT_LAYERS51, (13, 30))
        x, fs = read_recording51(note, layer)
        fs == FS || error("Unexpected sample rate for $(note)v$(layer): $fs")
        on = find_onset(vec(sum(x; dims = 2)), fs)
        n = min(round(Int, GOLDEN_SECONDS * fs), size(x, 1) - on + 1)
        write_wav(joinpath(dir, "$(note)v$(layer)_recording.wav"), x[on:on+n-1, :], fs)
        for (name, T) in models
            render_wav(T, "$(note)_midi$(vel)_$(name).wav", event51(note_midi(note), vel), n / fs; out = dir)
        end
    end
    println("Wrote WAVs to $dir")
end

function compare51(out, results, notes; render_notes = RENDER_KEYS51)
    model_dir = joinpath(out, "model")
    shipped = read_tables51(MODEL_DIR, LAYERS)
    models = (("shipped", shipped), ("six", read_tables51(model_dir, LAYERS51)))
    F = partials48(shipped)
    levels = recording_levels51(read_csv(joinpath(T006, "partials.csv")))
    rows = reduce(vcat, [compare_note51(models, note, levels, bands48(F, note_midi(note)))
                         for note in sort(notes; by = note_midi)])
    path = joinpath(results, "t051_compare.csv")
    open(path, "w") do io
        println(io, join(keys(first(rows)), ","))
        foreach(r -> println(io, join(values(r), ",")), rows)
    end
    println("Wrote $path")
    report_compare51(rows)
    render51(out, models, render_notes)
    print_sizes51(model_dir)
end

function main51(args)
    length(args) == 1 || error("usage: t051_soft_layers.jl fit | model | compare | smoke")
    mode = only(args)
    if mode == "fit"
        fit51(OUT51, T006, NAMES37)
    elseif mode == "model"
        model51(OUT51, T006)
    elseif mode == "compare"
        compare51(OUT51, T006, NAMES37)
    elseif mode == "smoke"
        out = joinpath(OUT51, "smoke")
        fit51(out, out, SMOKE_KEYS51; iters37 = 5, iters38 = 5, refine_iters = 5)
        model51(out, out; smoke = true)
        compare51(out, out, SMOKE_KEYS51; render_notes = SMOKE_KEYS51)
    else
        error("unknown mode $mode; expected fit, model, compare or smoke")
    end
end

if abspath(PROGRAM_FILE) == @__FILE__
    main51(ARGS)
end
