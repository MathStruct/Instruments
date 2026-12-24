# How much equal strikes of one key differ in MAPS' isolated repeated notes: a check of T-130.
#
#   julia --project=training training/scripts/t130_maps.jl <folder with ENSTDkAm/ and ENSTDkCl/ unpacked>
#
# MAPS (V. Emiya, N. Bertin, B. David, R. Badeau) is licensed CC BY-NC-SA 2.0 FR; its audio is not in
# the repository. This writes aggregate figures only, to training/results/maestro/t130_maps.csv.
#
# ISOL/RE, files without pedal (S0): one key at one constant velocity, 15 strikes that follow
# each other faster and faster. Partials 1-16 below 9 kHz, 100 ms Hann window from the detected
# onset, only while the note is held; so the fastest strikes of every file (about the last six) are
# never used. There is no control with identical strikes on the same schedule. The values therefore
# still contain effects of the shrinking interval, of ringing, of the attack's noise and of the
# onset detector: they are the spread seen in MAPS, not the size of a random variation.

using FFTW, Statistics, Printf, Random
# From T-130, on this branch only after its merge. Until then:
#   git show 8e9e08d:training/src/piano/StrikeVariation.jl > training/src/piano/StrikeVariation.jl
include(joinpath(@__DIR__, "..", "src", "piano", "StrikeVariation.jl"))
using .StrikeVariation

const ROOT = get(ARGS, 1, joinpath(@__DIR__, "..", "..", "data", "maps"))
const OUT = joinpath(@__DIR__, "..", "results", "maestro", "t130_maps.csv")

function wav(f)
    b = read(f); fs = reinterpret(UInt32, b[25:28])[1]
    i = 13
    while String(b[i:i+3]) != "data"; i += 8 + reinterpret(UInt32, b[i+4:i+7])[1]; end
    n = Int(reinterpret(UInt32, b[i+4:i+7])[1])
    x = reshape(reinterpret(Int16, b[i+8:i+7+n]), 2, :)
    vec(sum(Float64.(x); dims = 1)) ./ 65536, Int(fs)
end
const W = 0.1
function spec(x, fs, t; n = 1 << 15)
    i = round(Int, t * fs); m = round(Int, W * fs)
    (i < 0 || i + m > length(x)) && return nothing
    y = x[i+1:i+m] .* sinpi.((0:m-1) ./ (m - 1)) .^ 2
    abs2.(rfft([y; zeros(n - m)]))
end
function onset(x, fs, t)   # steepest rise of 3 ms energy within 30 ms of the annotation
    h = round(Int, 0.003fs); a = round(Int, (t - 0.03) * fs)
    c = [sum(abs2, @view x[j-h:j-1]) for j in max(a, 2h + 1):16:min(a + round(Int, 0.07fs), length(x) - 2h)]
    d = [log((c[i+3] + 1e-9) / (c[i] + 1e-9)) * sqrt(c[i+3]) for i in 1:length(c)-3]
    (max(a, 2h + 1) + 16 * (argmax(d) - 1) - h) / fs
end
levels = Dict{String,Vector{Any}}()
for piano in ("ENSTDkAm", "ENSTDkCl")
    out = levels[piano] = []
    for (g, f) in enumerate(filter(f -> endswith(f, ".wav") && occursin("_S0_", f), readdir(joinpath(ROOT, piano, "ISOL", "RE"); join = true)))
        x, fs = wav(f)
        rows = [parse.(Float64, split(l)) for l in readlines(replace(f, ".wav" => ".txt"))[2:end] if !isempty(strip(l))]
        key = Int(rows[1][3]); f0 = 440 * 2.0^((key - 69) / 12)
        f0 < 45 && continue
        ts = [onset(x, fs, r[1]) for r in rows]
        post = [spec(x, fs, t) for t in ts]; pre = [spec(x, fs, t - W - 0.004) for t in ts]
        ok = [post[i] !== nothing && pre[i] !== nothing && (i == length(ts) || ts[i+1] - ts[i] > W + 0.005) &&
              rows[i][2] - ts[i] >= W for i in eachindex(ts)]
        count(ok) < 2 && continue
        mean_ = sum(p ./ sum(p) for p in post[ok]); hz = fs / (1 << 15)
        # partials: follow the stiff-string series, updating B as peaks are found
        best = (-Inf, 0.0, f0)
        for B in 10 .^ range(-4.5, -1.7, 80), c in -20:4:20
            fn = [f0 * 2^(c / 1200) * n * sqrt(1 + B * n^2) for n in 1:16]
            s = sum(log(mean_[round(Int, v / hz)+1] + 1e-12) for v in fn if v < 9000; init = 0.0)
            s / count(<(9000), fn) > best[1] && (best = (s / count(<(9000), fn), B, f0 * 2^(c / 1200)))
        end
        for n in 1:16
            v = best[3] * n * sqrt(1 + best[2] * n^2)
            v > 9000 && break
            k = round(Int, v / hz) + 1; r = round(Int, 10 / hz)
            lv(p) = sum(@view p[k-r:k+r])
            typical = median([lv(post[i]) for i in eachindex(ts) if ok[i]])   # not the strike's own
            for i in eachindex(ts)
                ok[i] || continue
                gap = i == 1 ? Inf : ts[i] - ts[i-1]
                push!(out, (; g, key, i, n, f = v, gap, p = lv(post[i]), r = lv(pre[i]) / typical))
            end
        end
    end
end
rng = MersenneTwister(1)
function result(v, maxr)
    xs = [StrikeLevel(x.g, 100x.g + x.i, x.n, 0.0, 10log10(x.p), x.r) for x in v if x.r < maxr]
    fit(ys) = (s = strike_spread(strike_pairs(ys)); (s.common_db, s.own_db, s.n))
    a = fit(xs)
    by = Dict{Int,Vector{StrikeLevel}}()
    foreach(x -> push!(get!(by, x.group, StrikeLevel[]), x), xs)
    ks = sort(collect(keys(by)))
    draws = map(1:100) do _                                  # bootstrap over files
        fit([StrikeLevel(i, 10^6 * i + x.strike, x.partial, x.u, x.level, x.r)
             for (i, k) in enumerate(rand(rng, ks, length(ks))) for x in by[k]])
    end
    q(j) = quantile(filter(isfinite, [d[j] for d in draws]), [0.16, 0.84])
    (length(ks), length(unique(x.strike for x in xs)), a[3], a[1], q(1)..., a[2], q(2)...)
end

open(OUT, "w") do io
    println(io, "recording,selection,band,files,strikes,pairs,common_db,common_lo,common_hi,own_db,own_lo,own_hi")
    for piano in sort(collect(keys(levels)))
        for (name, mingap, first_too, maxr) in (("gap over 0.3 s, ringing below -20 dB", 0.3, true, 0.01),
            ("the same without first strikes", 0.3, false, 0.01), ("any gap, ringing below -20 dB", 0.0, true, 0.01),
            ("any eligible gap, ringing below 0 dB", 0.0, true, 1.0))
            v = filter(x -> x.gap > mingap && (first_too || isfinite(x.gap)), levels[piano])
            for (band, lo, hi) in (("all", 0, 9000), ("<1k", 0, 1000), ("1-2k", 1000, 2000), ("2-4k", 2000, 4000), ("4-9k", 4000, 9000))
                r = result(filter(x -> lo <= x.f < hi, v), maxr)
                @printf(io, "%s,\"%s\",%s,%d,%d,%d,%.2f,%.2f,%.2f,%.2f,%.2f,%.2f\n", piano, name, band, r...)
            end
        end
    end
end
print(read(OUT, String))
