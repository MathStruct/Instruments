# T-109, measurement only: where the top keys' first 100 ms lose their level against the
# recordings; docs/backlog/piano/t-109-missing-string-energy.md (gap 2).
#
#   julia --project=training -t 8 training/scripts/t109_treble.jl measure
#
# Needs T-012's residuals (data/t012/) and T-109's fits (t109_low_bass.jl). Output:
# training/results/salamander/t109_treble.csv (CC BY 4.0). No shipped model changes.

include(joinpath(@__DIR__, "t109_low_bass.jl"))

const KEYS_TOP = 88:108                       # E6 … C8; the sampled ones are F#6, A6, C7, D#7, F#7, A7, C8
const STFT = (win = 512, hop = 96)            # 10.7 ms Hann, 2 ms hop: the partials are ≥ 1.4 kHz apart
const SLICES = ((0.0, 0.01), (0.01, 0.03), (0.03, 0.1), (0.1, 0.3), (0.3, 1.0))
const TOP_BAND = 20000.0

"Frames of `x` centred from `t0` (sample) on: power per bin; and the frame centres in s after `t0`."
function frames(x, t0, fs; upto = 1.0)
    W, h = STFT.win, STFT.hop; w = [0.5 - 0.5cospi(2i / W) for i in 0:W-1]
    cs = 0:h:round(Int, upto * fs)
    P = [abs2.(rfft(w .* [1 <= t0 + c - W ÷ 2 + i <= length(x) ? x[t0+c-W÷2+i] : 0.0 for i in 0:W-1])) for c in cs]
    return P, collect(cs) ./ fs
end

"Energy per frame at each partial (bins within ±0.35 f0 of it), between them up to `TOP_BAND`, and in all."
function split_frames(P, fs, fn, fa)
    W = STFT.win; f = (0:W÷2) .* (fs / W)
    band = f .< TOP_BAND; at = [(abs.(f .- v) .<= 0.35fa) .& band for v in fn]
    any_ = reduce(.|, at)
    return [(; parts = [sum(p[m]) for m in at], between = sum(p[band .& .!any_]), all = sum(p[band])) for p in P]
end

"The partial frequencies the recording shows: the peak within ±0.1 f0 of each model frequency, 20–700 ms after the strike."
function measured_freqs(x, t0, fs, fn, fa)
    N = 32768; a = t0 + round(Int, 0.02fs); seg = x[a:min(a+N-1, end)]; seg = [seg; zeros(N - length(seg))]
    P = abs2.(rfft(seg .* blackman_harris(N))); df = fs / N
    map(fn) do v
        r = max(2, round(Int, (v - 0.1fa) / df) + 1):min(length(P) - 1, round(Int, (v + 0.1fa) / df) + 1)
        isempty(r) && return NaN
        (argmax(P[r]) + r[1] - 2) * df
    end
end

"Broadband onset: the end of the first 2 ms window (0.25 ms steps) whose level reaches 20 dB below the peak window in 50 ms."
function onset_time(x, t0, fs)
    a = max(1, t0 - round(Int, 0.005fs)); L = round(Int, 0.002fs); s = round(Int, 0.00025fs)
    e = [sum(abs2, x[b:b+L-1]) for b in a:s:t0+round(Int, 0.05fs)]
    i = findfirst(>=(maximum(e) / 100), e)
    return ((i - 1) * s + a + L - t0) / fs
end

