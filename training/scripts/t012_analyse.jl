# T-012 What 2–6: what is in the residual (`t012_soundboard.jl residual`), two estimates of the
# soundboard's radiation response per mic, P-007, a designed modal response, and the attack
# with each candidate added. Decisions on docs/backlog/piano/t-012-spike-soundboard-radiation-responses.md.
#
#   julia --project=training -t 4 training/scripts/t012_analyse.jl
#
# Needs the residual run's cache (data/t012/cache, resid/), the Salamander samples (notes and the
# rel* release noises) and the committed results. Output: training/results/salamander/t012_*.csv
# (CC BY 4.0, listed in that folder's README); renders for listening in data/t012/renders/.

include(joinpath(@__DIR__, "t012_soundboard.jl"))

using FFTW: irfft
using Random: Xoshiro

const CENTRES = third_octaves(25.0, 16000.0)
const MASK_HW = 1.5          # Hz: a partial's bins left out of the field between the partials (2 s: 0.5 Hz bins)
const KNOCK_AFTER = 0.005    # s: the knock is the strike's contact plus this
const RING_END = 0.3         # s: the ring window ends here (T-036's attack span)
const TAIL_WINS = ((0.3, 0.8), (0.8, 1.3), (1.3, 1.8))   # s: the slow field ("room"), between the partials
const RING_WINS = [(a, a + 0.05) for a in 0.0:0.05:0.25] # s: the ring's decay (first window from the knock's end)
const BETA = 0.12            # T-035: strike position in the bass; used everywhere, comb notches left out
const COH_LAG = 480          # samples (10 ms): the inter-mic delay searched
const REGISTERS12 = (("A0–B1", 21, 35), ("C2–F#3", 36, 54), ("A3–F#5", 57, 78), ("G5–C8", 79, 108))
const OUTA = joinpath(OUT12, "renders")

register12(k) = first(r[1] for r in REGISTERS12 if r[2] <= k <= r[3])
db(x) = 10log10(x + 1e-300)

"Band-limited copies of `x` (brick-wall third-octave bands of its whole length; bins within `hw` Hz of `freqs` removed and the rest scaled to the band's width). NaN columns where too little is left."
function band_signals(x::AbstractVector, fs, centres; freqs = Float64[], hw = 0.0)
    n = length(x)
    X = rfft(Float64.(x))
    f = (0:length(X)-1) .* (fs / n)
    fq = sort(collect(Float64, freqs))
    free = map(f) do v
        hw <= 0 && return true
        i = searchsortedfirst(fq, v)
        min(i <= length(fq) ? fq[i] - v : Inf, i > 1 ? v - fq[i-1] : Inf) > hw
    end
    out = zeros(n, length(centres))
    for (b, fc) in enumerate(centres)
        inb = (fc * 2^(-1 / 6) .<= f .< fc * 2^(1 / 6))
        keep = inb .& free
        nk, ni = count(keep), count(inb)
        if nk < 3 || nk < 0.2ni
            out[:, b] .= NaN
        else
            out[:, b] .= irfft(X .* keep, n) .* sqrt(ni / nk)
        end
    end
    return out
end

wenergy(B, r) = vec(sum(abs2, view(B, r, :); dims = 1))

"Least-squares slope (dB/s) of levels `L` (dB) at times `t`, finite points only; NaN with fewer than 2."
function slope(t, L)
    ok = isfinite.(L)
    count(ok) < 2 && return NaN
    tt, ll = t[ok], L[ok]
    tm, lm = sum(tt) / length(tt), sum(ll) / length(ll)
    return sum((tt .- tm) .* (ll .- lm)) / sum((tt .- tm) .^ 2)
end

"|P(f)| of `hann_pulse(L)` at `f` (Hz)."
pulse_mag(p, f, fs) = abs(sum(p[i] * cis(-2π * f * (i - 1) / fs) for i in eachindex(p)))

partial_freqs(fits) = vcat([p.f for p in fits], [p.f + p.beat for p in fits])

# ---------------------------------------------------------------------------------------
# What 2: knock, ring, slow field; per sample and mic

function split_sample(q, T)
    fs = q.fs
    L = contact_s(T, q.key, layer_vel(q.vel)) * fs
    pre = round(Int, 0.002fs)
    o = pre + 1                                            # the onset's index in x
    rows = Any[]
    for c in 1:2
        x = q.r[q.on-pre:end, c]
        y = (q.rec[:, c] .- q.r[:, c])[q.on-pre:end]      # the refit: the note as the model has it
        freqs = partial_freqs(q.info[c].fits)
        B = band_signals(x, fs, CENTRES; freqs, hw = MASK_HW)
        idx(t) = clamp(o + round(Int, t * fs), 1, length(x))
        ke = idx(L / fs + KNOCK_AFTER)
        knock = wenergy(B, 1:ke)
        ring_all = wenergy(B, ke+1:idx(RING_END))
        tails = [wenergy(B, idx(a)+1:idx(b)) ./ (b - a) for (a, b) in TAIL_WINS]   # energy per second
        tt = [(a + b) / 2 for (a, b) in TAIL_WINS]
        rw = [(max(a, L / fs + KNOCK_AFTER), b) for (a, b) in RING_WINS]
        rl = [wenergy(B, idx(a)+1:idx(b)) ./ (b - a) for (a, b) in rw]
        rt = [(a + b) / 2 for (a, b) in rw]
        note = sum(abs2, y[1:idx(RING_END)])
        t1, t2 = L / fs + KNOCK_AFTER, RING_END
        for b in eachindex(CENTRES)
            tl = [db(e[b]) for e in tails]
            s = slope(tt, tl)
            if isfinite(s)
                s = min(s, 0.0)                            # a rising tail is the floor: held flat
                tm = sum(tt) / 3; lm = sum(tl) / 3
                # ∫ 10^((lm + s (t − tm))/10) dt over the ring window
                k = s * log(10) / 10
                room = 10^(lm / 10) * (k == 0 ? (t2 - t1) : (exp(k * (t2 - tm)) - exp(k * (t1 - tm))) / k)
            else
                room = NaN
            end
            ra = ring_all[b]
            push!(rows, (; note = q.note, vel = q.vel, key = q.key, c, band = CENTRES[b], knock = knock[b], ring_all = ra,
                         room, ring = isfinite(room) ? max(ra - room, 0.0) : NaN, tail_slope = s,
                         ring_slope = slope(rt, [db(e[b]) for e in rl]), note_e = note))
        end
    end
    return rows
