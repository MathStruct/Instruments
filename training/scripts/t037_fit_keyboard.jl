# T-037: the keyboard-wide differentiable fit over curves (Piano 12 step 3), Salamander V3.
#
#   julia --project=training -t 4 training/scripts/t037_fit_keyboard.jl            # stages A and B
#   julia --project=training -t 4 training/scripts/t037_fit_keyboard.jl A          # stage A only
#   julia --project=training -t 4 training/scripts/t037_fit_keyboard.jl B          # B from A's checkpoint
#   julia --project=training -t 4 training/scripts/t037_fit_keyboard.jl B0B        # B from B0's checkpoint
#   julia --project=training -t 4 training/scripts/t037_fit_keyboard.jl BR         # resume B (saved every 25 steps)
#   julia --project=training -t 4 training/scripts/t037_fit_keyboard.jl time       # cost per register
#
# Each sample's model has every partial up to the highest T-006 fitted at either mic (gaps
# start 6 dB above the floor). Samples: all 30 keys × layers 4, 8, 12, 16 (E3), both mics jointly (E2), each key decimated
# to the lowest of 8/12/16/24/48 kHz that puts its highest fitted partial below 0.35 fs, window
# as long as the sample allows up to 6 s (E4); STFT frames long enough to resolve the partials. Stage A fits every sample alone with its own
# decay laws; stage B makes the laws curves over the key (E1, E5): B0 re-fits each sample with
# its laws held at the initial curves, then all samples are fitted at once.
# Checkpoints go to data/t037/ (not committed), results to training/results/salamander/
# (t037_samples.csv, t037_partials.csv, t037_curves.toml; CC BY 4.0). The loss only judges the
# band up to half a partial spacing above the highest partial in the model.

include(joinpath(@__DIR__, "t036_fit_real_note.jl"))       # T-006 tables, start_values (PairFit)

using InstrumentsTraining.NoteAnalysis: median, decay_model_db, decay_law, fit_piecewise, eval_piecewise, et_frequency, partial_envelopes
using InstrumentsTraining.Piano.KeyboardFit
using InstrumentsTraining.Piano.KeyboardFit: KeyboardFit, coef_index, NCURVE
using InstrumentsTraining.Piano.TailFit: fade_start
using TOML: TOML

const NAMES37 = [n * string(o) for o in 0:8 for n in ("C", "D#", "F#", "A")
                 if 21 <= note_midi(n * string(o)) <= 108]
const LAYERS = [4, 8, 12, 16]
const OUT37 = joinpath(ROOT, "data", "t037")
const RATES = (8_000, 12_000, 16_000, 24_000, 48_000)
const MAXDUR = 6.0
const FIX_B_ABOVE = 84          # E1: B from T-006's curve in the top two octaves
const ITERS_A = 400
const ITERS_B0 = 150           # per note, laws held at the initial curves
const ITERS_B = 250

struct Sample
    note::String
    key::Int
    vel::Int
    fs::Float64                  # fitting rate after decimation
    dur::Float64
    P::Any                       # NoteProblem
    θ0::Vector{Float64}          # stage A start
    t006::Vector{Float64}        # T-006's per-partial fits, STFT loss per channel
    ns_ch::Vector{Vector{Int}}   # partials T-006 fitted, per channel
    targets::Vector{Vector{Float64}}   # decimated, per channel
    repaired::Bool               # a mic ignored or a degenerate T-006 fit rebuilt (stage A reruns)
    ndegenerate::Int
end

curve_B(k) = 10^(TOML.parsefile(joinpath(T006, "curves.toml"))["log10_B"]["values"][k-20])

