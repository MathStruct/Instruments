# T-038: the slow tail beyond 6 s. Which slow decay do the curves carry?
#
#   julia --project=training -t 4 training/scripts/t038_slow_tail.jl diag    # step 1: diagnosis (~15 min)
#   julia --project=training -t 4 training/scripts/t038_slow_tail.jl fit     # step 2: envelope-domain fit, tables
#   julia --project=training -t 4 training/scripts/t038_slow_tail.jl audio   # G1 check: audio domain, C2/C4/A4 v8
#   julia --project=training -t 4 training/scripts/t038_slow_tail.jl report  # step 3/4 from the checkpoints
#
# Samples and per-sample models are T-037's (data/t037/stage_b.csv: 119 samples, 30 keys ×
# layers 4, 8, 12, 16 × both mics). Envelopes as T-006 measured them (12 periods of f0, a frame
# every 20 ms) over the whole sample up to its fade. Decisions (maintainer, Dec 2026): G1 (c) the
# keyboard in the envelope domain, three keys in the audio domain as the check (stop if their
# slow T60 differ by more than 10 %); G2 (b) the spans 0–2 s, 2–6 s, 6 s–end count a third each;
# G3 (c) keep three components unless more than a third of a register's partials stay > 3 dB
# above the model over the tail; G4 (a) the measured floor, 10 dB margin after 6 s, foreign lines
# reported. Maintainer, Dec 2026, after the G1 check failed: G5 per-partial deviations of the
# rates as curves over the key for partials 1–8 (pulled towards the law by a penalty), G6 the
# G1 check compares level-weighted slow T60 over n = 1–8 with the deviations free per sample in
# both domains, G7 every window stops where the sample's measured fade-out begins.
# Checkpoints in data/t038/, results in training/results/salamander/t038_* (CC BY 4.0).

include(joinpath(@__DIR__, "t037_fit_keyboard.jl"))

using InstrumentsTraining.Piano.TailFit
using InstrumentsTraining.NoteAnalysis: track_partials, fit_decay, quantile
using InstrumentsTraining.Piano.KeyboardFit: dev_index, dev_indices, curve_devs, ndevcoef, Penalised
using FFTW: FFTW

const OUT38 = joinpath(ROOT, "data", "t038")
const TAIL_FROM = 6.0
# T-007 H8 (maintainer, Dec 2026): the attack as its own span, four spans a quarter each
# (T-038's final fit had (2.0, TAIL_FROM); its checkpoints and tables are in data/t038/v2/)
const EDGES = (0.5, 2.0, TAIL_FROM)
# T-007 H9: samples from this key up start with each partial's level set to the recording's first
# frame (T-037's STFT loss left some treble samples 7–57 dB too loud)
const LEVEL_START_FROM = 81
const ITERS_EA = 300          # per sample, own laws
const ITERS_EB0 = 150         # per sample, laws held at the initial curves
const ITERS_EB = 300          # curves and all samples jointly
const CHECK = [("C2", 8), ("C4", 8), ("A4", 8)]
# more check samples (maintainer, Dec 2026: is C4 v8 an outlier?); `audio C4v4 D#4v8 …` runs any
const CHECK_MORE = [("C4", 4), ("C4", 12), ("C4", 16), ("D#4", 8)]
parse_sample(a) = (m = match(r"^([A-G]#?\d)v(\d+)$", a); (String(m[1]), parse(Int, m[2])))
const ITERS_AUDIO = 250
const NDEV = 8                # G5: partials 1–8 get deviations from the law
const KAPPA = 0.1             # G5: penalty λ Σδ² with λ = KAPPA · (loss at the start) / (number of δ)
const REGISTERS = (("A0–G#2", 21, 44), ("A2–B3", 45, 59), ("C4–F#5", 60, 78), ("G5–C8", 79, 108))

struct TailSample
    note::String
    key::Int
    vel::Int
    P::EnvelopeProblem
    θB::Vector{Float64}      # T-037 stage B (laws = T-037's curves)
    usable::Float64          # seconds from the onset to the fade
    f0::Float64
end

nparts(θ) = (length(θ) - KeyboardFit.nglobal(2)) ÷ KeyboardFit.nper(2)

function read_note(note, vel)
    x, fs48 = read_wav(joinpath(SAMPLES, "$(note)v$(vel).wav"))
    L = size(x, 1)
    ons = [find_onset(view(x, :, c), fs48) for c in 1:2]
    s0 = max(1, minimum(ons) - round(Int, PRE * fs48))
    stop = L - round(Int, min(2fs48, 0.3L))
    f = fade_start(x, fs48)                      # G7: the measured fade-out, if earlier
    f === nothing || (stop = min(stop, f))
    return x, fs48, ons, s0, stop
