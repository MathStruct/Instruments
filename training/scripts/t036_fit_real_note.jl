# T-036: the differentiable fit (T-013) on real notes of Salamander, started from T-006.
#
#   julia --project=training -t 4 training/scripts/t036_fit_real_note.jl C4v8          # both channels
#   julia --project=training -t 4 training/scripts/t036_fit_real_note.jl C4v1 C4v16    # several
#   julia --project=training -t 4 training/scripts/t036_fit_real_note.jl --sweep C4    # 16 × 2, 200 steps
#
# Per sample and channel it fits the PairFit model three ways and prints the tables of
# docs/backlog/piano/t-036-differentiable-fit-on-real-notes.md:
#   T-006   the per-partial fits of T-006 rendered as they are (no fitting): the baseline;
#   laws    decay laws shared by all partials (D2 of T-036), amplitudes, phases, beat rates free;
#   free    each partial with its own two rates, started from T-006.
# Renders (target, fits, residual) go to data/t036/ (not committed); per-partial results of
# the fits to training/results/salamander/t036_fits.csv (CC BY 4.0, like the T-006 tables).

using InstrumentsTraining.Wav
using InstrumentsTraining.NoteAnalysis: find_onset, partial_envelopes, note_midi
using InstrumentsTraining.NoteFit: NoteFit, FitProblem, fit!
using InstrumentsTraining.PairFit
using InstrumentsTraining.PairFit: PairFit
using Printf: @printf, @sprintf

const ROOT = dirname(dirname(@__DIR__))
const SAMPLES = joinpath(ROOT, "data", "salamander", "samples", "SalamanderGrandPianoV3_48khz24bit",
                         "48khz24bit")
const T006 = joinpath(ROOT, "training", "results", "salamander")
const RENDERS = joinpath(ROOT, "data", "t036")

const PRE = 0.005          # window starts this long before the onset found
const NFFTS = (512, 1024, 2048, 4096)

dbs(x) = 20log10(x)
t60(σ) = 3log(10) / σ
cents(a, b) = 1200log2(a / b)

# ---------------------------------------------------------------------------------------
# T-006 tables (hand-written CSV reader: no quotes, no commas in fields)

function read_csv(path)
    lines = readlines(path)
    head = split(lines[1], ',')
    return [Dict(zip(head, split(l, ','))) for l in lines[2:end]]
end
num(r, k) = (v = get(r, k, ""); isempty(v) ? NaN : parse(Float64, v))

const TABLES = Ref{Any}(nothing)
function tables()
    TABLES[] === nothing && (TABLES[] = (notes = read_csv(joinpath(T006, "notes.csv")),
                                         keys = read_csv(joinpath(T006, "keys.csv")),
                                         partials = read_csv(joinpath(T006, "partials.csv"))))
    return TABLES[]
end

struct Start
    cfg::PairConfig
    laws::PairParams           # decay laws of keys.csv, δ = 0
    t006::PairParams           # with per-partial rates of partials.csv
    peaks::Tuple{Vector{Int},Vector{Float64}}
    kinds::Vector{Int}
    nondecaying::Vector{Int}   # partials whose slow component did not decay in T-006
end