function measure_top()
    T, _ = tables109_6(); ton = onsets38(); qs = filter(q -> q.key in KEYS_TOP, load_all())
    T0 = with_attack(T, nothing)
    println("### The model at the sampled top keys\n")
    for k in unique(q.key for q in qs)
        i = k - FIRST_KEY + 1
        @printf("- %s: npart %d, contact %s ms, σ partial 1–3 (string 1) %s 1/s, excite_db partial 1–3 (layer 4..16) %s\n", midi_name12(k), T.npart[i],
                join((@sprintf("%.2f", 1e3c) for c in T.contact[:, i]), "/"), join((@sprintf("%.1f", T.decay[i, 1, n]) for n in 1:min(3, T.npart[i])), ", "),
                join((join((@sprintf("%.0f", T.excite_db[v, i, 1, n]) for n in 1:min(3, T.npart[i])), ",") for v in axes(T.excite_db, 1)), " | "))
    end
    res = Vector{Any}(undef, length(qs))
    Threads.@threads :greedy for j in eachindex(qs)
        q = qs[j]; fs = q.fs; N = size(q.rec, 1); k = q.key; i = k - FIRST_KEY + 1
        ev = [Event(round(Int, ton[(q.note, q.vel)] * fs), ON, k, layer_vel(q.vel))]
        y = render_events(T, ev, N); y0 = render_events(T0, ev, N)
        np = T.npart[i]; fn = [T.freq[i, 1, n] for n in 1:np]; fa = fn[1]
        fn = filter(<(TOP_BAND), fn)
        out = Any[]
        for c in 1:2
            S(x) = let (P, t) = frames(x, q.on, fs)
                (split_frames(P, fs, fn, fa), t)
            end
            (R, t), (M, _), (M0, _) = S(q.rec[:, c]), S(y[:, c]), S(y0[:, c])
            fm = measured_freqs(q.rec[:, c], q.on, fs, fn, fa)
            for (si, (a, b)) in enumerate(SLICES)
                sel = findall(v -> a <= v < b, t)
                sum_(F, g) = sum(g(F[s]) for s in sel)
                for n in eachindex(fn)
                    push!(out, (; c, slice = si, what = "p$n", rec = sum_(R, r -> r.parts[n]), model = sum_(M, r -> r.parts[n]), bare = sum_(M0, r -> r.parts[n]),
                                df = fm[n] - fn[n]))
                end
                push!(out, (; c, slice = si, what = "between", rec = sum_(R, r -> r.between), model = sum_(M, r -> r.between), bare = sum_(M0, r -> r.between), df = NaN))
                push!(out, (; c, slice = si, what = "all", rec = sum_(R, r -> r.all), model = sum_(M, r -> r.all), bare = sum_(M0, r -> r.all), df = NaN))
            end
            push!(out, (; c, slice = 0, what = "onset_ms", rec = 1e3onset_time(q.rec[:, c], q.on, fs), model = 1e3onset_time(y[:, c], q.on, fs),
                        bare = 1e3onset_time(y0[:, c], q.on, fs), df = NaN))
        end
        res[j] = (; q.note, q.vel, q.key, out)
    end
    open(joinpath(T006, "t109_treble.csv"), "w") do io
        println(io, "note,key,velocity,channel,slice,what,rec,model,model_without_noise,df_hz")
        for r in res, o in r.out
            @printf(io, "%s,%d,%d,%d,%s,%s,%.6g,%.6g,%.6g,%.2f\n", r.note, r.key, r.vel, o.c, o.slice == 0 ? "-" : "$(SLICES[o.slice][1])-$(SLICES[o.slice][2])",
                    o.what, o.rec, o.model, o.bare, o.df)
        end
    end
    d(o, f) = 10log10(max(f(o), 1e-30) / max(o.rec, 1e-30))
    slices = join(("$(round(Int, 1e3a))–$(round(Int, 1e3b)) ms" for (a, b) in SLICES), " | ")
    for (title, f) in (("with T-108's noise", o -> o.model), ("strings only", o -> o.bare))
        println("\n### Model less recording, dB, median over layers and mics ($title)\n")
        println("| key | what | $slices |\n| --- | --- |", repeat(" --- |", length(SLICES)))
        for k in unique(r.key for r in res), w in ("all", "p1", "p2", "p3", "p4", "between")
            os = [o for r in res if r.key == k for o in r.out if o.what == w && o.slice > 0]
            isempty(os) && continue
            print("| $(midi_name12(k)) | $w |")
            for si in eachindex(SLICES)
                print(@sprintf(" %+.1f |", med(d(o, f) for o in os if o.slice == si)))
            end
            println()
        end
    end
    println("\n### Share of the recording's energy, 0–100 ms: partials 1, 2, 3+, between (median of the layers, mics pooled)\n")
    for k in unique(r.key for r in res)
        sh = map(res[[r.key == k for r in res]]) do r
            os = [o for o in r.out if o.slice in (1, 2, 3)]
            tot = sum(o.rec for o in os if o.what == "all"); s(w) = sum((o.rec for o in os if w(o.what)); init = 0.0) / tot
            [s(==("p1")), s(==("p2")), s(w -> startswith(w, "p") && w ∉ ("p1", "p2")), s(==("between"))]
        end
        os = [o for r in res if r.key == k for o in r.out if o.slice in (1, 2, 3)]; tot = sum(o.rec for o in os if o.what == "all")
        p1 = sum(o.rec for o in os if o.what == "p1") / tot
        @printf("- %s: %s; partial 1 over all layers and mics pooled %.0f %%\n", midi_name12(k), join((@sprintf("%.0f %%", 100med(v[m] for v in sh)) for m in 1:4), ", "), 100p1)
    end
    println("\n### Recording's partial less the model's frequency (Hz, median) and onset (ms after the event: recording / model)\n")
    for k in unique(r.key for r in res)
        os = [o for r in res if r.key == k for o in r.out]
        dfs = join((@sprintf("p%d %+.0f", n, med(o.df for o in os if o.what == "p$n" && o.slice == 1)) for n in 1:3 if any(o.what == "p$n" for o in os)), ", ")
        on = [o for o in os if o.what == "onset_ms"]
        @printf("- %s: %s; onset %.2f / %.2f\n", midi_name12(k), dfs, med(o.rec for o in on), med(o.model for o in on))
    end
