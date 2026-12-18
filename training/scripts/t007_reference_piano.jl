# T-007: the modal reference piano (Piano M2). Decisions H1–H7 (maintainer, Dec 2026) on
# docs/backlog/piano/t-007-modal-reference-piano.md.
#
#   julia --project=training -t 4 training/scripts/t007_reference_piano.jl export  # T-038 stage EB → t038_partials.csv
#   julia --project=training -t 4 training/scripts/t007_reference_piano.jl build   # tables, model directory, golden, renders
#   julia --project=training -t 4 training/scripts/t007_reference_piano.jl check   # against the recordings, leave-one-key-out
#
# `export` needs T-038's checkpoints (data/t038/env_b.csv); `build` only the committed results
# (t038_partials.csv, curves.toml, t038_curves.toml); `check` the Salamander samples.
# Output: training/results/salamander/t038_partials.csv, t007_check.csv (CC BY 4.0),
# models/piano/salamander-c5/<MODEL_VERSION>/, renders in data/t007/.

include(joinpath(@__DIR__, "t038_slow_tail.jl"))

using InstrumentsTraining: write_model, read_model
using InstrumentsTraining.Piano.PianoModelFile: write_piano_model, validate_piano_model
using InstrumentsTraining.Piano.ReferencePiano
using InstrumentsTraining.Piano.ReferencePiano: Curves, PianoTables, onset_s, NCOMP, FAST, FAST_PARTIALS, FIRST_KEY, ncomp
using InstrumentsTraining.Wav: write_wav
using InstrumentsTraining.Piano.ReleaseFit: ReleaseFit, DamperLaw, damper_rate
using SHA: sha256

const OUT7 = joinpath(ROOT, "data", "t007")
const PARTIALS38 = joinpath(T006, "t038_partials.csv")
const MODEL_VERSION = "2026-12-18"              # T-109 top keys: a fast partial 1 where the first 100 ms fell short (built by `t109_treble.jl build`); 2026-12-17: T-109 low bass on its recorded lines (built by `t109_low_bass.jl build`); 2026-12-16: T-108 attack noise from between the partials; 2026-12-09 (v6): T-057 mechanical noises (key release, pedal thump + physical string breath); 2026-12-07-r4 (v5): T-065 attack rises with the contact; r3: T-064 six layers; r2: T-063 parametric attack; 2026-12-07: T-062 fast fourth component
const MODEL_DIR = joinpath(ROOT, "models", "piano", "salamander-c5", MODEL_VERSION)
const LAYER_VEL = [40.0, 60.5, 92.5, 124.0]        # H3: middle of each layer's MIDI range (SFZ)
# T-051/T-064: Salamander v1 and v2 as excitation layers of their own (fitted with the rates held,
# `t051_soft_layers.jl fit`) below LAYERS, which stay the modal basis
const SOFT_LAYERS = [1, 2]
const SOFT_VEL = [13.5, 30.5]
const SOFT_PARTIALS = joinpath(T006, "t051_partials.csv")
const SOFT_FAST = joinpath(T006, "t051_fast.csv")
const FS = 48000
const GOLDEN_SECONDS = 2.0
# H9 (b): layers whose attack level is more than +6 dB above the recording's after the refit
# (`check` lists them) are left out and filled from the key's other layers like a missing one
const EXCLUDED = [("C7", 8), ("A7", 8)]
const ATTACK_REGISTERS = (("A0–B1", 21, 35), ("C2–F#3", 36, 54), ("A3–F#5", 57, 78), ("A5–F#6", 81, 90), ("A6–C8", 93, 108))
const LOO_KEYS = ["F#1", "D#3", "C4", "A4", "F#5"]  # leave-one-key-out (What 4)

curves() = Curves(TOML.parsefile(joinpath(T006, "curves.toml")), TOML.parsefile(joinpath(T006, "t038_curves.toml")))
layer_vel(L) = LAYER_VEL[findfirst(==(L), LAYERS)]

