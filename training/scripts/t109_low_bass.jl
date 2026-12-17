# T-109, the fix: the low bass's partials at their own frequencies and up to 5 kHz;
# docs/backlog/piano/t-109-missing-string-energy.md (D1–D3).
#
#   julia --project=training -t 8 training/scripts/t109_low_bass.jl freq       # D1: t109_freq.csv
#   julia --project=training -t 8 training/scripts/t109_low_bass.jl fit        # D2, D3: t109_partials.csv
#   julia --project=training -t 8 training/scripts/t109_low_bass.jl residual   # T-012's residual of A0 … C2 again (data/t109/)
#   julia --project=training -t 8 training/scripts/t109_low_bass.jl noise      # T-108's noise of A0 … C2 from it: t109_attack/
#   julia --project=training -t 8 training/scripts/t109_low_bass.jl build      # models/piano/salamander-c5/<VERSION109>/
#   julia --project=training -t 8 training/scripts/t109_low_bass.jl listen     # data/t109/listening/: recording, shipped, new
#   julia --project=training -t 8 training/scripts/t109_low_bass.jl check      # shipped and new against the recordings
#
# T-038's decay laws, its fits of the other partials, T-062's fast component and every key from D#2 up stay.

include(joinpath(@__DIR__, "t109_partials.jl"))

using InstrumentsTraining.Piano.ReferencePiano: FreqDeviation, dev_cents, partial_freq, loglaws, contact_s, pmax, fill_partials, partial_excitation, REF_ORDER
using InstrumentsTraining.Piano.TailFit: TailFit, EnvelopeProblem, measured_envelopes, envelope_db
using InstrumentsTraining.Piano.KeyboardFit: JointConfig, joint_index, joint_partial
using InstrumentsTraining.NoteAnalysis: NoteAnalysis

const VERSION109 = "2026-12-17"
const FREQ109 = joinpath(T006, "t109_freq.csv")
const FITS109 = joinpath(T006, "t109_partials.csv")
const ATTACK109 = joinpath(T006, "t109_attack")
const OUT109 = joinpath(ROOT, "data", "t109")
const MODEL109 = joinpath(ROOT, "models", "piano", "salamander-c5", VERSION109)
const REJOIN_KEY = 39                         # D#2: one B describes it again (within 5 cents up to its 60th partial)
const TUNED = (8, 16)                         # partials up to the first keep the curves' frequencies (the tuning), the correction is whole from the second
const LINE_CENTS = 10.0                       # a line farther from the smooth curve than this is taken for another one
const CEIL_HZ = 5000.0                        # D2
const FIT_HZ = 5400.0                         # fitted this far, so that the keys a semitone below a sampled one reach CEIL_HZ too
const ALL_LAYERS = [SOFT_LAYERS..., LAYERS...]

# ---------------------------------------------------------------------------------------
# D1: frequencies

"Weighted least-squares polynomial of degree `deg` in n/50 through `(n, y)`, reweighted so single wrong lines do not count."
function robust_poly(n, y, deg)
    X = [(a / 50)^p for a in n, p in 0:deg]; w = ones(length(y)); c = zeros(deg + 1)
    for _ in 1:30
        c = (X .* w) \ (y .* w)
        r = abs.(y .- X * c); s = max(med(r) / 0.6745, 0.2)
        w = sqrt.(1 ./ (1 .+ (r ./ 3s) .^ 2))
    end
    return m -> sum(c[p+1] * (m / 50)^p for p in 0:deg)
end

