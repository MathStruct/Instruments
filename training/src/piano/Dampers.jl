"""
What recordings show of a damper (T-127).

**Nodes:** does it leave the partials alone that have a node under it? A felt at the relative position `x` of a string takes energy from partial `n` in proportion to its
movement there, `sin²(nπx)`. Measured damped rates `σ` (1/s) of one key are compared with
`σ_n = c + a·sin²(nπx)`, `a, c ≥ 0`, against one rate for all partials. A difference counts only
if it predicts another release of the same key that was not in the fit.

**Landing:** how long after the note-off does it bite, and how fast do the partials fall then?
[`fit_landing`] fits the mean level around note-offs with [`landing_curves`].
"""
module Dampers

using Statistics: mean, median

export node_rate, fit_nodes, held_out, repeating_share, landing_curves, fit_landing

node_rate(p, n) = p.c + p.a * sinpi(n * p.x)^2

"The best `c, a, x` for the rates `σ` of the partials `n`: least squares of `log σ`."
function fit_nodes(n::AbstractVector{<:Integer}, σ::AbstractVector{<:Real};
                   positions = 0.02:0.002:0.5, ratios = (0.0, 0.1, 0.2, 0.35, 0.6, 1.0, 1.7, 3.0, 6.0, 12.0, 30.0))
    y = log.(σ)
    best = (loss = Inf, x = 0.0, a = 0.0, c = 0.0)
    for r in ratios, x in positions
        shape = [log(1 + r * sinpi(k * x)^2) for k in n]
        level = mean(y .- shape)
        loss = sum(abs2, y .- shape .- level)
        loss < best.loss && (best = (; loss, x, a = r * exp(level), c = exp(level)))
    end
    return best
end

rms(v) = sqrt(mean(abs2, v))

"""
Each release of a key (a `Dict` from partial to rate) predicted from the others: the RMS error
of `log σ`, in dB (`20/ln 10`), of one rate for all partials, of the node pattern, and of the other
releases' own mean per partial. The level of the release itself is taken out of all three.
`nothing` with fewer than two releases that share `least` partials with the others.
"""
function held_out(releases::AbstractVector{<:AbstractDict}; least = 6)
    length(releases) < 2 && return nothing
    flat, nodes, own = Float64[], Float64[], Float64[]
    for (i, test) in pairs(releases)
        train = [r for (j, r) in pairs(releases) if j != i]
        seen = Dict{Int,Float64}()
        for k in union(keys.(train)...)
            seen[k] = exp(mean(log(r[k]) for r in train if haskey(r, k)))
        end
        common = sort!(collect(intersect(keys(seen), keys(test))))
        length(common) < least && continue
        p = fit_nodes(common, [seen[k] for k in common])
        y = [log(test[k]) for k in common]
        centred(v) = v .- mean(v)
        push!(flat, rms(centred(y)))
        push!(nodes, rms(centred(y .- [log(node_rate(p, k)) for k in common])))
        push!(own, rms(centred(y .- [log(seen[k]) for k in common])))
    end
    length(flat) < 2 && return nothing
    db = 20 / log(10)
    return (flat = db * rms(flat), nodes = db * rms(nodes), own = db * rms(own))
end

"""
The share of the variance of `log σ` between the partials of a key that is the same in every
release: the covariance between two releases over their mean variance, pooled over all pairs.
"""
function repeating_share(keys_releases; least = 6)
    cov = var = 0.0
    for releases in keys_releases, i in eachindex(releases), j in 1:i-1
        a, b = releases[i], releases[j]
        common = collect(intersect(keys(a), keys(b)))
        length(common) < least && continue
        u, v = [log(a[k]) for k in common], [log(b[k]) for k in common]
        u, v = u .- mean(u), v .- mean(v)
        cov += sum(u .* v)
        var += (sum(abs2, u) + sum(abs2, v)) / 2
    end
    return cov / var
end

"""
Levels (dB) that Hann windows of `window` seconds centred at `at` (s after the note-off) measure of
a partial whose power falls at `free` dB/s until `delay` and at `damped` dB/s after it, down to a
part `rest` of its power that stays (the room, other strings). One column per grid point.
"""
function landing_curves(at, window; delays = -0.03:0.005:0.12, damped = exp.(range(log(10), log(600); length = 24)),
                        rests = [0.0; exp.(range(log(0.003), log(0.5); length = 10))], free = (0.0, 5.0, 10.0, 20.0, 40.0))
    points = vec([(; delay, damped = d, rest, free = f) for delay in delays, d in damped, rest in rests, f in free])
    u = range(-0.5, 0.5; length = 42)[2:end-1]
    weight = cospi.(u) .^ 4                    # the window acts on the amplitude, squared here
    weight ./= sum(weight)
    drop(db) = 10^(-db / 10)
    power(p, t) = t <= p.delay ? drop(p.free * t) :
        drop(p.free * p.delay) * ((1 - p.rest) * drop(p.damped * (t - p.delay)) + p.rest)
    curves = [10log10(sum(weight[i] * power(p, t + window * u[i]) for i in eachindex(u))) for t in at, p in points]
    return points, curves
end

"The grid point whose curve is nearest to `level` (dB, least squares, any constant offset)."
function fit_landing(level, points, curves)
    y = level .- mean(level)
    best, at = Inf, 1
    for j in axes(curves, 2)
        c = view(curves, :, j)
        m = mean(c)
        loss = sum(abs2(y[i] - c[i] + m) for i in eachindex(y))
        loss < best && ((best, at) = (loss, j))
    end
    return (; points[at]..., rms_db = sqrt(best / length(y)))
end

end