# ---------------------------------------------------------------------------------------
# export: stage EB's per-sample parameters, amplitudes and phases at the onset (H4)

function export_partials(d = load_thetas(joinpath(OUT38, "env_b.csv")), path = PARTIALS38)
    ks = sort(collect(keys(d)); by = k -> (note_midi(k[1]), k[2]))
    open(path, "w") do io
        println(io, "note,velocity,channel,n,f_hz,t_on_ms,a_p_db,sigma_p,phi_p,a_s_db,sigma_s,phi_s,a_b_db,beat_hz,phi_b")
        for (note, vel) in ks
            θ = d[(note, vel)]
            A, fb = sample_amplitudes(θ)
            t = onset_s(θ)
            for n in 1:size(A, 3), c in 1:2
                fn, σp, σs = KeyboardFit.joint_partial(θ, 2, n, n, c)
                q(z) = (20log10(abs(z)), angle(z))
                ap, φp = q(A[c, 1, n]); as, φs = q(A[c, 2, n]); ab, φb = q(A[c, 3, n])
                println(io, join((note, vel, c, n, repr(fn), repr(1000t), repr(ap), repr(σp), repr(φp), repr(as),
                                  repr(σs), repr(φs), repr(ab), repr(fb[n]), repr(φb)), ","))
            end
        end
    end
    println("wrote $(path): $(length(ks)) samples")
end

# T-062: the fast fourth component of partials 1–2 (`t062_fast.jl fit`): its rate over the keys
# and the amplitudes of all four components of those partials, refitted with that rate held
const FAST_TOML = joinpath(T006, "t062_fast.toml")
const FAST_CSV = joinpath(T006, "t062_fast.csv")
has_fast() = isfile(FAST_TOML) && isfile(FAST_CSV)

"The fast rate σf(key, n) (1/s) of `t062_fast.toml`: log σ linear between the sampled keys, held outside."
function fast_law(law = TOML.parsefile(FAST_TOML))
    return function (k, n)
        d = law["partial_$n"]; kn = Float64.(d["knots"]); v = Float64.(d["log_sigma"])
        k <= kn[1] && return exp(v[1])
        k >= kn[end] && return exp(v[end])
        j = findlast(<=(k), kn); w = (k - kn[j]) / (kn[j+1] - kn[j])
        return exp((1 - w) * v[j] + w * v[j+1])
    end
end

"The fitted samples from `t038_partials.csv`; with `fast`, partials 1–2 from `t062_fast.csv` with four components (T-062)."
function load_samples38(; fast = has_fast(), partials_path = PARTIALS38, fast_path = FAST_CSV)
    rows = read_csv(partials_path)
    groups = Dict{Tuple{String,Int},Vector{Dict{SubString{String},SubString{String}}}}()
    for r in rows
        push!(get!(groups, (r["note"], parse(Int, r["velocity"])), []), r)
    end
    fast_amplitudes = fast ? load_fast(fast_path) : nothing
    out = SampleFit[]
    for ((note, vel), rs) in sort(collect(groups); by = g -> (note_midi(g[1][1]), g[1][2]))
        m = maximum(parse(Int, r["n"]) for r in rs)
        A = zeros(ComplexF64, 2, fast ? FAST : NCOMP, m); fb = zeros(m)
        for r in rs
            n = parse(Int, r["n"]); c = parse(Int, r["channel"])
            A[c, 1, n] = exp10(num(r, "a_p_db") / 20) * cis(num(r, "phi_p"))
            A[c, 2, n] = exp10(num(r, "a_s_db") / 20) * cis(num(r, "phi_s"))
            A[c, 3, n] = exp10(num(r, "a_b_db") / 20) * cis(num(r, "phi_b"))
            fb[n] = num(r, "beat_hz")
        end
        (note, vel) in EXCLUDED && continue
        if fast       # the fits held T-038's beat, so `fb` stays
            Af, use = fast_amplitudes[(note, vel)]
            for n in 1:min(m, FAST_PARTIALS)
                use[n] && (A[:, :, n] .= Af[:, :, n])
            end
        end
        push!(out, SampleFit(note_midi(note), vel, A, fb))
    end
    return out