"""
Start values from T-006 for one sample and channel. Partials T-006 did not fit (kind 0) are
left out; missing components start 40 dB below the slow one (kind 1: no prompt, kinds 1–2:
no beat partner, which then starts at 0.5 Hz).
"""
function start_values(note, vel, ch, fs; t0 = PRE)
    T = tables()
    sel(r) = r["note"] == note && r["velocity"] == string(vel) && r["channel"] == string(ch)
    nr = only(filter(sel, T.notes))
    kr = only(filter(r -> r["note"] == note, T.keys))
    rows = filter(r -> sel(r) && r["kind"] != "0", T.partials)
    f0, B = num(nr, "f0_hz"), num(nr, "B")
    αs, βs, αp, βp = num(kr, "alpha_s"), num(kr, "beta_s"), num(kr, "alpha_p"), num(kr, "beta_p")
    αd = max(αp - αs, 0.05 * αp)
    βd = max(βp - βs, 0.05 * βp)
    ns = [parse(Int, r["n"]) for r in rows]
    kinds = [parse(Int, r["kind"]) for r in rows]
    fn = partial_freqs(f0, B, ns)
    np = length(ns)
    a_p, a_s, a_b, φp, φb, fb, ds, dp = (zeros(np) for _ in 1:8)
    nondecaying = Int[]
    for (i, r) in enumerate(rows)
        as = 10^(num(r, "a_s_db") / 20)
        a_s[i] = as
        k = kinds[i]
        a_p[i] = k >= 2 ? 10^(num(r, "a_p_db") / 20) : 0.01as
        φp[i] = k >= 2 ? num(r, "phase") : 0.0
        a_b[i] = k == 3 ? max(10^(num(r, "a_b_db") / 20), 1e-3as) : 0.01as
        fb[i] = k == 3 && num(r, "beat_hz") > 0.02 ? num(r, "beat_hz") : 0.5
        φb[i] = k == 3 ? num(r, "phase_b") : 0.0
        σs = num(r, "sigma_s")
        σs < 1e-3 && push!(nondecaying, ns[i])
        ds[i] = log(max(σs, 1e-3) / (αs + βs * fn[i]^2))
        σp = num(r, "sigma_p")
        dp[i] = k >= 2 && σp > max(σs, 1e-3) ? log((σp - max(σs, 1e-3)) / (αd + βd * fn[i]^2)) : 0.0
    end
    common = (; f0, B, alpha_s = αs, beta_s = βs, alpha_d = αd, beta_d = βd, t0, tau = 0.001,
              a_p, a_s, a_b, phi_p = φp, phi_s = zeros(np), phi_b = φb, f_b = fb)
    peaks = (ns, [num(r, "f_hz") for r in rows])
    return Start(PairConfig(fs, ns), PairParams(; common...),
                 PairParams(; common..., d_s = clamp.(ds, -5, 5), d_p = clamp.(dp, -5, 5)),
                 peaks, kinds, nondecaying)
end

# ---------------------------------------------------------------------------------------
# Diagnostics

render(θ, cfg, n) = (y = zeros(n); PairFit.render_recurrence!(y, θ, cfg); y)

"""
Per-partial envelope error in dB (model vs target) where the target is 6 dB above its floor,
in the time ranges `spans` (s from the window start): RMS over partials and frames.
"""
function envelope_errors(target, y, fs, freqs, f0; spans = ((0.0, 0.3), (0.3, 2.0), (2.0, Inf)))
    et = partial_envelopes(target, fs, 1, freqs, f0; hop = 0.02)
    em = partial_envelopes(y, fs, 1, freqs, f0; hop = 0.02)
    np = length(freqs)
    per_partial = fill(NaN, np)
    per_span = zeros(length(spans))
    counts = zeros(Int, length(spans))
    for i in 1:np
        ok = et.amp[:, i] .> 2et.floor[i]
        d = dbs.(em.amp[ok, i] .+ 1e-12) .- dbs.(et.amp[ok, i])
        isempty(d) || (per_partial[i] = sqrt(sum(abs2, d) / length(d)))
        for (s, (a, b)) in enumerate(spans)
            sel = ok .& (a .<= et.t .< b)
            dd = dbs.(em.amp[sel, i] .+ 1e-12) .- dbs.(et.amp[sel, i])
            per_span[s] += sum(abs2, dd); counts[s] += length(dd)
        end
    end
    return per_partial, sqrt.(per_span ./ max.(counts, 1))
end

struct FitResult
    name::String
    θ::Vector{Float64}
    loss::NTuple{3,Float64}
    loss_start::Float64
    seconds::Float64
    env_partial::Vector{Float64}
    env_span::Vector{Float64}
end