end

function prepare_tail(note, vel, θB; edges = EDGES)
    x, fs48, ons, s0, stop = read_note(note, vel)
    m = nparts(θB)
    cfg = JointConfig(fs48, collect(1:m), 2)
    f0 = exp2(θB[1] / 12); B = exp(θB[2])
    freqs = [n * f0 * sqrt(1 + B * n^2) for n in 1:m]
    envs = [measured_envelopes(view(x, :, c), fs48, ons[c], freqs, f0; stop) for c in 1:2]
    P = EnvelopeProblem(cfg, envs, [(ons[c] - s0) / fs48 for c in 1:2]; tail_from = TAIL_FROM, edges)
    return TailSample(note, note_midi(note), vel, P, θB, (stop - minimum(ons)) / fs48, f0)
end

function load_samples(; edges = EDGES)
    d = load_thetas(joinpath(OUT37, "stage_b.csv"))
    ks = sort(collect(keys(d)); by = k -> (note_midi(k[1]), k[2]))
    out = Vector{TailSample}(undef, length(ks))
    t = @elapsed Threads.@threads :greedy for j in eachindex(ks)
        out[j] = prepare_tail(ks[j]..., d[ks[j]]; edges)
    end
    @printf("envelopes of %d samples in %.0f s\n", length(out), t); flush(stdout)
    return out
end

"G5: problem `P` with the deviations of partials 1–$(NDEV) free and pulled towards the law."
function penalised(P, θ0)
    idx = dev_indices(P.cfg, NDEV)
    return Penalised(P, idx, KAPPA * NoteFit.loss(P, θ0) / max(1, length(idx)))
end

med(v) = (v = sort(filter(isfinite, collect(v))); isempty(v) ? NaN : (v[(end+1)÷2] + v[end÷2+1]) / 2)
slow_prompt_t60(θ, f) = T60.(σpair(laws(θ), f))

# ---------------------------------------------------------------------------------------
# Step 1: diagnosis

"Per key: the recording against T-037's extrapolation after 6 s (dB, + = recording above)."
function extrapolation_table(samples)
    println("\n### T-037 (stage B) extrapolated past 6 s against the recording\n")
    println("| key | usable / s | partials with tail | excess median (dB) | excess p90 (dB) | partials > 3 dB above | RMS 0.3–6 s / 6 s–end (dB) |")
    println("| --- | --- | --- | --- | --- | --- | --- |")
    rows = []
    for k in sort(unique(s.key for s in samples))
        ss = filter(s -> s.key == k, samples)
        ex = Float64[]; e1 = Float64[]; e2 = Float64[]
        for s in ss
            append!(ex, filter(isfinite, vcat(partial_tail_excess(s.P, s.θB)...)))
            append!(e1, filter(isfinite, vcat(envelope_rms(s.P, s.θB; from = 0.3, to = TAIL_FROM)...)))
            append!(e2, filter(isfinite, vcat(envelope_rms(s.P, s.θB; from = TAIL_FROM)...)))
        end
        isempty(ex) && continue
        r = (; key = k, note = ss[1].note, usable = med(s.usable for s in ss), n = length(ex), med = med(ex),
             p90 = quantile(ex, 0.9), frac = count(>(3), ex) / length(ex), e1 = med(e1), e2 = med(e2))
        push!(rows, r)
        @printf("| %s | %.1f | %d | %+.1f | %+.1f | %.0f %% | %.1f / %.1f |\n", r.note, r.usable, r.n, r.med, r.p90,
                100r.frac, r.e1, r.e2)
    end
    return rows
end