end

"""
`t062_fast.csv`: per sample the amplitudes [c, s, n] of the four components of partials 1–2 at
the strike (fitted with T-038's beat held) and whether partial n uses them (`use`: the fit describes its band and the fast component helps; otherwise T-038's three
components stay, with no fast one).
"""
function load_fast(path = FAST_CSV)
    d = Dict{Tuple{String,Int},Tuple{Array{ComplexF64,3},Vector{Bool}}}()
    for r in read_csv(path)
        A, use = get!(d, (r["note"], parse(Int, r["velocity"])), (zeros(ComplexF64, 2, FAST, FAST_PARTIALS), falses(FAST_PARTIALS)))
        c = parse(Int, r["channel"]); n = parse(Int, r["n"])
        use[n] = r["use"] == "1"
        for (s, a) in enumerate(("p", "s", "b", "f"))
            A[c, s, n] = exp10(num(r, "a_$(a)_db") / 20) * cis(num(r, "phi_$a"))
        end
    end
    return d
end

# T-039: the damper law (`t039_release_fit.jl fit`); without it, T-007's placeholder dampers
const DAMPER_LAW = joinpath(T006, "t039_damper.toml")
damper_law() = isfile(DAMPER_LAW) ? DamperLaw(TOML.parsefile(DAMPER_LAW)) : nothing

# T-042 D3: hammer contact time. The recordings do not resolve it (`t042_contact.jl measure`: the
# onset build-up at the mics is the soundboard's and the room's, the two mics disagree by up to
# 6×), so every key takes D3's fallback law: 4 ms at A0 to 1 ms at C8, log-linear over the keys,
# ×1.3 at the quietest layer to ×0.8 at the loudest (log-linear in velocity), clamped to 0.3–5 ms.
const CONTACT_A0_S = 0.004
const CONTACT_C8_S = 0.001
const CONTACT_SOFT, CONTACT_HARD = 1.3, 0.8
const CONTACT_RANGE_S = (0.0003, 0.005)

"Contact time (s) of MIDI `key` at MIDI velocity `vel` (T-042 D3 (b))."
function contact_law(key, vel)
    t = CONTACT_A0_S * (CONTACT_C8_S / CONTACT_A0_S)^((key - 21) / 87)
    w = clamp((vel - LAYER_VEL[1]) / (LAYER_VEL[end] - LAYER_VEL[1]), 0, 1)
    return clamp(t * CONTACT_SOFT * (CONTACT_HARD / CONTACT_SOFT)^w, CONTACT_RANGE_S...)
end

"The contact table [V, K] at the layers' velocities, rounded to `Float32` as the model file holds it."
contact_table(layer_vel = LAYER_VEL) = [Float64(Float32(contact_law(k, v))) for v in layer_vel, k in FIRST_KEY:FIRST_KEY+87]

# T-063: the parametric attack, band powers of the residual's first 0.5 s, refitted by T-108 from
# between the partials only (`t108_attack_noise.jl fit`; `t063_attack/` is T-063's own fit)
const ATTACK_TABLE = joinpath(T006, "t108_attack")
has_attack() = isfile(joinpath(ATTACK_TABLE, "model.safetensors"))

"T-108's attack table (`t108_attack/`), without the key `drop` (MIDI) if given."
function attack_table(; drop = nothing)
    m = read_model(ATTACK_TABLE)
    keys_ = Int.(m.tensors["attack.keys"]); P = Float64.(m.tensors["attack.power_db"])
    sel = drop === nothing ? eachindex(keys_) : findall(!=(drop), keys_)
    return AttackTable(keys_[sel], Float64.(m.tensors["attack.band_hz"]), m.manifest["step_s"], P[:, sel, :, :, :])
