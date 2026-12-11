"""
    KeyboardFit

T-037: the keyboard-wide differentiable fit.

**Joint model** ([`render_joint!`](@ref)): T-036's per-partial model (prompt component and a
beating slow pair, `PairFit`) seen by `C` microphones at once: frequencies, decay rates and
beat rates are the string's and shared; amplitudes, phases and the onset gate are per
microphone. The unconstrained vector θ:

    θ[1] 12 log2 f0   θ[2] log B   θ[3..6] log α_s, log β_s, log α_d, log β_d
    θ[7..6+2C]        per channel c: t0 in ms, log τ (τ in ms)
    then per partial i, 3 + 6C entries from G = 6 + 2C, o = G + (3 + 6C)(i - 1):
      o+1 log f_b, o+2 δ_s, o+3 δ_p (shared),
      o+3+6(c-1)+{1..6} log a_p, log a_s, log a_b, φ_p, φ_s, φ_b of channel c

with the rates of `PairFit`: ``σ_s = (α_s + β_s f^2)e^{δ_s}``, ``σ_p = σ_s + (α_d + β_d f^2)e^{δ_p}``.

**Problems:** [`NoteProblem`](@ref) is one sample (all its channels; STFT loss with noise floor
per channel, averaged, plus T-013's frequency term); [`CurveProblem`](@ref) is many samples
whose decay laws are piecewise-quadratic **curves over the key** (in ``x = (k - 60)/12``,
segments split at `break`), the Piano 12 step 3 parametrisation. Both work with
`NoteFit.fit!` (Adam).

**Decimation** ([`decimate`](@ref)): a windowed-sinc low-pass and every `D`-th sample, so each
key is fitted at a rate set by its highest partial.
"""
module KeyboardFit

using Enzyme: Enzyme, Reverse, Const, Duplicated, autodiff
using ...NoteFit: NoteFit, STFTLoss, stft_loss, stft_loss_grad!, freq_loss

export JointConfig, nglobal, nper, joint_index, render_joint!, render_joint_closed!, decimate,
       NoteProblem, channel_losses, CurveProblem, curve_laws, note_view, law_mask_joint, NCURVE,
       curve_devs, dev_index, dev_indices, ndevcoef, Penalised

"Sample rate, partial numbers (gaps allowed) and number of channels."
struct JointConfig
    fs::Float64
    ns::Vector{Int}
    nch::Int
end

nglobal(nch) = 6 + 2nch
nper(nch) = 3 + 6nch
nparams(cfg::JointConfig) = nglobal(cfg.nch) + nper(cfg.nch) * length(cfg.ns)

"""
    joint_index(cfg, i, what; ch = 1) -> index into θ

`what` ∈ `:fb, :ds, :dp` (shared) or `:ap, :as, :ab, :phip, :phis, :phib` (channel `ch`) of
partial `i` (position in `cfg.ns`); `:t0, :tau` of channel `ch` with `i` ignored.
"""
function joint_index(cfg::JointConfig, i, what::Symbol; ch = 1)
    C = cfg.nch
    what === :t0 && return 6 + 2(ch - 1) + 1
    what === :tau && return 6 + 2(ch - 1) + 2
    o = nglobal(C) + nper(C) * (i - 1)
    j = findfirst(==(what), (:fb, :ds, :dp))
    j === nothing || return o + j
    j = findfirst(==(what), (:ap, :as, :ab, :phip, :phis, :phib))
    j === nothing && throw(ArgumentError("unknown parameter $what"))
    return o + 3 + 6(ch - 1) + j
end

"""
    law_mask_joint(cfg; fix_B = false) -> mask

Holds the per-partial rate factors δ at 0 (the decays are the laws) and, with `fix_B`,
``\\log B``.
"""
function law_mask_joint(cfg::JointConfig; fix_B = false)
    m = ones(nparams(cfg))
    fix_B && (m[2] = 0)
    for i in eachindex(cfg.ns)
        m[joint_index(cfg, i, :ds)] = 0
        m[joint_index(cfg, i, :dp)] = 0
    end
    return m