function pooled_laws(rows, f0, B, kr)
    fs_, σs_, fd_, σd_ = Float64[], Float64[], Float64[], Float64[]
    for r in rows
        kind = parse(Int, r["kind"])
        kind >= 2 || continue
        n = parse(Int, r["n"])
        f = n * f0 * sqrt(1 + B * n^2)
        σs, σp = num(r, "sigma_s"), num(r, "sigma_p")
        isfinite(σs) && σs > 1e-3 && (push!(fs_, f); push!(σs_, σs))
        isfinite(σp) && isfinite(σs) && σp > σs && (push!(fd_, f); push!(σd_, σp - max(σs, 1e-3)))
    end
    αs, βs, _ = length(fs_) >= 3 ? decay_law(fs_, σs_) : (NaN, NaN, NaN)
    αd, βd, _ = length(fd_) >= 3 ? decay_law(fd_, σd_) : (NaN, NaN, NaN)
    # fallback: keys.csv's laws (T-006, all layers), and a floor so the logs stay finite
    kαs, kβs, kαp, kβp = num(kr, "alpha_s"), num(kr, "beta_s"), num(kr, "alpha_p"), num(kr, "beta_p")
    ok(x) = isfinite(x) && x > 0
    αs = ok(αs) ? αs : kαs; βs = ok(βs) ? βs : kβs
    αd = ok(αd) ? αd : max(kαp - kαs, 0.1kαp); βd = ok(βd) ? βd : max(kβp - kβs, 0.1kβp)
    return [log(max(αs, 1e-3)), log(max(βs, 1e-12)), log(max(αd, 1e-2)), log(max(βd, 1e-12))]
end

"""
Start amplitudes and phases of one channel's partial from its T-006 row. T-006's envelope fit
has degenerate solutions that are harmless as envelopes but not as starts: two loud components
of one rate in antiphase whose small difference is the partial (they stop cancelling once the
rates come from a law), or a prompt component of +500 dB decaying in a nanosecond. A row is
**degenerate** if a component is above full scale, the prompt rate above 100/s, or the loudest
component more than 20 dB above the row's own level at the onset (they cancel); it then starts
from that level (slow and prompt components equal, no partner, phases 0).
"""
function row_start(r, kind)
    g(k) = (v = num(r, k); isfinite(v) ? v : NaN)
    db(k) = (v = g(k); isfinite(v) ? 10^(v / 20) : 0.0)
    as = db("a_s_db"); σs = g("sigma_s")
    ap = kind >= 2 ? db("a_p_db") : 0.0; σp = kind >= 2 ? g("sigma_p") : 0.0
    ab = kind == 3 ? db("a_b_db") : 0.0
    φp = kind >= 2 ? g("phase") : 0.0
    φb = kind == 3 ? g("phase_b") : 0.0
    fb = kind == 3 ? g("beat_hz") : 0.0
    z(x) = isfinite(x) ? x : 0.0
    L = decay_model_db(0.0, ap, z(σp), z(φp), as, z(σs), ab, z(fb), z(φb), 0.0)
    loud = 20log10(max(ap, as, ab, 1e-30))
    if loud > 0 || (kind >= 2 && z(σp) > 100) || loud - L > 20
        a = 0.5 * 10^(min(L, -10.0) / 20)
        return a, a, 0.01a, 0.0, 0.0, true
    end
    return (kind >= 2 ? ap : 0.01as), as, (kind == 3 ? max(ab, 1e-3as) : 0.01as), z(φp), z(φb), false
end

