"""
    BarFit

E-016: one fit of all recorded strokes of a keyboard of bars with pickups (Electric piano 12,
steps 1 and 2). It explains the levels of the pickup's harmonics over time, `level[i, k]` in dB, by

    volume(stroke) + equaliser(k·f0) + 20 log10 H_k(swing(stroke)·e^(-σt), rest(key))

with `H_k` from [`BarAnalysis.bell_harmonics`](@ref): one rest position and one decay per key, one
swing and one volume per stroke, and one equaliser for the whole set, a curve over the *absolute*
frequency. The last is what a gain per harmonic and note could not do: harmonic 4 of one key and
harmonic 2 of the octave above must agree on it. Swing and rest are in widths of the pickup's bell;
only that ratio can be known (Electric piano 12, *Identifiability*).

A second trade-off lies in the equaliser. At small swings harmonic `k` grows with the `k`-th power of
the swing, so a gain of `a·f` dB cannot be told from swings that are `a·f0` dB larger. Only strokes
with a large swing decide it, and they lie in the bass. The fit therefore holds the equaliser
down with a penalty (`gain_db`), an assumption; how much the result depends on that has to be reported.
"""
module BarFit

using LinearAlgebra: dot, Symmetric, Diagonal, diag, I
using ..BarAnalysis: HarmonicLines
using ..NoteAnalysis: median

export Stroke, stroke, other_modes, BarsFit, fit_keyboard, fit_stroke, polish, model_levels, equaliser, bell_levels, held_cost

"Levels (dB) of the harmonics of one stroke over time; `NaN` where they cannot be trusted."
struct Stroke
    key::Int
    layer::Int
    f0::Float64
    t::Vector{Float64}
    level::Matrix{Float64}
end

"""
    stroke(key, layer, lines; from = 0.1, frames = 50, margin_db = 10, lowest_db = -70)

Keeps up to `frames` times from `from` seconds on, and of those the levels `margin_db` above the
floor and above `lowest_db` of full scale: below that, removed noise took parts of the tone along.
"""
function stroke(key, layer, l::HarmonicLines; from = 0.1, frames = 50, margin_db = 10, lowest_db = -70)
    i = findall(>=(from), l.t)
    i = i[unique(round.(Int, range(1, length(i); length = min(frames, length(i)))))]
    db = 20log10.(l.amp[i, :] .+ 1e-12)
    floors = 20log10.(l.floor .+ 1e-12) .+ margin_db
    for k in axes(db, 2), j in axes(db, 1)
        db[j, k] > max(floors[k], lowest_db) || (db[j, k] = NaN)
    end
    return Stroke(key, layer, l.f0, l.t[i], db)
end

"""
    bell_levels(swing, rest, K; exponent = 1.5, blur = 0.05) -> dB of harmonics 1…K

As `20log10.(bell_harmonics(...))`, for the bell `(1 + u²)^(-exponent)`. At some swings a harmonic
passes through zero. No measurement over a stretch of time shows a perfect zero, and its infinite
slope in dB would stop a fit; so `blur` times the change per unit of log swing is added in power.
"""
function bell_levels(swing, rest, K; exponent = 1.5, blur = 0.05)
    n = 64 + 8ceil(Int, 4swing)
    re, slope = zeros(K), zeros(K)
    # The motion is even in time, so half a period does.
    for j in 0:n÷2
        c = cospi(2j / n)
        u = rest + swing * c
        y = (1 + u^2)^-exponent * (j == 0 || 2j == n ? 1 : 2)
        dy = -2exponent * u / (1 + u^2) * y * swing * c
        a, b = 1.0, c                                         # cos(0), cos(θ), then the recurrence
        for k in 1:K
            re[k] += y * b
            slope[k] += dy * b
            a, b = b, 2c * b - a
        end
    end
    return [10log10((2k / n)^2 * (re[k]^2 + (blur * slope[k])^2) + 1e-24) for k in 1:K]
end