function freq109()
    C = curves(); ton = onsets38(); qs = load_all(); cents = Vector{Vector{Float64}}(undef, length(KEYS109)); out = Vector{Any}(undef, length(KEYS109))
    Threads.@threads for j in eachindex(KEYS109)
        k = KEYS109[j]; qk = filter(q -> q.key == k, qs); fs = qk[1].fs; f0, B = f0_of(C, k), B_of(C, k)
        Ps = [sum(line_spectrum(q.rec[:, c], fs, ton_sample(q, ton)) for c in 1:2) for q in qk]; Ss = [line_snr(P, fs) for P in Ps]
        path = follow(Ss, fs, f0, B); pts = NamedTuple[]
        for n in sort(collect(keys(path)))
            g = [f for (f, s) in (line_at(P, S, fs, path[n]) for (P, S) in zip(Ps, Ss)) if s >= SNR_DB]
            isempty(g) || push!(pts, (; n, f = med(g), c = 1200log2(med(g) / mode_freq(f0, B, n)), layers = length(g), all = [1200log2(f / mode_freq(f0, B, n)) for f in g]))
        end
        # the tables' range has its own fit; the higher lines serve the residual and the noise's mask only
        low = [q for q in pts if q.f < 1.1CEIL_HZ]; p_low = robust_poly([q.n for q in low], [q.c for q in low], 6); p_all = robust_poly([q.n for q in pts], [q.c for q in pts], 8)
        p(n) = n <= low[end].n ? p_low(n) : p_all(n)
        top = pts[end].n
        seen = Dict{Int,Float64}()                                # the line itself where at least two layers agree on one
        for q in pts
            near = filter(c -> abs(c - p(q.n)) <= LINE_CENTS, q.all); length(near) >= 2 && (seen[q.n] = med(near))
        end
        cents[j] = [n <= TUNED[1] ? 0.0 : get(seen, n, p(n)) * clamp((n - TUNED[1]) / (TUNED[2] - TUNED[1]), 0, 1) for n in 1:top]
        out[j] = (; pts, p)
    end
    open(FREQ109, "w") do io
        println(io, "key,n,line_hz,layers,line_cents,deviation_cents")
        for (j, k) in enumerate(KEYS109)
            by = Dict(q.n => q for q in out[j].pts)
            for n in eachindex(cents[j])
                q = get(by, n, nothing)
                println(io, join((k, n, q === nothing ? "" : @sprintf("%.2f", q.f), q === nothing ? 0 : q.layers,
                                  q === nothing ? "" : @sprintf("%.2f", q.c), @sprintf("%.3f", cents[j][n])), ","))
            end
            r = [abs(q.c - cents[j][q.n]) for q in out[j].pts if q.n >= TUNED[2]]
            @printf("- %s: partials to %d, lines less the curve from n = %d: median %.1f, p90 %.1f, max %.1f cents; deviation at n = 30, 50, 70: %s\n",
                    midi_name12(k), length(cents[j]), TUNED[2], med(r), quantile(r, 0.9), maximum(r),
                    join((@sprintf("%+.1f", cents[j][min(n, end)]) for n in (30, 50, 70)), ", "))
        end
    end
end

"T-109's frequencies (`t109_freq.csv`), without the key `drop` if given."
function deviation109(; drop = nothing)
    rows = read_csv(FREQ109); ks = [k for k in KEYS109 if k != drop]
    return FreqDeviation([ks; REJOIN_KEY], [[[num(r, "deviation_cents") for r in rows if r["key"] == string(k)] for k in ks]; [[0.0]]])
end
curves109(; kw...) = (C = curves(); Curves(C.tuning, C.laws, deviation109(; kw...)))

# ---------------------------------------------------------------------------------------
# D2, D3: amplitudes. The tables hold one balance of components per partial and one gain per
# layer, so that is what is fitted: the components on the layer where the partial stands
# highest above its floor, a gain on the others.

"One recording ready for fitting: its strike (1-based, fractional) and the line of every partial to fit."
function recording109(C, rows, k, vel, lines)
    note = String(rows[1]["note"]); x, fs, ons, s0, stop = read_note(note, vel)
    t0 = s0 + num(rows[1], "t_on_ms") / 1000 * fs
    nmax = findlast(n -> partial_freq(C, k, n) < FIT_HZ, 1:1000)
    fr = [partial_freq(C, k, n) for n in 1:nmax]
    P = sum(line_spectrum(x[:, c], fs, round(Int, t0)) for c in 1:2); S = line_snr(P, fs)
    seen(n) = get(lines, (k, n), fr[n])              # the layers' median line where this one shows none
    own = [n < N1 ? fr[n] : (l = line_at(P, S, fs, seen(n)); l[2] >= SNR_DB ? l[1] : seen(n)) for n in 1:nmax]
    f0 = f0_of(C, k)
    envs = [measured_envelopes(view(x, :, c), fs, ons[c], own, f0; stop) for c in 1:2]
    return (; note, key = k, vel, x, fs, ons, t0, own, envs, f38 = Dict(parse(Int, r["n"]) => num(r, "f_hz") for r in rows))