end

function coherence_sample(q)
    fs = q.fs
    freqs = vcat(partial_freqs(q.info[1].fits), partial_freqs(q.info[2].fits))
    w(a, b) = q.on+round(Int, a * fs):min(size(q.r, 1), q.on + round(Int, b * fs) - 1)
    out = Any[]
    for (name, r, fr) in (("0–50 ms", w(-0.002, 0.05), Float64[]), ("50–300 ms", w(0.05, 0.3), Float64[]),
                          ("0.3–1.8 s", w(0.3, 1.8), freqs))
        coh, d = band_coherence(q.r[:, 1], q.r[:, 2], fs, r, CENTRES; maxlag = COH_LAG, freqs = fr, halfwidth = MASK_HW)
        push!(out, (; span = name, coh, delay_ms = -1000d / fs, what = "residual"))
    end
    coh, d = band_coherence(q.rec[:, 1], q.rec[:, 2], fs, w(-0.002, 0.05), CENTRES; maxlag = COH_LAG)
    push!(out, (; span = "0–50 ms", coh, delay_ms = -1000d / fs, what = "recording"))
    return out
end

# the release noises rel1–rel88 (key release, one layer): board, case and room after a knock, no strings
function release_noises()
    out = Any[]
    for j in 1:88
        path = joinpath(SAMPLES, "rel$(j).wav")
        isfile(path) || continue
        x, fs = read_wav(path)
        e = vec(sum(abs2, x; dims = 2))
        w = round(Int, 0.005fs)
        fr = [sum(e[i:min(end, i + w - 1)]) for i in 1:w:length(e)]
        pk = (argmax(fr) - 1) * w + 1
        a = max(1, pk - round(Int, 0.01fs))
        X = Float64.(x[a:end, :])
        o = pk - a + 1
        idx(t) = clamp(o + round(Int, t * fs), 1, size(X, 1))
        r = idx(-0.005):idx(0.2)
        coh, d = band_coherence(X[:, 1], X[:, 2], fs, r, CENTRES; maxlag = COH_LAG)
        slopes = map(1:2) do c
            B = band_signals(X[:, c], fs, CENTRES)
            ws = ((0.01, 0.06), (0.06, 0.11), (0.11, 0.16), (0.16, 0.21))
            ls = [wenergy(B, idx(a)+1:idx(b)) ./ (b - a) for (a, b) in ws]
            [slope([(a + b) / 2 for (a, b) in ws], [db(l[b]) for l in ls]) for b in eachindex(CENTRES)]
        end
        n = size(X, 1)
        spec = [abs2.(rfft(X[:, c] .* [sinpi(i / n)^2 for i in 0:n-1])) for c in 1:2]
        push!(out, (; j, fs, n, coh, delay_ms = -1000d / fs, slopes, spec))
    end
    return out
end

# ---------------------------------------------------------------------------------------
# What 3 (b): the gains of all partials of all keys (T-038), per mic

function gains_b(T)
    rows = read_csv(PARTIALS38)
    by = Dict{Tuple{String,Int,Int},Dict{Int,Any}}()
    for r in rows
        get!(by, (r["note"], parse(Int, r["velocity"]), parse(Int, r["n"])), Dict{Int,Any}())[parse(Int, r["channel"])] = r
    end
    amp(r) = sum((v = num(r, "a_$(k)_db"); isfinite(v) ? 10^(v / 20) * cis(num(r, "phi_$(k)")) : 0.0im) for k in ("p", "s", "b"))
    pts = Any[]
    for ((note, vel, n), d) in by
        (haskey(d, 1) && haskey(d, 2)) || continue
        k = note_midi(note)
        f = num(d[1], "f_hz")
        sn = abs(sinpi(n * BETA))
        L = contact_s(T, k, layer_vel(vel)) * FS
        P = pulse_mag(hann_pulse(L), f, FS)
        push!(pts, (; note, vel, key = k, n, f, A1 = amp(d[1]), A2 = amp(d[2]), sn, P))
    end
    return pts
end

# ---------------------------------------------------------------------------------------

function load_all()
    files = sort(readdir(joinpath(OUT12, "cache"); join = true))
    qs = Vector{Any}(undef, length(files))
    Threads.@threads for j in eachindex(files)
        qs[j] = load_sample(files[j])
    end
    return sort(qs; by = q -> (q.key, q.vel))
end