end


"Partial 1's band level in 2 ms steps: its decay rate (dB/s) over 20–50, 50–100, 100–300 and 300–1000 ms, recording and model; and the model's fast component."
function rates_top()
    T, _ = tables109_6(); ton = onsets38(); qs = filter(q -> q.key in KEYS_TOP, load_all())
    T = with_attack(T, nothing)
    println("### The fast component (T-062) at the sampled keys: σ (1/s) and excite_db partial 1 per layer, against string 1\n")
    for k in unique(q.key for q in qs)
        i = k - FIRST_KEY + 1
        @printf("- %s: σ fast %.1f, string 1 %.1f; excite fast %s; string 1 %s\n", midi_name12(k), T.decay[i, FAST, 1], T.decay[i, 1, 1],
                join((@sprintf("%.0f", T.excite_db[v, i, FAST, 1]) for v in axes(T.excite_db, 1)), "/"),
                join((@sprintf("%.0f", T.excite_db[v, i, 1, 1]) for v in axes(T.excite_db, 1)), "/"))
    end
    spans = ((0.02, 0.05), (0.05, 0.1), (0.1, 0.3), (0.3, 1.0))
    res = Vector{Any}(undef, length(qs))
    Threads.@threads :greedy for j in eachindex(qs)
        q = qs[j]; fs = q.fs; N = size(q.rec, 1); k = q.key; i = k - FIRST_KEY + 1
        ev = [Event(round(Int, ton[(q.note, q.vel)] * fs), ON, k, layer_vel(q.vel))]
        y = render_events(T, ev, N); fa = T.freq[i, 1, 1]
        out = Any[]
        for c in 1:2
            lv(x) = let (P, t) = frames(x, q.on, fs)
                (10log10.(max.([s.parts[1] for s in split_frames(P, fs, [fa], fa)], 1e-30)), t)
            end
            (R, t), (M, _) = lv(q.rec[:, c]), lv(y[:, c])
            slope(L, a, b) = (s = findall(v -> a <= v < b, t); tm = sum(t[s]) / length(s); sum((t[s] .- tm) .* L[s]) / sum(abs2, t[s] .- tm))
            push!(out, (; rec = [slope(R, a...) for a in spans], model = [slope(M, a...) for a in spans],
                        drop = (R[findfirst(>=(0.02), t)] - R[findfirst(>=(0.3), t)]) - (M[findfirst(>=(0.02), t)] - M[findfirst(>=(0.3), t)])))
        end
        res[j] = (; q.key, q.vel, out)
    end
    println("\n### Partial 1's decay, dB/s (recording / model), median over mics; and the recording's extra drop from 20 to 300 ms (dB); frames 10.7 ms long, by their centres\n")
    println("| key | layer | 20–50 ms | 50–100 ms | 100–300 ms | 0.3–1 s | extra drop |\n| --- | --- | --- | --- | --- | --- | --- |")
    for r in res
        m(f, s) = med(f(o)[s] for o in r.out)
        @printf("| %s | %d | %s | %+.1f |\n", midi_name12(r.key), r.vel, join((@sprintf("%.0f / %.0f", m(o -> o.rec, s), m(o -> o.model, s)) for s in 1:4), " | "),
                med(o.drop for o in r.out))
    end