"""
T-006's decay fit on the same envelopes, over the whole length and cut at 6 s (frames whose
centre is at most 6 s after the onset); per key, T-006's pooling (median rates per partial over
layers and mics, two-slope fits with a knee) and its log-domain decay law; T60 at f0.
"""
function t006_cut_table(samples)
    keys_ = sort(unique(s.key for s in samples if s.usable > TAIL_FROM + 1))
    jobs = [(note, vel) for k in keys_ for (note, vel) in unique((s.note, s.vel) for s in samples if s.key == k)]
    res = Vector{Any}(undef, length(jobs))
    t = @elapsed Threads.@threads :greedy for j in eachindex(jobs)
        note, vel = jobs[j]
        x, fs48, ons, _, stop = read_note(note, vel)
        k = note_midi(note)
        out = []
        for c in 1:2
            tr = track_partials(view(x, :, c), fs48, ons[c], et_frequency(k))
            isempty(tr.n) && continue
            f0 = isfinite(tr.f0) ? tr.f0 : et_frequency(k)
            Lw = clamp(round(Int, 12 * fs48 / f0), 2048, 24000)
            for (cut, st) in (("full", stop), ("6s", min(stop, ons[c] + round(Int, TAIL_FROM * fs48) + Lw ÷ 2)))
                env = measured_envelopes(view(x, :, c), fs48, ons[c], tr.f, f0; stop = st)
                for i in eachindex(tr.n)
                    d = fit_decay(env.t, view(env.amp, :, i), env.floor[i])
                    push!(out, (; c, cut, n = tr.n[i], f = tr.f[i], d))
                end
            end
        end
        res[j] = (; note, vel, k, out)
    end
    @printf("\nT-006's decay fit on %d samples, full and cut at 6 s: %.0f s\n", length(jobs), t)
    println("\n### T-006's decay fit, whole length against cut at 6 s (T60 at f0, same samples)\n")
    println("| key | T-006 table slow / prompt (s) | full: slow / prompt (s) | cut at 6 s: slow / prompt (s) | T-037 curves slow / prompt (s) | non-decaying slow components full / 6 s |")
    println("| --- | --- | --- | --- | --- | --- |")
    T = tables()
    Θ37 = TOML.parsefile(joinpath(T006, "t037_curves.toml"))
    rows = []
    for k in keys_
        rs = filter(r -> r.k == k, res)
        f0 = med(s.f0 for s in samples if s.key == k)
        kr = only(filter(r -> note_midi(r["note"]) == k, T.keys))
        t6 = (T60(num(kr, "alpha_s") + num(kr, "beta_s") * f0^2), T60(num(kr, "alpha_p") + num(kr, "beta_p") * f0^2))
        law = Dict{String,Any}()
        nondec = Dict{String,Int}()
        for cut in ("full", "6s")
            items = [o for r in rs for o in r.out if o.cut == cut]
            nondec[cut] = count(o -> o.d.kind >= 1 && o.d.sigma_s < 1e-3, items)
            fn = Float64[]; σs = Float64[]; σp = Float64[]; wn = Float64[]
            for n in sort(unique(o.n for o in items))
                os = filter(o -> o.n == n && o.d.kind >= 2 && isfinite(o.d.knee), items)
                length(os) >= 3 || continue
                push!(fn, med(o.f for o in os)); push!(σs, med(o.d.sigma_s for o in os))
                push!(σp, med(o.d.sigma_p for o in os)); push!(wn, length(os))
            end
            αs, βs, _ = length(fn) >= 3 ? decay_law(fn, σs; w = wn) : (NaN, NaN, NaN)
            αp, βp, _ = length(fn) >= 3 ? decay_law(fn, σp; w = wn) : (NaN, NaN, NaN)
            law[cut] = (T60(αs + βs * f0^2), T60(αp + βp * f0^2))
        end
        t37 = (Θ37["t60_slow_f0"][k-20], Θ37["t60_prompt_f0"][k-20])
        r = (; key = k, note = rs[1].note, t006 = t6, full = law["full"], cut = law["6s"], t037 = t37, nondec)
        push!(rows, r)
        @printf("| %s | %.1f / %.2f | %.1f / %.2f | %.1f / %.2f | %.1f / %.2f | %d / %d |\n", r.note, t6..., r.full...,
                r.cut..., t37..., nondec["full"], nondec["6s"])
    end
    return rows
end

