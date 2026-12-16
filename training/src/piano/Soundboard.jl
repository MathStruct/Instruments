"""
    Soundboard

T-012: the residual of a recording after the fitted modal model, the material for the
soundboard's radiation response (Piano 06, 12 step 1 item 5). Building blocks only; the
driver is `training/scripts/t012_soundboard.jl`.

- [`fine_shift`](@ref) and [`frac_shift`](@ref): align a rendered note with its recording to a
  fraction of a sample (D3 (a)).
- [`mode_refit`](@ref): the best-case model of a recording (D3 (b)): the same modes (fixed
  frequencies and rates, the same hammer contact), their complex amplitudes refitted by linear
  least squares.
- [`partial_refit`](@ref): the residual's model (D3′): every partial refitted on its own band
  with free frequency, beat rate and decay rates.
- [`fast_refit`](@ref) (T-062): one partial's three components with their rates held and a
  fourth, fast one.
- [`span_levels`](@ref) and [`band_levels`](@ref): energy by time span and by third-octave band;
  [`partial_share`](@ref): how much of a residual lies at the partials' frequencies.
- What 2–6: [`masked_band_levels`](@ref) (the bands between the partials), [`band_envelopes`](@ref)
  and [`envelope_error`](@ref) (the attack measure), [`band_coherence`](@ref) (L/R),
  [`hann_pulse`](@ref) (the contact as the force estimate), [`resonator_bank`](@ref) (the modal
  design) and [`smooth_with_offsets`](@ref) (a response sampled by many keys at unknown levels).
"""
module Soundboard

using FFTW: rfft, irfft, fft, ifft
using LinearAlgebra: Symmetric, cholesky, tr, I
using Random: Xoshiro

export fine_shift, frac_shift, mode_refit, span_db, span_levels, third_octaves, band_levels,
       PartialStart, PartialFit, partial_refit, fast_refit, partial_share, masked_band_levels, band_envelopes, masked_band_envelopes, gap_band_envelopes,
       envelope_error, band_coherence, hann_pulse, resonator_bank, smooth_with_offsets

"""
    fine_shift(x, y; maxlag) -> d

The delay `d` (samples, fractional) by which `y` must be delayed to match `x` best: the peak of
their cross-correlation within ±`maxlag`, refined by a parabola through it and its neighbours.
"""
function fine_shift(x::AbstractVector, y::AbstractVector; maxlag::Integer)
    n = max(length(x), length(y)) + maxlag + 1
    N = nextpow(2, 2n)
    X = fft(vcat(Float64.(x), zeros(N - length(x))))
    Y = fft(vcat(Float64.(y), zeros(N - length(y))))
    r = real(ifft(X .* conj(Y)))                  # r[k+1] = Σ x[t] y[t-k], k mod N
    lag(k) = r[mod(k, N)+1]
    ks = -maxlag:maxlag
    k = ks[argmax([lag(k) for k in ks])]
    abs(k) == maxlag && return Float64(k)
    a, b, c = lag(k - 1), lag(k), lag(k + 1)
    den = a - 2b + c
    return k + (den == 0 ? 0.0 : 0.5 * (a - c) / den)
end

"""
    frac_shift(y, d; pad) -> y delayed by `d` samples (fractional, linear phase via the FFT)

`pad` zeros are added at both ends before the FFT so nothing wraps around (≥ |d|).
"""
function frac_shift(y::AbstractVector, d::Real; pad::Integer = ceil(Int, abs(d)) + 64)
    n = length(y)
    N = nextpow(2, n + 2pad)
    z = zeros(N); z[pad+1:pad+n] .= y
    Z = rfft(z)
    for j in eachindex(Z)
        Z[j] *= cis(-2π * (j - 1) * d / N)
    end
    return irfft(Z, N)[pad+1:pad+n]
end

"""
    mode_refit(x, fs, freqs, rates, t0, L; from = t0, to = length(x), ridge = 1e-9) -> (y, a)

The best-case model of `x` (one channel) with the modes `freqs` (Hz) and `rates` (σ, 1/s) fixed:
each mode is ``\\operatorname{Re}(a\\,p^{n} C(n/L))`` with ``n = t - t_0`` samples after the
strike at the fractional sample `t0` (1-based index of the sample where ``n = 0``),
``p = e^{(-σ + iω)/f_s}`` and ``C`` the contact's Hann rise (T-042; `L` samples, 0 = impulse),
zero before ``t_0``. The complex amplitudes `a` are the least-squares fit to `x[from:to]` (a
relative `ridge` keeps near-equal modes, such as prompt and slow at one frequency, solvable).
Modes at or above `fs/2` are left out (`a = 0`). Returns the model over the whole of `x`.
"""
function mode_refit(x::AbstractVector, fs, freqs::AbstractVector, rates::AbstractVector, t0, L;
                    from::Integer = max(1, floor(Int, t0)), to::Integer = length(x), ridge = 1e-9)
    use = findall(f -> 0 < f < fs / 2, freqs)
    M = length(use)
    a = zeros(ComplexF64, length(freqs))
    M == 0 && return zeros(length(x)), a
    s = [complex(-rates[j], 2π * freqs[j]) / fs for j in use]
    rise(n) = L <= 0 ? (n >= 0 ? 1.0 : 0.0) : (n <= 0 ? 0.0 : n >= L ? 1.0 : n / L - sinpi(2n / L) / (2π))
    function basis!(X, rows)
        for (i, t) in enumerate(rows)
            n = t - t0
            g = n < 0 ? 0.0 : rise(n)
            for (j, sj) in enumerate(s)
                e = g == 0 ? 0.0im : g * exp(sj * n)
                X[i, 2j-1] = real(e); X[i, 2j] = -imag(e)     # Re(a e) = Re a Re e − Im a Im e
            end
        end
        return X
    end
    G = zeros(2M, 2M); b = zeros(2M)
    chunk = 4096
    X = zeros(chunk, 2M)
    for c0 in from:chunk:to
        rows = c0:min(to, c0 + chunk - 1)
        Xv = view(X, 1:length(rows), :)
        basis!(Xv, rows)
        G .+= Xv' * Xv
        b .+= Xv' * view(x, rows)
    end
    λ = ridge * tr(G) / (2M)
    coef = cholesky(Symmetric(G + λ * I)) \ b
    for (j, u) in enumerate(use)
        a[u] = complex(coef[2j-1], coef[2j])
    end
    y = zeros(length(x))
    for c0 in 1:chunk:length(x)
        rows = c0:min(length(x), c0 + chunk - 1)
        Xv = view(X, 1:length(rows), :)
        basis!(Xv, rows)
        y[rows] .= Xv * coef
    end
    return y, a