"""
The result. `rest[key]`, `σ[key]` (1/s, of the bar's motion), `swing[(key, layer)]` at the onset,
`volume[(key, layer)]` in dB, `eq` in dB at the frequencies `2 .^ knots`. `cost` is the sum of
squared, limited residuals with the penalty.
"""
struct BarsFit
    exponent::Float64
    rest::Dict{Int,Float64}
    σ::Dict{Int,Float64}
    swing::Dict{Tuple{Int,Int},Float64}
    volume::Dict{Tuple{Int,Int},Float64}
    knots::Vector{Float64}
    eq::Vector{Float64}
    cost::Float64
end

"The two knots around log2-frequency `y` and the weight of the upper one. Flat beyond the ends."
function hat(knots, y)
    j = clamp(searchsortedlast(knots, y), 1, length(knots) - 1)
    return j, clamp((y - knots[j]) / (knots[j+1] - knots[j]), 0.0, 1.0)
end

"The equaliser's gain in dB at `f` Hz."
equaliser(knots, eq, f) = ((j, w) = hat(knots, log2(f)); (1 - w) * eq[j] + w * eq[j+1])
equaliser(fit::BarsFit, f) = equaliser(fit.knots, fit.eq, f)

# Around a harmonic's zero, and where noise removal took part of the tone, a level says little: a
# residual counts for at most LIMIT dB.
const LIMIT = 4.0
soft(e, limit = LIMIT) = e / sqrt(1 + (e / limit)^2)
dsoft(e, limit = LIMIT) = (1 + (e / limit)^2)^-1.5

"Levels of every harmonic over log swing at one rest position, to look up instead of compute."
struct Table
    lo::Float64
    step::Float64
    level::Matrix{Float64}                                    # K × swings
end
function Table(rest, K; exponent, lo = log(0.003), hi = log(12.0), n = 500)
    s = range(lo, hi; length = n)
    Table(lo, step(s), reduce(hcat, [bell_levels(exp(x), rest, K; exponent) for x in s]))
end
function lookup(t::Table, k, s)
    x = clamp((s - t.lo) / t.step, 0.0, size(t.level, 2) - 1.001)
    j = floor(Int, x)
    return (1 - (x - j)) * t.level[k, j+1] + (x - j) * t.level[k, j+2]
end

"Best log swing and volume of a stroke, everything else given: a search over all swings, refined."
function scan_stroke(s::Stroke, table::Table, σ, eq)
    use = [(i, k) for k in axes(s.level, 2) for i in eachindex(s.t) if !isnan(s.level[i, k])]
    y = [s.level[i, k] - eq[k] for (i, k) in use]
    function at(x)
        e = [y[j] - lookup(table, use[j][2], x - σ * s.t[use[j][1]]) for j in eachindex(use)]
        v = median(e)
        return sum(abs2(soft(z - v)) for z in e), x, v
    end
    isempty(use) && return (0.0, log(0.1), 0.0)
    best = minimum(at, range(log(0.02), log(10.0); length = 48))
    for h in (0.06, 0.02, 0.006)
        best = min(best, minimum(at, best[2] .+ h .* (-2:2)))
    end
    return best
end

"""
The strokes of one key at given rest and decay, where every harmonic may have a gain of its own, the
same for all strokes, beyond the equaliser `eq`; it costs `(gain / 6 dB)²` per value it serves.
Returns (cost, [(cost, log swing, volume) per stroke], gains).
"""
function scan_key(strokes, table, σ, eq; free, turns = free ? 5 : 1)
    gain = zeros(length(eq[1]))
    each = nothing
    total = Inf
    for turn in 1:turns
        each = [scan_stroke(s, table, σ, e .+ gain) for (s, e) in zip(strokes, eq)]
        total = sum(first, each) + sum(abs2, gain) / 36 * sum(s -> length(s.t), strokes) / 10
        turn == turns && break
        for k in eachindex(gain)
            left = [s.level[i, k] - e[k] - v - lookup(table, k, x - σ * s.t[i])
                    for (s, e, (_, x, v)) in zip(strokes, eq, each) for i in eachindex(s.t) if !isnan(s.level[i, k])]
            isempty(left) || (gain[k] = 0.95median(left))
        end
    end
    return total, each, gain