"""
Lines in the tail (6 s to the fade) that are not the note's: peaks of a Hann spectrum from
0.75 f0 up to the model's highest partial, standing 15 dB above the median of ± f0/2 (noise
maxima reach that with odds of 1e-9) and more than f0/10 from every partial of the model; matched
against the undamped strings (keys ≥ 90, T-006's tuning and B curves, n ≤ 8) within 3 cents.
"""
function foreign_lines(samples; vel = 8)
    c6 = TOML.parsefile(joinpath(T006, "curves.toml"))
    und = Float64[]
    for k in 90:108
        f0 = et_frequency(k) * 2^(c6["cents_et"]["values"][k-20] / 1200)
        B = 10^c6["log10_B"]["values"][k-20]
        append!(und, [n * f0 * sqrt(1 + B * n^2) for n in 1:8])
    end
    println("\n### Lines in the tail that are not the note's (v$vel, both mics)\n")
    println("| key | tail / s | foreign lines | of them undamped strings (±3 cent) | strongest foreign line vs strongest partial in the tail (dB) | its frequency (Hz) |")
    println("| --- | --- | --- | --- | --- | --- |")
    rows = []
    for s in filter(s -> s.vel == vel && s.usable > TAIL_FROM + 2, samples)
        x, fs48, ons, _, stop = read_note(s.note, s.vel)
        f0 = exp2(s.θB[1] / 12); B = exp(s.θB[2])
        nmax = floor(Int, 0.45fs48 / f0)
        part = [n * f0 * sqrt(1 + B * n^2) for n in 1:nmax]
        nl = 0; nu = 0; best = -Inf; bestf = NaN
        for c in 1:2
            a = ons[c] + round(Int, TAIL_FROM * fs48)
            N = stop - a + 1
            N > fs48 || continue
            nfft = nextpow(2, 2N)
            buf = zeros(nfft)
            buf[1:N] .= view(x, a:stop, c) .* [0.5 - 0.5cos(2π * j / N) for j in 0:N-1]
            mag = 20log10.(abs.(FFTW.rfft(buf)) .+ 1e-12)
            binhz = fs48 / nfft
            fmax = min(maximum(part) + f0 / 2, 0.45fs48)
            h = max(2, round(Int, f0 / 2 / binhz))
            kmax = round(Int, fmax / binhz)
            ptop = maximum(mag[clamp(round(Int, f / binhz) + 1, 1, length(mag))] for f in part if f < fmax)
            k = max(2, round(Int, 0.75 * f0 / binhz))
            while k < kmax
                if mag[k] > mag[k-1] && mag[k] >= mag[k+1]
                    f = (k - 1) * binhz
                    if minimum(abs.(part .- f)) > f0 / 10
                        loc = sort(mag[max(1, k - h):min(length(mag), k + h)])
                        if mag[k] > loc[(end+1)÷2] + 15
                            nl += 1
                            any(u -> abs(1200log2(f / u)) < 3, und) && (nu += 1)
                            mag[k] - ptop > best && (best = mag[k] - ptop; bestf = f)
                        end
                    end
                end
                k += 1
            end
        end
        r = (; s.note, tail = s.usable - TAIL_FROM, nl, nu, best, bestf)
        push!(rows, r)
        @printf("| %s | %.1f | %d | %d | %.1f | %.0f |\n", r.note, r.tail, nl, nu, best, bestf)
    end
    return rows
end

# ---------------------------------------------------------------------------------------
# Step 2: the envelope-domain fit

"""
T-007 H9: θ with each partial's components (per mic) scaled together so the model's envelope
equals the recording's at the partial's first used frame.
"""
function level_start(P::EnvelopeProblem, θ)
    θ = copy(θ)
    cfg = P.cfg
    for c in 1:cfg.nch, i in eachindex(cfg.ns)
        P.nused[c][i] >= 1 || continue
        d = P.y[c][1, i] - TailFit.envelope_db(θ, cfg, i, c, P.tau[c][1], P.floor2[c][i])
        for w in (:ap, :as, :ab)
            θ[joint_index(cfg, i, w; ch = c)] += d * log(10) / 20
        end
    end
    return θ
end

function stage_ea(samples; iters = ITERS_EA)
    θs = [s.key >= LEVEL_START_FROM ? level_start(s.P, s.θB) : copy(s.θB) for s in samples]
    t0 = time()
    Threads.@threads :greedy for j in sortperm([-length(s.θB) * s.usable for s in samples])
        fit!(θs[j], penalised(samples[j].P, θs[j]); iters, lr = 0.02)
    end
    @printf("stage EA (each sample, own laws): %.0f s\n", time() - t0); flush(stdout)
    return θs
end

"Initial deviation curves (G5): per partial number, the per-key means of the stage EA δ."
function initial_devs(samples, θs)
    keys = sort(unique(s.key for s in samples))
    Θd = zeros(ndevcoef(NDEV))
    for n in 1:NDEV, (w, what) in ((1, :ds), (2, :dp))
        ks = Int[]; y = Float64[]
        for k in keys
            v = [θs[j][joint_index(samples[j].P.cfg, i, what)] for j in eachindex(samples) if samples[j].key == k
                 for (i, m) in enumerate(samples[j].P.cfg.ns) if m == n]
            isempty(v) || (push!(ks, k); push!(y, sum(v) / length(v)))
        end
        for (sg, lo, hi) in ((1, 0, 45), (2, 45, 200))
            sel = findall(k -> lo <= k < hi, ks)
            length(sel) >= 3 || continue
            c = only(fit_piecewise(ks[sel], y[sel]; breaks = Int[], degree = 2, robust = true))[3]
            for p in 0:length(c)-1
                Θd[dev_index(n, w, sg, p) - NCURVE] = c[p+1]
            end
        end
    end
    return Θd