end

"The envelope problem of partial `n` alone in recording `r`, time from the strike."
function problem109(r, n)
    cfg = JointConfig(r.fs, [n], 2)
    envs = [NoteAnalysis.Envelopes((f === :amp ? e.amp[:, n:n] : f === :floor ? e.floor[n:n] : getfield(e, f) for f in fieldnames(typeof(e)))...) for e in r.envs]
    P = EnvelopeProblem(cfg, envs, [(r.ons[c] - r.t0) / r.fs for c in 1:2]; tail_from = TAIL_FROM, edges = EDGES)
    P.mask[3:6] .= 0                              # the decay laws stay T-038's
    return P
end

"How far partial `n` stands above its floor at the start (dB, the better mic)."
above_floor(r, n) = maximum(20log10(maximum(e.amp[1:min(5, end), n]) / max(e.floor[n], 1e-15)) for e in r.envs)

"θ of partial `n` at `r`: rates of the law at its frequency (through δ, as f0 and B put it elsewhere), amplitudes from `line_amps`."
function start109(C, r, P, n)
    k = r.key; cfg = P.cfg; θ = zeros(KeyboardFit.nparams(cfg)); amps = [line_amps(r.x[:, c], r.fs, round(Int, r.t0), r.own[n], rates(C, k, n)...)[1] for c in 1:2]
    θ[1] = 12log2(f0_of(C, k)); θ[2] = log(B_of(C, k)); θ[3:6] .= loglaws(C, k)
    σp, σs = rates(C, k, n); f = mode_freq(f0_of(C, k), B_of(C, k), n)
    θ[joint_index(cfg, 1, :ds)] = log(σs / (exp(θ[3]) + exp(θ[4]) * f^2))
    θ[joint_index(cfg, 1, :dp)] = log((σp - σs) / (exp(θ[5]) + exp(θ[6]) * f^2))
    θ[joint_index(cfg, 1, :fb)] = log(0.5)
    for c in 1:2
        a = abs.(amps[c]); t = max(sum(a), 1e-7)
        θ[joint_index(cfg, 1, :ap; ch = c)] = log(max(a[1], 0.1t)); θ[joint_index(cfg, 1, :as; ch = c)] = log(max(a[2], 0.1t))
        θ[joint_index(cfg, 1, :ab; ch = c)] = log(0.05t)
    end
    return θ
end

"Components [c, s] at the strike of the fitted θ, turned to the recording's phase (the envelope sees only relative ones)."
function components109(r, P, θ, n)
    f = r.own[n]; w = round(Int, 0.1r.fs); A = zeros(ComplexF64, 2, 3); fb = exp(θ[joint_index(P.cfg, 1, :fb)])
    for c in 1:2
        _, σp, σs, ap, as, ab, φp, φs, φb, _ = joint_partial(θ, 2, 1, n, c)
        a = [ap * cis(φp), as * cis(φs), ab * cis(φb)]
        m(t) = a[1] * exp(-σp * t) + (a[2] + a[3] * cispi(2fb * t)) * exp(-σs * t)
        z = 0.0im
        for i in ceil(Int, r.t0 + 0.006r.fs):min(size(r.x, 1), round(Int, r.t0) + 4w)
            t = (i - r.t0) / r.fs
            z += r.x[i, c] * cispi(-2 * f * t) * conj(m(t))
        end
        A[c, :] .= a .* cis(angle(z))
    end
    return A, fb
end

