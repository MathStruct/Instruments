"""
    TailFit

T-038: the decay laws fitted in the **envelope domain** over the whole length of a sample.

The model is T-037's joint model ([`KeyboardFit`](@ref)) with the same parameter vector θ, seen
through per-partial amplitude envelopes instead of audio: partial `i` of channel `c` has

    A²(τ) = |a_p e^{-σ_p τ} e^{iφ_p} + a_s e^{-σ_s τ} e^{iφ_s} + a_b e^{-σ_s τ} e^{i(2π f_b τ + φ_b)}|² + F²

(`F` the partial's measured floor), compared in dB with the measured envelope
(`NoteAnalysis.partial_envelopes`). τ is the model's time (from the start of the window T-037
fitted, so its θ can be used as it is); the onset gate is left out (frames start half a
window after the onset). Only relative phases are seen.

**Frames used** (decision G4): a partial's frames up to its last one that stands `margin`
above its floor, `margin = 6 dB` before `tail_from` (6 s after the onset) and `10 dB` after;
a partial needs `min_points` such frames and `min_range` dB of decay above its floor.

**Time weighting** (G2, [`span_weights`](@ref)): the spans 0–2 s, 2–6 s and 6 s–end count a
third each (of the spans a partial has); `edges = ()` weighs every frame alike.

[`EnvelopeProblem`](@ref) is one sample (all channels) and works with `NoteFit.fit!` and, for
curves over the key, with `KeyboardFit.CurveProblem` unchanged.
"""
module TailFit

using Enzyme: Enzyme, Reverse, Const, Duplicated, Active, autodiff
using ...NoteFit: NoteFit
using ..KeyboardFit: KeyboardFit, JointConfig, joint_index, law_mask_joint
using ...NoteAnalysis: partial_envelopes
using FFTW: FFTW

export EnvelopeProblem, span_weights, envelope_db, tail_mask, measured_envelopes, partial_tail_excess,
       envelope_rms, fade_start

"""
    span_weights(t; edges = (2.0, 6.0)) -> w

Weights of frames at times `t` (from the onset) summing to 1: each span between consecutive
`edges` (and 0, ∞) that holds frames gets an equal share, spread evenly over its frames.
`edges = ()`: every frame alike.
"""
function span_weights(t::AbstractVector; edges = (2.0, 6.0))
    bounds = (-Inf, edges..., Inf)
    span = [findlast(b -> b <= x, bounds[1:end-1]) for x in t]
    present = unique(span)
    w = zeros(length(t))
    for s in present
        idx = findall(==(s), span)
        w[idx] .= 1 / (length(present) * length(idx))
    end
    return w
end

"""
    EnvelopeProblem(cfg, envs, offsets; tail_from = 6.0, margin = 6.0, tail_margin = 10.0,
                    edges = (2.0, 6.0), min_points = 10, min_range = 6.0, mask = tail_mask(cfg))

`envs[c]`: the `NoteAnalysis.Envelopes` of channel `c` for the frequencies of `cfg.ns`;
`offsets[c]`: the model time of that channel's onset (s), so τ = t + offset. Loss = mean over
the used (channel, partial) pairs of the weighted mean squared dB error.
"""
struct EnvelopeProblem
    cfg::JointConfig
    tau::Vector{Vector{Float64}}          # per channel: model time of each frame
    t::Vector{Vector{Float64}}            # per channel: time from the onset
    y::Vector{Matrix{Float64}}            # per channel: measured level in dB, frames × partials
    floor2::Vector{Vector{Float64}}       # per channel: floor amplitude² per partial
    w::Vector{Matrix{Float64}}            # per channel: frame weights (0 = not used), / number of used pairs
    nused::Vector{Vector{Int}}            # per channel: frames used per partial (0: partial not used)
    tail_from::Float64
    mask::Vector{Float64}
end

