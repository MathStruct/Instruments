"""
    ReleaseFit

T-039: damped decay rates from Salamander's string-release samples (`harmL/S/V3<note>`, a
held note whose damper falls), decisions H1–H5 on the T-039 page.

1. [`level_db`](@ref) and [`damping_onset`](@ref): the broadband level of a release sample and
   the time the damper takes hold, from a hinge (two lines in dB) fitted to it.
2. [`damped_rate`](@ref): one partial's damped rate, a line fitted to its dB envelope from the
   first frame whose window lies wholly after the onset, over the first `span_db` (H2: the
   residual the damper misses is measured, not modelled).
3. [`fit_damper_law`](@ref): per sampled key ``\\log\\sigma_d = a(k) + b(k)\\log f``, a robust
   line over all partials, layers and mics (H3); [`damper_rate`](@ref) evaluates it with ``a``,
   ``b`` linear over the key between sampled keys and held outside them.
"""
module ReleaseFit

export level_db, damping_onset, damped_rate, DamperLaw, fit_damper_law, damper_rate, damper_law_dict

"""
    level_db(x, fs; hop = 0.005) -> (t, L)

RMS level in dB of `x` in consecutive frames of `hop` seconds, `t` at the frame centres.
"""
function level_db(x::AbstractVector, fs; hop = 0.005)
    H = max(1, round(Int, hop * fs))
    nf = length(x) ÷ H
    L = [10log10(sum(abs2, view(x, (j-1)*H+1:j*H)) / H + 1e-30) for j in 1:nf]
    t = [((j - 0.5) * H) / fs for j in 1:nf]
    return t, L
end

"""
    damping_onset(t, L; drop_db = 25, lead_s = 0.6) -> (t0, level, slope_before, slope_after)

The damper's onset in a release sample's level `L` (dB at times `t`): a hinge
``L ≈ c + s_1 \\min(t - t_0, 0) + s_2 \\max(t - t_0, 0)`` fitted by least squares on a grid of
``t_0``, over the frames from the loudest one in the first `lead_s` seconds until the level
has fallen `drop_db` below it (so the slow residual does not pull the second line). Slopes
in dB/s; `level` is the hinge's level at `t0`.
"""
function damping_onset(t::AbstractVector, L::AbstractVector; drop_db = 25.0, lead_s = 0.6)
    lead = findall(<=(lead_s), t)
    imax = lead[argmax(view(L, lead))]
    iend = something(findfirst(j -> j > imax && L[j] < L[imax] - drop_db, eachindex(L)), length(L))
    # frames before the maximum belong to the held note (a fade-in at the start is skipped)
    i1 = max(1, imax - round(Int, 0.2 / (t[2] - t[1])))
    idx = i1:iend
    best = (Inf, NaN, NaN, NaN, NaN)
    for j in idx[2:end-1]
        τ = t[j]
        X = hcat(ones(length(idx)), min.(t[idx] .- τ, 0), max.(t[idx] .- τ, 0))
        β = X \ L[idx]
        r = sum(abs2, X * β .- L[idx])
        r < best[1] && (best = (r, τ, β[1], β[2], β[3]))
    end
    return (t0 = best[2], level = best[3], slope_before = best[4], slope_after = best[5])
end

"""
    damped_rate(t, env_db, floor_db, t0; window_s, span_db = 30, margin_db = 6, min_points = 5,
                min_drop_db = 6) -> (sigma, level_db, npoints, drop_db)

One partial's damped decay rate (1/s) from its dB envelope `env_db` at frame centres `t`
(`NoteAnalysis.partial_envelopes`, windows `window_s` long): a least-squares line over the
frames whose window starts after the onset `t0`, until the envelope has fallen `span_db`
below its first such frame or comes within `margin_db` of the partial's floor. `NaN` when
fewer than `min_points` frames qualify, the partial falls less than `min_drop_db` over them,
or it does not decay.
"""
function damped_rate(t::AbstractVector, env_db::AbstractVector, floor_db, t0; window_s, span_db = 30.0,
                     margin_db = 6.0, min_points = 5, min_drop_db = 6.0)
    nan = (sigma = NaN, level_db = NaN, npoints = 0, drop_db = NaN)
    i1 = findfirst(>=(t0 + window_s / 2), t)
    i1 === nothing && return nan
    start = env_db[i1]
    start > floor_db + margin_db + min_drop_db || return nan
    i2 = i1
    while i2 < length(t) && env_db[i2+1] > start - span_db && env_db[i2+1] > floor_db + margin_db
        i2 += 1
    end
    idx = i1:i2
    length(idx) >= min_points || return nan
    X = hcat(ones(length(idx)), t[idx] .- t[i1])
    β = X \ env_db[idx]
    drop = -β[2] * (t[i2] - t[i1])
    (β[2] < 0 && drop >= min_drop_db) || return (; nan..., npoints = length(idx), drop_db = drop)
    return (sigma = -β[2] * log(10) / 20, level_db = β[1], npoints = length(idx), drop_db = drop)
end

"""
    huber_line(x, y; w = ones, δ = 1.345, iters = 50) -> (a, b)

``y ≈ a + b x``, robust: iteratively reweighted least squares with Huber weights, the scale
from the median absolute residual.
"""
function huber_line(x::AbstractVector, y::AbstractVector; w = ones(length(x)), δ = 1.345, iters = 50)
    β = huber_fit(hcat(ones(length(x)), x), y; w, δ, iters)
    return β[1], β[2]