# `maxdur`: window length (s, up to the fade); `span_edges`: G2's time weighting of the STFT
# frames (T-038's audio-domain check), times from the onset; `fade`: stop where the sample's
# measured fade-out begins if that is earlier (T-038, G7; `TailFit.fade_start`)
function prepare(note, vel; maxdur = MAXDUR, span_edges = (), fade = false)
    x, fs48 = read_wav(joinpath(SAMPLES, "$(note)v$(vel).wav"))
    k = note_midi(note)
    L = size(x, 1)
    ons = [find_onset(view(x, :, c), fs48) for c in 1:2]
    s0 = max(1, minimum(ons) - round(Int, PRE * fs48))
    stop = L - round(Int, min(2fs48, 0.3L))
    if fade
        f = fade_start(x, fs48)
        f === nothing || (stop = min(stop, f))
    end
    n48 = min(round(Int, min(maxdur, 1e4) * fs48), stop - s0 + 1)
    T = tables()
    sel(r, c) = r["note"] == note && r["velocity"] == string(vel) && r["channel"] == string(c)
    rows = [filter(r -> sel(r, c), T.partials) for c in 1:2]
    nrs = [only(filter(r -> sel(r, c), T.notes)) for c in 1:2]
    kr = only(filter(r -> r["note"] == note, T.keys))
    floors = [median([num(r, "floor_db") for r in rows[c]]) for c in 1:2]
    # a mic whose T-006 f0 is > 20 cent off its key's median was mis-tracked (its partial
    # numbers are shifted): its rows are not used; both mis-tracked: the sample is left out
    tracked = [abs(cents(num(nrs[c], "f0_hz"), num(kr, "f0_hz"))) <= 20 for c in 1:2]
    any(tracked) || return nothing
    rows = [tracked[c] ? rows[c] : empty(rows[c]) for c in 1:2]
    fitted = [[parse(Int, r["n"]) for r in rows[c] if r["kind"] != "0"] for c in 1:2]
    ns = collect(1:maximum(union(fitted...)))     # every partial up to the highest T-006 fitted
    f0 = sum(num(nrs[c], "f0_hz") for c in 1:2 if tracked[c]) / count(tracked)
    Bs = [num(nrs[c], "B") for c in 1:2 if tracked[c] && num(nrs[c], "B") > 0]
    fix_B = k > FIX_B_ABOVE || isempty(Bs)
    B = fix_B ? curve_B(k) : sum(Bs) / length(Bs)
    # at 48 kHz nothing is decimated: there only Nyquist limits (C8's 4th partial is at 17.7 kHz)
    ns = filter(n -> n * f0 * sqrt(1 + B * n^2) < 0.45 * fs48, ns)
    fmax = maximum(n * f0 * sqrt(1 + B * n^2) for n in ns) + 10
    rate = something(findfirst(r -> fmax < 0.35r, RATES[1:end-1]), length(RATES))
    rate = RATES[rate]
    D = round(Int, fs48 / rate)
    targets = [decimate(Float64.(x[s0:s0+n48-1, c]), D) for c in 1:2]
    cfg = JointConfig(Float64(rate), ns, 2)
    θ = zeros(KeyboardFit.nparams(cfg))
    θ[1] = 12log2(f0); θ[2] = log(B)
    θ[3:6] .= pooled_laws(vcat(rows...), f0, B, kr)
    for c in 1:2
        θ[joint_index(cfg, 0, :t0; ch = c)] = 1000 * (ons[c] - s0) / fs48
        θ[joint_index(cfg, 0, :tau; ch = c)] = log(1.0)
    end
    peak_n = Int[]; peak_f = Float64[]
    ndeg = 0
    for (i, n) in enumerate(ns)
        rs = [findfirst(r -> r["n"] == string(n), rows[c]) for c in 1:2]
        beats = [num(rows[c][rs[c]], "beat_hz") for c in 1:2 if rs[c] !== nothing && rows[c][rs[c]]["kind"] == "3"]
        beats = filter(b -> isfinite(b) && b > 0.02, beats)
        θ[joint_index(cfg, i, :fb)] = log(isempty(beats) ? 0.5 : sum(beats) / length(beats))
        fsum = 0.0; fn = 0
        for c in 1:2
            r = rs[c] === nothing ? nothing : rows[c][rs[c]]
            kind = r === nothing ? 0 : parse(Int, r["kind"])
            if kind == 0
                a = 2 * 10^((r === nothing ? floors[c] : num(r, "floor_db")) / 20)   # 6 dB above the floor
                ap, as, ab, φp, φb = a, a, a, 0.0, 0.0
            else
                ap, as, ab, φp, φb, degenerate = row_start(r, kind)
                ndeg += degenerate
                fsum += num(r, "f_hz"); fn += 1
            end
            θ[joint_index(cfg, i, :ap; ch = c)] = log(ap)
            θ[joint_index(cfg, i, :as; ch = c)] = log(as)
            θ[joint_index(cfg, i, :ab; ch = c)] = log(ab)
            θ[joint_index(cfg, i, :phip; ch = c)] = φp
            θ[joint_index(cfg, i, :phib; ch = c)] = φb
        end
        fn > 0 && (push!(peak_n, n); push!(peak_f, fsum / fn))
    end
    # STFT sizes: T-036's durations (512…4096 at 48 kHz), but the largest frame gives at least
    # 8 bins per partial spacing, or the bass partials are not resolved (A0: 0.5 s frames)
    Nmax = max(2 * round(Int, 4096 * rate / fs48 / 2), nextpow(2, 8rate / f0))
    nffts = (Nmax ÷ 8, Nmax ÷ 4, Nmax ÷ 2, Nmax)
    P = NoteProblem(targets, cfg; nffts, peaks = (peak_n, peak_f), fs = Float64(rate),
                    noise_halfwidth = 0.5 * f0, max_hz = fmax + 0.5 * f0, mask = law_mask_joint(cfg; fix_B),
                    freq_weight = fix_B ? 0.0 : 1e-2, span_edges, span_t0 = (sum(ons) / 2 - s0) / fs48)
    # baseline: T-006's per-partial fits of each channel rendered as they are
    t006 = zeros(2)
    for c in 1:2
        st = start_values(note, vel, c, Float64(rate); t0 = (ons[c] - s0) / fs48)
        y = zeros(length(targets[c]))
        PairFit.render_recurrence!(y, pack(st.t006), st.cfg)
        t006[c] = NoteFit.stft_loss(P.stfts[c], y)
    end
    return Sample(note, k, vel, Float64(rate), n48 / fs48, P, θ, t006, fitted, targets,
                  !all(tracked) || ndeg > 0, ndeg)