end

"Energy of `x` over the samples `r` in dB (10 log10 Σx²; −Inf if silent)."
span_db(x, r) = 10log10(sum(abs2, view(x, r)))

"""
    span_levels(x, fs, on, spans) -> [dB]

Energy of `x` in each span `(a, b)` (s after the sample `on`), in dB; spans beyond the end are
cut, an empty one is NaN.
"""
function span_levels(x::AbstractVector, fs, on::Integer, spans)
    map(spans) do (a, b)
        r = on+round(Int, a * fs):min(length(x), on + round(Int, b * fs) - 1)
        isempty(r) ? NaN : span_db(x, r)
    end
end

"Third-octave band centres (Hz, base-2 series about 1 kHz) from `lo` to `hi`."
third_octaves(lo = 25.0, hi = 16000.0) = [1000 * 2.0^(k / 3) for k in -40:40 if lo <= 1000 * 2.0^(k / 3) <= hi]

"""
    band_levels(x, fs, r, centres) -> [dB]

Energy of `x[r]` (Hann window) in each third-octave band (edges at the centres × 2^(±1/6)),
in dB (power spectrum summed over the band's bins).
"""
function band_levels(x::AbstractVector, fs, r::AbstractRange, centres)
    n = length(r)
    w = [sinpi(i / n)^2 for i in 0:n-1]
    P = abs2.(rfft(Float64.(view(x, r)) .* w))
    f = (0:length(P)-1) .* (fs / n)
    map(centres) do fc
        lo, hi = fc * 2^(-1 / 6), fc * 2^(1 / 6)
        sel = findall(v -> lo <= v < hi, f)
        isempty(sel) ? NaN : 10log10(sum(P[sel]) + 1e-300)
    end
end

# ---------------------------------------------------------------------------------------
# D3′: the per-partial free refit

"Start of one partial's fit: frequency (Hz), beat rate (Hz, partner − slow), prompt and slow rates σ (1/s)."
struct PartialStart
    f::Float64
    beat::Float64
    σp::Float64
    σs::Float64
end

"One partial's fit: the parameters as in `PartialStart`, the complex amplitudes of prompt, slow and partner at the strike, and the band's residual energy relative to the band (dB)."
struct PartialFit
    f::Float64
    beat::Float64
    σp::Float64
    σs::Float64
    a::NTuple{3,ComplexF64}
    band_resid_db::Float64
end

function nelder_mead(f, x0, step; iters = 400)
    n = length(x0)
    P = [copy(x0)]
    for i in 1:n
        p = copy(x0); p[i] += step[i]; push!(P, p)
    end
    F = f.(P)
    for _ in 1:iters
        o = sortperm(F); P = P[o]; F = F[o]
        c = sum(P[1:n]) / n
        xr = c + (c - P[end]); fr = f(xr)
        if fr < F[1]
            xe = c + 2(c - P[end]); fe = f(xe)
            fe < fr ? (P[end] = xe; F[end] = fe) : (P[end] = xr; F[end] = fr)
        elseif fr < F[n]
            P[end] = xr; F[end] = fr
        else
            xc = c + 0.5(P[end] - c); fc = f(xc)
            if fc < F[end]
                P[end] = xc; F[end] = fc
            else
                for i in 2:n+1
                    P[i] = P[1] + 0.5(P[i] - P[1]); F[i] = f(P[i])
                end
            end
        end
    end
    return P[argmin(F)]
end

const RESTARTS = (1.0, 0.5, 0.3, 0.1, 0.05, 0.03, 0.01)
const BEAT_STARTS = (1.0, 0.5, 0.75, 1.33, 2.0)   # the beat's basin is narrow (T-036): a few starts

