"""
    Attack

T-063: the parametric attack, the knock and ring after a strike (T-012 What 2) as noise in
third-octave bands whose power follows a fitted envelope. The engine in Rust plays the same
definition; everything here is the reference for it.

- **Noise:** one xorshift32 generator per channel and band ([`xorshift32`](@ref), seeds
  [`noise_seed`](@ref)), mapped to a uniform value of unit variance ([`noise_value`](@ref)).
- **Bands:** two identical RBJ band-pass sections (constant 0 dB peak, ``Q`` =
  [`ATTACK_Q`](@ref)) per band, in transposed direct form II, `Float64`; the output scaled to
  unit power for unit-variance input ([`band_filter`](@ref)). Bands whose upper edge is at or
  above 0.45 of the rate are left out.
- **Envelope:** per note, channel and band a power `a(t)` on a uniform time grid from the strike
  (linear in power between its points, zero from the last point on); a band's gain is
  ``\\sqrt{\\sum_\\text{notes} a(t)}``, applied after the filter.
- **Fit:** [`band_kernel`](@ref) and [`fit_band_power`](@ref): the grid powers whose expected band
  energies in the analysis frames match a target (multiplicative updates).
"""
module Attack

using FFTW: rfft, fft, ifft

export ATTACK_Q, xorshift32, noise_value, noise_seed, BandFilter, band_filter, band_active, filter_step!,
       band_response2, frame_weights, band_kernel, fit_band_power, expected_energy

"Third-octave quality factor: ``\\sqrt{2^{1/3}}/(2^{1/3} - 1)``."
const ATTACK_Q = sqrt(2^(1 / 3)) / (2^(1 / 3) - 1)

"One step of xorshift32 (13, 17, 5)."
@inline function xorshift32(x::UInt32)
    x ⊻= x << 13
    x ⊻= x >> 17
    x ⊻= x << 5
    return x
end

"A generator state as a uniform value of unit variance: ``(2x/2^{32} - 1)\\sqrt 3``."
@inline noise_value(x::UInt32) = (2 * Float64(x) / 4294967296.0 - 1) * sqrt(3.0)

"The seed of channel `c` and band `b` (1-based): never zero."
noise_seed(c::Integer, b::Integer) = UInt32(mod(0x9E3779B9 * UInt64(64 * (c - 1) + b) + 0x7F4A7C15, 2^32)) | 0x00000001

"Two identical biquad sections and the output scale to unit power."
struct BandFilter
    b0::Float64; b2::Float64; a1::Float64; a2::Float64   # b1 = 0, b2 = −b0
    scale::Float64
end

"Is band `fc` played at rate `fs` (its upper edge below 0.45 `fs`)."
band_active(fc, fs) = fc * 2^(1 / 6) < 0.45fs

"""
    band_filter(fc, fs; q = ATTACK_Q) -> BandFilter

The RBJ band-pass (constant 0 dB peak) at `fc`, two sections in series; `scale` makes its output
unit power for unit-variance white input (the impulse response's energy, summed until the last
`fs ÷ 10` samples add less than 1e-15 of it, at most 20 s).
"""
function band_filter(fc, fs; q = ATTACK_Q)
    w = 2π * fc / fs
    α = sin(w) / (2q)
    a0 = 1 + α
    f = BandFilter(α / a0, -α / a0, -2cos(w) / a0, (1 - α) / a0, 1.0)
    st = zeros(4)
    e = 0.0; chunk = 0.0
    n = 0; blk = max(1, round(Int, fs) ÷ 10)
    x = 1.0
    while n < 20fs
        y = filter_step!(st, f, x)
        x = 0.0
        e += y * y; chunk += y * y
        n += 1
        if n % blk == 0
            chunk < 1e-15 * e && break
            chunk = 0.0
        end
    end
    return BandFilter(f.b0, f.b2, f.a1, f.a2, 1 / sqrt(e))
end

"One sample through both sections (transposed direct form II, state `st` = [s1, s2, t1, t2]); unscaled."
@inline function filter_step!(st, f::BandFilter, x)
    y = f.b0 * x + st[1]
    st[1] = -f.a1 * y + st[2]
    st[2] = f.b2 * x - f.a2 * y
    z = f.b0 * y + st[3]
    st[3] = -f.a1 * z + st[4]
    st[4] = f.b2 * y - f.a2 * z
    return z
end

"``|H(e^{iω})|^2`` of the scaled filter at frequency `f` (Hz)."
function band_response2(fl::BandFilter, f, fs)
    z = cis(-2π * f / fs)
    h = fl.b0 * (1 - z^2) / (1 + fl.a1 * z + fl.a2 * z^2)
    return fl.scale^2 * abs2(h)^2