end

# ---------------------------------------------------------------------------------------
# Checkpoints: one line per sample, "note,vel,θ..."

function save_thetas(path, samples, θs)
    mkpath(dirname(path))
    open(path, "w") do io
        for (s, θ) in zip(samples, θs)
            println(io, s.note, ",", s.vel, ",", join(θ, ","))
        end
    end
end

function load_thetas(path)
    d = Dict{Tuple{String,Int},Vector{Float64}}()
    for l in readlines(path)
        p = split(l, ',')
        d[(p[1], parse(Int, p[2]))] = parse.(Float64, p[3:end])
    end
    return d
end

# ---------------------------------------------------------------------------------------

function stage_a(samples; iters = ITERS_A)
    θs = [copy(s.θ0) for s in samples]
    t = zeros(length(samples))
    done = Threads.Atomic{Int}(0)
    t0 = time()
    Threads.@threads :greedy for j in sortperm([-cost(s) for s in samples])   # big ones first
        t[j] = @elapsed fit!(θs[j], samples[j].P; iters, lr = 0.03)
        Threads.atomic_add!(done, 1)
        @printf("stage A: %3d/%d done (%s v%d, %.0f s; %.0f s elapsed)\n", done[], length(samples),
                samples[j].note, samples[j].vel, t[j], time() - t0)
        flush(stdout)
    end
    return θs, t
end

cost(s::Sample) = length(s.P.cfg.ns) * length(s.P.ys[1])

function initial_curves(samples, θs)
    keys = sort(unique(s.key for s in samples))
    Θc = zeros(NCURVE)
    for l in 1:4
        y = [sum(θs[j][2+l] for j in eachindex(samples) if samples[j].key == k) /
             count(s -> s.key == k, samples) for k in keys]
        segs = fit_piecewise(keys, y; breaks = [45], degree = 2, robust = true)
        for (s, (_, _, c)) in enumerate(segs), p in 0:length(c)-1
            Θc[coef_index(l, s, p)] = c[p+1]
        end
    end
    return Θc