# the bounds of D3′, relative to the partial's original start `c`: frequency within `maxdf`, beat
# within `maxdf` plus the start's, both rates within `ratefactor` of the start's, prompt the faster
inbounds(q, c, maxdf, k) = abs(q[1] - c[1]) <= maxdf && abs(q[2]) <= maxdf + abs(c[2]) &&
    c[3] / k <= q[3] <= k * c[3] + 0.5 && c[4] / k <= q[4] <= k * c[4] + 0.2 && q[3] >= q[4]

# Nelder–Mead restarted from the best point with shrinking steps; the prompt is the faster
# component (σp ≥ σs ≥ 0) and the frequency within `maxdf` of the start; from each start in `beats` (× the start's beat), the best kept
function fit_partial(p0, z, ks, M, fs, τ0, gL; beats, maxdf, centre = p0, ratefactor = 3.0)
    bestp = p0; bestv = Inf
    for bf in beats
        p = [p0[1], bf * p0[2], p0[3], p0[4]]
        v = Inf
        for scale in RESTARTS
            corrs = corrs_at(p, ks, M, fs, gL)
            obj(q) = !inbounds(q, centre, maxdf, ratefactor) ? Inf : first(solve(columns(q, ks, M, fs, τ0, corrs), z))
            step = scale .* [0.2, 0.2 * abs(p[2]) + 0.02, 0.3p[3] + 0.2, 0.3p[4] + 0.1]
            p = nelder_mead(obj, p, step)
            vn = obj(p)
            scale < 0.1 && vn > 0.999v && (v = min(v, vn); break)
            v = min(v, vn)
        end
        v < bestv && (bestv = v; bestp = p)
    end
    return bestp
end

# DFT, at the bins `ks` (0-based) of an `M`-sample segment, of `g[n] e^{s (τ0 + n/fs)}` (n = 0 … M−1) with
# `g` the contact rise (1 from sample `length(gL)` on): the geometric series plus the rise's correction
# `corr` (Σ_{n<nL} (g_n − 1) q^n, computed by `risecorr` near the current `s`; it changes little)
function expdft(s, ks, M, fs, τ0, corr)
    out = Vector{ComplexF64}(undef, length(ks))
    qM = exp(s * M / fs)                      # (q^M with e^{-i2πk} = 1)
    for (i, k) in enumerate(ks)
        q = exp(s / fs - 2π * im * k / M)
        out[i] = exp(s * τ0) * ((1 - qM) / (1 - q) + corr[i])
    end
    return out
end

risecorr(s, ks, M, fs, gL) = [sum((gL[n+1] - 1) * exp((s / fs - 2π * im * k / M) * n) for n in 0:length(gL)-1; init = 0.0im)
                              for k in ks]

# the real signal Re(c e^{st}) of each component at the bins: columns for Re c and Im c
function columns(p, ks, M, fs, τ0, corrs)
    f, b, σp, σs = p
    ss = (complex(-σp, 2π * f), complex(-σs, 2π * f), complex(-σs, 2π * (f + b)))
    A = Matrix{ComplexF64}(undef, length(ks), 6)
    for j in 1:3
        U = expdft(ss[j], ks, M, fs, τ0, corrs[j][1])
        V = expdft(conj(ss[j]), ks, M, fs, τ0, corrs[j][2])
        A[:, 2j-1] .= (U .+ V) ./ 2           # Re c
        A[:, 2j] .= im .* (U .- V) ./ 2       # Im c
    end
    return A
end

function corrs_at(p, ks, M, fs, gL)
    f, b, σp, σs = p
    ss = (complex(-σp, 2π * f), complex(-σs, 2π * f), complex(-σs, 2π * (f + b)))
    return [(risecorr(s, ks, M, fs, gL), risecorr(conj(s), ks, M, fs, gL)) for s in ss]
end