function analyse()
    T, _ = build_tables()
    qs = load_all()
    println("$(length(qs)) samples")
    mkpath(OUTA)

    # ---- What 2: the split ----
    splits = Vector{Any}(undef, length(qs))
    cohs = Vector{Any}(undef, length(qs))
    Threads.@threads for j in eachindex(qs)
        splits[j] = split_sample(qs[j], T)
        cohs[j] = coherence_sample(qs[j])
    end
    rows = reduce(vcat, splits)
    open(joinpath(T006, "t012_split.csv"), "w") do io
        println(io, "note,velocity,channel,band_hz,knock_db,ring_window_db,slow_db,ring_db,slow_slope_db_s,ring_slope_db_s,note_db")
        for r in rows
            @printf(io, "%s,%d,%d,%.1f,%.2f,%.2f,%.2f,%.2f,%.1f,%.1f,%.2f\n", r.note, r.vel, r.c, r.band, db(r.knock), db(r.ring_all),
                    db(r.room), db(r.ring), r.tail_slope, r.ring_slope, db(r.note_e))
        end
    end
    rel = release_noises()
    open(joinpath(T006, "t012_coherence.csv"), "w") do io
        println(io, "note,velocity,what,span,delay_ms,band_hz,coherence")
        for (q, cs) in zip(qs, cohs), c in cs, (b, fc) in enumerate(CENTRES)
            @printf(io, "%s,%d,%s,%s,%.3f,%.1f,%.3f\n", q.note, q.vel, c.what, c.span, c.delay_ms, fc, c.coh[b])
        end
        for r in rel, (b, fc) in enumerate(CENTRES)
            @printf(io, "rel%d,0,release noise,-5–200 ms,%.3f,%.1f,%.3f\n", r.j, r.delay_ms, fc, r.coh[b])
        end
    end
    open(joinpath(T006, "t012_release.csv"), "w") do io
        println(io, "rel,channel,band_hz,slope_db_s")
        for r in rel, c in 1:2, (b, fc) in enumerate(CENTRES)
            @printf(io, "%d,%d,%.1f,%.1f\n", r.j, c, fc, r.slopes[c][b])
        end
    end

    # summary per register and band group
    groups = (("25–200 Hz", 25, 200), ("200 Hz–1 kHz", 200, 1000), ("1–4 kHz", 1000, 4000), ("4–16 kHz", 4000, 16001))
    println("\n### Split of the residual's first 0.3 s (between the partials), energy relative to the note (refit, 0–0.3 s), median over samples and mics\n")
    println("| register | band | knock | ring | slow field in the ring window | ring decay (dB/s) | slow field decay (dB/s) | release noise decay (dB/s) |")
    println("| --- | --- | --- | --- | --- | --- | --- | --- |")
    for (rn, k1, k2) in REGISTERS12, (gn, f1, f2) in groups
        sel = filter(r -> k1 <= r.key <= k2 && f1 <= r.band < f2, rows)
        isempty(sel) && continue
        # sum the bands of the group per sample and mic first
        per = Dict{Tuple{String,Int,Int},Vector{Float64}}()
        for r in sel
            v = get!(per, (r.note, r.vel, r.c), zeros(4))
            isfinite(r.room) || continue
            v .+= (r.knock, r.ring, r.room, 0.0)
            v[4] = r.note_e
        end
        rel_db(i) = med([db(v[i] / v[4]) for v in values(per) if v[4] > 0])
        rs = med(r.ring_slope for r in sel); ts = med(r.tail_slope for r in sel)
        bs = [i for (i, fc) in enumerate(CENTRES) if f1 <= fc < f2]
        ls = med(r.slopes[c][b] for r in rel for c in 1:2 for b in bs)
        @printf("| %s | %s | %.1f | %.1f | %.1f | %.0f | %.0f | %.0f |\n", rn, gn, rel_db(1), rel_db(2), rel_db(3), rs, ts, ls)
    end
    println("\n### L/R coherence (third-octave bands, delay-compensated), median over samples\n")
    println("| register | what | span | 100–400 Hz | 400 Hz–1.6 kHz | 1.6–6.3 kHz | delay (ms, mic 2 after mic 1) |")
    println("| --- | --- | --- | --- | --- | --- | --- |")
    cgroups = ((100, 400), (400, 1600), (1600, 6400))
    for (rn, k1, k2) in REGISTERS12, (what, span) in (("recording", "0–50 ms"), ("residual", "0–50 ms"), ("residual", "50–300 ms"), ("residual", "0.3–1.8 s"))
        cs = [c for (q, cc) in zip(qs, cohs) if k1 <= q.key <= k2 for c in cc if c.what == what && c.span == span]
        vals = [med(c.coh[b] for c in cs for b in eachindex(CENTRES) if f1 <= CENTRES[b] < f2) for (f1, f2) in cgroups]
        @printf("| %s | %s | %s | %.2f | %.2f | %.2f | %+.2f |\n", rn, what, span, vals..., med(c.delay_ms for c in cs))
    end
    vals = [med(r.coh[b] for r in rel for b in eachindex(CENTRES) if f1 <= CENTRES[b] < f2) for (f1, f2) in cgroups]
    @printf("| all | release noise | −5–200 ms | %.2f | %.2f | %.2f | %+.2f |\n", vals..., med(r.delay_ms for r in rel))

    # the ring's colour across keys: correlation of the ring spectra (dB, 100 Hz–8 kHz, each less its mean)
    bsel = [i for (i, fc) in enumerate(CENTRES) if 100 <= fc <= 8000]
    spec = Dict{Tuple{Int,Int,Int},Vector{Float64}}()
    for r in rows
        v = get!(spec, (r.key, r.vel, r.c), fill(NaN, length(CENTRES)))
        v[findfirst(==(r.band), CENTRES)] = db(r.ring_all)
    end
    println("\n### The ring's colour across keys: correlation of ring-window spectra (100 Hz–8 kHz), median over pairs\n")
    println("| | ", join((r[1] for r in REGISTERS12), " | "), " |")
    println("| --- | ", join(fill("---", length(REGISTERS12)), " | "), " |")
    for (rn, k1, k2) in REGISTERS12
        cells = map(REGISTERS12) do (rn2, l1, l2)
            cs = Float64[]
            for ((ka, va, ca), sa) in spec, ((kb, vb, cb), sb) in spec
                (k1 <= ka <= k2 && l1 <= kb <= l2 && ca == cb && va == vb && ka < kb) || continue
                ok = [i for i in bsel if isfinite(sa[i]) && isfinite(sb[i])]
                length(ok) < 8 && continue
                a = sa[ok] .- sum(sa[ok]) / length(ok); b = sb[ok] .- sum(sb[ok]) / length(ok)
                push!(cs, sum(a .* b) / sqrt(sum(a .^ 2) * sum(b .^ 2)))
            end
            @sprintf("%.2f", med(cs))
        end
        println("| $rn | ", join(cells, " | "), " |")
    end
    return (; T, qs, rows, rel, cohs)