"""
The factor that gives the fitted partial the recording's level on its own line: energy in 0.4 s
Hann frames (±5 Hz) over the first 0.8 s, both mics, less the level beside the line (median of four
places between the partials). The envelopes cannot say it: they take the highest peak within f0/4,
in a soft layer often noise or a phantom partial. At most 10 dB is taken off for what lies beside.
"""
function level109(r, A, σp, σs, fb, n)
    L = round(Int, 0.4r.fs); w = [0.5 - 0.5cospi(2i / L) for i in 0:L-1]; w .*= 2 / sum(w); f = r.own[n]
    d = n < length(r.own) ? r.own[n+1] - f : f - r.own[n-1]; t0 = ceil(Int, r.t0)
    e(x, g, a) = abs2(sum(w[i+1] * x(a + i) * cispi(-2 * g * (a + i - r.t0) / r.fs) for i in 0:L-1))
    rec = beside = model = 0.0
    for c in 1:2, a in t0 + round(Int, 0.006r.fs):L÷4:t0+round(Int, 0.4r.fs)
        x(i) = r.x[i, c]
        function y(i)                                  # analytic: half the real partial's two lines, so twice the real part's demodulation
            t = (i - r.t0) / r.fs
            (A[c, 1] * exp(-σp * t) + (A[c, 2] + A[c, 3] * cispi(2fb * t)) * exp(-σs * t)) * cispi(2 * f * t) / 2
        end
        rec += e(x, f, a); model += e(y, f, a); beside += med(e(x, f + q * d, a) for q in (-0.45, -0.3, 0.3, 0.45))
    end
    return sqrt(max(rec - beside, 0.1rec) / model), rec / beside
end

"The layer whose balance of components the tables take, among those for which `has(L)`; `nothing` without one."
balance_layer(has) = (i = findfirst(has, REF_ORDER); i === nothing ? nothing : REF_ORDER[i])

function fit109()
    C = curves109(); groups = Dict{Tuple{Int,Int},Vector{Any}}()
    for path in (PARTIALS38, SOFT_PARTIALS), r in read_csv(path)
        k = note_midi(r["note"]); k in KEYS109 && push!(get!(groups, (k, parse(Int, r["velocity"])), []), r)
    end
    lines = Dict((parse(Int, r["key"]), parse(Int, r["n"])) => num(r, "line_hz") for r in read_csv(FREQ109) if r["line_hz"] != "")
    ids = sort(collect(keys(groups))); recs = Vector{Any}(undef, length(ids))
    Threads.@threads :greedy for j in eachindex(ids)
        recs[j] = recording109(C, groups[ids[j]], ids[j]..., lines)
    end
    jobs = [(k, n) for k in KEYS109 for n in TUNED[2]:maximum(length(r.own) for r in recs if r.key == k)]
    rows = Vector{Any}(undef, length(jobs))
    Threads.@threads :greedy for i in eachindex(jobs)
        k, n = jobs[i]; rk = filter(r -> r.key == k, recs); f = partial_freq(C, k, n); out = NamedTuple[]; rows[i] = out
        # T-038 read the highest peak within f0/4 of its own frequency, so nearer ones were measured on the line
        # and stay; a partial only some layers have is filled from the louder ones as before (`fill_partials`).
        # The layer the tables take the balance of components from decides for all.
        ref = balance_layer(L -> any(r -> r.vel == L && haskey(r.f38, n), rk))
        if ref !== nothing
            r = only(filter(r -> r.vel == ref, rk)); abs(r.f38[n] - r.own[n]) <= f0_of(C, k) / 8 && continue
        end
        best = rk[argmax([above_floor(r, n) for r in rk])]; P = problem109(best, n)
        θ = start109(C, best, P, n); sum(P.nused[c][1] for c in 1:2) > 0 && fit!(θ, P; iters = 500, lr = 0.03)
        A, fb = components109(best, P, θ, n); σp, σs = rates(C, k, n)
        for r in rk                                  # all layers: one balance of components per partial
            g, over = level109(r, A, σp, σs, fb, n)
            push!(out, (; r.note, r.vel, n, f, σp, σs, fb, A = A .* g, over = 10log10(over), g = 20log10(g), best = r === best,
                        rms = r === best ? med(vcat(TailFit.envelope_rms(P, θ)...)) : NaN, t_on = num(groups[(k, r.vel)][1], "t_on_ms")))
        end
    end
    all_ = reduce(vcat, rows); sort!(all_; by = r -> (note_midi(r.note), r.vel, r.n))
    open(FITS109, "w") do io
        println(io, "note,velocity,channel,n,f_hz,t_on_ms,a_p_db,sigma_p,phi_p,a_s_db,sigma_s,phi_s,a_b_db,beat_hz,phi_b,over_beside_db")
        for r in all_, c in 1:2
            q(z) = (20log10(max(abs(z), 1e-12)), angle(z))
            (ap, φp), (as, φs), (ab, φb) = q(r.A[c, 1]), q(r.A[c, 2]), q(r.A[c, 3])
            println(io, join((r.note, r.vel, c, r.n, repr(r.f), repr(r.t_on), repr(ap), repr(r.σp), repr(φp), repr(as), repr(r.σs), repr(φs), repr(ab), repr(r.fb), repr(φb), @sprintf("%.1f", r.over)), ","))
        end
    end
    for k in KEYS109
        rs = filter(r -> note_midi(r.note) == k, all_)
        @printf("- %s: partials %d–%d (%d refitted), envelope RMS of the fitted layer: median %.1f dB; the fitted layer's own level %+.1f dB; lines under 6 dB over what lies beside: %d of %d\n", midi_name12(k),
                extrema(r.n for r in rs)..., length(unique(r.n for r in rs)), med(r.rms for r in rs), med(r.g for r in rs if r.best), count(r -> r.over < 6, rs), length(rs))
    end