function solve(A, z; ridge = 1e-10)
    R = vcat(real(A), imag(A)); y = vcat(real(z), imag(z))
    G = R' * R
    c = (G + ridge * tr(G) / size(G, 1) * I) \ (R' * y)
    return sum(abs2, y - R * c), c
end

"""
    partial_refit(x, fs, t0, L, starts; halfwidth, sweeps = 2) -> (y, fits)

The residual's model of one channel `x` (D3′). Every partial in `starts` is the model's three
components (prompt at ``f`` with ``σ_p``, slow at ``f`` with ``σ_s``, partner at ``f + b`` with
``σ_s``), each rising with the contact's Hann rise over `L` samples from the strike at the
fractional sample `t0`. Each is fitted to the recording's DFT (from the strike to the end of
`x`) on the bins within ``f ±`` `halfwidth` Hz, with free ``f``, ``b``, ``σ_p``, ``σ_s``: the
model's DFT is exact (the damped sinusoids' geometric series, cut at the same window), so the
window's leakage is in both. Variable projection: amplitudes by least squares, the four
parameters by Nelder–Mead from the start, restarted from the best point with shrinking steps, from a few beat starts in the first sweep (`BEAT_STARTS`); the prompt is kept the faster component. In the second
and later `sweeps` the fitted contributions of the `neighbours` partials on each side (in the
order of `starts`) are subtracted from the band first. The frequency stays within
`maxdev_cents` (at least 0.5 Hz, at most `halfwidth`/2: it stays inside its bins) of its start, the beat within as much plus the start's, and
both rates within `ratefactor` of the start's (+0.5 and +0.2 1/s of slack), all relative to the
original start in every sweep: so a partial cannot wander onto a soundboard resonance in its
band, nor take up the fast ring and knock after the strike.
Partials whose band reaches `fs/2` are skipped. Returns the sum of the fitted partials over the
whole of `x` (zero before the strike) and one `PartialFit` per fitted partial.
"""
function partial_refit(x::AbstractVector, fs, t0, L, starts::AbstractVector{PartialStart}; halfwidth, sweeps = 2,
                       maxdev_cents = 10.0, neighbours = 3, ratefactor = 3.0)
    n0 = ceil(Int, t0)
    seg = Float64.(x[n0:end]); M = length(seg)
    τ0 = (n0 - t0) / fs                                  # the first sample's time after the strike
    X = fft(seg)
    rise(t) = L <= 0 ? 1.0 : (u = t * fs / L; u >= 1 ? 1.0 : u - sinpi(2u) / (2π))
    nL = L <= 0 ? 0 : clamp(ceil(Int, L - τ0 * fs) + 1, 0, M)
    gL = [rise(τ0 + n / fs) for n in 0:nL-1]
    use = [st for st in starts if st.f + halfwidth < fs / 2]
    bins = [collect(max(1, ceil(Int, (st.f - halfwidth) * M / fs)):floor(Int, (st.f + halfwidth) * M / fs)) for st in use]
    P = [[st.f, st.beat, st.σp, st.σs] for st in use]
    C = [zeros(6) for _ in use]
    E = zeros(length(use)); Z = zeros(length(use))
    for sweep in 1:sweeps
        # the other partials' contributions in each band, from the previous sweep
        others = [zeros(ComplexF64, length(bins[j])) for j in eachindex(use)]
        if sweep > 1
            Threads.@threads for j in eachindex(use)
                for i in max(1, j - neighbours):min(length(use), j + neighbours)
                i == j && continue
                others[j] .+= columns(P[i], bins[j], M, fs, τ0, corrs_at(P[i], bins[j], M, fs, gL)) * C[i]
                end
            end
        end
        Pn = similar(P); Cn = similar(C)
        Threads.@threads for j in eachindex(use)
            ks = bins[j]
            z = X[ks .+ 1] .- others[j]
            # within half the bins' span, or a partial could leave its bins and fit their leakage
            maxdf = min(max(0.5, use[j].f * (exp2(maxdev_cents / 1200) - 1)), halfwidth / 2)
            p = fit_partial(P[j], z, ks, M, fs, τ0, gL; beats = sweep == 1 ? BEAT_STARTS : (1.0,), maxdf,
                            centre = [use[j].f, use[j].beat, use[j].σp, use[j].σs], ratefactor)
            e, c = solve(columns(p, ks, M, fs, τ0, corrs_at(p, ks, M, fs, gL)), z)
            Pn[j] = p; Cn[j] = c; E[j] = e; Z[j] = sum(abs2, z)
        end
        P, C = Pn, Cn
    end
    y = zeros(length(x))
    tf = τ0 .+ (0:M-1) ./ fs
    gf = [n < nL ? gL[n+1] : 1.0 for n in 0:M-1]
    fits = PartialFit[]
    for (j, p) in enumerate(P)
        f, b, σp, σs = p
        ss = (complex(-σp, 2π * f), complex(-σs, 2π * f), complex(-σs, 2π * (f + b)))
        a = ntuple(k -> complex(C[j][2k-1], C[j][2k]), 3)
        for k in 1:3
            y[n0:end] .+= real.(a[k] .* gf .* exp.(ss[k] .* tf))
        end
        push!(fits, PartialFit(f, b, σp, σs, a, 10log10(E[j] / Z[j])))
    end
    return y, fits
end

# columns (Re c, Im c) of components with the complex rates `ss` at the bins, as `columns`; the
# contact rise's corrections `corrs` (one pair per rate) at the rates themselves unless given
corrs_s(ss, ks, M, fs, gL) = [(risecorr(s, ks, M, fs, gL), risecorr(conj(s), ks, M, fs, gL)) for s in ss]
function columns_s(ss, ks, M, fs, τ0, gL; corrs = corrs_s(ss, ks, M, fs, gL))
    A = Matrix{ComplexF64}(undef, length(ks), 2length(ss))
    for (j, s) in enumerate(ss)
        U = expdft(s, ks, M, fs, τ0, corrs[j][1])
        V = expdft(conj(s), ks, M, fs, τ0, corrs[j][2])
        A[:, 2j-1] .= (U .+ V) ./ 2
        A[:, 2j] .= im .* (U .- V) ./ 2
    end
    return A
end

"""
    fast_refit(x, fs, t0, L, f, b, σp, σs; halfwidth, σf = nothing, σf_max = 80.0, maxdf = 0.0, beat_free = true, ridge = 1e-4)
        -> (; f, beat, σf, a, resid_db, resid3_db)

One partial of `x` (T-062) as four components rising with the contact's Hann rise over `L`
samples from the strike at the fractional sample `t0`: prompt at `f` with `σp`, slow at `f`
with `σs`, partner at `f + b` with `σs`, and **fast** at `f` with `σf`. Fitted, as
[`partial_refit`](@ref), to the DFT of `x` from the strike on the bins within `f ±`
`halfwidth`, with `σp`, `σs` held: the four complex amplitudes `a` (at the strike) by least
squares; `σf`, unless given, by a search in log σ from just above the prompt's rate
(`1.2σp + 0.3`) to `σf_max`; with `maxdf > 0` also the frequency (within `maxdf` Hz of `f`)
and, with `beat_free`, the beat (within `maxdf` plus `|b|`), by Nelder–Mead from the start (a partial's frequency
must be right to a fraction of a hertz over seconds, closer than a smooth tuning curve puts
it). `resid_db` and `resid3_db`: the band's residual relative to the band (dB) with the four
components and with the best three alone (the same search without the fast one). The amplitudes'
least squares carry a relative `ridge` (of the columns' mean energy): with the beat free, the
partner can come close to the slow component, and without it the two then cancel at huge
amplitudes, which no smoothed table reproduces. Held (`beat_free = false`), the beat stays the
one a table renders: the amplitudes of slow and partner are only right for their own beat.
"""
function fast_refit(x::AbstractVector, fs, t0, L, f, b, σp, σs; halfwidth, σf = nothing,
                    σf_max = 80.0, maxdf = 0.0, beat_free = true, ridge = 1e-4, refine_iters = 200)
    n0 = ceil(Int, t0)
    seg = Float64.(x[n0:end]); M = length(seg)
    τ0 = (n0 - t0) / fs
    rise(t) = L <= 0 ? 1.0 : (u = t * fs / L; u >= 1 ? 1.0 : u - sinpi(2u) / (2π))
    nL = L <= 0 ? 0 : clamp(ceil(Int, L - τ0 * fs) + 1, 0, M)
    gL = [rise(τ0 + n / fs) for n in 0:nL-1]
    ks = collect(max(1, ceil(Int, (f - halfwidth) * M / fs)):floor(Int, (f + halfwidth) * M / fs))
    X = fft(seg); z = X[ks .+ 1]; Z = sum(abs2, z)
    lo, hi = log(1.2σp + 0.3), log(σf_max)
    rates(ff, bb, ℓs) = (complex(-σp, 2π * ff), complex(-σs, 2π * ff), complex(-σs, 2π * (ff + bb)),
                         (complex(-exp(ℓ), 2π * ff) for ℓ in ℓs)...)
    cols(ff, bb, ℓs; corrs = corrs_s(rates(ff, bb, ℓs), ks, M, fs, gL)) = columns_s(rates(ff, bb, ℓs), ks, M, fs, τ0, gL; corrs)
    ok(ff, bb) = abs(ff - f) <= maxdf && (!beat_free || abs(bb) <= maxdf + abs(b))
    hold(bb) = beat_free ? bb : b
    err(ff, bb, ℓs; kw...) = !ok(ff, bb) || any(ℓ -> !(lo <= ℓ <= hi), ℓs) ? Inf : first(solve(cols(ff, hold(bb), ℓs; kw...), z; ridge))
    # Nelder–Mead over (f, b[, ℓ]) restarted with shrinking steps; the rise's corrections (slow to
    # compute, and changing little) held at each restart's start, as in `fit_partial`
    function polish(p, nℓ)
        par(q) = (q[1], q[2], Tuple(q[3:2+nℓ]))
        step0 = [0.3maxdf, beat_free ? 0.2abs(p[2]) + 0.3maxdf : 0.0, 0.3][1:length(p)]   # a zero step holds the beat
        v = err(par(p)...)
        for scale in (1.0, 0.3, 0.1, 0.03)
            cr = corrs_s(rates(par(p)...), ks, M, fs, gL)
            p = nelder_mead(q -> err(par(q)...; corrs = cr), p, scale .* step0; iters = refine_iters)
            vn = err(par(p)...); vn > 0.9999v && scale < 0.3 && break
            v = min(v, vn)
        end
        return p
    end
    free = maxdf > 0
    # the best three components alone
    f3, b3 = free ? Tuple(polish([f, b], 0)) : (f, b)
    e3 = err(f3, b3, ())
    ff, bb = f3, b3
    if σf === nothing
        grid = range(lo, hi; length = 25)
        cr3 = corrs_s(rates(ff, bb, ()), ks, M, fs, gL)
        ℓ = grid[argmin([err(ff, bb, (g,); corrs = vcat(cr3, corrs_s((complex(-exp(g), 2π * ff),), ks, M, fs, gL))) for g in grid])]
        if free
            ff, bb, ℓ = polish([ff, bb, ℓ], 1)
        else
            j = findfirst(==(ℓ), grid)
            a_, c_ = grid[max(1, j - 1)], grid[min(end, j + 1)]
            φ = (sqrt(5) - 1) / 2                        # golden section on the bracket
            p, q = c_ - φ * (c_ - a_), a_ + φ * (c_ - a_); fp, fq = err(ff, bb, (p,)), err(ff, bb, (q,))
            for _ in 1:40
                if fp < fq
                    c_, q, fq = q, p, fp; p = c_ - φ * (c_ - a_); fp = err(ff, bb, (p,))
                else
                    a_, p, fp = p, q, fq; q = a_ + φ * (c_ - a_); fq = err(ff, bb, (q,))
                end
            end
            ℓ = fp < fq ? p : q
        end
        σf = exp(ℓ)
    elseif free
        ℓf = log(σf)
        cr = corrs_s(rates(ff, bb, (ℓf,)), ks, M, fs, gL)
        ff, bb = Tuple(nelder_mead(q -> err(q[1], q[2], (ℓf,); corrs = cr), [ff, bb],
                                  [0.1maxdf, beat_free ? 0.1maxdf : 0.0]; iters = refine_iters))
    end
    bb = hold(bb)
    e, c = solve(cols(ff, bb, (log(σf),)), z; ridge)
    a = ntuple(k -> complex(c[2k-1], c[2k]), 4)
    return (; f = ff, beat = bb, σf = Float64(σf), a, resid_db = 10log10(e / Z), resid3_db = 10log10(e3 / Z))
end

"""
    partial_share(r, fs, rng, freqs; halfwidth) -> fraction

The share of the energy of `r[rng]` (Hann window) within ±`halfwidth` Hz of the frequencies
`freqs`: near 1, a residual is leftovers of the partials (fit error); near the bands' share of
the spectrum, it is spread like noise.
"""
function partial_share(r::AbstractVector, fs, rng::AbstractRange, freqs; halfwidth)
    n = length(rng)
    w = [sinpi(i / n)^2 for i in 0:n-1]
    P = abs2.(rfft(Float64.(view(r, rng)) .* w))
    f = (0:length(P)-1) .* (fs / n)
    near = [any(abs(v - q) <= halfwidth for q in freqs) for v in f]
    return sum(P[near]) / sum(P)
end

# ---------------------------------------------------------------------------------------
# What 2–6

hann(n) = [sinpi(i / n)^2 for i in 0:n-1]

"""
    masked_band_levels(x, fs, r, centres, freqs; halfwidth, minshare = 0.2) -> [dB]

As `band_levels`, but only from the bins farther than `halfwidth` Hz from every frequency in
`freqs`: the band's mean power there times its number of bins, so the level is that of a band
filled the way its gaps between the partials are. NaN where fewer than `minshare` of a band's
bins (or fewer than 3) are left.
"""
function masked_band_levels(x::AbstractVector, fs, r::AbstractRange, centres, freqs; halfwidth, minshare = 0.2)
    n = length(r)
    P = abs2.(rfft(Float64.(view(x, r)) .* hann(n)))
    f = (0:length(P)-1) .* (fs / n)
    fq = sort(collect(Float64, freqs))
    free = map(f) do v
        i = searchsortedfirst(fq, v)
        d = min(i <= length(fq) ? fq[i] - v : Inf, i > 1 ? v - fq[i-1] : Inf)
        d > halfwidth
    end
    map(centres) do fc
        lo, hi = fc * 2^(-1 / 6), fc * 2^(1 / 6)
        sel = findall(v -> lo <= v < hi, f)
        keep = filter(i -> free[i], sel)
        (length(keep) < 3 || length(keep) < minshare * length(sel)) && return NaN
        10log10(sum(P[keep]) / length(keep) * length(sel) + 1e-300)
    end
end

"""
    band_envelopes(x, fs, start, nframes, centres; hop, win) -> Matrix (bands × frames), energy

Third-octave band energies of `x` in Hann frames of `win` samples, the `j`-th starting at
`start + (j-1)·hop − win÷2` (centred on `start + (j−1)·hop`); samples outside `x` count as zero.
"""
function band_envelopes(x::AbstractVector, fs, start::Integer, nframes::Integer, centres; hop::Integer, win::Integer)
    w = hann(win)
    f = (0:win÷2) .* (fs / win)
    sel = [findall(v -> fc * 2^(-1 / 6) <= v < fc * 2^(1 / 6), f) for fc in centres]
    E = zeros(length(centres), nframes)
    seg = zeros(win)
    for j in 1:nframes
        a = start + (j - 1) * hop - win ÷ 2
        for i in 1:win
            t = a + i - 1
            seg[i] = 1 <= t <= length(x) ? w[i] * x[t] : 0.0
        end
        P = abs2.(rfft(seg))
        for (b, s) in enumerate(sel)
            E[b, j] = isempty(s) ? NaN : sum(P[s])
        end
    end
    return E
end

"""
    masked_band_envelopes(x, fs, start, nframes, centres, freqs; hop, win, halfwidth, minshare = 0.2)
        -> Matrix (bands × frames), energy

As [`band_envelopes`](@ref), but each band's energy from its bins farther than `halfwidth` Hz
from every frequency in `freqs` (their mean power times the band's number of bins, as
[`masked_band_levels`](@ref)); where fewer than `minshare` of a band's bins (or fewer than 3)
are left, the band's full energy (T-063: the residual's noise between the partials, and where
the partials leave no gaps, all of it).
"""
function masked_band_envelopes(x::AbstractVector, fs, start::Integer, nframes::Integer, centres, freqs; hop::Integer,
                               win::Integer, halfwidth, minshare = 0.2)
    w = hann(win)
    f = (0:win÷2) .* (fs / win)
    fq = sort(collect(Float64, freqs))
    free = map(f) do v
        i = searchsortedfirst(fq, v)
        min(i <= length(fq) ? fq[i] - v : Inf, i > 1 ? v - fq[i-1] : Inf) > halfwidth
    end
    sel = [findall(v -> fc * 2^(-1 / 6) <= v < fc * 2^(1 / 6), f) for fc in centres]
    keep = [filter(i -> free[i], s_) for s_ in sel]
    use = [length(k) >= 3 && length(k) >= minshare * length(s_) for (k, s_) in zip(keep, sel)]
    E = zeros(length(centres), nframes)
    seg = zeros(win)
    for j in 1:nframes
        a = start + (j - 1) * hop - win ÷ 2
        for i in 1:win
            t = a + i - 1
            seg[i] = 1 <= t <= length(x) ? w[i] * x[t] : 0.0
        end
        P = abs2.(rfft(seg))
        for b in eachindex(sel)
            E[b, j] = isempty(sel[b]) ? NaN : use[b] ? sum(P[keep[b]]) / length(keep[b]) * length(sel[b]) : sum(P[sel[b]])
        end
    end
    return E
end

"""
    gap_band_envelopes(x, fs, start, nframes, centres, freqs; hop, win, w = hann(win), halfwidth = 2fs / win,
                       minshare = 0.5, minbins = 4, q = 0.25) -> Matrix (bands × frames), energy

The energy of the *noise* in third-octave bands when `x` also holds lines, in frames as
[`band_envelopes`](@ref)'s, windowed by `w`. From the bins farther than `halfwidth` Hz (the main
lobe) from every frequency in `freqs`: the `q`-quantile of their power turned into the mean of
noise bins ([`quantile_mean_ratio`](@ref)), times the band's number of bins. A band with too few
bins for that but none near `freqs`: all of its energy. Lines in the gaps (phantom partials, partials not in `freqs`)
raise the mean of the gaps but hardly their lower quantile.

A band whose gaps this frame length does not resolve (fewer than `minbins` bins or `minshare` of
the band left) is NaN, never its full energy: what cannot be told from the partials is not noise
(T-108; [`masked_band_envelopes`](@ref) counts it, which made the bass strings' misfit a hiss).
"""
function gap_band_envelopes(x::AbstractVector, fs, start::Integer, nframes::Integer, centres, freqs; hop::Integer,
                            win::Integer, w = hann(win), halfwidth = 2fs / win, minshare = 0.5, minbins::Integer = 4, q = 0.25)
    f = (0:win÷2) .* (fs / win)
    fq = sort(collect(Float64, freqs))
    free = map(f) do v
        i = searchsortedfirst(fq, v)
        min(i <= length(fq) ? fq[i] - v : Inf, i > 1 ? v - fq[i-1] : Inf) > halfwidth
    end
    sel = [findall(v -> fc * 2^(-1 / 6) <= v < fc * 2^(1 / 6), f) for fc in centres]
    keep = [filter(i -> free[i], s) for s in sel]
    use = [length(k) >= minbins && length(k) >= minshare * length(s) for (k, s) in zip(keep, sel)]
    rank = [clamp(ceil(Int, q * length(k)), 1, max(length(k), 1)) for k in keep]
    ratio = [use[b] ? quantile_mean_ratio(keep[b], rank[b], w) : NaN for b in eachindex(sel)]
    E = fill(NaN, length(centres), nframes)
    seg = zeros(win)
    for j in 1:nframes
        a = start + (j - 1) * hop - win ÷ 2
        for i in 1:win
            t = a + i - 1
            seg[i] = 1 <= t <= length(x) ? w[i] * x[t] : 0.0
        end
        P = abs2.(rfft(seg))
        for b in eachindex(sel)
            if use[b]
                E[b, j] = partialsort!(P[keep[b]], rank[b]) / ratio[b] * length(sel[b])
            elseif !isempty(sel[b]) && length(keep[b]) == length(sel[b])
                E[b, j] = sum(view(P, sel[b]))
            end
        end
    end
    return E
end

"""
    quantile_mean_ratio(bins, r, w; draws = 4000) -> ratio

The expected `r`-th smallest power of white noise in the DFT `bins` of a frame windowed by `w`,
relative to a bin's mean power. A window correlates neighbouring bins (a bin is the window's DFT
coefficients times independent ones), which matters for few bins: those are drawn (fixed seed).
From 200 bins on, that of independent exponential values, ``\\sum_{i=n-r+1}^{n} 1/i``.
"""
function quantile_mean_ratio(bins::AbstractVector{<:Integer}, r::Integer, w; draws = 4000)
    n = length(bins)
    n >= 200 && return sum(1 / i for i in n-r+1:n)
    m = 4                                             # Hann: 1 coefficient to each side, Blackman–Harris 3
    L = length(w)
    c = [sum(w[i] * cispi(-2 * d * (i - 1) / L) for i in 1:L) / L for d in -m:m]
    lo = first(bins); span = last(bins) - lo + 1
    rng = Xoshiro(n)
    total = 0.0
    P = zeros(n)
    for _ in 1:draws
        z = randn(rng, ComplexF64, span + 2m)
        for (i, b) in enumerate(bins)
            P[i] = abs2(sum(c[d] * z[b-lo+d] for d in eachindex(c)))
        end
        total += partialsort!(P, r)
    end
    return total / draws / sum(abs2, c)
end

"""
    envelope_error(Eref, Emod; range_db = 50, weighted = true) -> dB

The attack measure of What 6: the mean of |10 log10(Emod/Eref)| over the band-frame cells of
`Eref` (the recording) within `range_db` of its loudest cell (bands × frames from
`band_envelopes`), weighted by their energy or (`weighted = false`) all alike, which counts the
quiet bands between and above the partials as much as the loud ones. Both are floored at
`range_db` below that loudest cell, so a band the model leaves empty costs at most `range_db`.
Cells where either is NaN are left out.
"""
function envelope_error(Eref::AbstractMatrix, Emod::AbstractMatrix; range_db = 50, weighted = true)
    m = maximum(filter(isfinite, Eref))
    num = 0.0; den = 0.0
    for i in eachindex(Eref)
        a, b = Eref[i], Emod[i]
        fl = m * 10^(-range_db / 10)
        (isfinite(a) && isfinite(b) && a >= fl) || continue
        b = max(b, fl)
        w = weighted ? a : 1.0
        num += w * abs(10log10(b / a)); den += w
    end
    return num / den
end

"""
    band_coherence(l, r, fs, rng, centres; maxlag) -> (coh, delay)

How alike two channels are, band by band, over `l[rng]`, `r[rng]` (Hann window): the
frequency-averaged coherence |Σ L R̄|² / (Σ|L|² Σ|R|²) over each third-octave band's bins,
after `r` is advanced by the delay (samples, within ±`maxlag`) that maximises their
cross-correlation over the span. 1: one channel is the other filtered by a response smooth
across the band (one source, a direct path or a few board modes); near 1/(number of bins):
unrelated (a diffuse room, noise). Bins within `halfwidth` Hz of `freqs` are left out (the
partials, in a tail).
"""
function band_coherence(l::AbstractVector, r::AbstractVector, fs, rng::AbstractRange, centres; maxlag::Integer,
                        freqs = Float64[], halfwidth = 0.0)
    n = length(rng)
    w = hann(n)
    a = Float64.(view(l, rng)); b = Float64.(view(r, rng))
    d = fine_shift(a, b; maxlag)                     # b delayed by d matches a
    L = rfft(a .* w); R = rfft(b .* w)
    f = (0:length(L)-1) .* (fs / n)
    R .*= cis.(-2π .* f .* d ./ fs)                   # delay b by d
    coh = map(centres) do fc
        sel = findall(v -> fc * 2^(-1 / 6) <= v < fc * 2^(1 / 6) && all(q -> abs(v - q) > halfwidth, freqs), f)
        length(sel) < 2 && return NaN
        abs2(sum(L[sel] .* conj.(R[sel]))) / (sum(abs2, L[sel]) * sum(abs2, R[sel]))
    end
    return coh, d
end

"""
    hann_pulse(L) -> force samples

The contact force T-042's rise implies (its derivative): a Hann pulse over `L` samples (≥ 1,
rounded up), normalised to unit sum, so its spectrum is 1 at 0 Hz.
"""
function hann_pulse(L::Real)
    n = max(1, ceil(Int, L))
    p = [sinpi((i + 0.5) / n)^2 for i in 0:n-1]
    return p ./ sum(p)
end

"""
    resonator_bank(f, σ, g, φ, n, fs; drive = [1.0]) -> output samples

`n` samples of a bank of decaying resonators (frequency `f` Hz, rate `σ` 1/s, amplitude `g`,
phase `φ`): impulse response Σ g e^{−σt} cos(2πft + φ), convolved with `drive`.
"""
function resonator_bank(f, σ, g, φ, n::Integer, fs; drive = [1.0])
    t = (0:n-1) ./ fs
    h = zeros(n)
    for m in eachindex(f)
        @. h += g[m] * exp(-σ[m] * t) * cos(2π * f[m] * t + φ[m])
    end
    length(drive) == 1 && return drive[1] .* h
    N = nextpow(2, n + length(drive))
    y = irfft(rfft(vcat(h, zeros(N - n))) .* rfft(vcat(Float64.(drive), zeros(N - length(drive)))), N)
    return y[1:n]
end

"""
    smooth_with_offsets(x, y, group, knots; λ = 1.0) -> (s, offsets)

A response seen through many sources of unknown level: `y[i] ≈ s(x[i]) + offsets[group[i]]`,
`s` piecewise linear on `knots` (sorted; held constant outside), one offset per group (groups
1…G, the first fixed at 0), least squares with a second-difference penalty `λ` on `s`. Returns
the knot values and the offsets.
"""
function smooth_with_offsets(x::AbstractVector, y::AbstractVector, group::AbstractVector{<:Integer}, knots::AbstractVector; λ = 1.0)
    K = length(knots); G = maximum(group)
    A = zeros(length(x) + max(K - 2, 0), K + G - 1)
    rhs = zeros(size(A, 1))
    for i in eachindex(x)
        u = clamp(x[i], knots[1], knots[end])
        j = clamp(searchsortedlast(knots, u), 1, K - 1)
        t = (u - knots[j]) / (knots[j+1] - knots[j])
        A[i, j] += 1 - t; A[i, j+1] += t
        group[i] > 1 && (A[i, K+group[i]-1] = 1.0)
        rhs[i] = y[i]
    end
    for j in 1:K-2
        r = length(x) + j
        A[r, j] = λ; A[r, j+1] = -2λ; A[r, j+2] = λ
    end
    c = A \ rhs
    return c[1:K], vcat(0.0, c[K+1:end])
end

end # module