end

"Low-frequency spectrum on a 0.5 Hz grid `grid` (dB), from power `P` at bin spacing `df`; NaN off the bins."
regrid(P, df, grid) = [(i = round(Int, g / df) + 1; i <= length(P) ? db(P[i]) : NaN) for g in grid]

"Peaks of `s` (dB on `grid`): local maxima of a 3-point smooth standing `prom` dB above the median within ±`w` Hz."
function find_peaks(grid, s; prom = 3.0, w = 20.0)
    sm = [med(s[max(1, i - 1):min(end, i + 1)]) for i in eachindex(s)]
    out = Tuple{Float64,Float64}[]
    for i in 2:length(sm)-1
        (isfinite(sm[i]) && sm[i] >= sm[i-1] && sm[i] > sm[i+1]) || continue
        nb = [sm[j] for j in eachindex(sm) if abs(grid[j] - grid[i]) <= w]
        h = sm[i] - med(nb)
        h >= prom && push!(out, (grid[i], h))
    end
    return out
end

"−3 dB width (Hz) of the peak at `f0` in `s` on `grid` (from the 3-point smooth)."
function peak_width(grid, s, f0)
    sm = [med(s[max(1, i - 1):min(end, i + 1)]) for i in eachindex(s)]
    i = argmin(abs.(grid .- f0)); top = sm[i]
    a = i; while a > 1 && sm[a] > top - 3; a -= 1; end
    b = i; while b < length(sm) && sm[b] > top - 3; b += 1; end
    return grid[b] - grid[a]
end