end

"`base` (T-038's or T-051's samples) with T-109's partials in place of the misplaced ones and above; `others`: the key's further layers as T-038 left them."
function overlay109(base; others = SampleFit[])
    fits = Dict{Tuple{Int,Int},Vector{Any}}()
    for r in read_csv(FITS109)
        push!(get!(fits, (note_midi(r["note"]), parse(Int, r["velocity"])), []), r)
    end
    return map(base) do s
        rs = get(fits, (s.key, s.layer), nothing); rs === nothing && return s
        m = maximum(parse(Int, r["n"]) for r in rs); A = zeros(ComplexF64, size(s.A, 1), size(s.A, 2), max(m, size(s.A, 3)))
        A[:, :, axes(s.A, 3)] .= s.A; fb = vcat(s.fb, zeros(size(A, 3) - length(s.fb)))
        for r in rs
            n = parse(Int, r["n"]); c = parse(Int, r["channel"])
            for (j, a) in enumerate(("p", "s", "b"))
                A[c, j, n] = exp10(num(r, "a_$(a)_db") / 20) * cis(num(r, "phi_$a"))
            end
            fb[n] = num(r, "beat_hz")
        end
        # partials between a layer's own fits and T-109's: the excitation `fill_partials` gives them, as in the
        # shipped tables, on the balance the tables would take without the filling
        gap = [n for n in size(s.A, 3)+1:size(A, 3) if iszero(norm(view(A, :, :, n)))]
        if !isempty(gap)
            own = [q for q in vcat(base, others) if q.key == s.key]
            E = fill_partials(Dict(q.layer => partial_excitation(q.A, size(q.A, 2)) for q in own), s.layer, maximum(gap), ALL_LAYERS)
            for n in gap
                ref = balance_layer(L -> any(q -> q.layer == L && size(q.A, 3) >= n, own)); q = only(filter(q -> q.layer == ref, own))
                A[:, :, n] .= q.A[:, :, n] .* (exp10(E[1, n] / 20) / norm(view(q.A, :, :, n))); fb[n] = q.fb[n]
            end
        end
        SampleFit(s.key, s.layer, A, fb)
    end
end

function tables109(; attack = nothing, C = curves109())
    samples = overlay109(load_samples38(; fast = true)); T, _ = build_tables(samples, C); T = capped_hz(T, CEIL_HZ)
    attack === nothing || (T = with_attack(T, attack))
    return T, samples, C
end

function attack109()
    m = read_model(ATTACK109)
    m.manifest["inputs_sha256"] == inputs109() || error("the noise belongs to other frequencies or fits: run `residual` and `noise` first")
    return AttackTable(Int.(m.tensors["attack.keys"]), Float64.(m.tensors["attack.band_hz"]), m.manifest["step_s"], Float64.(m.tensors["attack.power_db"]))
