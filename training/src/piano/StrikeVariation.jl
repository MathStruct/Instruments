"""
How much two strikes of one key differ (T-130), from per-partial onset levels.

A level is modelled as `offset(piece, key, partial) + slope(partial) · u + common(strike) +
own(strike, partial) + interference`. Taking differences of two strikes of the same piece and key
removes the offset. `common` moves all partials together (also the rounding of MIDI velocity and
the action); `own` changes the colour. Other notes still ringing add an error whose variance grows
with the power ratio `r = pre / post`, so it is fitted and removed.
"""
module StrikeVariation

export StrikeLevel, strike_pairs, strike_spread

"""One partial of one strike: `group` identifies piece and key, `strike` the strike within all
of them, `u` its MIDI velocity, `level` in dB, `r` the power before the onset over that after."""
struct StrikeLevel
    group::Int
    strike::Int
    partial::Int
    u::Float64
    level::Float64
    r::Float64
end

struct StrikePair
    a::Int
    b::Int
    partial::Int
    du::Float64
    d::Float64
    r::Float64          # mean ratio of the two
end

"All pairs of strikes of one group at most `max_du` velocity steps apart, per shared partial."
function strike_pairs(xs::AbstractVector{StrikeLevel}; max_du = 8)
    by = Dict{Tuple{Int,Int},Vector{StrikeLevel}}()
    foreach(x -> push!(get!(by, (x.group, x.partial), StrikeLevel[]), x), xs)
    out = StrikePair[]
    for key in sort!(collect(keys(by)))
        v = by[key]
        for i in eachindex(v), j in i+1:lastindex(v)
            a, b = v[i], v[j]
            abs(a.u - b.u) <= max_du || continue
            push!(out, StrikePair(a.strike, b.strike, a.partial, a.u - b.u, a.level - b.level, (a.r + b.r) / 2))
        end
    end
    return out
end

"Weighted least squares line `y ≈ a + b x`; returns `(a, b)`."
function line(x, y, w)
    W = sum(w); mx = sum(w .* x) / W; my = sum(w .* y) / W
    sxx = sum(w .* (x .- mx) .^ 2)
    b = sxx > 0 ? sum(w .* (x .- mx) .* (y .- my)) / sxx : 0.0
    return my - b * mx, b
end

"""
    strike_spread(pairs; clip_db = 6) -> (; slope, common_db, own_db, interference, n)

`slope` in dB per velocity step, the standard deviations of `common` and `own` per strike in dB,
and the fitted interference variance per unit `r`. Differences are clipped at `clip_db`, so that
single wrong notes do not decide the result. Strikes that occur in many pairs are weighted down.
"""
function strike_spread(pairs; clip_db = 6)
    isempty(pairs) && return (; slope = NaN, common_db = NaN, own_db = NaN, interference = NaN, n = 0)
    count_ = Dict{Tuple{Int,Int},Int}()
    for p in pairs, s in (p.a, p.b)
        count_[(s, p.partial)] = get(count_, (s, p.partial), 0) + 1
    end
    w = [1 / sqrt(count_[(p.a, p.partial)] * count_[(p.b, p.partial)]) for p in pairs]
    du = [p.du for p in pairs]
    d = [p.d for p in pairs]
    good = abs.(d) .<= 2clip_db
    sxx = sum(w[good] .* du[good] .^ 2)
    slope = sxx > 0 ? sum(w[good] .* du[good] .* d[good]) / sxx : 0.0
    e = clamp.(d .- slope .* du, -clip_db, clip_db)
    # half the variance of a difference is the variance of one strike
    total, inter = line([p.r for p in pairs], e .^ 2 ./ 2, w)
    # the common part is what two partials of the same pair share
    of = Dict{Tuple{Int,Int},Vector{Int}}()
    foreach(i -> push!(get!(of, (pairs[i].a, pairs[i].b), Int[]), i), eachindex(pairs))
    num = den = 0.0
    for v in values(of), i in eachindex(v), j in i+1:lastindex(v)
        ww = sqrt(w[v[i]] * w[v[j]])
        num += ww * e[v[i]] * e[v[j]] / 2
        den += ww
    end
    common = den > 0 ? max(num / den, 0.0) : NaN
    return (; slope, common_db = sqrt(common), own_db = sqrt(max(total - common, 0.0)), interference = inter,
        n = length(pairs))
end

end
