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
- [`span_levels`](@ref) and [`band_levels`](@ref): energy by time span and by third-octave band;
  [`partial_share`](@ref): how much of a residual lies at the partials' frequencies.
"""
module Soundboard

using FFTW: rfft, irfft, fft, ifft
using LinearAlgebra: Symmetric, cholesky, tr, I

export fine_shift, frac_shift, mode_refit, span_db, span_levels, third_octaves, band_levels,
       PartialStart, PartialFit, partial_refit, partial_share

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

function solve(A, z)
    R = vcat(real(A), imag(A)); y = vcat(real(z), imag(z))
    G = R' * R
    c = (G + 1e-10 * tr(G) / 6 * I) \ (R' * y)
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

end # module