end

function tables109_6()
    T4, samples, C = tables109(; attack = attack109())
    soft = overlay109(load_samples38(; fast = true, partials_path = SOFT_PARTIALS, fast_path = SOFT_FAST); others = load_samples38(; fast = true))
    T6 = capped_hz(with_soft_layers(samples, soft, C, T4), CEIL_HZ); N = noises_table(); b = N.pedal_breath_excite_db
    br = fill(DB_FLOOR, size(b)[1:3]..., maximum(T6.npart)); br[:, :, :, axes(b, 4)] .= b
    return shortened(with_noises(T6, NoisesTable((f === :pedal_breath_excite_db ? br : getfield(N, f) for f in fieldnames(NoisesTable))...))), C
end

"The tables without the partial numbers no key uses."
function shortened(T)
    P = maximum(T.npart); cut(a) = copy(selectdim(a, ndims(a), 1:P)); N = T.noises
    Nc = NoisesTable((f === :pedal_breath_excite_db ? cut(N.pedal_breath_excite_db) : getfield(N, f) for f in fieldnames(NoisesTable))...)
    return PianoTables(T.fs_ref, T.layer_vel, T.layers, T.npart, T.has_damper, cut(T.freq), cut(T.decay), cut(T.damped), cut(T.excite_db),
                       cut(T.out_gain), T.contact, T.attack, Nc)
end

# ---------------------------------------------------------------------------------------
# The noise between the partials, again from what the corrected partials leave

"What the residual, and so the noise, was computed from."
inputs109() = join((file_sha(f) for f in (FREQ109, FITS109)), " ")

function residual109()
    T, _, C = tables109(); ton = onsets38(); byrow = Dict{Tuple{String,Int},Vector{Any}}()
    for r in read_csv(PARTIALS38)
        push!(get!(byrow, (r["note"], parse(Int, r["velocity"])), []), r)
    end
    for r in read_csv(FITS109)                       # T-109's row for a partial stands for T-038's
        key = (r["note"], parse(Int, r["velocity"])); haskey(byrow, key) || continue
        filter!(q -> !(q["n"] == r["n"] && q["channel"] == r["channel"]), byrow[key]); push!(byrow[key], r)
    end
    stamp = inputs109(); mark = joinpath(OUT109, "inputs.txt")
    isfile(mark) && read(mark, String) == stamp || rm(OUT109; recursive = true, force = true)     # no residuals of older fits
    mkpath(OUT109); write(mark, stamp); mkpath(joinpath(OUT109, "resid")); mkpath(joinpath(OUT109, "cache"))
    cases = sort([q for q in keys(ton) if note_midi(q[1]) in KEYS109]; by = q -> (note_midi(q[1]), q[2]))
    Threads.@threads :greedy for (note, vel) in cases
        cache = joinpath(OUT109, "cache", "$(note)v$(vel).csv"); isfile(cache) && continue
        t1 = time(); old = load_sample(joinpath(OUT12, "cache", "$(note)v$(vel).csv")); k = old.key; fs = old.fs
        t0 = ton[(note, vel)] * fs + 1; L = contact_s(T, k, layer_vel(vel)) * fs; r = zero(old.rec); info = Any[]
        for c in 1:2
            st, nfit, nadd = starts_for(T, C, byrow[(note, vel)], k, c, old.rec[ceil(Int, t0):end, c], fs)
            y, fits = partial_refit(old.rec[:, c], fs, t0, L, st; halfwidth = f0_of(C, k) / 2)
            r[:, c] .= old.rec[:, c] .- y; push!(info, (; nfit, nadd, fits))
        end
        save_sample(cache, (; note, vel, key = k, fs, old.on, old.rec, r, info, secs = time() - t1); out = OUT109)
        @printf("  %sv%d: %d+%d partials, %.0f s\n", note, vel, info[1].nfit, info[1].nadd, time() - t1); flush(stdout)
    end
end