end

@inline function joint_partial(θ, C, i, n, ch)
    f0 = exp2(θ[1] / 12); B = exp(θ[2])
    fn = n * f0 * sqrt(1 + B * n * n)
    o = 6 + 2C + (3 + 6C) * (i - 1)
    σs = (exp(θ[3]) + exp(θ[4]) * fn * fn) * exp(θ[o+2])
    σp = σs + (exp(θ[5]) + exp(θ[6]) * fn * fn) * exp(θ[o+3])
    q = o + 3 + 6(ch - 1)
    return fn, σp, σs, exp(θ[q+1]), exp(θ[q+2]), exp(θ[q+3]), θ[q+4], θ[q+5], θ[q+6], exp(θ[o+1])
end

function joint_gate!(y, θ, fs, ch)
    t0 = θ[6+2(ch-1)+1] / 1000
    τ = exp(θ[6+2(ch-1)+2]) / 1000
    @inbounds for k in eachindex(y)
        t = (k - 1) / fs
        y[k] *= t > t0 ? -expm1(-(t - t0) / τ) : 0.0
    end
    return nothing
end

"""
    render_joint!(y, θ, cfg, ch)

Channel `ch` of the joint model: complex one-poles in delta form (as the Rust engine),
three per partial, times the channel's onset gate; components at or above Nyquist skipped.
"""
function render_joint!(y, θ, cfg::JointConfig, ch::Int)
    fill!(y, 0.0)
    fs = cfg.fs
    C = cfg.nch
    for (i, n) in enumerate(cfg.ns)
        fn, σp, σs, ap, as, ab, φp, φs, φb, fb = joint_partial(θ, C, i, n, ch)
        fn < fs / 2 || continue
        ω = 2π * fn / fs
        NoteFit.resonate!(y, ap, φp, σp, ω, fs)
        NoteFit.resonate!(y, as, φs, σs, ω, fs)
        fn + fb < fs / 2 && NoteFit.resonate!(y, ab, φb, σs, 2π * (fn + fb) / fs, fs)
    end
    joint_gate!(y, θ, fs, ch)
    return nothing
end

"The same as a sum of damped sinusoids (the test oracle)."
function render_joint_closed!(y, θ, cfg::JointConfig, ch::Int)
    fill!(y, 0.0)
    fs = cfg.fs
    for (i, n) in enumerate(cfg.ns)
        fn, σp, σs, ap, as, ab, φp, φs, φb, fb = joint_partial(θ, cfg.nch, i, n, ch)
        fn < fs / 2 || continue
        @inbounds for k in 0:length(y)-1
            t = k / fs
            y[k+1] += ap * exp(-σp * t) * cos(2π * fn * t + φp) + as * exp(-σs * t) * cos(2π * fn * t + φs)
            fn + fb < fs / 2 && (y[k+1] += ab * exp(-σs * t) * cos(2π * (fn + fb) * t + φb))
        end
    end
    joint_gate!(y, θ, fs, ch)
    return nothing
end

# ---------------------------------------------------------------------------------------
# Decimation

"""
    decimate(x, D; zeros_per_side = 32) -> y

Low-pass (windowed sinc, Blackman window, cutoff 0.45/D cycles per input sample, i.e. 0.9 of
the new Nyquist) and keep every `D`-th sample,
`y[m] = (h * x)[1 + (m-1)D]`, zero-phase (the filter is centred, so times are unchanged).
`D = 1` returns a copy.
"""
function decimate(x::AbstractVector, D::Integer; zeros_per_side = 32)
    D == 1 && return collect(Float64, x)
    M = zeros_per_side * D
    fc = 0.45 / D
    h = [(k == 0 ? 2fc : sin(2π * fc * k) / (π * k)) *
         (0.42 + 0.5cos(π * k / M) + 0.08cos(2π * k / M)) for k in -M:M]
    h ./= sum(h)
    n = length(x)
    m = cld(n, D)
    y = zeros(m)
    @inbounds for j in 1:m
        c = 1 + (j - 1) * D
        s = 0.0
        for k in max(-M, 1 - c):min(M, n - c)
            s += h[k+M+1] * x[c+k]
        end
        y[j] = s
    end
    return y