end

"Robust least squares `y ≈ X β` (IRLS, Huber weights; scale from the median absolute residual)."
function huber_fit(X::AbstractMatrix, y::AbstractVector; w = ones(length(y)), δ = 1.345, iters = 50)
    β = (X .* sqrt.(w)) \ (y .* sqrt.(w))
    for _ in 1:iters
        r = y .- X * β
        s = 1.4826 * median_(abs.(r)) + 1e-12
        u = abs.(r) ./ (δ * s)
        wr = w .* min.(1.0, 1.0 ./ max.(u, 1e-12))
        βn = (X .* sqrt.(wr)) \ (y .* sqrt.(wr))
        maximum(abs.(βn .- β)) < 1e-10 && (β = βn; break)
        β = βn
    end
    return β
end

function median_(v)
    s = sort(v)
    n = length(s)
    return isodd(n) ? s[(n+1)÷2] : (s[n÷2] + s[n÷2+1]) / 2
end

"""
    DamperLaw(keys, a, b[, fmin, fmax])

The damper law of H3: at a sampled MIDI key `keys[j]`, ``\\sigma_d(f) = \\exp(a_j + b_j \\log f)``
(1/s, `f` in Hz), with `f` clamped to the range `fmin[j]`…`fmax[j]` the key's rates were
measured in (the law is held, not extrapolated, beyond it; without them, 1 mHz…1 MHz).
"""
struct DamperLaw
    keys::Vector{Int}
    a::Vector{Float64}
    b::Vector{Float64}
    fmin::Vector{Float64}
    fmax::Vector{Float64}
end

DamperLaw(keys, a, b) = DamperLaw(keys, a, b, fill(1e-3, length(keys)), fill(1e6, length(keys)))

"""
    fit_damper_law(keys, freqs, sigmas; weights = ones, shared_b = true) -> DamperLaw

A robust fit ([`huber_fit`](@ref)) of ``\\log\\sigma = a(k) + b(k)\\log f`` to the fitted damped
rates (all partials, layers and mics; `NaN` rates are skipped): one intercept per distinct key,
and either one slope for all keys (`shared_b`, the default: per-key slopes are not determined
where a key has few measurable partials) or one per key.
"""
function fit_damper_law(keys::AbstractVector, freqs::AbstractVector, sigmas::AbstractVector;
                        weights = ones(length(keys)), shared_b = true)
    ok = [i for i in eachindex(keys) if isfinite(sigmas[i]) && sigmas[i] > 0]
    ks = sort(unique(keys[ok]))
    fmin = Float64[]; fmax = Float64[]
    for k in ks
        sel = [i for i in ok if keys[i] == k]
        length(sel) >= 3 || error("key $k: fewer than 3 damped rates")
        push!(fmin, minimum(freqs[sel])); push!(fmax, maximum(freqs[sel]))
    end
    col = Dict(k => j for (j, k) in enumerate(ks))
    nk = length(ks)
    lf = log.(freqs[ok])
    X = zeros(length(ok), shared_b ? nk + 1 : 2nk)
    for (r, i) in enumerate(ok)
        j = col[keys[i]]
        X[r, j] = 1
        X[r, shared_b ? nk + 1 : nk + j] = lf[r]
    end
    β = huber_fit(X, log.(sigmas[ok]); w = weights[ok])
    b = shared_b ? fill(β[end], nk) : β[nk+1:end]
    return DamperLaw(ks, β[1:nk], b, fmin, fmax)
end

function interp(xs, ys, x)
    x <= xs[1] && return ys[1]
    x >= xs[end] && return ys[end]
    j = searchsortedlast(xs, x)
    w = (x - xs[j]) / (xs[j+1] - xs[j])
    return (1 - w) * ys[j] + w * ys[j+1]
end

"""
    damper_rate(law, key, f) -> 1/s

The damped rate of a partial at `f` Hz of MIDI `key`: ``a``, ``b`` and the measured range of
``\\log f`` linear over the key between the law's keys, held beyond the first and the last; `f`
clamped to that range.
"""
function damper_rate(law::DamperLaw, key, f)
    lf = clamp(log(f), interp(law.keys, log.(law.fmin), key), interp(law.keys, log.(law.fmax), key))
    return exp(interp(law.keys, law.a, key) + interp(law.keys, law.b, key) * lf)
end

"The law as a TOML-ready dictionary (`DamperLaw(dict)` reads it back)."
damper_law_dict(law::DamperLaw) = Dict{String,Any}(
    "law" => "log(sigma_d) = a(key) + b(key) * log(f_hz), f_hz clamped to [f_min_hz, f_max_hz]; a, b, log f_min, log f_max linear between keys, held outside",
    "keys" => law.keys, "a" => law.a, "b" => law.b, "f_min_hz" => law.fmin, "f_max_hz" => law.fmax)

DamperLaw(d::AbstractDict) = DamperLaw(Int.(d["keys"]), Float64.(d["a"]), Float64.(d["b"]), Float64.(d["f_min_hz"]),
                                       Float64.(d["f_max_hz"]))

end # module