"T-012's samples with A0 … C2 from T-109's residual."
load_all109() = [q.key in KEYS109 ? load_sample(joinpath(OUT109, "cache", "$(q.note)v$(q.vel).csv"); out = OUT109) : q for q in load_all()]

function noise109()
    mark = joinpath(OUT109, "inputs.txt")
    isfile(mark) && read(mark, String) == inputs109() || error("the residuals belong to other frequencies or fits: run `residual` first")
    C = curves109(); qs = load_all109(); jobs, _, fin, _ = ring_fits(qs, C); skeys = sort(unique(q.key for q in qs))
    θs = checked_decays(jobs, fin, skeys)
    fits = Dict((k, v) => permutedims(cat((10log10.(max.(decay_power(θs[(v, k, c)], RING_RATES, ATTACK_STEP, ATTACK_POINTS; delays = RING_DELAYS), 1e-20))
                                           for c in 1:2)...; dims = 3), (3, 1, 2)) for (k, v) in unique((q.key, q.vel) for q in qs))
    new = Float16.(max.(table_from(fits, skeys), -200.0)); old = read_model(ATTACK_DIR108); P = copy(old.tensors["attack.power_db"])
    @assert Int.(old.tensors["attack.keys"]) == skeys
    low = findall(in(KEYS109), skeys); P[:, low, :, :, :] .= new[:, low, :, :, :]      # from D#2 up T-108's table as it is
    rm(ATTACK109; recursive = true, force = true); man = copy(old.manifest); delete!(man, "tensors"); man["architecture"] = "t109-attack"; man["inputs_sha256"] = inputs109()
    man["description"] = "T-108's attack noise with A0 … C2 fitted again beside T-109's partials, [V, K', C, B, T]"
    write_model(ATTACK109; tensors = merge(old.tensors, Dict("attack.power_db" => P)), manifest = man)
    for f in ("LICENSE", "ATTRIBUTION.md")
        isfile(joinpath(ATTACK_DIR108, f)) && cp(joinpath(ATTACK_DIR108, f), joinpath(ATTACK109, f); force = true)
    end
    e(A, j, bs) = 10log10(sum(exp10.(Float64.(A[:, j, :, bs, :]) ./ 10)))
    for j in low
        println("- ", midi_name12(skeys[j]), ": new less T-108's noise, dB, 0.1–1 / 1–2 / 2–5 / 5–13 kHz: ",
                join((@sprintf("%+.1f", e(P, j, bs) - e(old.tensors["attack.power_db"], j, bs)) for bs in (findall(f -> a <= f < b, CENTRES) for (a, b) in ((100, 1000), (1000, 2000), (2000, 5000), (5000, 13000)))), " / "))
    end
end

function build109()
    T, C = tables109_6(); golden, y = golden_set(T); man = manifest(T)
    man["model_version"] = VERSION109; push!(man["fit"]["tasks"], "T-109")
    rm(MODEL109; recursive = true, force = true)
    write_piano_model(MODEL109; tensors = piano_tensors(T, C; extra_curves = damper_curves()), manifest = man, golden)
    r = validate_piano_model(MODEL109); @assert r.golden["output"] == golden["output"]
    println("wrote $MODEL109: up to $(pmax(T)) partials; A0 … C2 ", [T.npart[k-20] for k in KEYS109], @sprintf(", golden peak %.4f", maximum(abs, y)))
end

# ---------------------------------------------------------------------------------------