end

# ---------------------------------------------------------------------------------------
# The fix (D4–D6, 2026-12-18): a fast component for partial 1 at every sampled key whose first
# 100 ms fall short, fitted on partial 1's band level 10–300 ms with the other components as the
# tables play them; in phase with the prompt, its rate per key, its amplitude per layer.

const VERSION_TOP = "2026-12-18"
const MODEL_TOP = joinpath(ROOT, "models", "piano", "salamander-c5", VERSION_TOP)
const FAST_TOP = joinpath(T006, "t109_top_fast.csv")       # per sample: ρ (fast over prompt amplitude) at the key's rate
const GAPS_TOP = joinpath(T006, "t109_top_gaps.csv")       # per sampled key: the gap and the fit
const GAP_DB = 2.0                                         # D4: a key is fitted where partial 1's 10–100 ms are this much too soft
const MIN_GAIN = 0.2                                       # … and the fast component lowers its error over FIT_SPAN by this much (dB rms)
const MAX_WIN = 1024                                       # … and partial 1's band window resolves 10–100 ms (from about D#3 up)
const GAP_SPAN = (0.01, 0.1)
const FIT_SPAN = (0.01, 0.3)                               # the 10 ms frames lie past the recordings' rise (3–7 ms)
const SIGMAS = exp.(range(log(4.0), log(150.0); length = 25))
const RHOS = vcat(0.0, exp10.(range(-2.0, 1.5; length = 176)))

function onsets_all()
    d = onsets38()
    for r in read_csv(SOFT_PARTIALS)
        d[(r["note"], parse(Int, r["velocity"]))] = num(r, "t_on_ms") / 1000
    end
    return d
end

"The recording of one sample from T-037's window start (as `t062_fast.jl`'s `sample_window`), 1.2 s from the strike."
function top_window(note, vel, ton)
    x, fs = read_wav(joinpath(SAMPLES, "$(note)v$(vel).wav"))
    s0 = max(1, minimum(find_onset(view(x, :, c), fs) for c in 1:2) - round(Int, PRE * fs))
    N = min(size(x, 1) - s0 + 1, round(Int, ton * fs) + round(Int, 1.2fs))
    return Float64.(x[s0:s0+N-1, :]), Float64(fs)
end

"Window for partial 1's band (±0.35 fp): bins at most 0.3 fp apart."
band_win(fp, fs) = clamp(nextpow(2, ceil(Int, 3.3fs / fp)), 512, 8192)

"Complex bins of partial 1's band per frame (Hann `W`, 2 ms hop), centres from the 1-based strike sample `on`; the centres in s."
function band_bins(x, on, fs, fp, W; upto = 1.0)
    w = [0.5 - 0.5cospi(2i / W) for i in 0:W-1]; f = (0:W÷2) .* (fs / W); m = findall(v -> abs(v - fp) <= 0.35fp, f)
    cs = 0:STFT.hop:round(Int, upto * fs)
    X = [rfft(w .* [1 <= on + c - W ÷ 2 + i <= length(x) ? x[on+c-W÷2+i] : 0.0 for i in 0:W-1])[m] for c in cs]
    return X, collect(cs) ./ fs
end

"The tables `T` with only key index `i`'s fast component of partial 1 sounding: the prompt's excitation and gain, rate `σ`."
function only_fast(T, i, σ)
    E = fill(DB_FLOOR, size(T.excite_db)); E[:, i, FAST, 1] .= T.excite_db[:, i, 1, 1]
    D = copy(T.decay); D[i, FAST, 1] = σ; Dm = copy(T.damped); Dm[i, FAST, 1] = σ
    F = copy(T.freq); F[i, FAST, 1] = T.freq[i, 1, 1]
    G = copy(T.out_gain); G[:, i, FAST, 1] .= T.out_gain[:, i, 1, 1]
    return PianoTables(T.fs_ref, T.layer_vel, T.layers, T.npart, T.has_damper, F, D, Dm, E, G, T.contact)
end