function run_fit(name, θ0, target, st, fs; iters, mask, nffts = NFFTS)
    P = FitProblem(target, st.cfg; renderer = PairFit.render_recurrence!, nffts, peaks = st.peaks,
                   fs, noise_halfwidth = 0.5 * st.laws.f0, mask)
    θ = copy(θ0)
    l0 = NoteFit.loss(P, θ)
    t = @elapsed iters > 0 && fit!(θ, P; iters, lr = 0.03)
    lt = NoteFit.loss(P, θ)                        # of the final θ (fit! reports the step before)
    lf = NoteFit.freq_loss(θ, P.peak_n, P.peak_f)
    last = (lt, lt - P.freq_weight * lf, lf)
    y = render(θ, st.cfg, length(target))
    ep, es = envelope_errors(target, y, fs, partial_freqs(exp2(θ[1] / 12), exp(θ[2]), st.cfg.ns),
                             exp2(θ[1] / 12))
    return FitResult(name, θ, last, l0, t, ep, es), y
end

function fit_channel(note, vel, ch; dur = 6.0, iters = 400, write = true, verbose = true)
    x, fs = read_wav(joinpath(SAMPLES, "$(note)v$(vel).wav"))
    xc = Vector{Float64}(view(x, :, ch))
    on = find_onset(xc, fs)
    s0 = max(1, on - round(Int, PRE * fs))
    n = round(Int, dur * fs)
    s0 + n - 1 <= length(xc) - round(Int, 2fs) || error("$(note)v$vel is shorter than $dur s + fade")
    target = xc[s0:s0+n-1]
    st = start_values(note, vel, ch, fs; t0 = (on - s0) / fs)
    np = length(st.cfg.ns)
    base, _ = run_fit("T-006", pack(st.t006), target, st, fs; iters = 0, mask = nothing)
    laws, ylaws = run_fit("laws", pack(st.laws), target, st, fs; iters, mask = law_mask(np))
    free, yfree = run_fit("free", pack(st.t006), target, st, fs; iters, mask = nothing)
    if write
        mkpath(RENDERS)
        peak = maximum(abs, target)
        tag = "$(note)v$(vel)_ch$(ch)"
        write_wav(joinpath(RENDERS, "$(tag)_target.wav"), target ./ peak .* 0.5, fs)
        write_wav(joinpath(RENDERS, "$(tag)_laws.wav"), ylaws ./ peak .* 0.5, fs)
        write_wav(joinpath(RENDERS, "$(tag)_free.wav"), yfree ./ peak .* 0.5, fs)
        write_wav(joinpath(RENDERS, "$(tag)_residual_free.wav"), (target .- yfree) ./ peak .* 0.5, fs)
    end
    verbose && report(note, vel, ch, st, (base, laws, free))
    return (; note, vel, ch, st, fits = (base, laws, free))
end