end

"""
B0: every note re-fitted with its laws held at the initial curves, from whichever start is
better at those laws: its stage A values or its T-006 start (a stage A fit whose laws
collapsed has amplitudes that do not fit sane laws at all).
"""
function stage_b0(samples, θA, Θc; iters = ITERS_B0)
    θs = Vector{Vector{Float64}}(undef, length(samples))
    fromA = falses(length(samples))
    done = Threads.Atomic{Int}(0)
    t0 = time()
    Threads.@threads :greedy for j in sortperm([-cost(s) for s in samples])
        s = samples[j]
        cl = curve_laws(Θc, s.key)
        a = copy(θA[j]); a[3:6] .= cl
        b = copy(s.θ0); b[3:6] .= cl
        fromA[j] = NoteFit.loss(s.P, a) <= NoteFit.loss(s.P, b)
        θ = fromA[j] ? a : b
        keep = copy(s.P.mask)
        s.P.mask[3:6] .= 0
        fit!(θ, s.P; iters, lr = 0.03)
        s.P.mask .= keep
        θs[j] = θ
        Threads.atomic_add!(done, 1)
        done[] % 20 == 0 && (@printf("stage B0: %d/%d (%.0f s)\n", done[], length(samples), time() - t0); flush(stdout))
    end
    return θs, fromA
end

const PROGRESS = joinpath(OUT37, "stage_b_progress.txt")   # Θ every 25 steps (restarts)

"""
Stage B. `start`: `:b0` runs B0 first; `:b0_checkpoint` takes B0 from `stage_b0.csv`;
`:progress` resumes from the last saved Θ (`stage_b_progress.txt`; Adam's state and the
learning-rate schedule start afresh for the remaining steps).
"""
function stage_b(samples, θA; iters = ITERS_B, start = :b0)
    C = CurveProblem([s.P for s in samples], [s.key for s in samples])
    Θc = initial_curves(samples, θA)
    done = 0
    if start == :progress
        lines = readlines(PROGRESS)
        done = parse(Int, lines[1])
        Θ = parse.(Float64, split(lines[2], ','))
        @printf("stage B: resuming after step %d\n", done)
    else
        if start == :b0
            θ0, fromA = stage_b0(samples, θA, Θc)
            save_thetas(joinpath(OUT37, "stage_b0.csv"), samples, θ0)
            @printf("stage B0: %d of %d notes started from stage A, the rest from T-006\n", count(fromA), length(fromA))
        else
            d = load_thetas(joinpath(OUT37, "stage_b0.csv"))
            θ0 = [d[(s.note, s.vel)] for s in samples]
        end
        Θ = vcat(Θc, θ0...)
    end
    l0 = NoteFit.loss(C, Θ)
    t0 = time()
    function cb(i, Θ, ls)
        (i == 1 || i % 25 == 0) || return
        @printf("stage B: step %d, loss %.5f (%.0f s)\n", done + i, ls[1], time() - t0); flush(stdout)
        i % 25 == 0 && open(io -> (println(io, done + i - 1); println(io, join(Θ, ","))), PROGRESS, "w")
    end
    iters - done > 0 && fit!(Θ, C; iters = iters - done, lr = 0.02, callback = cb)
    θB = [note_view(C, Θ, j) for j in eachindex(samples)]
    return Θ, θB, l0, time() - t0
end

# ---------------------------------------------------------------------------------------
# Reports and results

T60(σ) = 3log(10) / σ
laws(θ) = exp.(θ[3:6])
σpair(l, f) = (l[1] + l[2] * f^2, l[1] + l[2] * f^2 + l[3] + l[4] * f^2)

function sample_rows(samples, θA, θB)
    rows = []
    for (j, s) in enumerate(samples)
        for (stage, θ) in (("A", θA[j]), ("B", θB[j]))
            lc = channel_losses(s.P, θ)
            ee = env_err(s, θ)
            push!(rows, (; s, stage, θ, lc, ee))
        end
    end
    return rows