end

function stage_eb(samples, θA; iters = ITERS_EB)
    Θc = initial_curves(samples, θA)
    Θd = initial_devs(samples, θA)
    Θcd = vcat(Θc, Θd)
    t0 = time()
    θ0 = Vector{Vector{Float64}}(undef, length(samples))
    Pn = Vector{Any}(undef, length(samples))
    Threads.@threads :greedy for j in eachindex(samples)
        s = samples[j]
        θ = copy(θA[j]); θ[3:6] .= curve_laws(Θc, s.key)
        d = curve_devs(Θcd, s.key, NDEV)
        idx = dev_indices(s.P.cfg, NDEV)
        for (i, n) in enumerate(s.P.cfg.ns)
            n <= NDEV || continue
            θ[joint_index(s.P.cfg, i, :ds)] = d[n, 1]; θ[joint_index(s.P.cfg, i, :dp)] = d[n, 2]
        end
        keep = copy(s.P.mask)
        s.P.mask[3:6] .= 0; s.P.mask[idx] .= 0          # laws and deviations held at the initial curves
        fit!(θ, s.P; iters = ITERS_EB0, lr = 0.02)
        s.P.mask .= keep
        θ0[j] = θ
        Pn[j] = penalised(s.P, θ)
    end
    C = CurveProblem([p for p in Pn], [s.key for s in samples]; ndev = NDEV)
    Θ = vcat(Θcd, θ0...)
    l0 = NoteFit.loss(C, Θ)
    cb(i, Θ, ls) = (i == 1 || i % 50 == 0) && (@printf("stage EB: step %d, loss %.4f (%.0f s)\n", i, ls[1], time() - t0); flush(stdout))
    fit!(Θ, C; iters, lr = 0.02, callback = cb)
    θB = [note_view(C, Θ, j) for j in eachindex(samples)]
    @printf("stage EB: loss %.4f → %.4f, %.0f s\n", l0, NoteFit.loss(C, Θ), time() - t0)
    return Θ, θB
end

curves_only(Θ) = Θ[1:NCURVE+ndevcoef(NDEV)]

function save_curves(path, Θ)
    mkpath(dirname(path)); open(io -> println(io, join(curves_only(Θ), ",")), path, "w")
end
load_curves(path) = parse.(Float64, split(readline(path), ','))

# ---------------------------------------------------------------------------------------
# Reports

"Per key: T60 at f0 of T-006, T-037 and T-038 (stage EA medians, curves); envelope errors."
function fit_table(samples, θA, θE, Θ)
    T = tables()
    Θ37 = TOML.parsefile(joinpath(T006, "t037_curves.toml"))
    println("\n### Per key: slow / prompt T60 at f0 (s) and envelope errors\n")
    println("| key | usable / s | T-006 | T-037 (6 s) | T-038 per sample | T-038 curves | RMS 0.3–6 s: T-037 / T-038 (dB) | RMS 6 s–end: T-037 / T-038 (dB) | tail excess median T-037 / T-038 (dB) |")
    println("| --- | --- | --- | --- | --- | --- | --- | --- | --- |")
    rows = []
    for k in sort(unique(s.key for s in samples))
        js = findall(s -> s.key == k, samples)
        f0 = med(samples[j].f0 for j in js)
        kr = only(filter(r -> note_midi(r["note"]) == k, T.keys))
        t6 = (T60(num(kr, "alpha_s") + num(kr, "beta_s") * f0^2), T60(num(kr, "alpha_p") + num(kr, "beta_p") * f0^2))
        t37 = (Θ37["t60_slow_f0"][k-20], Θ37["t60_prompt_f0"][k-20])
        pa = [slow_prompt_t60(θA[j], f0) for j in js]
        ta = (med(p[1] for p in pa), med(p[2] for p in pa))
        tc = T60.(σpair(exp.(curve_laws(Θ, k)), f0))
        e(θs, a, b) = med(x for j in js for x in vcat(envelope_rms(samples[j].P, θs[j]; from = a, to = b)...))
        x(θs) = med(x for j in js for x in vcat(partial_tail_excess(samples[j].P, θs[j])...))
        θ37 = [samples[j].θB for j in js]
        r = (; key = k, note = samples[js[1]].note, usable = med(samples[j].usable for j in js), t6, t37, ta, tc,
             e1 = (e([s.θB for s in samples], 0.3, TAIL_FROM), e(θE, 0.3, TAIL_FROM)),
             e2 = (e([s.θB for s in samples], TAIL_FROM, Inf), e(θE, TAIL_FROM, Inf)),
             ex = (x([s.θB for s in samples]), x(θE)))
        push!(rows, r)
        f(p) = @sprintf("%.1f / %.2f", p...)
        g(p) = all(isnan, p) ? "–" : @sprintf("%.1f / %.1f", p...)
        @printf("| %s | %.1f | %s | %s | %s | %s | %s | %s | %s |\n", r.note, r.usable, f(t6), f(t37), f(ta), f(tc),
                g(r.e1), g(r.e2), all(isnan, r.ex) ? "–" : @sprintf("%+.1f / %+.1f", r.ex...))
    end
    return rows