function check109()
    C0 = curves(); T0, _ = build_tables(load_samples38(; fast = true), C0; attack = true); T1, _, _ = tables109(; attack = attack109())
    ton = onsets38(); sel = filter(q -> 21 <= q.key <= 42, load_all()); res = Vector{Any}(undef, length(sel))
    bands = ((100.0, 300.0), (300.0, 1000.0), BANDS109[1:3]...); spans = SPANS109
    Threads.@threads :greedy for j in eachindex(sel)
        q = sel[j]; t0 = ton_sample(q, ton); N = size(q.rec, 1)
        E(x) = sum(band_energy(x[:, c], q.fs, t0; bands) for c in 1:2); R = E(q.rec)
        res[j] = [10log10.(E(render_events(T, [Event(t0 - 1, ON, q.key, layer_vel(q.vel))], N)) ./ R) for T in (T0, T1)]
    end
    open(joinpath(T006, "t109_check.csv"), "w") do io
        println(io, "key,velocity,span,band_lo_hz,band_hi_hz,shipped_db,t109_db")
        for (q, r) in zip(sel, res), (s, sp) in enumerate(spans), (b, bd) in enumerate(bands)
            @printf(io, "%d,%d,%.1f-%.1f,%.0f,%.0f,%.2f,%.2f\n", q.key, q.vel, sp..., bd..., r[1][b, s], r[2][b, s])
        end
    end
    for (s, sp) in enumerate(spans)
        println("\n### Model less recording, $(sp[1])–$(sp[2]) s, dB: shipped → T-109, median over the layers [worst layer of T-109]\n")
        println("| key | ", join(("$(Int(a))–$(Int(b)) Hz" for (a, b) in bands), " | "), " |\n|", " --- |"^(length(bands) + 1))
        for k in sort(unique(q.key for q in sel))
            v(i, b) = [r[i][b, s] for (q, r) in zip(sel, res) if q.key == k]
            println("| $(midi_name12(k)) | ", join((@sprintf("%+.1f → %+.1f [%+.1f]", med(v(1, b)), med(v(2, b)), v(2, b)[argmax(abs.(v(2, b)))]) for b in eachindex(bands)), " | "), " |")
        end
    end
end

"Listening files in data/t109/listening: each note as recording, shipped model, T-109 (one gain of 0.8 for all, against clipping; 3 s each), and a bass phrase shipped, T-109."
function listen109()
    T0, _ = build_tables6(); T1, _ = tables109_6(); dir = mkpath(joinpath(OUT109, "listening")); top = 0.0; ton = onsets38(); qs = load_all()
    for k in (21, 24, 27, 30), v in (4, 8, 16)
        i = findfirst(q -> q.key == k && q.vel == v, qs); i === nothing && continue
        q = qs[i]; fs = round(Int, q.fs); t0 = ton_sample(q, ton); n = 3fs; gap = zeros(fs ÷ 2, 2); fade = [min(1.0, (n - j) / (0.1fs)) for j in 1:n]
        cut(x) = (z = zeros(n, 2); a = max(1, t0 - fs ÷ 50); m = min(n, size(x, 1) - a + 1); z[1:m, :] .= x[a:a+m-1, :]; z .* fade)
        y(T) = cut(render_events(T, [Event(t0 - 1, ON, k, layer_vel(v))], t0 + n))
        out = 0.8 .* reduce(vcat, (cut(q.rec), gap, y(T0), gap, y(T1))); top = max(top, maximum(abs, out))
        write_wav(joinpath(dir, "$(q.note)v$(v)_recording-shipped-t109.wav"), out, fs; bits = 24)
    end
    fs = Int(T0.fs_ref); ev = Event[]; t = 0.1
    for (ks, v) in (((21, 33), 90), ((24, 36), 70), ((26,), 100), ((27,), 50), ((29, 41), 90), ((22, 34), 110), ((21, 28, 33), 80))
        for k in ks
            push!(ev, Event(round(Int, t * fs), ON, k, v), Event(round(Int, (t + 0.95) * fs), OFF, k, 0))
        end
        t += 1.0
    end
    sort!(ev; by = e -> e.t); n = round(Int, (t + 1) * fs)
    for (name, T) in (("shipped", T0), ("t109", T1))
        out = 0.8 .* render_events(T, ev, n); top = max(top, maximum(abs, out))
        write_wav(joinpath(dir, "phrase_$name.wav"), out, fs; bits = 24)
    end
    println("wrote ", length(readdir(dir)), " files to $dir; largest sample ", round(top; digits = 3))
end

if abspath(PROGRAM_FILE) == @__FILE__
    modes = (; freq = freq109, fit = fit109, residual = residual109, noise = noise109, build = build109, check = check109, listen = listen109)
    f = get(modes, Symbol(isempty(ARGS) ? "" : ARGS[1]), nothing)
    f === nothing && error("modes: $(join(keys(modes), ", "))")
    f()
end