"One sample: per mic the band powers of the recording and the model, and the model's cross term with a fast component per σ."
function top_case(T, note, vel, ton; sigmas = SIGMAS)
    x, fs = top_window(note, vel, ton); on = round(Int, ton * fs) + 1
    k = note_midi(note); i = k - FIRST_KEY + 1; lv = T.layer_vel[findfirst(==(vel), T.layers)]
    N = min(size(x, 1), on + round(Int, 1.05fs)); ev = [Event(on - 1, ON, k, lv)]
    fp = T.freq[i, 1, 1]; W = band_win(fp, fs)
    y0 = render_events(T, ev, N); yf = [render_events(only_fast(T, i, σ), ev, N) for σ in sigmas]
    pw(X) = [sum(abs2, v) for v in X]
    chans = map(1:2) do c
        R, t = band_bins(x[1:N, c], on, fs, fp, W); M, _ = band_bins(y0[:, c], on, fs, fp, W)
        Fs = [band_bins(y[:, c], on, fs, fp, W)[1] for y in yf]
        (; R = pw(R), P0 = pw(M), Pf = [pw(F) for F in Fs], C = [[real(sum(M[j] .* conj.(F[j]))) for j in eachindex(M)] for F in Fs], t)
    end
    return (; note, vel, key = k, W, fs, chans)
end

"Mean square dB error over `span` of both mics with a fast component ρ at σ index `s` (0: none)."
function case_err(cs, s, ρ, span)
    e = 0.0; n = 0
    for ch in cs.chans, j in eachindex(ch.t)
        span[1] <= ch.t[j] < span[2] || continue           # a 1024-sample frame at 10 ms reaches 0.7 ms before the strike
        P = s == 0 ? ch.P0[j] : ch.P0[j] + 2ρ * ch.C[s][j] + ρ^2 * ch.Pf[s][j]
        e += (10log10(max(P, 1e-30)) - 10log10(max(ch.R[j], 1e-30)))^2; n += 1
    end
    return e / max(n, 1)
end

"Partial 1's band, model less recording over `span` (dB, per mic), with ρ at σ index `s`."
function case_gap(cs, s, ρ, span)
    map(cs.chans) do ch
        sel = [j for j in eachindex(ch.t) if span[1] <= ch.t[j] < span[2]]
        P = s == 0 ? sum(ch.P0[sel]) : sum(ch.P0[sel] .+ 2ρ .* ch.C[s][sel] .+ ρ^2 .* ch.Pf[s][sel])
        10log10(P / sum(ch.R[sel]))
    end
end

best_rho(cs, s) = RHOS[argmin([case_err(cs, s, ρ, FIT_SPAN) for ρ in RHOS])]

"The sampled keys (and their samples) that T-062 already gives a fast partial 1."
function t062_fast_p1()
    S = Set{Tuple{Int,Int}}()
    for path in (FAST_CSV, SOFT_FAST), r in read_csv(path)
        r["n"] == "1" && r["use"] == "1" && push!(S, (note_midi(r["note"]), parse(Int, r["velocity"])))
    end
    return S
end

