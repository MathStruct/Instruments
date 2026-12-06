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
- [`span_levels`](@ref) and [`band_levels`](@ref): energy by time span and by third-octave band.
"""
module Soundboard

using FFTW: rfft, irfft, fft, ifft
using LinearAlgebra: Symmetric, cholesky, tr, I

export fine_shift, frac_shift, mode_refit, span_db, span_levels, third_octaves, band_levels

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

end # module