end

function env_err(s::Sample, θ)
    cfg = s.P.cfg
    f0 = exp2(θ[1] / 12)
    freqs = [n * f0 * sqrt(1 + exp(θ[2]) * n^2) for n in cfg.ns]
    out = zeros(2)
    for c in 1:2
        y = zeros(length(s.P.ys[c])); render_joint!(y, θ, cfg, c)
        tgt = s.targets[c]
        _, span = envelope_errors(tgt, y, s.fs, freqs, f0; spans = ((0.3, Inf),))
        out[c] = span[1]
    end
    return out
end

function report(samples, θA, θB, Θ, tA, tB)
    rows = sample_rows(samples, θA, θB)
    keys = sort(unique(s.key for s in samples))
    med(v) = (v = sort(collect(v)); isempty(v) ? NaN : (v[(end+1)÷2] + v[end÷2+1]) / 2)
    println("\n### Per key (medians over layers $(join(LAYERS, ", ")); loss = STFT loss, mean of the two mics)\n")
    println("| key | fs / kHz | window / s | partials | loss T-006 | loss A | loss B | B/A | env. error A / B (dB, 0.3 s on) | T60 slow @ f0 A / B (s) | T60 prompt @ f0 A / B (s) |")
    println("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |")
    perkey = Dict{Int,Any}()
    for k in keys
        js = findall(s -> s.key == k, samples)
        rA = [r for r in rows if r.s.key == k && r.stage == "A"]
        rB = [r for r in rows if r.s.key == k && r.stage == "B"]
        s = samples[js[1]]
        f0 = exp2(θA[js[1]][1] / 12)
        lT = med(sum(samples[j].t006) / 2 for j in js)
        lA = med(sum(r.lc) / 2 for r in rA); lB = med(sum(r.lc) / 2 for r in rB)
        eA = med(sum(r.ee) / 2 for r in rA); eB = med(sum(r.ee) / 2 for r in rB)
        sA = [σpair(laws(θA[j]), f0) for j in js]; sB = σpair(laws(θB[js[1]]), f0)
        perkey[k] = (; lT, lA, lB)
        @printf("| %s | %g | %.1f | %d | %.4f | %.4f | %.4f | %.2f | %.1f / %.1f | %.1f / %.1f | %.2f / %.2f |\n",
                s.note, s.fs / 1000, s.dur, length(s.P.cfg.ns), lT, lA, lB, lB / lA, eA, eB,
                T60(med(x[1] for x in sA)), T60(sB[1]), T60(med(x[2] for x in sA)), T60(sB[2]))
    end
    println("\n### Mics (stage A: shared rates) against T-006 (each mic alone, per-partial rates)\n")
    println("| key | mic 1: loss T-006 / A | mic 2: loss T-006 / A |")
    println("| --- | --- | --- |")
    for k in keys
        js = findall(s -> s.key == k, samples)
        rA = [r for r in rows if r.s.key == k && r.stage == "A"]
        @printf("| %s | %.4f / %.4f | %.4f / %.4f |\n", samples[js[1]].note,
                med(samples[j].t006[1] for j in js), med(r.lc[1] for r in rA),
                med(samples[j].t006[2] for j in js), med(r.lc[2] for r in rA))
    end
    @printf("\nstage A: %.0f thread-s (%.0f s per sample, median); stage B: %.0f s wall\n", sum(tA),
            med(tA), tB)
    return rows
end