end

# T-057: mechanical noises (`t057_noises.jl fit`): key release, pedal thump, physical string breath
const NOISES_TABLE = joinpath(T006, "t057_noises")
has_noises() = isfile(joinpath(NOISES_TABLE, "model.safetensors"))

"T-057's mechanical noises table (`t057_noises/`)."
function noises_table()
    m = read_model(NOISES_TABLE)
    man = m.manifest
    return NoisesTable(
        Float64.(m.tensors["noise.band_hz"]),
        Int.(m.tensors["noise.release_keys"]),
        Float64(man["step_s"]),
        Float64.(m.tensors["noise.release_power_db"]),
        Float64.(m.tensors["noise.pedal_down_power_db"]),
        Float64.(m.tensors["noise.pedal_up_power_db"]),
        Float64.(m.tensors["noise.pedal_breath_excite_db"]),
        Float64(man["release_vel_track"]),
        Float64(man["release_hold_decay_db_per_s"]),
        Float64(man["release_max_hold_decay_db"]),
        Float64(man["pedal_breath_rise_s"]),
    )
end

"""
The tables of the reference: T-038's samples (with T-062's fast component where `fast`), the
damper `law`, the `contact` law; with `attack` T-063's table (only the model's build asks for it:
the analyses of the partials leave it out).
"""
function build_tables(samples = nothing, C = curves(); law = damper_law(), contact = true, fast = has_fast(),
                      attack = false, layers = LAYERS, layer_vel = LAYER_VEL, basis_layers = layers)
    samples === nothing && (samples = load_samples38(; fast))
    rate = law === nothing ? nothing : (k, f) -> damper_rate(law, k, f)
    T, resid = expand(samples, C; layers, layer_vel, basis_layers, fs_ref = FS, damped_rate = rate,
                      fast_rate = size(samples[1].A, 2) == FAST ? fast_law() : nothing)
    contact && (T = with_contact(T, contact_table(layer_vel)))
    attack && (T = with_attack(T, attack_table()))
    return T, resid
end

"""
T-064: the shipped four-layer tables `shipped` (from `samples`) with T-051's `soft` samples as
layers SOFT_LAYERS below them: the four layers keep their modal basis, the soft layers give
excitation on it; the attack's soft rows are what `shipped` gives at those velocities.
"""
function with_soft_layers(samples, soft, C, shipped)
    T, _ = build_tables(vcat(samples, soft), C; layers = [SOFT_LAYERS..., LAYERS...],
                        layer_vel = [SOFT_VEL..., LAYER_VEL...], basis_layers = LAYERS)
    shipped.attack === nothing && return T
    A = shipped.attack
    nsoft = length(SOFT_LAYERS)
    power = Array{Float64}(undef, nsoft + size(A.power_db, 1), size(A.power_db)[2:end]...)
    for (v, vel) in enumerate(SOFT_VEL), (j, key) in enumerate(A.keys)
        power[v, j, :, :, :] .= attack_db(shipped, key, vel)
    end
    power[nsoft+1:end, :, :, :, :] .= A.power_db
    return with_attack(T, AttackTable(A.keys, A.bands, A.step, power))
end

"T-064: the shipped model's tables, six layers (T-051's v1, v2 below T-038's four), with T-063 attack and T-057 noises."
function build_tables6(; attack = has_attack(), noises = has_noises())
    C = curves()
    samples = load_samples38(; fast = true)
    T4, resid = build_tables(samples, C; attack)
    soft = load_samples38(; fast = true, partials_path = SOFT_PARTIALS, fast_path = SOFT_FAST)
    T6 = with_soft_layers(samples, soft, C, T4)
    noises && (T6 = with_noises(T6, noises_table()))
    return T6, resid
end