function report(note, vel, ch, st, fits)
    @printf("\n### %sv%d, channel %d: %d partials (%s), onset %.2f ms into the window\n", note, vel, ch,
            length(st.cfg.ns), join(st.cfg.ns, " "), 1000 * st.laws.t0)
    isempty(st.nondecaying) || println("non-decaying slow components in T-006: partials ", join(st.nondecaying, ", "))
    println("\n| fit | loss start | loss end (STFT, freq) | env. error 0–0.3 s / 0.3–2 s / 2–6 s (dB) | time |")
    println("| --- | --- | --- | --- | --- |")
    for r in fits
        @printf("| %s | %.4f | %.4f (%.4f, %.3f) | %.1f / %.1f / %.1f | %.0f s |\n", r.name, r.loss_start,
                r.loss[1], r.loss[2], r.loss[3], r.env_span..., r.seconds)
    end
    s, l, f = (unpack(r.θ) for r in fits)
    println("\n| quantity | start (T-006) | laws | free |\n| --- | --- | --- | --- |")
    @printf("| f0 (cent vs start) | %.3f Hz | %+.3f | %+.3f |\n", s.f0, cents(l.f0, s.f0), cents(f.f0, s.f0))
    @printf("| B | %.3e | %+.1f %% | %+.1f %% |\n", s.B, 100(l.B / s.B - 1), 100(f.B / s.B - 1))
    @printf("| onset t0 / ms, rise τ / ms | %.2f, %.2f | %.2f, %.2f | %.2f, %.2f |\n", 1000s.t0, 1000s.tau,
            1000l.t0, 1000l.tau, 1000f.t0, 1000f.tau)
    for (fr, lab) in ((s.f0, "f0"), (3000.0, "3 kHz"))
        σ(q, fr) = (q.alpha_s + q.beta_s * fr^2, q.alpha_s + q.beta_s * fr^2 + q.alpha_d + q.beta_d * fr^2)
        a, b, c = σ(s, fr), σ(l, fr), σ(f, fr)
        @printf("| law T60 slow / prompt @ %s / s | %.1f / %.2f | %.1f / %.2f | %.1f / %.2f |\n", lab,
                t60(a[1]), t60(a[2]), t60(b[1]), t60(b[2]), t60(c[1]), t60(c[2]))
    end
    rs, rl, rf = (component_rates(r.θ, st.cfg) for r in fits)
    println("\n| n | kind | a_p / a_s / a_b dB (T-006 → free) | T60 prompt T-006 / laws / free | T60 slow T-006 / laws / free | beat Hz T-006 / laws / free | env. error dB T-006 / laws / free |")
    println("| --- | --- | --- | --- | --- | --- | --- |")
    for (i, n) in enumerate(st.cfg.ns)
        @printf("| %d | %d | %.0f/%.0f/%.0f → %.0f/%.0f/%.0f | %.2f / %.2f / %.2f | %.1f / %.1f / %.1f | %.2f / %.2f / %.2f | %.1f / %.1f / %.1f |\n",
                n, st.kinds[i], dbs(s.a_p[i]), dbs(s.a_s[i]), dbs(s.a_b[i]), dbs(f.a_p[i]), dbs(f.a_s[i]),
                dbs(f.a_b[i]), t60(rs[i][2]), t60(rl[i][2]), t60(rf[i][2]), t60(rs[i][3]), t60(rl[i][3]),
                t60(rf[i][3]), s.f_b[i], l.f_b[i], f.f_b[i], fits[1].env_partial[i], fits[2].env_partial[i],
                fits[3].env_partial[i])
    end
end

const CSV = joinpath(T006, "t036_fits.csv")

function write_csv(results)
    open(CSV, "w") do io
        println(io, "note,velocity,channel,fit,n,f_hz,a_p_db,sigma_p,phi_p,a_s_db,sigma_s,phi_s,a_b_db,beat_hz,phi_b,env_err_db,f0_hz,B,t0_ms,tau_ms,loss")
        for r in results, fr in r.fits
            q = unpack(fr.θ)
            rates = component_rates(fr.θ, r.st.cfg)
            for (i, n) in enumerate(r.st.cfg.ns)
                @printf(io, "%s,%d,%d,%s,%d,%.4f,%.2f,%.4g,%.3f,%.2f,%.4g,%.3f,%.2f,%.4g,%.3f,%.2f,%.4f,%.4e,%.3f,%.3f,%.4f\n",
                        r.note, r.vel, r.ch, fr.name, n, rates[i][1], dbs(q.a_p[i]), rates[i][2], q.phi_p[i],
                        dbs(q.a_s[i]), rates[i][3], q.phi_s[i], dbs(q.a_b[i]), q.f_b[i], q.phi_b[i],
                        fr.env_partial[i], q.f0, q.B, 1000q.t0, 1000q.tau, fr.loss[1])
            end
        end
    end
end