function fit_top()
    T, _ = tables109_6(); ton = onsets_all(); t62 = t062_fast_p1()
    jobs = sort([(n, v) for (n, v) in keys(ton) if (n, v) ∉ EXCLUDED]; by = j -> (note_midi(j[1]), j[2]))
    cases = Vector{Any}(undef, length(jobs))
    Threads.@threads :greedy for j in eachindex(jobs)
        cases[j] = top_case(T, jobs[j]..., ton[jobs[j]])
    end
    rows = []; fits = []
    for k in sort(unique(c.key for c in cases))
        cs = [c for c in cases if c.key == k]
        gap = med(g for c in cs for g in case_gap(c, 0, 0.0, GAP_SPAN))
        E0 = sum(case_err(c, 0, 0.0, FIT_SPAN) for c in cs) / length(cs)
        Es = [sum(case_err(c, s, best_rho(c, s), FIT_SPAN) for c in cs) / length(cs) for s in eachindex(SIGMAS)]
        s = argmin(Es); gain = sqrt(E0) - sqrt(Es[s])
        has62 = any((k, c.vel) in t62 for c in cs)
        use = gap < -GAP_DB && gain >= MIN_GAIN && !has62 && cs[1].W <= MAX_WIN
        push!(rows, (; key = k, W = cs[1].W, gap, rms0 = sqrt(E0), rms = sqrt(Es[s]), σ = SIGMAS[s], has62, use))
        use && push!(fits, (; key = k, σ = SIGMAS[s]))
    end
    # D5: the rate smoothed over the fitted keys (median of three neighbours in log σ), the amplitudes refitted with it held
    ks = [f.key for f in fits]; lσ = log.([f.σ for f in fits])
    sm = [med(lσ[max(1, j - 1):min(end, j + 1)]) for j in eachindex(lσ)]
    out = []; refit = [(c, exp(sm[findfirst(==(c.key), ks)])) for c in cases if c.key in ks]
    recs = Vector{Any}(undef, length(refit))
    Threads.@threads :greedy for j in eachindex(refit)
        c, σ = refit[j]
        recs[j] = top_case(T, c.note, c.vel, ton[(c.note, c.vel)]; sigmas = [σ])    # rendered at the smoothed rate itself
    end
    for (j, (_, σ)) in enumerate(refit)
        c = recs[j]; k = c.key; s = 1
        begin
            ρ = best_rho(c, s)
            push!(out, (; c.note, c.vel, key = k, σ, ρ, gap0 = case_gap(c, 0, 0.0, GAP_SPAN), gap = case_gap(c, s, ρ, GAP_SPAN),
                        late0 = case_gap(c, 0, 0.0, (0.3, 1.0)), late = case_gap(c, s, ρ, (0.3, 1.0)),
                        rms0 = sqrt(case_err(c, 0, 0.0, FIT_SPAN)), rms = sqrt(case_err(c, s, ρ, FIT_SPAN))))
        end
    end
    open(GAPS_TOP, "w") do io
        println(io, "note,key,window,gap_10_100ms_db,rms_db,rms_with_fast_db,sigma_fast,t062_fast_p1,fitted")
        for r in rows
            @printf(io, "%s,%d,%d,%.4f,%.4f,%.4f,%.3f,%d,%d\n", midi_name12(r.key), r.key, r.W, r.gap, r.rms0, r.rms, r.σ, r.has62, r.use)
        end
    end
    open(FAST_TOP, "w") do io
        println(io, "note,key,velocity,sigma_fast,rho,gap_db_m1,gap_db_m2,gap_fast_db_m1,gap_fast_db_m2,late_db_m1,late_db_m2,late_fast_db_m1,late_fast_db_m2,rms_db,rms_fast_db")
        for r in out
            @printf(io, "%s,%d,%d,%.3f,%.5f,%.2f,%.2f,%.2f,%.2f,%.2f,%.2f,%.2f,%.2f,%.2f,%.2f\n", r.note, r.key, r.vel, r.σ, r.ρ, r.gap0..., r.gap..., r.late0..., r.late..., r.rms0, r.rms)
        end
    end
    println("### Partial 1's band, 10–100 ms, model less recording (dB, median over layers and mics), and the fit\n")
    println("| key | gap | rms 10–300 ms | with fast | σ fast (1/s) | fitted |\n| --- | --- | --- | --- | --- | --- |")
    for r in rows
        @printf("| %s | %+.1f | %.1f | %.1f | %.1f | %s |\n", midi_name12(r.key), r.gap, r.rms0, r.rms, r.σ,
                r.use ? "yes" : r.has62 ? "T-062 has one" : r.W > MAX_WIN ? "window $(r.W)" : "no")
    end
    sort!(out; by = o -> (o.key, o.vel))
    println("\n### Fitted keys after the refit at the smoothed rate: gap 10–100 ms and 0.3–1 s, before → after (median)\n")
    for k in ks
        os = [o for o in out if o.key == k]
        @printf("- %s: σ %.1f/s; 10–100 ms %+.1f → %+.1f; 0.3–1 s %+.1f → %+.1f; ρ %s\n", midi_name12(k), os[1].σ, med(vcat((collect(o.gap0) for o in os)...)),
                med(vcat((collect(o.gap) for o in os)...)), med(vcat((collect(o.late0) for o in os)...)), med(vcat((collect(o.late) for o in os)...)),
                join((@sprintf("v%d %.2f", o.vel, o.ρ) for o in os), ", "))
    end
end