"The damper law's a and b at every key (`curve.damper_a`, `curve.damper_b` in the model file)."
function damper_curves(law = damper_law())
    law === nothing && return Dict{String,Any}()
    return Dict{String,Any}("damper_a" => k -> ReleaseFit.interp(law.keys, law.a, k),
                            "damper_b" => k -> ReleaseFit.interp(law.keys, law.b, k))
end

# ---------------------------------------------------------------------------------------
# build: tables, model directory with golden vectors (H6, H7), renders for listening

function residual_table(resid)
    println("\n### Factorisation A = E(velocity) · G(mic): residuals (dB)\n")
    println("| register | components | median abs | p90 abs | within 30 dB of the sample's peak: components, median, p90 |")
    println("| --- | --- | --- | --- | --- |")
    for (name, lo, hi) in REGISTERS
        rl = vcat([v for (k, v) in resid if lo <= k <= hi]...)
        isempty(rl) && continue
        r = abs.(first.(rl)); r30 = abs.([x for (x, l) in rl if l > -30])
        @printf("| %s | %d | %.2f | %.2f | %d, %.2f, %.2f |\n", name, length(r), quantile(r, 0.5), quantile(r, 0.9),
                length(r30), quantile(r30, 0.5), quantile(r30, 0.9))
    end
end

function golden_set(T)
    ev = golden_events(FS)
    y = render_events(T, ev, round(Int, GOLDEN_SECONDS * FS))
    return golden_tensors(ev, y), y
end

git_commit() = strip(read(`git -C $ROOT rev-parse HEAD`, String))
file_sha(p) = bytes2hex(open(sha256, p))

function manifest(T)
    return piano_manifest(T;
        name = "salamander-c5", model_version = MODEL_VERSION,
        channel_names = ["Salamander mic 1", "Salamander mic 2"],
        license = "CC-BY-4.0",
        sources = [Dict("name" => "Salamander Grand Piano V3", "author" => "Alexander Holm", "license" => "CC-BY-3.0",
                        "url" => "https://sfzinstruments.github.io/pianos/salamander",
                        "sha256" => "ae30854d2cb686f81dbfae3c0475173838b0053454feb28df0ec425fdc64ad1e",
                        "attribution" => "Salamander Grand Piano V3 by Alexander Holm (CC BY 3.0)")],
        fit = Dict("commit" => git_commit(), "tasks" => ["T-006", "T-037", "T-038", "T-007", "T-039", "T-042", "T-062", "T-063", "T-064", "T-065", "T-057", "T-108"],
                   "julia_manifest_sha256" => file_sha(joinpath(ROOT, "training", "Manifest.toml"))),
        golden = Dict("rate_hz" => FS, "seconds" => GOLDEN_SECONDS, "max_abs_error_rel_peak" => 1e-4,
                      "block_sizes" => [1, 64, 513]),
        damper = damper_law() === nothing ? Dict("placeholder" => true, "damped_t60_s" => DAMPED_T60) :
                 Dict("placeholder" => false))
end

function render_wav(T, name, events, seconds; out = OUT7)
    y = render_events(T, events, round(Int, seconds * FS))
    pk = maximum(abs, y)
    write_wav(joinpath(out, name), y ./ max(pk / 0.5, 1.0), FS)
    return pk
end