end

"""
    frame_weights(nframes, hop, win, step, npoints, fs) -> W [frames, points]

How much each grid point's power reaches each analysis frame: frame `j` a Hann window of `win`
samples centred on sample `(j-1)·hop` after the strike (as `band_envelopes` from the strike),
``W_{jm} = \\sum_n w^2(n - c_j)\\,φ_m(n/f_s)`` over samples ``n ≥ 0`` with ``φ_m`` the hat
function of grid point `m` (spacing `step` s).
"""
function frame_weights(nframes, hop, win, step, npoints, fs)
    w = [0.5 - 0.5cospi(2(i - 1) / win) for i in 1:win]       # as Soundboard.hann
    W = zeros(nframes, npoints)
    for j in 1:nframes, i in 1:win
        n = (j - 1) * hop - win ÷ 2 + i - 1
        n < 0 && continue
        u = n / fs / step
        m = floor(Int, u); r = u - m
        m + 1 <= npoints && (W[j, m+1] += w[i]^2 * (1 - r))
        m + 2 <= npoints && (W[j, m+2] += w[i]^2 * r)
    end
    return W
end

"""
    band_kernel(filters, centres, win, fs; oversample = 8) -> Q [filters, bands]

The expected energy in analysis band `b` (the rfft bins of a Hann frame of `win` samples from
``f_b 2^{-1/6}`` up to ``f_b 2^{1/6}``) per unit of power of filter `i`'s output and unit
``\\sum w^2``: the filter's power spectrum seen through the window's (``E|X_k|^2 =
\\frac{1}{L}\\sum_l |W(ω_k - ω_l)|^2 S(ω_l)`` on an `oversample`-times finer grid), so a
filter narrower than the window's main lobe leaks into the bands next to it as it does in the
frames.
"""
function band_kernel(filters, centres, win, fs; oversample = 8)
    L = oversample * win
    w = [0.5 - 0.5cospi(2(i - 1) / win) for i in 1:win]
    W2 = abs2.(fft(vcat(w, zeros(L - win))))                  # |W(ω_l)|², ω_l = 2π l / L
    sw = sum(abs2, w)
    f = (0:win÷2) .* (fs / win)
    sels = [findall(v -> fc * 2^(-1 / 6) <= v < fc * 2^(1 / 6), f) for fc in centres]
    Q = zeros(length(filters), length(centres))
    for (i, fl) in enumerate(filters)
        S = [band_response2(fl, (l <= L ÷ 2 ? l : l - L) * fs / L, fs) for l in 0:L-1]
        # E|X_k|² = (1/L) Σ_l W2[(k·os − l) mod L] S[l]: a circular convolution, by FFT
        C = real.(ifft(fft(W2) .* fft(S))) ./ L
        for (b, sel) in enumerate(sels)
            Q[i, b] = sum(C[mod(oversample * (k - 1), L)+1] for k in sel; init = 0.0) / sw
        end
    end
    return Q
end

"Expected band energies [bands, frames] of grid powers `a` [filters, points]: ``Q^T a W^T``."
expected_energy(a, Q, W) = Q' * a * W'

"""
    fit_band_power(targets; iters = 300, floor = 1e-30) -> a [filters, points]

The grid powers `a ≥ 0` whose expected band energies match each `(E, Q, W)` in `targets`
(target energies [bands, frames] with NaN for cells left out, the band kernel and the frame
weights): multiplicative updates of the KL divergence (Lee–Seung), from a flat start at each
band's mean target level. The last grid point is held at zero (the envelope ends there).
"""
function fit_band_power(targets; iters = 300, floor = 1e-30)
    nf = size(targets[1][2], 1); np = size(targets[1][3], 2)
    a = zeros(nf, np)
    for (E, Q, W) in targets                                     # start: the band's own mean level
        for i in 1:nf
            b = argmax(view(Q, i, :))
            v = filter(isfinite, view(E, b, :))
            isempty(v) || (a[i, 1:np-1] .= max(a[i, 1], sum(v) / length(v) / max(Q[i, b] * sum(W) / size(W, 1), 1e-300)))
        end
    end
    a .= max.(a, floor)
    a[:, end] .= 0
    num = similar(a); den = similar(a)
    for _ in 1:iters
        num .= 0; den .= 0
        for (E, Q, W) in targets
            M = expected_energy(a, Q, W)
            ok = isfinite.(E)
            R = ifelse.(ok, E ./ max.(M, 1e-300), 0.0)
            num .+= Q * R * W
            den .+= Q * Float64.(ok) * W
        end
        a .*= num ./ max.(den, 1e-300)
        a .= max.(a, floor)
        a[:, end] .= 0
    end
    return a
end

end