"Holds ``f_0``, ``B``, the onsets and the per-partial rate factors (as T-037) fixed."
function tail_mask(cfg::JointConfig)
    m = law_mask_joint(cfg; fix_B = true)
    m[1] = 0
    m[7:6+2cfg.nch] .= 0
    return m
end

function EnvelopeProblem(cfg::JointConfig, envs, offsets; tail_from = 6.0, margin = 6.0, tail_margin = 10.0,
                         edges = (2.0, 6.0), min_points = 10, min_range = 6.0, mask = tail_mask(cfg))
    C = cfg.nch
    length(envs) == C || throw(DimensionMismatch("$(length(envs)) envelopes for $C channels"))
    np = length(cfg.ns)
    taus, ts, ys, fls, ws, nus = Vector{Float64}[], Vector{Float64}[], Matrix{Float64}[], Vector{Float64}[],
                                 Matrix{Float64}[], Vector{Int}[]
    for c in 1:C
        e = envs[c]
        size(e.amp, 2) == np || throw(DimensionMismatch("envelopes of $(size(e.amp, 2)) partials, model has $np"))
        y = 20 .* log10.(max.(e.amp, 1e-15))
        w = zeros(size(y))
        nu = zeros(Int, np)
        for i in 1:np
            fl = 20log10(max(e.floor[i], 1e-15))
            last = findlast(j -> y[j, i] > fl + (e.t[j] < tail_from ? margin : tail_margin), eachindex(e.t))
            last === nothing && continue
            (last >= min_points && maximum(view(y, 1:last, i)) - fl >= min_range) || continue
            w[1:last, i] .= span_weights(e.t[1:last]; edges)
            nu[i] = last
        end
        push!(taus, e.t .+ offsets[c]); push!(ts, copy(e.t)); push!(ys, y)
        push!(fls, max.(e.floor, 1e-15) .^ 2); push!(ws, w); push!(nus, nu)
    end
    npairs = sum(count(>(0), nu) for nu in nus)
    npairs > 0 && foreach(w -> w ./= npairs, ws)
    return EnvelopeProblem(cfg, taus, ts, ys, fls, ws, nus, Float64(tail_from), collect(Float64, mask))
end

"Model level (dB) of partial `i`, channel `ch` at model time τ (floor `fl2` added in power)."
@inline function envelope_db(θ, cfg::JointConfig, i, ch, τ, fl2)
    _, σp, σs, ap, as, ab, φp, φs, φb, fb = KeyboardFit.joint_partial(θ, cfg.nch, i, cfg.ns[i], ch)
    P = ap * exp(-σp * τ)
    S = as * exp(-σs * τ)
    Q = ab * exp(-σs * τ)
    β = 2π * fb * τ + φb
    pw = P * P + S * S + Q * Q + 2P * S * cos(φp - φs) + 2P * Q * cos(φp - β) + 2S * Q * cos(φs - β)
    return 10 * log10(max(pw, 0.0) + fl2)
end

function env_loss(θ, P::EnvelopeProblem)
    s = 0.0
    for c in 1:P.cfg.nch
        τ = P.tau[c]; y = P.y[c]; w = P.w[c]; fl = P.floor2[c]; nu = P.nused[c]
        for i in eachindex(P.cfg.ns)
            for j in 1:nu[i]
                d = envelope_db(θ, P.cfg, i, c, τ[j], fl[i]) - y[j, i]
                s += w[j, i] * d * d
            end
        end
    end
    return s
end

NoteFit.loss(P::EnvelopeProblem, θ) = env_loss(θ, P)

function NoteFit.loss_and_grad!(g, P::EnvelopeProblem, θ)
    fill!(g, 0.0)
    _, l = autodiff(Enzyme.ReverseWithPrimal, env_loss, Active, Duplicated(θ, g), Const(P))
    g .*= P.mask
    return l, l, 0.0
end