function listening(T)
    mkpath(OUT7)
    s(t) = round(Int, t * FS)
    on(t, k, v) = Event(s(t), ON, k, v); off(t, k) = Event(s(t), OFF, k)
    ev = vcat([[on(0.3(k - 21), k, 80.0), off(0.3(k - 21) + 0.25, k)] for k in 21:108]...)
    t = @elapsed render_wav(T, "scale.wav", ev, 0.3 * 88 + 2)
    @printf("scale (28 s): rendered in %.1f s\n", t)
    render_wav(T, "velocities_C4.wav", vcat([[on(2.5j, 60, v), off(2.5j + 2.2, 60)] for (j, v) in enumerate((20, 40, 60, 80, 100, 127))]...), 17)
    render_wav(T, "repeated_C4.wav", [on(0.15j, 60, 90.0) for j in 0:7], 4)
    chords = Event[]
    for (j, root) in enumerate((36, 48, 60, 72))
        for k in (root, root + 4, root + 7, root + 12)
            push!(chords, on(3(j - 1), k, 85.0), off(3(j - 1) + 2.5, k))
        end
    end
    render_wav(T, "chords.wav", chords, 13)
    arp = Event[Event(0, PEDAL_DOWN)]
    for (j, k) in enumerate((36, 43, 48, 52, 55, 60, 64, 67, 72, 76, 79, 84))
        push!(arp, on(0.18(j - 1), k, 70.0 + 2j), off(0.18(j - 1) + 0.15, k))
    end
    push!(arp, Event(s(5.0), PEDAL_UP))
    t = @elapsed render_wav(T, "pedalled.wav", arp, 7)
    @printf("pedalled arpeggio (7 s, 12 keys): rendered in %.1f s\n", t)
    # recording, then the reference, for a few sampled notes (v8, 6 s)
    for note in ("C2", "C4", "A4")
        x, fs48 = read_wav(joinpath(SAMPLES, "$(note)v8.wav"))
        ons = minimum(find_onset(view(x, :, c), fs48) for c in 1:2)
        rec = Float64.(x[ons:ons+6FS-1, :])
        y = render_events(T, [Event(0, ON, note_midi(note), layer_vel(8))], 6FS)
        write_wav(joinpath(OUT7, "compare_$(note)v8.wav"), vcat(rec, zeros(FS ÷ 2, 2), y), FS)
    end
    println("renders in $(OUT7)")
end

function build()
    # these tables lack T-109's low bass: written here they would replace the shipped model with an older sound
    m = joinpath(MODEL_DIR, "manifest.toml")
    isfile(m) && "T-109" in TOML.parsefile(m)["fit"]["tasks"] && error("$(MODEL_VERSION) is built by `t109_low_bass.jl build`; set another MODEL_VERSION to build without T-109")
    t = @elapsed (T, resid) = build_tables6()
    @printf("tables: %d keys, up to %d partials × %d components, %.1f s\n", 88, size(T.freq, 3), ncomp(T), t)
    residual_table(resid)
    C = curves()
    golden, y = golden_set(T)
    @printf("\ngolden: %d events, %.1f s, peak %.4f\n", length(golden["events.sample"]), GOLDEN_SECONDS, maximum(abs, y))
    rm(MODEL_DIR; recursive = true, force = true)
    write_piano_model(MODEL_DIR; tensors = piano_tensors(T, C; extra_curves = damper_curves()), manifest = manifest(T), golden)
    r = validate_piano_model(MODEL_DIR)
    @assert r.golden["output"] == golden["output"]
    for f in readdir(MODEL_DIR)
        @printf("  %-20s %8.0f kB\n", f, filesize(joinpath(MODEL_DIR, f)) / 1000)
    end
    println("wrote $(MODEL_DIR)")
    listening(T)
end

# ---------------------------------------------------------------------------------------
# check: the reference against the recordings and against T-038's per-sample fits (What 4)

struct CheckRow
    note::String
    key::Int
    vel::Int
    env38::NTuple{2,Float64}     # envelope RMS dB, 0.3–6 s and 6 s–end, T-038 per sample
    envref::NTuple{2,Float64}    # the same for the reference
    envloo::NTuple{2,Float64}    # the reference without this key (NaN unless a LOO key)
    stft37::Float64              # STFT loss (6 s, mean over mics): T-037 stage B
    stft38::Float64              # T-038 per sample
    stftref::Float64             # reference
    stftloo::Float64
    att37::Float64               # attack level error (dB, `attack_error`): T-037, T-038, reference
    att38::Float64
    attref::Float64
end