end

# ---------------------------------------------------------------------------------------
# One sample, all channels

"""
    NoteProblem(targets, cfg; renderer = render_joint!, freq_weight = 1e-2, peaks = nothing,
                mask = nothing, kw...)

Loss = mean over channels of the STFT loss (`kw...` to `NoteFit.STFTLoss`, per channel)
+ `freq_weight` × T-013's frequency term on the shared ``f_0``, ``B``. Gradient × `mask`.
"""
struct NoteProblem{R}
    cfg::JointConfig
    stfts::Vector{STFTLoss}
    renderer::R
    freq_weight::Float64
    peak_n::Vector{Int}
    peak_f::Vector{Float64}
    mask::Vector{Float64}
    ys::Vector{Vector{Float64}}
    dys::Vector{Vector{Float64}}
end

function NoteProblem(targets::AbstractVector{<:AbstractVector}, cfg::JointConfig; renderer = render_joint!,
                     freq_weight = 1e-2, peaks = nothing, mask = nothing, kw...)
    length(targets) == cfg.nch || throw(DimensionMismatch("$(length(targets)) targets for $(cfg.nch) channels"))
    pn, pf = peaks === nothing ? (Int[], Float64[]) : peaks
    return NoteProblem(cfg, [STFTLoss(t; kw...) for t in targets], renderer, Float64(freq_weight),
                       collect(Int, pn), collect(Float64, pf),
                       mask === nothing ? Float64[] : collect(Float64, mask),
                       [zeros(length(t)) for t in targets], [zeros(length(t)) for t in targets])
end

function NoteFit.loss_and_grad!(g, P::NoteProblem, θ)
    fill!(g, 0.0)
    C = P.cfg.nch
    ls = 0.0
    for c in 1:C
        P.renderer(P.ys[c], θ, P.cfg, c)
        ls += stft_loss_grad!(P.dys[c], P.stfts[c], P.ys[c]) / C
        P.dys[c] ./= C
        autodiff(Reverse, P.renderer, Const, Duplicated(P.ys[c], P.dys[c]), Duplicated(θ, g),
                 Const(P.cfg), Const(c))
    end
    lf = 0.0
    if P.freq_weight > 0 && !isempty(P.peak_n)
        lf = freq_loss(θ, P.peak_n, P.peak_f)
        gf = zero(θ)
        autodiff(Reverse, freq_loss, Duplicated(θ, gf), Const(P.peak_n), Const(P.peak_f))
        g .+= P.freq_weight .* gf
    end
    isempty(P.mask) || (g .*= P.mask)
    return ls + P.freq_weight * lf, ls, lf
end

"STFT loss of each channel (not averaged)."
function channel_losses(P::NoteProblem, θ)
    return [(P.renderer(P.ys[c], θ, P.cfg, c); stft_loss(P.stfts[c], P.ys[c])) for c in 1:P.cfg.nch]
end

function NoteFit.loss(P::NoteProblem, θ)
    ls = sum(channel_losses(P, θ)) / P.cfg.nch
    lf = P.freq_weight > 0 && !isempty(P.peak_n) ? freq_loss(θ, P.peak_n, P.peak_f) : 0.0
    return ls + P.freq_weight * lf
end

# ---------------------------------------------------------------------------------------
# Many samples, decay laws as curves over the key