"The fit (`t109_top_fast.csv`): per sample ρ, per key σ."
function fast_top()
    ρ = Dict{Tuple{Int,Int},Float64}(); σ = Dict{Int,Float64}()
    for r in read_csv(FAST_TOP)
        k = parse(Int, r["key"]); ρ[(k, parse(Int, r["velocity"]))] = num(r, "rho"); σ[k] = num(r, "sigma_fast")
    end
    return ρ, σ
end

"""
The tables `T` with the fit's fast partial 1: at a fitted key, per layer the prompt's excitation
plus 20 log10 ρ, the prompt's gain and frequency, the key's rate (what `only_fast` played in the
fit). The format stores an excitation per component, which T-007's factorisation (one per
partial, the reference layer's balance of components) cannot give a ρ that grows with velocity.
Between sampled keys as T-062's: ρ in dB and log σ linear where both neighbours are fitted,
towards the floor where only the nearer is; keys nearer an unfitted one keep what they had.
Layers without a sample (`EXCLUDED`) take ρ in dB linear in velocity between their neighbouring layers.
"""
function with_fast_top(T, ρ, σ)
    E = copy(T.excite_db); D = copy(T.decay); Dm = copy(T.damped); F = copy(T.freq); G = copy(T.out_gain)
    fitted = sort(collect(keys(σ))); V = length(T.layers)
    function rdb(k)                                   # 20 log10 ρ per layer at a fitted key
        d = [haskey(ρ, (k, L)) ? 20log10(max(ρ[(k, L)], 1e-5)) : NaN for L in T.layers]
        for v in 1:V
            isnan(d[v]) || continue
            lo = findlast(!isnan, d[1:v-1]); hi = findfirst(!isnan, d[v+1:end])
            lv = T.layer_vel
            d[v] = lo === nothing ? d[v+hi] : hi === nothing ? d[lo] :
                   d[lo] + (d[v+hi] - d[lo]) * (lv[v] - lv[lo]) / (lv[v+hi] - lv[lo])     # linear in velocity
        end
        return d
    end
    skeys = FIRST_KEY:3:FIRST_KEY+NKEYS-1
    for i in 1:NKEYS
        k = FIRST_KEY + i - 1
        k1 = skeys[findlast(<=(k), skeys)]; k2 = skeys[something(findfirst(>=(k), skeys), length(skeys))]
        w = k1 == k2 ? 0.0 : (k - k1) / (k2 - k1); near, far = w <= 0.5 ? (k1, k2) : (k2, k1)
        near in fitted || continue
        wf = near == k1 ? w : 1 - w                  # weight of the far key
        if far in fitted && wf > 0
            d = (1 - wf) .* rdb(near) .+ wf .* rdb(far); s = exp((1 - wf) * log(σ[near]) + wf * log(σ[far]))
        else
            d = rdb(near); s = σ[near]
        end
        for v in 1:V
            e = T.excite_db[v, i, 1, 1] + d[v]
            E[v, i, FAST, 1] = far in fitted ? e : (1 - wf) * e + wf * DB_FLOOR
        end
        D[i, FAST, 1] = s; Dm[i, FAST, 1] = max(s, T.damped[i, 1, 1]); F[i, FAST, 1] = T.freq[i, 1, 1]
        G[:, i, FAST, 1] .= T.out_gain[:, i, 1, 1]
    end
    return PianoTables(T.fs_ref, T.layer_vel, T.layers, T.npart, T.has_damper, F, D, Dm, E, G, T.contact, T.attack, T.noises)
end

"The tables of model version `VERSION_TOP`: T-109's (`tables109_6`) with the fitted fast partial 1."
function tables_top6()
    T, C = tables109_6(); ρ, σ = fast_top()
    return with_fast_top(T, ρ, σ), C
end

function build_top()
    T, C = tables_top6(); golden, y = golden_set(T); man = manifest(T)
    man["model_version"] = VERSION_TOP; push!(man["fit"]["tasks"], "T-109")
    unique!(man["fit"]["tasks"])
    rm(MODEL_TOP; recursive = true, force = true)
    write_piano_model(MODEL_TOP; tensors = piano_tensors(T, C; extra_curves = damper_curves()), manifest = man, golden)
    r = validate_piano_model(MODEL_TOP); @assert r.golden["output"] == golden["output"]
    println("wrote $MODEL_TOP", @sprintf(", golden peak %.4f", maximum(abs, y)))
end