function analyse_response(A)
    T, qs, rows, rel = A.T, A.qs, A.rows, A.rel
    knots = log2.(CENTRES)
    # ---- (a): the residual's first 0.3 s between the partials, over the contact pulse's spectrum ----
    sa = Vector{Vector{Float64}}(undef, 2); na = zeros(Int, 2, length(CENTRES))
    lr_a = [Float64[] for _ in CENTRES]
    for c in 1:2
        x = Float64[]; y = Float64[]; g = Int[]
        for (j, q) in enumerate(qs)
            for r in rows
                (r.note == q.note && r.vel == q.vel && r.c == c) || continue
                e = r.knock + r.ring_all
                (isfinite(e) && e > 0) || continue
                push!(x, log2(r.band)); push!(y, db(e) - db(r.band)); push!(g, j)     # a density: less the band's width
                na[c, findfirst(==(r.band), CENTRES)] += 1
            end
        end
        sa[c], _ = smooth_with_offsets(x, y, g, knots; λ = 1.0)
    end
    bykey = Dict{Tuple{String,Int,Float64},Vector{Float64}}()
    for r in rows
        v = get!(bykey, (r.note, r.vel, r.band), [NaN, NaN]); v[r.c] = db(r.knock + r.ring_all)
    end
    for ((_, _, fc), v) in bykey
        all(isfinite, v) && push!(lr_a[findfirst(==(fc), CENTRES)], v[2] - v[1])
    end
    # ---- (b): the partials' onset amplitudes (T-038) over the comb and the pulse ----
    pts = filter(p -> p.sn > 0.5 && p.f < 0.45FS && abs(p.A1) > 0 && abs(p.A2) > 0, gains_b(T))
    gk = unique((p.note, p.vel) for p in pts); gi = Dict(k => i for (i, k) in enumerate(gk))
    sb = Vector{Vector{Float64}}(undef, 2); nb = zeros(Int, length(CENTRES)); dev = Dict{Any,Float64}()
    for c in 1:2
        x = [log2(p.f) for p in pts]
        y = [20log10(abs(c == 1 ? p.A1 : p.A2)) - 20log10(p.sn) for p in pts]
        g = [gi[(p.note, p.vel)] for p in pts]
        sb[c], off = smooth_with_offsets(x, y, g, knots; λ = 1.0)
        for (i, p) in enumerate(pts)
            u = clamp(x[i], knots[1], knots[end]); j = clamp(searchsortedlast(knots, u), 1, length(knots) - 1)
            t = (u - knots[j]) / (knots[j+1] - knots[j])
            dev[(p.note, p.vel, p.n, c)] = y[i] - ((1 - t) * sb[c][j] + t * sb[c][j+1]) - off[g[i]]
        end
    end
    lr_b = [Float64[] for _ in CENTRES]
    for p in pts
        b = argmin(abs.(log2.(CENTRES) .- log2(p.f)))
        push!(lr_b[b], 20log10(abs(p.A2) / abs(p.A1))); nb[b] += 1
    end
    corr(a, b) = (a = a .- sum(a) / length(a); b = b .- sum(b) / length(b); sum(a .* b) / sqrt(sum(a .^ 2) * sum(b .^ 2)))
    pair(f) = (ks = [k for k in keys(dev) if haskey(dev, f(k))]; corr([dev[k] for k in ks], [dev[f(k)] for k in ks]))
    c_layers = pair(k -> k[2] == 8 ? (k[1], 12, k[3], k[4]) : (:none,))
    c_layers2 = pair(k -> k[2] == 4 ? (k[1], 16, k[3], k[4]) : (:none,))
    c_mics = pair(k -> k[4] == 1 ? (k[1], k[2], k[3], 2) : (:none,))
    # delays: residual (cross-correlation of the first 50 ms) and partials (phases)
    dl_a = med(c.delay_ms for cs in A.cohs for c in cs if c.what == "residual" && c.span == "0–50 ms")
    dl_r = med(c.delay_ms for cs in A.cohs for c in cs if c.what == "recording")
    # common level: both shapes 0 dB on average over 100 Hz–1 kHz, where both are defined
    common = [i for (i, fc) in enumerate(CENTRES) if 100 <= fc <= 1000 && na[1, i] >= 20 && nb[i] >= 20]
    for c in 1:2
        sa[c] .-= sum(sa[c][common]) / length(common); sb[c] .-= sum(sb[c][common]) / length(common)
    end
    open(joinpath(T006, "t012_hrad.csv"), "w") do io
        println(io, "band_hz,a_mic1_db,a_mic2_db,a_lr_db,a_points,b_mic1_db,b_mic2_db,b_lr_db,b_points")
        for (i, fc) in enumerate(CENTRES)
            @printf(io, "%.1f,%.2f,%.2f,%.2f,%d,%.2f,%.2f,%.2f,%d\n", fc, sa[1][i], sa[2][i], med(lr_a[i]), na[1, i],
                    sb[1][i], sb[2][i], med(lr_b[i]), nb[i])
        end
    end
    println("\n### Radiation response × hammer spectrum (dB density, each 0 on average over 100 Hz–1 kHz; L/R = mic 2 − mic 1)\n")
    println("| band (Hz) | (a) mic 1 | (b) mic 1 | (a) mic 2 | (b) mic 2 | (a) L/R | (b) L/R | points (a) / (b) |")
    println("| --- | --- | --- | --- | --- | --- | --- | --- |")
    for (i, fc) in enumerate(CENTRES)
        (na[1, i] >= 20 || nb[i] >= 20) || continue
        fa(v) = na[1, i] >= 20 ? @sprintf("%+.1f", v) : "—"
        fb(v) = nb[i] >= 20 ? @sprintf("%+.1f", v) : "—"
        @printf("| %.0f | %s | %s | %s | %s | %s | %s | %d / %d |\n", fc, fa(sa[1][i]), fb(sb[1][i]), fa(sa[2][i]), fb(sb[2][i]),
                fa(med(lr_a[i])), fb(med(lr_b[i])), na[1, i], nb[i])
    end
    @printf("\ninter-mic delay (mic 2 after mic 1, cross-correlation of the first 50 ms): residual %.2f ms, recording %.2f ms\n", dl_a, dl_r)
    @printf("(b)'s deviations from the smooth response: correlation v8–v12 %.2f, v4–v16 %.2f, mic 1–mic 2 %.2f (%d partials)\n",
            c_layers, c_layers2, c_mics, length(pts))

    # ---- What 5: low resonances (release noises; the strikes' residual) and the fundamentals of C2–F#3 ----
    grid = collect(20.0:0.5:500.0)
    relspec = [med(regrid(r.spec[c], r.fs / r.n, [g])[1] - db(sum(r.spec[c]) / length(r.spec[c])) for r in rel) for c in 1:2, g in grid]
    rels = vec(sum(relspec; dims = 1) ./ 2)
    pk_rel = find_peaks(grid, rels)
    resspec = fill(NaN, length(qs) * 2, length(grid))
    Threads.@threads for j in eachindex(qs)
        q = qs[j]; fs = q.fs
        pre = round(Int, 0.002fs); n1 = pre + round(Int, RING_END * fs)
        p = hann_pulse(contact_s(T, q.key, layer_vel(q.vel)) * fs)
        for c in 1:2
            x = q.r[q.on-pre:q.on-pre+n1-1, c] .* [i <= n1 - 2400 ? 1.0 : cospi((i - n1 + 2400) / 4800)^2 for i in 1:n1]
            nfft = round(Int, fs)                               # 1 Hz bins
            P = abs2.(rfft(vcat(x, zeros(nfft - n1))))
            note = sum(abs2, (q.rec[:, c].-q.r[:, c])[q.on:q.on+round(Int, RING_END * fs)])
            fr = partial_freqs(q.info[c].fits)
            for (i, g) in enumerate(grid)
                any(f -> abs(f - g) < 6, fr) && continue
                P2 = pulse_mag(p, g, fs)^2
                P2 > 0.01 || continue
                resspec[2(j-1)+c, i] = db(P[round(Int, g)+1] / P2 / note)
            end
        end
    end
    ress = [med(resspec[:, i]) for i in eachindex(grid)]
    pk_res = find_peaks(grid, ress)
    open(joinpath(T006, "t012_lowfreq.csv"), "w") do io
        println(io, "f_hz,release_db,residual_db")
        for (i, g) in enumerate(grid)
            @printf(io, "%.1f,%.2f,%.2f\n", g, rels[i], ress[i])
        end
    end
    println("\n### Low resonances (20–500 Hz): peaks ≥ 3 dB above their ±20 Hz surroundings\n")
    println("release noises (f Hz, height dB, −3 dB width Hz): ", join([@sprintf("%.1f (%.1f, %.1f)", f, h, peak_width(grid, rels, f)) for (f, h) in pk_rel], ", "))
    println("strikes' residual 0–0.3 s:                     ", join([@sprintf("%.1f (%.1f, %.1f)", f, h, peak_width(grid, ress, f)) for (f, h) in pk_res], ", "))
    both = [(f, h) for (f, h) in pk_rel if any(abs(f - g) <= 4 for (g, _) in pk_res)]
    println("in both (±4 Hz): ", join([@sprintf("%.1f", f) for (f, _) in both], ", "))

    # P-007: the fundamentals; their measured decay (the recording's band f1 ± f1/3), early and late
    fdec = Dict{Int,Vector{Tuple{Float64,Float64}}}()
    for q in qs, c in 1:2
        isempty(q.info[c].fits) && continue
        f1 = q.info[c].fits[1].f
        x = q.rec[q.on:end, c]; n = length(x); fs = q.fs
        X = rfft(x); f = (0:length(X)-1) .* (fs / n)
        b = irfft(X .* (abs.(f .- f1) .<= f1 / 3), n)
        lev(a, z) = db(sum(abs2, b[round(Int, a * fs)+1:min(n, round(Int, z * fs))]) / (z - a))
        ew = ((0.05, 0.1), (0.1, 0.2), (0.2, 0.3), (0.3, 0.4), (0.4, 0.5)); lw = ((0.5, 0.9), (0.9, 1.3), (1.3, 1.8))
        se = slope([(a + z) / 2 for (a, z) in ew], [lev(a, z) for (a, z) in ew])
        sl = slope([(a + z) / 2 for (a, z) in lw], [lev(a, z) for (a, z) in lw])
        push!(get!(fdec, q.key, Tuple{Float64,Float64}[]), (-se * log(10) / 20, -sl * log(10) / 20))
    end
    r38 = filter(r -> r["n"] == "1", read_csv(PARTIALS38))
    println("\n### Fundamentals (T-038, median over layers and mics) and the nearest low resonance\n")
    println("| key | f1 (Hz) | T-038 σ prompt / slow | prompt − slow at onset (dB) | refit σ prompt | measured σ 0.05–0.5 s / 0.5–1.8 s | nearest resonance (release / residual) |")
    println("| --- | --- | --- | --- | --- | --- | --- |")
    open(joinpath(T006, "t012_p007.csv"), "w") do io
        println(io, "note,f1_hz,sigma_p,sigma_s,prompt_minus_slow_db,refit_sigma_p,measured_sigma_early,measured_sigma_late,nearest_release_hz,nearest_residual_hz")
        for k in sort(unique(note_midi(r["note"]) for r in r38))
            k <= 72 || continue
            rs = filter(r -> note_midi(r["note"]) == k, r38)
            f1 = med(num(r, "f_hz") for r in rs)
            σp = med(num(r, "sigma_p") for r in rs); σs = med(num(r, "sigma_s") for r in rs)
            dps = med(num(r, "a_p_db") - num(r, "a_s_db") for r in rs)
            rq = filter(q -> q.key == k, qs)
            σr = med(q.info[c].fits[1].σp for q in rq for c in 1:2 if !isempty(q.info[c].fits))
            near(pk) = isempty(pk) ? NaN : pk[argmin([abs(f - f1) for (f, _) in pk])][1]
            nr, ns = near(pk_rel), near(pk_res)
            me = med(first.(get(fdec, k, [(NaN, NaN)]))); ml = med(last.(get(fdec, k, [(NaN, NaN)])))
            @printf("| %s | %.1f | %.1f / %.2f | %+.1f | %.1f | %.1f / %.1f | %.1f / %.1f |\n", rs[1]["note"], f1, σp, σs, dps, σr, me, ml, nr, ns)
            @printf(io, "%s,%.2f,%.3f,%.3f,%.2f,%.3f,%.3f,%.3f,%.1f,%.1f\n", rs[1]["note"], f1, σp, σs, dps, σr, me, ml, nr, ns)
        end
    end
    return (; sa, sb, lr_a, lr_b, pk_rel, pk_res, grid, rels, ress, na, nb)