"""
    envelope_rms(P, θ; from = 0.0, to = Inf) -> per channel, per partial RMS dB error
    (unweighted, frames used with `from ≤ t < to`; NaN where none)
"""
function envelope_rms(P::EnvelopeProblem, θ; from = 0.0, to = Inf)
    out = [fill(NaN, length(P.cfg.ns)) for _ in 1:P.cfg.nch]
    for c in 1:P.cfg.nch, i in eachindex(P.cfg.ns)
        js = [j for j in 1:P.nused[c][i] if from <= P.t[c][j] < to]
        isempty(js) && continue
        d = [envelope_db(θ, P.cfg, i, c, P.tau[c][j], P.floor2[c][i]) - P.y[c][j, i] for j in js]
        out[c][i] = sqrt(sum(abs2, d) / length(d))
    end
    return out
end

"""
    partial_tail_excess(P, θ; from = P.tail_from) -> per channel, per partial

Mean of (recording − model) in dB over the used frames from `from` on (NaN where a partial
has none): positive where the recording decays more slowly than the model.
"""
function partial_tail_excess(P::EnvelopeProblem, θ; from = P.tail_from)
    out = [fill(NaN, length(P.cfg.ns)) for _ in 1:P.cfg.nch]
    for c in 1:P.cfg.nch, i in eachindex(P.cfg.ns)
        js = [j for j in 1:P.nused[c][i] if P.t[c][j] >= from]
        isempty(js) && continue
        out[c][i] = sum(P.y[c][j, i] - envelope_db(θ, P.cfg, i, c, P.tau[c][j], P.floor2[c][i]) for j in js) /
                    length(js)
    end
    return out
end

"""
    measured_envelopes(x, fs, onset, freqs, f0; hop = 0.02, stop = length(x)) -> Envelopes

`NoteAnalysis.partial_envelopes` as T-006 used it (12 periods, a frame every 20 ms).
"""
measured_envelopes(x, fs, onset, freqs, f0; hop = 0.02, stop = length(x)) =
    partial_envelopes(x, fs, onset, freqs, f0; hop, stop)

"""
    fade_start(x, fs; block = 0.25, band = (6000, 16000), drop = 1.5) -> sample index or `nothing`

Where a sample's **fade-out** begins (T-038, decision G7: Salamander's producer fades the
files out over their last 2–4.5 s, longer in the bass). The background noise fades with the
note, so the fade shows as the noise level falling: the median magnitude over `band` (Hz) of
the channels' sum in blocks of `block` s, against the median of the blocks 10–6 s before the
end (6–4 s for files shorter than 11 s). Returns the start of the block **before** the first
one `drop` dB below that level (the fade has begun by then), `nothing` if none falls.
"""
function fade_start(x::AbstractMatrix, fs; block = 0.25, band = (6000, 16000), drop = 1.5)
    L = size(x, 1)
    N = round(Int, block * fs)
    win = [0.5 - 0.5cos(2π * k / N) for k in 0:N-1]
    k1 = clamp(round(Int, band[1] * N / fs) + 1, 1, N ÷ 2 + 1)
    k2 = clamp(round(Int, band[2] * N / fs) + 1, k1, N ÷ 2 + 1)
    function level(a)
        seg = [sum(view(x, a + k - 1, :)) * win[k] for k in 1:N]
        m = sort(abs.(FFTW.rfft(seg))[k1:k2])
        return 20log10(m[(end+1)÷2] + 1e-300)
    end
    lo, hi = L >= 11fs ? (10.0, 6.0) : (6.0, 4.0)
    a0 = max(1, L - round(Int, lo * fs))
    ref = [level(a) for a in a0:N:(L - round(Int, hi * fs))]
    isempty(ref) && return nothing
    r = sort(ref)[(length(ref)+1)÷2]
    for a in (L - round(Int, hi * fs)):N:(L - N + 1)
        level(a) < r - drop && return max(1, a - N)
    end
    return nothing
end

end # module