"Old against new tables at the fitted keys, all layers: partial 1's band and the whole note (0–20 kHz), model less recording."
function check_top()
    T0, C = tables109_6(); ρ, σ = fast_top(); T1 = with_fast_top(T0, ρ, σ); ton = onsets_all()
    jobs = sort([(n, v) for (n, v) in keys(ton) if haskey(σ, note_midi(n)) && (n, v) ∉ EXCLUDED]; by = j -> (note_midi(j[1]), j[2]))
    spans = ((0.01, 0.1), (0.1, 0.3), (0.3, 1.0))
    res = Vector{Any}(undef, length(jobs))
    Threads.@threads :greedy for j in eachindex(jobs)
        note, vel = jobs[j]; x, fs = top_window(note, vel, ton[jobs[j]]); on = round(Int, ton[jobs[j]] * fs) + 1
        k = note_midi(note); i = k - FIRST_KEY + 1; lv = T0.layer_vel[findfirst(==(vel), T0.layers)]
        N = min(size(x, 1), on + round(Int, 1.05fs)); ev = [Event(on - 1, ON, k, lv)]
        ys = [render_events(T, ev, N) for T in (T0, T1)]; fp = T0.freq[i, 1, 1]; W = band_win(fp, fs)
        out = Any[]
        for c in 1:2
            pb(z) = let (X, t) = band_bins(z, on, fs, fp, W)
                ([sum(abs2, v) for v in X], t)
            end
            pa(z) = let (P, t) = frames(z, on, fs)
                ([sum(p[(0:STFT.win÷2) .* (fs / STFT.win) .< TOP_BAND]) for p in P], t)
            end
            for (what, f) in (("p1", pb), ("all", pa))
                (R, t) = f(x[1:N, c]); Ms = [f(y[:, c])[1] for y in ys]
                for (si, (a, b)) in enumerate(spans)
                    sel = findall(v -> a <= v < b, t)
                    push!(out, (; what, si, d = [10log10(sum(M[sel]) / sum(R[sel])) for M in Ms]))
                end
            end
        end
        res[j] = (; note, vel, key = k, out)
    end
    open(joinpath(T006, "t109_top_check.csv"), "w") do io
        println(io, "note,key,velocity,band,span,old_db,new_db")
        for r in res, o in r.out
            @printf(io, "%s,%d,%d,%s,%s,%.2f,%.2f\n", r.note, r.key, r.vel, o.what, "$(spans[o.si][1])-$(spans[o.si][2])", o.d...)
        end
    end
    println("### Model less recording, dB, median over layers and mics, `2026-12-17` → `$VERSION_TOP`\n")
    println("| key | partial 1, 10–100 ms | 100–300 ms | 0.3–1 s | whole note, 10–100 ms | 100–300 ms | 0.3–1 s |\n| --- | --- | --- | --- | --- | --- | --- |")
    for k in sort(collect(keys(σ)))
        print("| $(midi_name12(k)) |")
        for w in ("p1", "all"), si in 1:3
            os = [o for r in res if r.key == k for o in r.out if o.what == w && o.si == si]
            print(@sprintf(" %+.1f → %+.1f |", med(o.d[1] for o in os), med(o.d[2] for o in os)))
        end
        println()
    end
    println("\n### The tables: fast partial 1 at the fitted keys, excitation less the prompt's (dB, per layer), gain less the prompt's\n")
    for k in sort(collect(keys(σ)))
        i = k - FIRST_KEY + 1
        @printf("- %s: σ %.1f; %s; |G_fast − G_prompt| %.2g\n", midi_name12(k), T1.decay[i, FAST, 1],
                join((@sprintf("%+.1f", T1.excite_db[v, i, FAST, 1] - T1.excite_db[v, i, 1, 1]) for v in axes(T1.excite_db, 1)), "/"),
                maximum(abs.(T1.out_gain[:, i, FAST, 1] .- T1.out_gain[:, i, 1, 1])))
    end
end

if abspath(PROGRAM_FILE) == @__FILE__
    mode = isempty(ARGS) ? "measure" : ARGS[1]
    modes = Dict("measure" => measure_top, "rates" => rates_top, "fit" => fit_top, "build" => build_top, "check" => check_top)
    haskey(modes, mode) ? modes[mode]() : error("unknown mode $mode ($(join(sort(collect(keys(modes))), ", ")))")
end