end

# ---------------------------------------------------------------------------------------
# What 4: a designed modal response; What 6: the attack with each candidate

const EARLY_FRAMES = (hop = 480, win = 2048, n = 31)    # 0–0.3 s, 10 ms apart
const LATE_FRAMES = (hop = 2400, win = 4096, n = 34)    # 0.3–1.95 s, 50 ms apart
const A_FADE = (0.3, 0.5)                               # s: candidate A (a neighbour's residual) fades out here
const MODE_SPACING = 15.0                               # Hz from 400 Hz (growing ∝ f above 2 kHz): a design choice, the data do not resolve it
const RENDER_CASES = [("C2", 8), ("F#3", 12), ("C4", 12), ("C6", 8)]

"Ring decay rate σ (1/s) per band: the median ring decay over all samples, at least 2."
function ring_sigma(rows)
    map(CENTRES) do fc
        s = med(r.ring_slope for r in rows if r.band == fc)
        isfinite(s) ? max(2.0, -s * log(10) / 20) : NaN
    end
end

function design_modes(R, rows, T; seed = 12)
    rng = Xoshiro(seed)
    σb = ring_sigma(rows)
    fill_nan!(v) = (for i in eachindex(v); isfinite(v[i]) || (v[i] = v[findmin(j -> isfinite(v[j]) ? abs(j - i) : typemax(Int), eachindex(v))[2]]); end; v)
    fill_nan!(σb)
    σat(f) = σb[argmin(abs.(log2.(CENTRES) .- log2(f)))]
    low = [f for (f, _) in R.pk_res if f < 400]
    Δ0 = MODE_SPACING
    f = copy(low)
    v = 400.0
    while v < 10000
        Δ = Δ0 * max(1.0, v / 2000)
        push!(f, v + Δ * rand(rng)); v += Δ
    end
    σ = σat.(f)
    # target: the ring's spectrum (dB per band, relative to its total), median over samples, per mic
    target = map(1:2) do c
        per = Dict{Tuple{String,Int},Vector{Float64}}()
        for r in rows
            r.c == c || continue
            per[(r.note, r.vel)] = get(per, (r.note, r.vel), fill(NaN, length(CENTRES)))
            per[(r.note, r.vel)][findfirst(==(r.band), CENTRES)] = r.ring
        end
        tv = [med(db(v[b] / sum(filter(isfinite, v))) for v in values(per) if isfinite(v[b]) && v[b] > 0) for b in eachindex(CENTRES)]
        tv
    end
    fs = FS; n = round(Int, 2fs)
    pulse = hann_pulse(contact_s(T, 60, 60.5) * fs)                 # C4 v8's contact
    g = [abs.(randn(rng, length(f)) .+ im .* randn(rng, length(f))) ./ sqrt(2) for _ in 1:2]
    φ = [2π .* rand(rng, length(f)) for _ in 1:2]
    band_of = [argmin(abs.(log2.(CENTRES) .- log2(x))) for x in f]
    for c in 1:2, _ in 1:3
        h = resonator_bank(f, σ, g[c], φ[c], n, fs; drive = pulse)
        B = band_signals(h, fs, CENTRES)
        e = wenergy(B, round(Int, 0.007fs):round(Int, RING_END * fs))
        tot = sum(filter(isfinite, e))
        for (m, b) in enumerate(band_of)
            (isfinite(target[c][b]) && isfinite(e[b]) && e[b] > 0) || continue
            g[c][m] *= sqrt(10^(target[c][b] / 10) / (e[b] / tot))
        end
    end
    open(joinpath(T006, "t012_modal.csv"), "w") do io
        println(io, "f_hz,sigma,gain_mic1,phase_mic1,gain_mic2,phase_mic2")
        for m in eachindex(f)
            @printf(io, "%.2f,%.3f,%.5g,%.4f,%.5g,%.4f\n", f[m], σ[m], g[1][m], φ[1][m], g[2][m], φ[2][m])
        end
    end
    @printf("\nmodal design: %d resonators (%d low, from the strikes' residual; spacing %.1f Hz from 400 Hz, growing ∝ f above 2 kHz), decay from the ring\n",
            length(f), length(low), Δ0)
    h = [resonator_bank(f, σ, g[c], φ[c], n, fs) for c in 1:2]
    return (; f, σ, g, φ, h)