end

"G3: per register, the share of partials (with tail frames) still > 3 dB above the model after 6 s."
function g3_table(samples, θE)
    println("\n### G3: partials whose recording stays > 3 dB above the model after 6 s\n")
    println("| register | partials with tail frames | T-037 extrapolated | T-038 curves | rule (> 1/3) |")
    println("| --- | --- | --- | --- | --- |")
    out = []
    for (nm, lo, hi) in REGISTERS
        js = findall(s -> lo <= s.key <= hi, samples)
        a = filter(isfinite, vcat((vcat(partial_tail_excess(samples[j].P, samples[j].θB)...) for j in js)...))
        b = filter(isfinite, vcat((vcat(partial_tail_excess(samples[j].P, θE[j])...) for j in js)...))
        isempty(b) && continue
        fa = count(>(3), a) / length(a); fb = count(>(3), b) / length(b)
        push!(out, (; nm, n = length(b), fa, fb))
        @printf("| %s | %d | %.0f %% | %.0f %% | %s |\n", nm, length(b), 100fa, 100fb, fb > 1 / 3 ? "**exceeded**" : "kept")
    end
    return out
end

"Slow and prompt T60 of partials 1..$(NDEV) at key `k` (laws and deviations of Θ; partial n at n f0)."
function partial_t60s(Θ, k, f0)
    l = exp.(curve_laws(Θ, k)); d = curve_devs(Θ, k, NDEV)
    σs = [(l[1] + l[2] * (n * f0)^2) * exp(d[n, 1]) for n in 1:NDEV]
    σp = [σs[n] + (l[3] + l[4] * (n * f0)^2) * exp(d[n, 2]) for n in 1:NDEV]
    return T60.(σs), T60.(σp)
end

"G5: per key, the curves' slow T60 of partials 1..$(NDEV) (with deviations) against the law alone."
function partial_table(samples, Θ)
    println("\n### Slow T60 of partials 1–$(NDEV) from the curves (s): with deviations / law alone\n")
    println("| key | " * join(["n = $n" for n in 1:NDEV], " | ") * " |")
    println("|" * " --- |"^(NDEV + 1))
    for k in sort(unique(s.key for s in samples))
        f0 = med(s.f0 for s in samples if s.key == k)
        t, _ = partial_t60s(Θ, k, f0)
        l = exp.(curve_laws(Θ, k))
        tl = [T60(l[1] + l[2] * (n * f0)^2) for n in 1:NDEV]
        println("| ", samples[findfirst(s -> s.key == k, samples)].note, " | ",
                join([@sprintf("%.1f / %.1f", t[n], tl[n]) for n in 1:NDEV], " | "), " |")
    end
end