"""
    attack_error(note, vel, θ) -> dB

The model's level at the attack against the recording's, through the same analysis
(`NoteAnalysis.partial_envelopes` of both, rendered at 48 kHz): each partial's peak in the first
0.5 s after the onset, model − recording in dB, over both mics and the partials within 30 dB of
the strongest; the median weighted by the recording's level (T-007, the check of H8).
"""
function attack_error(note, vel, θ)
    x, fs = read_wav(joinpath(SAMPLES, "$(note)v$(vel).wav"))
    ons = [find_onset(view(x, :, c), fs) for c in 1:2]
    s0 = max(1, minimum(ons) - round(Int, PRE * fs))
    n = min(round(Int, 1.5fs), size(x, 1) - s0 + 1)
    m = nparts(θ)
    cfg = JointConfig(Float64(fs), collect(1:m), 2)
    f0 = exp2(θ[1] / 12); B = exp(θ[2])
    freqs = [i * f0 * sqrt(1 + B * i^2) for i in 1:m]
    diffs = Float64[]; wts = Float64[]
    for c in 1:2
        y = zeros(n); render_joint!(y, θ, cfg, c)
        on = ons[c] - s0 + 1
        er = partial_envelopes(Float64.(x[s0:s0+n-1, c]), fs, on, freqs, f0; stop = n)
        em = partial_envelopes(y, fs, on, freqs, f0; stop = n)
        sel = findall(<=(0.5), er.t); isempty(sel) && (sel = [1])
        pr = [maximum(view(er.amp, sel, i)) for i in 1:m]; pm = [maximum(view(em.amp, sel, i)) for i in 1:m]
        top = maximum(pr)
        for i in 1:m
            pr[i] > top * 10^(-30 / 20) || continue
            push!(diffs, 20log10(pm[i] / pr[i])); push!(wts, pr[i])
        end
    end
    o = sortperm(diffs); cw = cumsum(wts[o]) ./ sum(wts)
    return diffs[o][findfirst(>=(0.5), cw)]
end

envpair(P, θ) = (med(x for x in vcat(envelope_rms(P, θ; from = 0.3, to = TAIL_FROM)...)),
                 med(x for x in vcat(envelope_rms(P, θ; from = TAIL_FROM)...)))
stftmean(P, θ) = sum(channel_losses(P, θ)) / 2

