# E-015: why the pickup model misses the levels of jRhodes3d. Three looks at the harmonics' levels.
#
#   julia -t4 --project=training training/scripts/e015_layers.jl
#
# 1. Without a pickup model: if the tine moves in one sine and the pickup has no memory, harmonic
#    k is a function of the swing alone, so all layers of a key lie on one curve over the
#    fundamental's level. A layer saved G dB quieter than another lies (k - 1) G above it for a
#    small swing. Layer 1 is the loudest stroke. At a large swing two swings can share one level of the
#    fundamental, so only the soft strokes (layers 3 to 5) say something about volumes.
# 2. Which values carry the squared error of `fit_pickup`.
# 3. The fundamental's decay rate early and late, for the softest stroke.
#
# Needs data/jrhodes3d and ffmpeg, as e015_jrhodes3d.jl. Samples by J. Learman, CC BY 4.0.

using InstrumentsTraining.BarAnalysis, InstrumentsTraining.NoteAnalysis, Printf, Statistics
using Statistics: median, quantile, mean, std

const DIR = joinpath(@__DIR__, "..", "..", "data", "jrhodes3d")
const FS = 44_100.0
readflac(path) = Float64.(reinterpret(Float32, read(`ffmpeg -v error -i $path -ac 1 -ar 44100 -f f32le -`)))
db(x) = 20log10(x + 1e-12)

function note(path)
    m = match(r"([A-G][#b]?-?\d)_(\d)", basename(path))
    m === nothing && return nothing
    x = readflac(path)
    key = note_midi(m[1])
    l = harmonic_lines(x, FS, et_frequency(key))
    (; key, layer = parse(Int, m[2]), l, fit = fit_pickup(l; equalised = true))
end
files = [joinpath(d, f) for (d, _, fs) in walkdir(DIR) for f in fs if endswith(lowercase(f), ".flac")]
notes = sort!(filter(!isnothing, fetch.([Threads.@spawn(note(f)) for f in files])); by = n -> (n.key, n.layer))

"Median of harmonic `k` where the fundamental lies within 1 dB of `v`; both 10 dB above the floor."
function course(l, k)
    k <= size(l.amp, 2) || return nothing
    i = [i for i in eachindex(l.t) if l.t[i] >= 0.1 && all(j -> l.amp[i, j] > l.floor[j] * 10^0.5, (1, k))]
    length(i) < 8 ? nothing : (db.(l.amp[i, 1]), db.(l.amp[i, k]))
end
near((x, y), v) = (j = abs.(x .- v) .< 1; any(j) ? median(y[j]) : NaN)

println("1. Harmonic k of the louder stroke less that of the next softer one at the same level of the")
println("   fundamental, dB: median over the common range (spread over it), median over the keys")
for k in 2:4
    for layer in 1:4
        d, spread = Float64[], Float64[]
        for key in unique(n.key for n in notes)
            pair = [n for n in notes if n.key == key && n.layer in (layer, layer + 1)]
            length(pair) == 2 || continue
            a, b = course(pair[1].l, k), course(pair[2].l, k)
            (a === nothing || b === nothing) && continue
            lo, hi = max(minimum(a[1]), minimum(b[1])), min(maximum(a[1]), maximum(b[1]))
            hi - lo < 6 && continue
            e = filter(isfinite, [near(a, v) - near(b, v) for v in range(lo, hi; length = 12)])
            length(e) < 4 || (push!(d, median(e)); push!(spread, std(e)))
        end
        isempty(d) || @printf("   k = %d, layers %d-%d: %5.1f, quartiles %5.1f to %5.1f, spread %.1f, %2d keys\n",
            k, layer, layer + 1, median(d), quantile(d, 0.25), quantile(d, 0.75), median(spread), length(d))
    end
end

println("\n2. Residuals of fit_pickup with a gain per harmonic, less their median per note and harmonic")
let all = NamedTuple[]
    for n in notes
        n.fit === nothing && continue
        l, f = n.l, n.fit
        pick = findall(>=(0.1), l.t)
        pick = pick[unique(round.(Int, range(1, length(pick); length = min(60, length(pick)))))]
        σ = 3log(10) / f.t60
        K = size(l.amp, 2)
        h = Dict(i => bell_harmonics(min(f.swing * exp(-σ * l.t[i]), 50.0), f.rest, K) for i in pick)
        for k in 1:K
            i = [i for i in pick if l.amp[i, k] > l.floor[k] * 10^0.5]
            isempty(i) && continue
            e = [db(l.amp[j, k]) - db(h[j][k]) for j in i]
            append!(all, [(; k, e = x - median(e), t = l.t[j], below = db(l.amp[j, 1]) - db(l.amp[j, k]),
                             above = db(l.amp[j, k]) - db(l.floor[k])) for (x, j) in zip(e, i)])
        end
    end
    total = sum(x -> x.e^2, all)
    @printf("   %d values, RMS %.1f dB, median |error| %.1f dB\n", length(all), sqrt(total / length(all)), median(abs(x.e) for x in all))
    for limit in (6, 10, 20)
        big = filter(x -> abs(x.e) > limit, all)
        @printf("   beyond %2d dB: %4.1f %% of the values, %2.0f %% of the squared error; median harmonic %d, %.0f dB below the fundamental, %.0f dB above the floor, at %.1f s; model too high in %.0f %%\n",
            limit, 100length(big) / length(all), 100sum(x -> x.e^2, big) / total, median(x.k for x in big),
            median(x.below for x in big), median(x.above for x in big), median(x.t for x in big), 100mean(x.e < 0 for x in big))
    end
    for k in 1:5
        v = [x.e for x in all if x.k == k]
        @printf("   harmonic %d: RMS %.1f, median |error| %.1f dB, %.0f %% of the values beyond 6 dB\n", k, sqrt(mean(abs2, v)), median(abs, v),
            100count(>(6), abs.(v)) / count(x -> abs(x.e) > 6, all))
    end
end

println("\n3. Decay rate of the fundamental, softest stroke, dB/s in 0.1-0.5 s, 0.5-2 s, 2-5 s after the onset")
for n in notes
    n.layer == maximum(m.layer for m in notes if m.key == n.key) || continue
    rate(a, b) = begin
        i = findall(t -> a <= t <= b, n.l.t)
        i = [j for j in i if n.l.amp[j, 1] > n.l.floor[1] * 10^0.5]
        length(i) < 5 ? NaN : -([ones(length(i)) n.l.t[i]] \ db.(n.l.amp[i, 1]))[2]
    end
    @printf("   key %d: %5.1f %5.1f %5.1f\n", n.key, rate(0.1, 0.5), rate(0.5, 2.0), rate(2.0, 5.0))
end