function write_curves38(Θ)
    allkeys = collect(21:108)
    cents = TOML.parsefile(joinpath(T006, "curves.toml"))["cents_et"]["values"]
    f0s = [et_frequency(k) * 2^(cents[k-20] / 1200) for k in allkeys]
    sl = [σpair(exp.(curve_laws(Θ, k)), f0s[i]) for (i, k) in enumerate(allkeys)]
    Θ37 = TOML.parsefile(joinpath(T006, "t037_curves.toml"))
    names = ("log_alpha_s", "log_beta_s", "log_alpha_d", "log_beta_d")
    d = Dict{String,Any}(
        "about" => "T-038: decay laws sigma_s(f) = alpha_s + beta_s f^2 and sigma_p(f) = sigma_s(f) + alpha_d + " *
                   "beta_d f^2 as curves over the key, fitted in the envelope domain to the whole usable length " *
                   "of Salamander V3 (30 keys x layers 4, 8, 12, 16 x 2 mics; spans 0-2 s, 2-6 s, 6 s-end weighted " *
                   "a third each). Format as t037_curves.toml: quadratic in x = (key - 60)/12 on segments " *
                   "key < 45 and key >= 45; 'values' at keys 21..108; t60_* at each key's f0 (tuning curve of " *
                   "curves.toml); t60_*_6s are T-037's (6 s windows) for comparison. Per-partial deviations " *
                   "(partials n = 1..8): sigma_s and the prompt difference times exp(dev_slow[n]), exp(dev_prompt[n]), " *
                   "curves of the same form; t60_*_f0 are the laws alone at f0, t60_*_partials[key] the T60 of " *
                   "partials 1..8 with the deviations (harmonic frequencies n f0; B is small there).",
        "keys" => allkeys,
        "t60_slow_f0" => [round(T60(x[1]); sigdigits = 4) for x in sl],
        "t60_prompt_f0" => [round(T60(x[2]); sigdigits = 4) for x in sl],
        "t60_slow_partials" => [[round(x; sigdigits = 4) for x in partial_t60s(Θ, k, f0s[i])[1]] for (i, k) in enumerate(allkeys)],
        "t60_prompt_partials" => [[round(x; sigdigits = 4) for x in partial_t60s(Θ, k, f0s[i])[2]] for (i, k) in enumerate(allkeys)],
        "t60_slow_f0_6s" => Θ37["t60_slow_f0"], "t60_prompt_f0_6s" => Θ37["t60_prompt_f0"])
    for (l, nm) in enumerate(names)
        d[nm] = Dict("segments" => [Dict("lo" => s == 1 ? 0.0 : 45.0, "hi" => s == 1 ? 45.0 : 128.0,
                                        "coeffs" => [Θ[coef_index(l, s, p)] for p in 0:2]) for s in 1:2],
                     "values" => [round(curve_laws(Θ, k)[l]; sigdigits = 6) for k in allkeys])
    end
    for (w, nm) in ((1, "dev_slow"), (2, "dev_prompt"))
        d[nm] = Dict("partials" => collect(1:NDEV),
                     "segments" => [[Dict("lo" => s == 1 ? 0.0 : 45.0, "hi" => s == 1 ? 45.0 : 128.0,
                                          "coeffs" => [Θ[dev_index(n, w, s, p)] for p in 0:2]) for s in 1:2] for n in 1:NDEV],
                     "values" => [[round(curve_devs(Θ, k, NDEV)[n, w]; sigdigits = 5) for k in allkeys] for n in 1:NDEV])
    end
    open(io -> TOML.print(io, d; sorted = true), joinpath(T006, "t038_curves.toml"), "w")
end

function write_keys38(rows, ext, cut)
    open(joinpath(T006, "t038_keys.csv"), "w") do io
        println(io, "note,key,usable_s,t60_slow_t006,t60_prompt_t006,t60_slow_t037,t60_prompt_t037," *
                    "t60_slow_t038_sample,t60_prompt_t038_sample,t60_slow_t038,t60_prompt_t038," *
                    "rms_early_t037,rms_early_t038,rms_tail_t037,rms_tail_t038,excess_tail_t037,excess_tail_t038," *
                    "t60_slow_t006fit_full,t60_slow_t006fit_6s")
        for r in rows
            c = findfirst(x -> x.key == r.key, cut)
            fs_, f6 = c === nothing ? (NaN, NaN) : (cut[c].full[1], cut[c].cut[1])
            @printf(io, "%s,%d,%.2f,%.4g,%.4g,%.4g,%.4g,%.4g,%.4g,%.4g,%.4g,%.2f,%.2f,%.2f,%.2f,%.2f,%.2f,%.4g,%.4g\n",
                    r.note, r.key, r.usable, r.t6..., r.t37..., r.ta..., r.tc..., r.e1..., r.e2..., r.ex..., fs_, f6)
        end
    end
end

# ---------------------------------------------------------------------------------------
# G1 check: the audio domain (T-037's model and loss) over the whole window, own laws

function audio_check(check = CHECK)
    d = load_thetas(joinpath(OUT37, "stage_b.csv"))
    res = Vector{Any}(undef, length(check))
    Threads.@threads :greedy for j in eachindex(check)
        note, vel = check[j]
        s = prepare(note, vel; maxdur = Inf, span_edges = (2.0, TAIL_FROM), fade = true)
        θ = copy(d[(note, vel)])
        l0 = NoteFit.loss(s.P, θ)
        t = @elapsed fit!(θ, penalised(s.P, θ); iters = ITERS_AUDIO, lr = 0.02, callback = (i, θ, ls) -> i % 50 == 0 &&
            (@printf("audio %s v%d: step %d, loss %.4f\n", note, vel, i, ls[1]); flush(stdout)))
        res[j] = (; note, vel, θ, l0, l1 = NoteFit.loss(s.P, θ), t, dur = s.dur, fs = s.fs)
        mkpath(OUT38)
        save_thetas(joinpath(OUT38, "audio_$(note)v$(vel).csv"), [s], [θ])
    end
    for r in res
        @printf("audio %s v%d: %.1f s at %g kHz, loss %.4f → %.4f, %.0f s\n", r.note, r.vel, r.dur, r.fs / 1000, r.l0,
                r.l1, r.t)
    end