function write_results(samples, θA, θB, Θ, rows)
    open(joinpath(T006, "t037_samples.csv"), "w") do io
        println(io, "note,key,velocity,stage,fs_fit,window_s,npartials,loss_ch1,loss_ch2,t006_ch1,t006_ch2,env_err_ch1,env_err_ch2,f0_hz,B,alpha_s,beta_s,alpha_d,beta_d,t0_ch1_ms,t0_ch2_ms")
        for r in rows
            s, θ = r.s, r.θ
            l = laws(θ)
            @printf(io, "%s,%d,%d,%s,%g,%.3f,%d,%.5f,%.5f,%.5f,%.5f,%.2f,%.2f,%.4f,%.4e,%.4g,%.4g,%.4g,%.4g,%.3f,%.3f\n",
                    s.note, s.key, s.vel, r.stage, s.fs, s.dur, length(s.P.cfg.ns), r.lc..., s.t006..., r.ee...,
                    exp2(θ[1] / 12), exp(θ[2]), l..., θ[7], θ[9])
        end
    end
    open(joinpath(T006, "t037_partials.csv"), "w") do io
        println(io, "note,velocity,channel,n,f_hz,a_p_db,sigma_p,phi_p,a_s_db,sigma_s,phi_s,a_b_db,beat_hz,phi_b")
        for (j, s) in enumerate(samples)
            θ = θB[j]; cfg = s.P.cfg
            f0 = exp2(θ[1] / 12); B = exp(θ[2]); l = laws(θ)
            for c in 1:2, (i, n) in enumerate(cfg.ns)
                f = n * f0 * sqrt(1 + B * n^2)
                σs, σp = σpair(l, f)
                g(w) = θ[joint_index(cfg, i, w; ch = c)]
                @printf(io, "%s,%d,%d,%d,%.4f,%.2f,%.4g,%.3f,%.2f,%.4g,%.3f,%.2f,%.4g,%.3f\n", s.note, s.vel, c, n, f,
                        g(:ap) * 20 / log(10), σp, g(:phip), g(:as) * 20 / log(10), σs, g(:phis),
                        g(:ab) * 20 / log(10), exp(θ[joint_index(cfg, i, :fb)]), g(:phib))
            end
        end
    end
    allkeys = collect(21:108)
    cents = TOML.parsefile(joinpath(T006, "curves.toml"))["cents_et"]["values"]
    f0s = [et_frequency(k) * 2^(cents[k-20] / 1200) for k in allkeys]
    lv = [exp.(curve_laws(Θ, k)) for k in allkeys]
    sl = [σpair(lv[i], f0s[i]) for i in eachindex(allkeys)]
    names = ("log_alpha_s", "log_beta_s", "log_alpha_d", "log_beta_d")
    d = Dict{String,Any}(
        "about" => "T-037 (Piano 12 step 3): decay laws sigma_s(f) = alpha_s + beta_s f^2 and " *
                   "sigma_p(f) = sigma_s(f) + alpha_d + beta_d f^2 as curves over the key, fitted jointly to " *
                   "Salamander V3 (30 keys x layers 4, 8, 12, 16 x 2 mics). Each curve: quadratic in " *
                   "x = (key - 60)/12 (coefficients from x^0 up) on segments key < 45 and key >= 45; " *
                   "'values' at keys 21..108; t60_*_f0 at each key's f0 (tuning curve of curves.toml).",
        "keys" => allkeys,
        "t60_slow_f0" => [round(T60(x[1]); sigdigits = 4) for x in sl],
        "t60_prompt_f0" => [round(T60(x[2]); sigdigits = 4) for x in sl])
    for (l, nm) in enumerate(names)
        d[nm] = Dict("segments" => [Dict("lo" => s == 1 ? 0.0 : 45.0, "hi" => s == 1 ? 45.0 : 128.0,
                                        "coeffs" => [Θ[coef_index(l, s, p)] for p in 0:2]) for s in 1:2],
                     "values" => [round(curve_laws(Θ, k)[l]; sigdigits = 6) for k in allkeys])
    end
    open(io -> TOML.print(io, d; sorted = true), joinpath(T006, "t037_curves.toml"), "w")
    println("\nwritten: t037_samples.csv, t037_partials.csv, t037_curves.toml in $T006")
end