function check()
    d38 = load_thetas(joinpath(OUT38, "env_b.csv"))
    d37 = load_thetas(joinpath(OUT37, "stage_b.csv"))
    C = curves()
    samples = load_samples38(; fast = false)        # the joint θ that scores the reference has three components (T-062)
    T, _ = build_tables(samples, C)
    loo = Dict(note => first(build_tables(filter(s -> s.key != note_midi(note), samples), C)) for note in LOO_KEYS)
    ks = sort(collect(keys(d38)); by = k -> (note_midi(k[1]), k[2]))
    rows = Vector{CheckRow}(undef, length(ks))
    tables()                                       # loaded once, before the threads
    t0 = time()
    Threads.@threads :greedy for j in eachindex(ks)
        note, vel = ks[j]
        θ38 = d38[(note, vel)]
        k = note_midi(note)
        ton = onset_s(θ38)
        v = layer_vel(vel)
        m = nparts(θ38)
        ts = prepare_tail(note, vel, θ38)
        θr, _ = joint_theta(T, C, k, v, ton; m)
        e38 = envpair(ts.P, θ38); er = envpair(ts.P, θr)
        el = (NaN, NaN); sl = NaN
        s = prepare(note, vel)                     # T-037's 6 s windows
        P = s.P
        θra, _ = joint_theta(T, C, k, v, ton; m, fs = P.cfg.fs)
        if haskey(loo, note)
            θl, _ = joint_theta(loo[note], C, k, v, ton; m)
            el = envpair(ts.P, θl)
            θla, _ = joint_theta(loo[note], C, k, v, ton; m, fs = P.cfg.fs)
            sl = stftmean(P, θla)
        end
        rows[j] = CheckRow(note, k, vel, e38, er, el, stftmean(P, d37[(note, vel)]), stftmean(P, θ38), stftmean(P, θra), sl,
                           attack_error(note, vel, d37[(note, vel)]), attack_error(note, vel, θ38), attack_error(note, vel, θr))
    end
    @printf("check: %d samples in %.0f s\n", length(rows), time() - t0)
    mkpath(OUT7)
    open(joinpath(T006, "t007_check.csv"), "w") do io
        println(io, "note,velocity,env_early_t038,env_tail_t038,env_early_ref,env_tail_ref,env_early_loo,env_tail_loo,stft_t037,stft_t038,stft_ref,stft_loo,attack_t037,attack_t038,attack_ref")
        for r in rows
            @printf(io, "%s,%d,%.3f,%.3f,%.3f,%.3f,%.3f,%.3f,%.5f,%.5f,%.5f,%.5f,%.2f,%.2f,%.2f\n", r.note, r.vel, r.env38...,
                    r.envref..., r.envloo..., r.stft37, r.stft38, r.stftref, r.stftloo, r.att37, r.att38, r.attref)
        end
    end
    println("\n### Per key (medians over layers): envelope RMS dB 0.3–6 s / 6 s–end, STFT loss (6 s)\n")
    println("| key | T-038 per sample | reference | STFT T-037 | STFT T-038 | STFT reference |")
    println("| --- | --- | --- | --- | --- | --- |")
    for k in sort(unique(r.key for r in rows))
        rs = filter(r -> r.key == k, rows)
        @printf("| %s | %.1f / %.1f | %.1f / %.1f | %.4f | %.4f | %.4f |\n", rs[1].note,
                med(r.env38[1] for r in rs), med(r.env38[2] for r in rs), med(r.envref[1] for r in rs),
                med(r.envref[2] for r in rs), med(r.stft37 for r in rs), med(r.stft38 for r in rs), med(r.stftref for r in rs))
    end
    println("\n### Attack level error (dB, model − recording): median [min, max] over the samples\n")
    println("| keys | T-037 | T-038 | reference |")
    println("| --- | --- | --- | --- |")
    for (name, lo, hi) in ATTACK_REGISTERS
        rs = filter(r -> lo <= r.key <= hi, rows)
        isempty(rs) && continue
        f(v) = @sprintf("%+.1f [%+.0f, %+.0f]", med(v), minimum(v), maximum(v))
        @printf("| %s | %s | %s | %s |\n", name, f([r.att37 for r in rs]), f([r.att38 for r in rs]), f([r.attref for r in rs]))
    end
    loud = [(r.note, r.vel, r.att38) for r in rows if r.att38 > 6]
    println("\nH9: samples whose fit is > 6 dB above the recording at the attack: ",
            isempty(loud) ? "none" : join(["$(n)v$(v) ($(round(a, digits = 1)) dB)" for (n, v, a) in loud], ", "),
            "; excluded from the reference: ", join(["$(n)v$(v)" for (n, v) in EXCLUDED], ", "))
    println("\n### Leave one key out: the key rendered from its neighbours only\n")
    println("| key | envelope 0.3–6 s: reference / LOO | 6 s–end: reference / LOO | STFT: reference / LOO |")
    println("| --- | --- | --- | --- |")
    for note in LOO_KEYS
        rs = filter(r -> r.note == note, rows)
        @printf("| %s | %.1f / %.1f | %.1f / %.1f | %.4f / %.4f |\n", note, med(r.envref[1] for r in rs), med(r.envloo[1] for r in rs),
                med(r.envref[2] for r in rs), med(r.envloo[2] for r in rs), med(r.stftref for r in rs), med(r.stftloo for r in rs))
    end
end

function main7(args)
    mode = isempty(args) ? "build" : args[1]
    mode == "export" ? export_partials() : mode == "build" ? build() : mode == "check" ? check() :
        error("unknown mode $mode (export, build, check)")
end

if abspath(PROGRAM_FILE) == @__FILE__
    main7(ARGS)
end