end

"""
Level-weighted slow T60 over partials `ns` (maintainer, Dec 2026: the G1 check compares the
laws over the partials that carry the sound, not at f0, where the law is least determined):
the mean of each partial's slow T60 under θ's law, weighted by the partial's peak measured
envelope amplitude (linear, mean over mics; the recording's, so both fits get the same weights).
"""
function weighted_slow_t60(s::TailSample, θ; ns = 1:8)
    P = s.P
    num = 0.0; den = 0.0
    for (i, n) in enumerate(P.cfg.ns)
        n in ns || continue
        a = [P.nused[c][i] > 0 ? exp10(maximum(view(P.y[c], 1:P.nused[c][i], i)) / 20) : 0.0 for c in 1:P.cfg.nch]
        w = sum(a) / length(a)
        w > 0 || continue
        _, _, σs = KeyboardFit.joint_partial(θ, P.cfg.nch, i, n, 1)
        num += w * T60(σs); den += w
    end
    return num / den
end

function audio_table(samples, θA)
    println("\n### G1 check: audio domain against envelope domain (own laws, whole window)\n")
    println("| sample | audio: slow / prompt at f0 (s) | envelope: slow / prompt at f0 (s) | slow at f0: envelope / audio | level-weighted slow T60 n = 1–8: audio / envelope (s) | ratio |")
    println("| --- | --- | --- | --- | --- | --- |")
    out = []
    for (note, vel) in vcat(CHECK, CHECK_MORE)
        p = joinpath(OUT38, "audio_$(note)v$(vel).csv")
        isfile(p) || (println("| $(note)v$vel | (not run) | | | | |"); continue)
        θa = only(values(load_thetas(p)))
        j = findfirst(s -> s.note == note && s.vel == vel, samples)
        f0 = samples[j].f0
        ta = slow_prompt_t60(θa, f0); te = slow_prompt_t60(θA[j], f0)
        wa = weighted_slow_t60(samples[j], θa); we = weighted_slow_t60(samples[j], θA[j])
        push!(out, (; note, vel, ta, te, ratio = te[1] / ta[1], wa, we, wratio = we / wa))
        @printf("| %sv%d | %.1f / %.2f | %.1f / %.2f | %.2f | %.1f / %.1f | %.2f |\n", note, vel, ta..., te...,
                te[1] / ta[1], wa, we, we / wa)
    end
    return out
end

# ---------------------------------------------------------------------------------------

function main38(args)
    isdir(SAMPLES) || error("Salamander not found in $SAMPLES; run training/scripts/download.jl salamander")
    mode = isempty(args) ? "fit" : args[1]
    mode == "audio" && return audio_check(length(args) > 1 ? parse_sample.(args[2:end]) : CHECK)
    samples = load_samples()
    if mode == "diag"
        extrapolation_table(samples)
        foreign_lines(samples)
        t006_cut_table(samples)
        return
    end
    ckA = joinpath(OUT38, "env_a.csv"); ckB = joinpath(OUT38, "env_b.csv"); ckC = joinpath(OUT38, "env_curves.csv")
    if mode == "fit"
        θA = stage_ea(samples)
        save_thetas(ckA, samples, θA)
        Θ, θE = stage_eb(samples, θA)
        save_thetas(ckB, samples, θE); save_curves(ckC, Θ)
    end
    dA = load_thetas(ckA); dB = load_thetas(ckB)
    θA = [dA[(s.note, s.vel)] for s in samples]; θE = [dB[(s.note, s.vel)] for s in samples]
    Θ = load_curves(ckC)
    rows = fit_table(samples, θA, θE, Θ)
    g3_table(samples, θE)
    partial_table(samples, Θ)
    audio_table(samples, θA)
    write_curves38(Θ)
    cut = mode == "report" && length(args) > 1 && args[2] == "cut" ? t006_cut_table(samples) : []
    write_keys38(rows, nothing, cut)
    println("\nwritten: t038_curves.toml, t038_keys.csv in $T006")
end

if abspath(PROGRAM_FILE) == @__FILE__
    main38(ARGS)
end