end

"""
    fit_stroke(s, rest, σ, fit) -> (; swing, volume, error)

Swing and volume of a stroke the fit has not seen, with rest position and decay given and the fit's
equaliser. `error[i, k]` is measured less modelled, dB, `NaN` where nothing was measured.

    fit_stroke(s, rest, σ, swing, fit)

The same with the swing given: only the volume is free.
"""
function fit_stroke(s::Stroke, rest, σ, swing, fit::BarsFit)
    any(!isnan, s.level) || throw(ArgumentError("stroke $(s.layer) of key $(s.key) has no levels to fit"))
    K = size(s.level, 2)
    model = reduce(vcat, [(bell_levels(swing * exp(-σ * t), rest, K; fit.exponent) .+ [equaliser(fit, k * s.f0) for k in 1:K])' for t in s.t])
    error = s.level .- model
    v = median(filter(!isnan, vec(error)))
    return (; swing, volume = v, error = error .- v)
end
function fit_stroke(s::Stroke, rest, σ, fit::BarsFit)
    any(!isnan, s.level) || throw(ArgumentError("stroke $(s.layer) of key $(s.key) has no levels to fit"))
    K = size(s.level, 2)
    eq = [equaliser(fit, k * s.f0) for k in 1:K]
    _, x, v = scan_stroke(s, Table(rest, K; fit.exponent), σ, eq)
    model = reduce(vcat, [bell_levels(exp(x - σ * t), rest, K; fit.exponent)' for t in s.t])
    return (; swing = exp(x), volume = v, error = s.level .- model .- eq' .- v)
end

"Modelled levels of a stroke that was fitted, `frames × harmonics`."
function model_levels(fit::BarsFit, s::Stroke)
    K, id = size(s.level, 2), (s.key, s.layer)
    eq = [equaliser(fit, k * s.f0) for k in 1:K]
    h = [bell_levels(fit.swing[id] * exp(-fit.σ[s.key] * t), fit.rest[s.key], K; fit.exponent) for t in s.t]
    return reduce(vcat, [(x .+ eq .+ fit.volume[id])' for x in h])
end

"""
    fit_keyboard(strokes; exponent = 1.5, per_octave = 2, gain_db = 6, bend_db = 3, rounds = 4,
        start = nothing, hold = nothing, bars = nothing) -> BarsFit

`gain_db` and `bend_db` are the scales of a quadratic penalty, not limits, on the equaliser's gain at its knots,
`per_octave` of them, and on its second differences. Rounds alternate a search over all rest positions, decays and swings of each key
with a least-squares step on everything together. `start` skips the search. `hold = (key, value)`
or `(key, layer, value)` keeps a rest position or a swing where it is, for [`held_cost`](@ref).
`bars[key] = (rest, σ)` gives the bars instead of fitting them: what is left is what only a recording
can tell of a given model, its equaliser, swings and volumes.
"""
function fit_keyboard(strokes; exponent = 1.5, per_octave = 2, gain_db = 6, bend_db = 3, rounds = 4,
    start = nothing, hold = nothing, bars = nothing)
    keys_ = sort!(unique(s.key for s in strokes))
    for s in strokes
        count(!isnan, s.level) >= 3 || throw(ArgumentError("stroke $(s.layer) of key $(s.key) has no levels to fit"))
    end
    for k in keys_
        any(s -> s.key == k && count(!isnan, s.level[:, 1]) >= 3, strokes) ||
            throw(ArgumentError("no stroke of key $k has a fundamental to follow"))
    end
    K = maximum(s -> size(s.level, 2), strokes)
    f(s, k) = k * s.f0
    top = maximum(f(s, k) for s in strokes for k in axes(s.level, 2) if any(!isnan, s.level[:, k]))
    lo = floor(per_octave * log2(minimum(s.f0 for s in strokes))) / per_octave
    knots = start === nothing ? collect(lo:1/per_octave:ceil(per_octave * log2(top))/per_octave) : start.knots
    nk, ns, ne = length(keys_), length(strokes), length(knots)
    # p = rest (keys), log σ (keys), log swing (strokes), volume (strokes), equaliser (knots)
    at = Dict(k => i for (i, k) in enumerate(keys_))
    R(i) = i
    D(i) = nk + i
    S(i) = 2nk + i
    V(i) = 2nk + ns + i
    E(j) = 2nk + 2ns + j
    # `local` below keeps the threads' variables apart from those of the enclosing scopes.
    np = 2nk + 2ns + ne
    p = zeros(np)
    if start !== nothing
        for (i, k) in enumerate(keys_)
            p[R(i)], p[D(i)] = start.rest[k], log(start.σ[k])
        end
        for (i, s) in enumerate(strokes)
            p[S(i)], p[V(i)] = log(start.swing[(s.key, s.layer)]), start.volume[(s.key, s.layer)]
        end
        p[E(1):E(ne)] = start.eq
    end
    frozen = Int[]
    if hold !== nothing
        fixed = length(hold) == 2 ? R(at[hold[1]]) : S(findfirst(s -> (s.key, s.layer) == hold[1:2], strokes))
        p[fixed] = length(hold) == 2 ? hold[2] : log(hold[3])
        push!(frozen, fixed)
    end
    bars === nothing || append!(frozen, 1:2nk)
    # Penalty rows on the equaliser. The levels of one line of a stroke rise and fall together, so
    # that some ten of them say as much as one; a penalty weighs as much as ten of 1 dB.
    penalty = zeros(2ne - 2, ne)
    for j in 1:ne
        penalty[j, j] = sqrt(10) / gain_db
    end
    for j in 1:ne-2
        penalty[ne+j, j:j+2] .= sqrt(10) / bend_db .* (1, -2, 1)
    end

    # The cost, and with `full` also J'J and J'r.
    function normal(p, full, limit)
        local c, A, g, e
        parts = Vector{Any}(undef, ns)
        Threads.@threads for i in 1:ns
            local s, q, c, A, g, row, Ks, σ, slots, x, r, h, dx, dr, m, w, e, d
            s, q = strokes[i], at[strokes[i].key]
            Ks, σ = size(s.level, 2), exp(p[D(q)])
            slots = [R(q), D(q), S(i), V(i)]
            c, A, g = 0.0, zeros(4 + ne, 4 + ne), zeros(4 + ne)
            row = zeros(4 + ne)
            for (j, t) in enumerate(s.t)
                any(!isnan, view(s.level, j, :)) || continue
                x, r = min(p[S(i)] - σ * t, log(20.0)), p[R(q)]
                h = bell_levels(exp(x), r, Ks; exponent)
                full && (dx = (bell_levels(exp(x + 1e-4), r, Ks; exponent) .- h) ./ 1e-4)
                full && (dr = (bell_levels(exp(x), r + 1e-4, Ks; exponent) .- h) ./ 1e-4)
                for k in 1:Ks
                    isnan(s.level[j, k]) && continue
                    m, w = hat(knots, log2(f(s, k)))
                    e = h[k] + p[V(i)] + (1 - w) * p[E(m)] + w * p[E(m+1)] - s.level[j, k]
                    c += soft(e, limit)^2
                    full || continue
                    fill!(row, 0.0)
                    row[1], row[2], row[3], row[4] = dr[k], -σ * t * dx[k], dx[k], 1.0
                    row[4+m] += 1 - w
                    row[5+m] += w
                    d = dsoft(e, limit)
                    row .*= d
                    A .+= row .* row'
                    g .+= row .* soft(e, limit)
                end
            end
            parts[i] = (c, A, g, [slots; E.(1:ne)])
        end
        e = penalty * p[E(1):E(ne)]
        c = sum(first, parts) + sum(abs2, e)
        full || return c, nothing, nothing
        A, g = zeros(np, np), zeros(np)
        for (_, a, b, i) in parts
            A[i, i] .+= a
            g[i] .+= b
        end
        last_ = E(1):E(ne)
        A[last_, last_] .+= penalty' * penalty
        g[last_] .+= penalty' * e
        A[frozen, :] .= 0
        A[:, frozen] .= 0
        g[frozen] .= 0
        return c, A, g
    end

    function descend(p; iters = 80, limit = LIMIT)
        local c, A, g, λ, q
        c, A, g = normal(p, true, limit)
        λ = 1e-2
        for _ in 1:iters
            done = false
            while true
                step = -(Symmetric(A + Diagonal(λ .* diag(A) .+ 1e-6)) \ g)
                step .= clamp.(step, -[fill(0.2, nk); fill(0.3, nk + ns); fill(20.0, ns + ne)],
                    [fill(0.2, nk); fill(0.3, nk + ns); fill(20.0, ns + ne)])
                q = p + step
                cq = first(normal(q, false, limit))
                if cq < c
                    done = c - cq < 1e-6c
                    p, λ = q, max(λ / 4, 1e-9)
                    c, A, g = normal(p, true, limit)
                    break
                end
                λ *= 5
                λ > 1e9 && return p, c
            end
            done && return p, c
        end
        return p, c
    end

    if start === nothing
        rests = 0.0:0.05:1.6
        tables = Vector{Table}(undef, length(rests))
        Threads.@threads for i in eachindex(rests)
            tables[i] = Table(rests[i], K; exponent)
        end
        best = (Inf, p)
        # First each key by itself with gains of its own, since nothing is known of the equaliser;
        # then with the equaliser that the fit of all of them gave.
        for round in 1:rounds
            q = copy(best[2])
            eq = q[E(1):E(ne)]
            gains = Vector{Vector{Float64}}(undef, nk)
            Threads.@threads for i in 1:nk
                local mine, given, s, l, x, σ, found, one, tries, r
                mine = [j for j in 1:ns if strokes[j].key == keys_[i]]
                given = [[equaliser(knots, eq, f(strokes[j], k)) for k in axes(strokes[j].level, 2)] for j in mine]
                # The softest stroke whose fundamental can be followed is nearly linear.
                s = strokes[mine[findlast(j -> count(!isnan, strokes[j].level[:, 1]) >= 3, mine)]]
                l = findall(!isnan, s.level[:, 1])
                x = s.t[l] .- sum(s.t[l]) / length(l)
                σ = clamp(-dot(x, s.level[l, 1]) / dot(x, x) * log(10) / 20, 0.02, 20.0)
                found = (Inf, 0.0, 0.0, [], Float64[])
                tries = [(r, table, σ * h) for (r, table) in zip(rests, tables) for h in (0.8, 0.9, 1.0, 1.1, 1.25)]
                if bars !== nothing
                    r, σ = bars[keys_[i]]
                    tries = [(r, Table(r, K; exponent), σ)]
                end
                for (r, table, σ) in tries
                    one = scan_key(strokes[mine], table, σ, given; free = round == 1)
                    one[1] < found[1] && (found = (one[1], r, σ, one[2], one[3]))
                end
                q[R(i)], q[D(i)], gains[i] = found[2], log(found[3]), found[5]
                for (j, (_, x, v)) in zip(mine, found[4])
                    q[S(j)], q[V(j)] = x, v
                end
            end
            if round == 1
                # The smooth curve closest to the keys' gains, each key's up to a constant.
                rows = [(i, hat(knots, log2(k * strokes[findfirst(s -> s.key == keys_[i], strokes)].f0)), gains[i][k])
                        for i in 1:nk for k in eachindex(gains[i]) if gains[i][k] != 0]
                M, y = zeros(length(rows) + 2ne - 2, ne + nk), zeros(length(rows) + 2ne - 2)
                for (n, (i, (m, w), g)) in enumerate(rows)
                    M[n, m], M[n, m+1], M[n, ne+i], y[n] = 1 - w, w, 1.0, g
                end
                M[length(rows)+1:end, 1:ne] .= penalty
                z = Symmetric(M' * M + 1e-6I) \ (M' * y)
                q[E(1):E(ne)] = z[1:ne]
                q, _ = descend(q; limit = 4LIMIT)
            end
            q, cost = descend(q)
            improved = cost < best[1] * (1 - 1e-4)
            cost < best[1] && (best = (cost, q))
            improved || break
        end
        total, p = best
    else
        p, total = descend(p)
    end
    return BarsFit(exponent, Dict(k => abs(p[R(i)]) for (k, i) in at), Dict(k => exp(p[D(i)]) for (k, i) in at),
        Dict((s.key, s.layer) => exp(p[S(i)]) for (i, s) in enumerate(strokes)),
        Dict((s.key, s.layer) => p[V(i)] for (i, s) in enumerate(strokes)), knots, p[E(1):E(ne)], total)
end

"""
    polish(strokes, fit; kw...) -> BarsFit

Tries to leave a local optimum: every key in turn starts again with its swings 1.5 times larger or
smaller, and what is better stays, until a whole round finds nothing. For small swings the level of
harmonic 1 alone moves the volume with it. `kw` as in [`fit_keyboard`](@ref).
"""
function polish(strokes, fit::BarsFit; rounds = 5, kw...)
    for _ in 1:rounds
        before = fit.cost
        for key in sort!(collect(keys(fit.rest))), factor in (1.5, 1 / 1.5)
            mine(id) = id[1] == key
            swing = Dict(id => mine(id) ? factor * v : v for (id, v) in fit.swing)
            volume = Dict(id => mine(id) ? v - 20log10(factor) : v for (id, v) in fit.volume)
            start = BarsFit(fit.exponent, fit.rest, fit.σ, swing, volume, fit.knots, fit.eq, fit.cost)
            other = fit_keyboard(strokes; fit.exponent, start, kw...)
            other.cost < fit.cost && (fit = other)
        end
        fit.cost < before * (1 - 1e-4) || break
    end
    return fit
end

"The best cost with one rest position `(key, value)` or swing `(key, layer, value)` held, from `fit` on."
held_cost(strokes, fit::BarsFit, hold; kw...) =
    fit_keyboard(strokes; fit.exponent, start = fit, hold, kw...).cost

"""
    other_modes(x, fs, lines, fit, key, layer, ratios; span = 0.03, periods = 20)
        -> (; ratios, t, level, spread, lines) or nothing

How far other modes of the bar swing, in dB of the fundamental's swing at the onset: `level[i, j]`
for mode `i` at the time `t[j]` after it. A mode at `ratio·f0` that swings little compared with the
bell reaches the output through the slope the fundamental is just passing: as a family of lines at
`|ratio + j|·f0` whose levels are the harmonics of that slope. Those follow from the fit, so every
line of the family gives the level; it is their median, and `spread` (dB, `NaN` for a single one)
tells how well they agree.

In windows of `periods` of the fundamental, all harmonics and all families are fitted by least
squares, each line with an amplitude and a phase of its own. Lines closer than one period per window
cannot be told apart and do not count, nor do those less than 10 dB above what the fit leaves over;
a mode without a line left has the level `NaN`. (`r` and `n - r` share all their lines.) `nothing` if
the recording is shorter than a window.
"""
function other_modes(x, fs, l::HarmonicLines, fit::BarsFit, key, layer, ratios; span = 0.03, periods = 20)
    f0, swing, rest, σ = l.f0, fit.swing[(key, layer)], fit.rest[key], fit.σ[key]
    n = round(Int, max(0.03, periods / f0) * fs)
    starts = [a for a in l.onset .+ round.(Int, (0:8) .* n ./ 2) if a + n <= length(x)]
    isempty(starts) && return nothing
    top = min(12e3, 0.45fs, 2^fit.knots[end])                 # beyond, the equaliser is unknown
    weight = [sinpi((k + 0.5) / n) for k in 0:n-1]            # its square is a Hann window
    time(a) = (a - l.onset + n / 2) / fs
    slope(a) = slope_harmonics(swing * exp(-σ * time(a)), rest, 12; fit.exponent)
    # (frequency, dB for a mode of unit swing) of a family's lines down to `below` of the strongest
    function family(ρ, c; below = 1 / 4)
        q = [(abs(ρ + j) * f0, abs(ρ + j) * c[abs(j)+1]) for j in -12:12 if abs(ρ + j) > 0.25 && abs(ρ + j) * f0 < top]
        isempty(q) && return Tuple{Float64,Float64}[]
        strongest = maximum(last, q)
        return [(f, 20log10(m) + equaliser(fit, f) + fit.volume[(key, layer)]) for (f, m) in q if m > strongest * below]
    end
    harmonics = [k * f0 for k in 1:floor(Int, top / f0)]
    apart(f, others) = all(g -> abs(f - g) >= fs / n, others)
    # The amplitude of each line, and the RMS of what is left, as the amplitude of a line.
    function amplitudes(a, lines)
        basis = zeros(n, 2length(lines))
        for (k, f) in enumerate(lines), i in 1:n
            basis[i, 2k], basis[i, 2k-1] = weight[i] .* sincospi(2f / fs * (i - 1))
        end
        y = view(x, a:a+n-1) .* weight
        A = Symmetric(basis' * basis + 1e-9n * I)
        z = A \ (basis' * y)
        left = sum(abs2, y - basis * z)
        return [hypot(z[2k-1], z[2k]) for k in eachindex(lines)], left
    end
    # Lines to fit: harmonics first, then what stands apart from everything before it.
    function chosen(families)
        lines = copy(harmonics)
        for fam in families, (f, _) in fam
            apart(f, lines) && push!(lines, f)
        end
        return lines
    end
    # Each ratio in turn moves to where the fit leaves least.
    ratios = collect(float.(ratios))
    c = slope(starts[1])
    for step in (0.01, 0.003, 0.001), i in eachindex(ratios)
        reach = step == 0.01 ? span : min(span, 3step)
        tries = ratios[i]-reach:step:ratios[i]+reach
        left = map(tries) do r
            q = copy(ratios)
            q[i] = r
            amplitudes(starts[1], chosen([family(ρ, c) for ρ in q]))[2]
        end
        ratios[i] = tries[argmin(left)]
    end
    level, spread, count_ = fill(NaN, length(ratios), length(starts)), fill(NaN, length(ratios), length(starts)), zeros(Int, length(ratios), length(starts))
    for (j, a) in enumerate(starts)
        c = slope(a)
        families = [family(ρ, c) for ρ in ratios]
        # A weak line of one mode may still spoil a strong one of another, weaker mode.
        spoilers = [first.(family(ρ, c; below = 1 / 30)) for ρ in ratios]
        lines = chosen(families)
        amp, left = amplitudes(a, lines)
        # White noise of this power gives a line this amplitude on average.
        floor_ = 20log10(sqrt(left / (n / 2) * 4 * 1.5 / n) + 1e-12)
        for (i, fam) in enumerate(families)
            others = [harmonics; reduce(vcat, [o for (k, o) in enumerate(spoilers) if k != i]; init = Float64[])]
            d = Float64[]
            for (g, (f, m)) in enumerate(fam)
                apart(f, others) && apart(f, [q[1] for (h, q) in enumerate(fam) if h != g]) || continue
                y = 20log10(amp[findfirst(==(f), lines)] + 1e-12)
                y > floor_ + 10 && push!(d, y - m)
            end
            count_[i, j] = length(d)
            isempty(d) && continue
            level[i, j] = median(d) - 20log10(swing)
            length(d) > 1 && (spread[i, j] = sqrt(sum(abs2, d .- sum(d) / length(d)) / (length(d) - 1)))
        end
    end
    return (; ratios, t = time.(starts), level, spread, lines = count_)
end

"Harmonics 0…J of the bell's slope along a cosine of peak `swing` around `rest`."
function slope_harmonics(swing, rest, J; exponent = 1.5, n = 64 + 8ceil(Int, 4swing))
    y = [(u = rest + swing * cospi(2i / n); -2exponent * u * (1 + u^2)^(-exponent - 1)) for i in 0:n-1]
    return [abs(sum(y[i+1] * cospi(2j * i / n) for i in 0:n-1)) / n for j in 0:J]
end

end