# The velocity sweep: per layer and channel the global quantities of the three fits.
function sweep(note; dur = 6.0, iters = 200)
    jobs = [(v, c) for v in 1:16 for c in 1:2]
    res = Vector{Any}(undef, length(jobs))
    Threads.@threads :greedy for j in eachindex(jobs)
        v, c = jobs[j]
        res[j] = try
            fit_channel(note, v, c; dur, iters, write = false, verbose = false)
        catch e
            @warn "$(note)v$v ch$c skipped" exception = e
            nothing
        end
    end
    res = filter(!isnothing, res)
    println("\n### $note, all velocities ($dur s, $iters steps)\n")
    println("| vel | ch | loss T-006 / laws / free | env. error dB T-006 / laws / free | f0 laws−free / cent | T60 slow @ f0 laws / free | T60 prompt @ f0 laws / free | median beat Hz laws / free |")
    println("| --- | --- | --- | --- | --- | --- | --- | --- |")
    med(v) = (s = sort(v); s[(length(s)+1)÷2])
    for r in res
        b, l, f = r.fits
        ql, qf = unpack(l.θ), unpack(f.θ)
        rl, rf = component_rates(l.θ, r.st.cfg), component_rates(f.θ, r.st.cfg)
        envm(x) = med(filter(isfinite, x.env_partial))
        @printf("| %d | %d | %.3f / %.3f / %.3f | %.1f / %.1f / %.1f | %+.2f | %.1f / %.1f | %.2f / %.2f | %.2f / %.2f |\n",
                r.vel, r.ch, b.loss[1], l.loss[1], f.loss[1], envm(b), envm(l), envm(f), cents(ql.f0, qf.f0),
                t60(rl[1][3]), t60(rf[1][3]), t60(rl[1][2]), t60(rf[1][2]), med(ql.f_b), med(qf.f_b))
    end
    return res
end

function main(args)
    isdir(SAMPLES) || error("Salamander not found in $SAMPLES; run training/scripts/download.jl salamander")
    if !isempty(args) && args[1] == "--sweep"
        sweep(args[2])
        return
    end
    names = isempty(args) ? ["C4v8"] : args
    jobs = Tuple{String,Int,Int}[]
    for a in names
        m = match(r"^(.+)v(\d+)$", a)
        m === nothing && error("sample names look like C4v8")
        push!(jobs, (m[1], parse(Int, m[2]), 1), (m[1], parse(Int, m[2]), 2))
    end
    res = Vector{Any}(undef, length(jobs))
    Threads.@threads :greedy for j in eachindex(jobs)
        res[j] = fit_channel(jobs[j]...; verbose = false)
    end
    for r in res
        report(r.note, r.vel, r.ch, r.st, r.fits)
    end
    channel_comparison(res)
    write_csv(res)
    println("\nper-partial results: $CSV; renders: $RENDERS")
end

function channel_comparison(res)
    println("\n### Channels (free fit unless noted)\n")
    println("| sample | f0 ch2−ch1 / cent | B ch2/ch1 | laws: T60 slow @ f0 ch1 / ch2 | laws: T60 prompt @ f0 ch1 / ch2 | beat Hz per partial ch1 / ch2 (free) |")
    println("| --- | --- | --- | --- | --- | --- |")
    for r1 in res
        r1.ch == 1 || continue
        i2 = findfirst(r -> r.note == r1.note && r.vel == r1.vel && r.ch == 2, res)
        i2 === nothing && continue
        r2 = res[i2]
        a, b = unpack(r1.fits[3].θ), unpack(r2.fits[3].θ)
        la, lb = component_rates(r1.fits[2].θ, r1.st.cfg), component_rates(r2.fits[2].θ, r2.st.cfg)
        common = intersect(r1.st.cfg.ns, r2.st.cfg.ns)
        beats = join([@sprintf("%d: %.2f/%.2f", n, a.f_b[findfirst(==(n), r1.st.cfg.ns)],
                               b.f_b[findfirst(==(n), r2.st.cfg.ns)]) for n in common[1:min(end, 6)]], ", ")
        @printf("| %sv%d | %+.2f | %.3f | %.1f / %.1f | %.2f / %.2f | %s |\n", r1.note, r1.vel, cents(b.f0, a.f0),
                b.B / a.B, t60(la[1][3]), t60(lb[1][3]), t60(la[1][2]), t60(lb[1][2]), beats)
    end
end

if abspath(PROGRAM_FILE) == @__FILE__
    main(ARGS)
end