# T60 at f0 of the curves vs T-006's smoothed laws, at a few keys
function curve_table(Θ)
    c6 = TOML.parsefile(joinpath(T006, "curves.toml"))
    cents = c6["cents_et"]["values"]
    get6(nm, k) = 10^c6[nm]["values"][k-20]
    println("\n### Curves vs T-006 (T60 at f0)\n")
    println("| key | T-006 slow / prompt (s) | T-037 slow / prompt (s) |")
    println("| --- | --- | --- |")
    for nm in ("A0", "C1", "F#1", "C2", "A2", "C3", "F#3", "C4", "A4", "C5", "F#5", "C6", "F#6", "C7", "F#7", "C8")
        k = note_midi(nm)
        f0 = et_frequency(k) * 2^(cents[k-20] / 1200)
        s6 = get6("log10_alpha_s", k) + get6("log10_beta_s", k) * f0^2
        p6 = get6("log10_alpha_p", k) + get6("log10_beta_p", k) * f0^2
        s7, p7 = σpair(exp.(curve_laws(Θ, k)), f0)
        @printf("| %s | %.1f / %.2f | %.1f / %.2f |\n", nm, T60(s6), T60(p6), T60(s7), T60(p7))
    end
end

function timing()
    for nm in ("A0", "C2", "C4", "C6", "A7")
        t = @elapsed s = prepare(nm, 8)
        θ = copy(s.θ0)
        g = zero(θ)
        NoteFit.loss_and_grad!(g, s.P, θ)
        tg = minimum(@elapsed(NoteFit.loss_and_grad!(g, s.P, θ)) for _ in 1:3)
        @printf("%s: fs %g kHz, %.1f s, %d partials, prepare %.1f s, gradient step %.3f s, loss T-006 %.4f/%.4f, start %.4f\n",
                nm, s.fs / 1000, s.dur, length(s.P.cfg.ns), t, tg, s.t006..., NoteFit.loss(s.P, θ))
    end
end

function main37(args)
    isdir(SAMPLES) || error("Salamander not found in $SAMPLES; run training/scripts/download.jl salamander")
    mode = isempty(args) ? "AB" : args[1]
    mode == "time" && return timing()
    t = @elapsed all_ = [(n, v, prepare(n, v)) for n in NAMES37 for v in LAYERS]
    left = [(n, v) for (n, v, s) in all_ if s === nothing]
    samples = Sample[s for (_, _, s) in all_ if s !== nothing]
    @printf("prepared %d samples in %.0f s; left out (T-006 mis-tracked both mics): %s\n", length(samples), t,
            join(["$(n)v$v" for (n, v) in left], ", "))
    @printf("repaired starts: %s (%d degenerate T-006 rows)\n",
            join(["$(s.note)v$(s.vel)" for s in samples if s.repaired], ", "), sum(s.ndegenerate for s in samples))
    flush(stdout)
    ckA = joinpath(OUT37, "stage_a.csv")
    if mode == "AB" || mode == "A"
        θA, tA = stage_a(samples)
        save_thetas(ckA, samples, θA)
    else      # "B": from stage A's checkpoint; "RB": rerun the repaired first; "B0B", "BR": restarts
        d = load_thetas(ckA)
        θA = [d[(s.note, s.vel)] for s in samples]
        tA = [NaN]
        if mode == "RB"
            js = findall(s -> s.repaired, samples)
            θr, _ = stage_a(samples[js])
            θA[js] .= θr
            save_thetas(ckA, samples, θA)
        end
    end
    occursin('B', mode) || return
    start = mode == "B0B" ? :b0_checkpoint : mode == "BR" ? :progress : :b0
    Θ, θB, l0, tB = stage_b(samples, θA; start)
    save_thetas(joinpath(OUT37, "stage_b.csv"), samples, θB)
    rows = report(samples, θA, θB, Θ, tA, tB)
    curve_table(Θ)
    write_results(samples, θA, θB, Θ, rows)
end

if abspath(PROGRAM_FILE) == @__FILE__
    main37(ARGS)
end