const NLAW = 4                       # log α_s, log β_s, log α_d, log β_d (θ[3..6] of a note)
const NSEG = 2
const NCOEF = 3
const NCURVE = NLAW * NSEG * NCOEF   # curve coefficients at the start of the global vector

"""
    dev_indices(cfg, ndev) -> indices into θ

The per-partial rate factors ``δ_s``, ``δ_p`` of the partials numbered `n ≤ ndev`.
"""
dev_indices(cfg::JointConfig, ndev) =
    [joint_index(cfg, i, w) for (i, n) in enumerate(cfg.ns) if n <= ndev for w in (:ds, :dp)]

# open a problem's mask for the entries `idx` (no mask: nothing to open)
open_mask!(P, idx) = (isempty(P.mask) || (P.mask[idx] .= 1); P)

"""
    Penalised(P, idx, λ)

Problem `P` plus ``λ \\sum_{i ∈ idx} θ_i^2`` (T-038: per-partial deviations pulled towards
the law). Opens `P`'s mask for `idx` (the problem is changed).
"""
struct Penalised{P}
    P::P
    cfg::JointConfig
    idx::Vector{Int}
    λ::Float64
end

function Penalised(P, idx, λ)
    open_mask!(P, idx)
    return Penalised(P, P.cfg, collect(Int, idx), Float64(λ))
end

open_mask!(Q::Penalised, idx) = (open_mask!(Q.P, idx); Q)

penalty(Q::Penalised, θ) = Q.λ * sum(i -> θ[i]^2, Q.idx; init = 0.0)

NoteFit.loss(Q::Penalised, θ) = NoteFit.loss(Q.P, θ) + penalty(Q, θ)

function NoteFit.loss_and_grad!(g, Q::Penalised, θ)
    l, ls, lf = NoteFit.loss_and_grad!(g, Q.P, θ)
    for i in Q.idx
        g[i] += 2Q.λ * θ[i]
    end
    pen = penalty(Q, θ)
    return l + pen, ls + pen, lf
end

"""
    CurveProblem(notes, keys; break_key = 45, ndev = 0)

Global vector Θ = `NCURVE` curve coefficients (law `l`, segment `s` (keys < `break_key`,
keys ≥ `break_key`), power `p` of ``x = (k-60)/12`` at `(l-1)·6 + (s-1)·3 + p + 1`), then
`ndevcoef(ndev)` coefficients of the **per-partial deviations** (T-038, decision G5: for
each partial number `n ≤ ndev` the log factors ``δ_s``, ``δ_p`` as curves of the same form,
[`dev_index`](@ref)), then each note's full θ in turn. A note's law entries θ[3..6] and its
``δ`` of the partials `n ≤ ndev` are overwritten by the curves at its key (their own
entries in Θ get no gradient); with `ndev > 0` the notes' masks are opened for those ``δ``.
Loss = mean over notes; the notes are evaluated in parallel (threads).
"""
struct CurveProblem{N}
    notes::Vector{N}
    keys::Vector{Int}
    offsets::Vector{Int}
    break_key::Int
    ndev::Int
    gs::Vector{Vector{Float64}}
    θs::Vector{Vector{Float64}}
end

ndevcoef(ndev) = ndev * 2 * NSEG * NCOEF

function CurveProblem(notes::AbstractVector, keys::AbstractVector; break_key = 45, ndev = 0)
    offs = Int[]
    o = NCURVE + ndevcoef(ndev)
    for P in notes
        push!(offs, o)
        o += nparams(P.cfg)
        ndev > 0 && open_mask!(P, dev_indices(P.cfg, ndev))
    end
    return CurveProblem(collect(notes), collect(Int, keys), offs, break_key, ndev,
                        [zeros(nparams(P.cfg)) for P in notes], [zeros(nparams(P.cfg)) for P in notes])
end

Base.length(C::CurveProblem) = C.offsets[end] + nparams(C.notes[end].cfg)