end

"The ring's level relative to the note for sample `q`: median over the other keys within ±7 semitones (same layer)."
function ring_ratio(q, ringtot)
    v = [r for ((k, vel), r) in ringtot if vel == q.vel && k != q.key && abs(k - q.key) <= 7]
    isempty(v) && (v = [r for ((k, vel), r) in ringtot if vel == q.vel && k != q.key])
    return med(v)
end

function analyse_candidates(A, R)
    T, qs, rows = A.T, A.qs, A.rows
    M = design_modes(R, rows, T)
    ton = onsets38()
    ringtot = Dict{Tuple{Int,Int},Float64}()          # (key, vel) => ring / note, both mics
    for q in qs
        num_ = sum(r.ring for r in rows if r.note == q.note && r.vel == q.vel && isfinite(r.ring))
        den_ = sum(r.note_e for r in rows if r.note == q.note && r.vel == q.vel && r.band == CENTRES[1])
        ringtot[(q.key, q.vel)] = num_ / den_
    end
    byk = Dict((q.key, q.vel) => q for q in qs)
    res = Vector{Any}(undef, length(qs))
    Threads.@threads for j in eachindex(qs)
        q = qs[j]; fs = q.fs; N = size(q.rec, 1)
        k = q.key; v = layer_vel(q.vel)
        y = render_events(T, [Event(round(Int, ton[(q.note, q.vel)] * fs), ON, k, v)], N)
        L = contact_s(T, k, v) * fs
        pulse = hann_pulse(L)
        nb = get(byk, (k - 3, q.vel), get(byk, (k + 3, q.vel), nothing))
        ρ = ring_ratio(q, ringtot)
        pre = round(Int, 0.002fs)
        out = Any[]
        cands = Dict{String,Matrix{Float64}}()
        for c in 1:2
            # A: the neighbour's residual, from 2 ms before its onset, faded out
            a = zeros(N)
            if nb !== nothing
                seg = nb.r[nb.on-pre:end, c]
                for i in eachindex(seg)
                    t = (i - pre - 1) / fs
                    w = t <= A_FADE[1] ? 1.0 : t >= A_FADE[2] ? 0.0 : cospi((t - A_FADE[1]) / (A_FADE[2] - A_FADE[1]) / 2)^2
                    d = q.on - pre + i - 1
                    1 <= d <= N && (a[d] = w * seg[i])
                end
            end
            # B: the modal design driven by this note's contact, scaled to the ring level of the neighbouring keys
            bsig = zeros(N)
            hb = resonator_bank(M.f, M.σ, M.g[c], M.φ[c], N - q.on + 1, fs; drive = pulse)
            ke = round(Int, L + KNOCK_AFTER * fs); re = round(Int, RING_END * fs)
            note = sum(abs2, (q.rec[:, c].-q.r[:, c])[q.on:q.on+re])
            bsig[q.on:end] .= hb .* sqrt(ρ / 2 * note / sum(abs2, hb[ke:re]))     # ρ counts both mics' ring
            cands["A$c"] = hcat(a); cands["B$c"] = hcat(bsig)
            rec = q.rec[:, c]
            refit = q.rec[:, c] .- q.r[:, c]
            env(x, fr, st) = band_envelopes(x, fs, st, fr.n, CENTRES; hop = fr.hop, win = fr.win)
            Re = env(rec, EARLY_FRAMES, q.on); Rl = env(rec, LATE_FRAMES, q.on + round(Int, 0.3fs))
            for (bn, base) in (("reference", y[:, c]), ("refit", refit)), (cn, add) in (("none", zeros(N)), ("A", a), ("B", bsig))
                (cn == "A" && nb === nothing) && continue
                m = base .+ add
                Me = env(m, EARLY_FRAMES, q.on); Ml = env(m, LATE_FRAMES, q.on + round(Int, 0.3fs))
                push!(out, (; c, base = bn, cand = cn, early = envelope_error(Re, Me), late = envelope_error(Rl, Ml),
                            early_u = envelope_error(Re, Me; weighted = false), late_u = envelope_error(Rl, Ml; weighted = false)))
            end
        end
        if (q.note, q.vel) in RENDER_CASES
            for (nm, sig) in (("recording", q.rec), ("reference", y[:, 1:2]),
                              ("reference+A", y[:, 1:2] .+ hcat(cands["A1"], cands["A2"])),
                              ("reference+B", y[:, 1:2] .+ hcat(cands["B1"], cands["B2"])),
                              ("B", hcat(cands["B1"], cands["B2"])))
                write_wav(joinpath(OUTA, "$(q.note)v$(q.vel)_$(nm).wav"), sig, fs; bits = 32, float = true)
            end
        end
        res[j] = (; q.note, q.vel, q.key, out, ρ)
    end
    open(joinpath(T006, "t012_candidates.csv"), "w") do io
        println(io, "note,velocity,channel,base,candidate,err_0_300ms_db,err_300ms_2s_db,err_0_300ms_unweighted_db,err_300ms_2s_unweighted_db")
        for r in res, o in r.out
            @printf(io, "%s,%d,%d,%s,%s,%.3f,%.3f,%.3f,%.3f\n", r.note, r.vel, o.c, o.base, o.cand, o.early, o.late, o.early_u, o.late_u)
        end
    end
    println("\n### Band-envelope error against the recording (dB; third-octaves, energy-weighted), median over samples and mics\n")
    println("| register | base | 0–0.3 s: none / +A / +B | 0.3–2 s: none / +A / +B |")
    println("| --- | --- | --- | --- |")
    for (rn, k1, k2) in (REGISTERS12..., ("all", 21, 108)), bn in ("reference", "refit")
        os = [o for r in res if k1 <= r.key <= k2 for o in r.out if o.base == bn]
        e(cn, f) = med(f(o) for o in os if o.cand == cn)
        @printf("| %s | %s | %.2f / %.2f / %.2f | %.2f / %.2f / %.2f |\n", rn, bn, e("none", o -> o.early), e("A", o -> o.early),
                e("B", o -> o.early), e("none", o -> o.late), e("A", o -> o.late), e("B", o -> o.late))
    end
    println("\n### The same, every band-frame cell counted alike (the quiet bands as much as the loud)\n")
    println("| register | base | 0–0.3 s: none / +A / +B | 0.3–2 s: none / +A / +B |")
    println("| --- | --- | --- | --- |")
    for (rn, k1, k2) in (REGISTERS12..., ("all", 21, 108)), bn in ("reference", "refit")
        os = [o for r in res if k1 <= r.key <= k2 for o in r.out if o.base == bn]
        e(cn, f) = med(f(o) for o in os if o.cand == cn)
        @printf("| %s | %s | %.2f / %.2f / %.2f | %.2f / %.2f / %.2f |\n", rn, bn, e("none", o -> o.early_u), e("A", o -> o.early_u),
                e("B", o -> o.early_u), e("none", o -> o.late_u), e("A", o -> o.late_u), e("B", o -> o.late_u))
    end
    println("\nrenders for listening in $(OUTA)")
    return res
end

if abspath(PROGRAM_FILE) == @__FILE__
    A = analyse()
    R = analyse_response(A)
    analyse_candidates(A, R)
end
