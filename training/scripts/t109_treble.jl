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

if abspath(PROGRAM_FILE) == @__FILE__
    mode = isempty(ARGS) ? "measure" : ARGS[1]
    mode == "measure" ? measure_top() : mode == "rates" ? rates_top() : error("unknown mode $mode (measure, rates)")
end