segment(C::CurveProblem, k) = k < C.break_key ? 1 : 2
coef_index(l, s, p) = (l - 1) * NSEG * NCOEF + (s - 1) * NCOEF + p + 1
"Index in Θ of deviation `w` (1: slow, 2: prompt) of partial number `n`, segment `s`, power `p`."
dev_index(n, w, s, p) = NCURVE + ((n - 1) * 2 + w - 1) * NSEG * NCOEF + (s - 1) * NCOEF + p + 1

"The four log-law values of the curves in Θ at key `k`."
function curve_laws(Θ, k; break_key = 45)
    s = k < break_key ? 1 : 2
    x = (k - 60) / 12
    return [sum(Θ[coef_index(l, s, p)] * x^p for p in 0:NCOEF-1) for l in 1:NLAW]
end

"The deviations at key `k`: `ndev × 2` (partial number; slow, prompt), log factors."
function curve_devs(Θ, k, ndev; break_key = 45)
    s = k < break_key ? 1 : 2
    x = (k - 60) / 12
    return [sum(Θ[dev_index(n, w, s, p)] * x^p for p in 0:NCOEF-1) for n in 1:ndev, w in 1:2]
end

function fill_curves!(θ, C::CurveProblem, Θ, j)
    k = C.keys[j]
    θ[3:6] .= curve_laws(Θ, k; break_key = C.break_key)
    if C.ndev > 0
        d = curve_devs(Θ, k, C.ndev; break_key = C.break_key)
        cfg = C.notes[j].cfg
        for (i, n) in enumerate(cfg.ns)
            n <= C.ndev || continue
            θ[joint_index(cfg, i, :ds)] = d[n, 1]
            θ[joint_index(cfg, i, :dp)] = d[n, 2]
        end
    end
    return θ
end

"Note `j`'s θ with the curve laws (and deviations) filled in (a copy)."
function note_view(C::CurveProblem, Θ, j)
    n = nparams(C.notes[j].cfg)
    return fill_curves!(Θ[C.offsets[j]+1:C.offsets[j]+n], C, Θ, j)
end

function NoteFit.loss_and_grad!(G, C::CurveProblem, Θ)
    fill!(G, 0.0)
    N = length(C.notes)
    res = Vector{NTuple{3,Float64}}(undef, N)
    Threads.@threads :greedy for j in 1:N
        n = nparams(C.notes[j].cfg)
        θ = C.θs[j]
        θ .= view(Θ, C.offsets[j]+1:C.offsets[j]+n)
        fill_curves!(θ, C, Θ, j)
        res[j] = NoteFit.loss_and_grad!(C.gs[j], C.notes[j], θ)
    end
    for j in 1:N
        g = C.gs[j]
        s = segment(C, C.keys[j])
        x = (C.keys[j] - 60) / 12
        for l in 1:NLAW, p in 0:NCOEF-1
            G[coef_index(l, s, p)] += g[2+l] * x^p / N
        end
        g[3:6] .= 0
        if C.ndev > 0
            cfg = C.notes[j].cfg
            for (i, n) in enumerate(cfg.ns)
                n <= C.ndev || continue
                for (w, what) in ((1, :ds), (2, :dp))
                    q = joint_index(cfg, i, what)
                    for p in 0:NCOEF-1
                        G[dev_index(n, w, s, p)] += g[q] * x^p / N
                    end
                    g[q] = 0
                end
            end
        end
        G[C.offsets[j]+1:C.offsets[j]+length(g)] .= g ./ N
    end
    return (sum(r[1] for r in res) / N, sum(r[2] for r in res) / N, sum(r[3] for r in res) / N)
end

function NoteFit.loss(C::CurveProblem, Θ)
    N = length(C.notes)
    ls = zeros(N)
    Threads.@threads :greedy for j in 1:N
        ls[j] = NoteFit.loss(C.notes[j], note_view(C, Θ, j))
    end
    return sum(ls) / N
end

end # module
