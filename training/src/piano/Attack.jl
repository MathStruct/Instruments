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
using ..Soundboard: gap_band_envelopes

export ATTACK_Q, xorshift32, noise_value, noise_seed, BandFilter, band_filter, band_active, filter_step!,
       band_response2, frame_weights, band_kernel, fit_band_power, expected_energy,
       RING_RATES, RING_DELAYS, RING_ENERGY, FLOOR_RATES, decay_weights, fit_band_decays, decay_power, SHORT_FRAMES, LONG_FRAMES,
       ring_targets, fit_ring, ring_shape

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
    band_kernel(filters, centres, win, fs; oversample = 8, w = hann(win)) -> Q [filters, bands]

The expected energy in analysis band `b` (the rfft bins of a Hann frame of `win` samples from
``f_b 2^{-1/6}`` up to ``f_b 2^{1/6}``) per unit of power of filter `i`'s output and unit
``\\sum w^2``: the filter's power spectrum seen through the window's (``E|X_k|^2 =
\\frac{1}{L}\\sum_l |W(ω_k - ω_l)|^2 S(ω_l)`` on an `oversample`-times finer grid), so a
filter narrower than the window's main lobe leaks into the bands next to it as it does in the
frames.
"""
function band_kernel(filters, centres, win, fs; oversample = 8, w = hann(win))
    L = oversample * win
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

const DECAYS = [40.0, 60.0, 90.0, 135.0, 200.0, 300.0, 450.0, 700.0, 1000.0]
const ONSETS = [0.0, 0.01, 0.02, 0.03, 0.05, 0.08]
"""
Decay rates (dB/s) of the ring's components: a struck passive board's band power is a sum of
decaying exponentials. T-012 measured −54 to −107 dB/s for the ring; the fast ones are the knock.
The board is not struck at one instant, though: the contact lasts and the case and key bed answer
later, so each decay may start at any of the [`RING_DELAYS`](@ref) (s, on the exported grid).
"""
const RING_RATES = repeat(DECAYS, length(ONSETS))
"The onset (s after the strike) of each component of [`RING_RATES`](@ref)."
const RING_DELAYS = repeat(ONSETS; inner = length(DECAYS))
"""
Rates (dB/s) fitted beside the ring and not played: the recording's own noise floor, the slow
field (T-012: −1 to −7 dB/s) and what is left of the strings, which decay slower than the board.
"""
const FLOOR_RATES = [0.0, 6.0, 12.0, 24.0]

"The periodic 4-term Blackman–Harris window: main lobe ±4 bins, sidelobes below −92 dB."
blackman_harris(n) = [0.35875 - 0.48829cospi(2i / n) + 0.14128cospi(4i / n) - 0.01168cospi(6i / n) for i in 0:n-1]
hann(n) = [0.5 - 0.5cospi(2i / n) for i in 0:n-1]                # as Soundboard.hann

# The exported envelope (T-063's): its power is linear between points, silent from the last.
const ATTACK_STEP = 0.01
const ATTACK_POINTS = 51

"The power of a decay of `r` dB/s at `t` s from its onset, zero before it (to rounding)."
decayed(r, t) = t < -1e-9 ? 0.0 : exp10(-r * t / 10)

"""
    decay_weights(rates, nframes, start, hop, win, fs; w = hann(win), grid = nothing, delays = 0) -> G [frames, rates]

How much energy a noise of power ``10^{-r (t - d) / 10}`` from its onset ``d`` after the strike on gives each frame of
`win` samples windowed by `w`, the `j`-th centred `start + (j-1)·hop` samples after the strike (as
[`frame_weights`](@ref) for the grid's hat functions).
With `grid` = (step, points) the power as the engine plays it: linear between the grid's points,
zero from the last on. (Gain and filter are taken as independent, as in T-063: for a band much
narrower than the decay is fast, 1000 dB/s at 125 Hz, the first frame is 3.5 dB off.)
`gain(t)` multiplies the power, and only the first `until` seconds after the strike count.
"""
function decay_weights(rates, nframes, start, hop, win, fs; w = hann(win), grid = nothing, delays = zeros(length(rates)),
                       gain = t -> 1.0, until = Inf)
    w2 = abs2.(w)
    exact(r, d, t) = decayed(r, t - d)
    function played(r, d, t)
        u = t / grid.step; m = floor(Int, u)
        m >= grid.points - 1 && return 0.0
        next = m + 2 == grid.points ? 0.0 : exact(r, d, (m + 1) * grid.step)
        return exact(r, d, m * grid.step) * (1 - (u - m)) + next * (u - m)
    end
    power = grid === nothing ? exact : played
    G = zeros(nframes, length(rates))
    for (k, (r, d)) in enumerate(zip(rates, delays)), j in 1:nframes
        a = start + (j - 1) * hop - win ÷ 2
        last = min(win, until == Inf ? win : floor(Int, until * fs) + 1 - a)
        G[j, k] = sum(w2[i] * power(r, d, (a + i - 1) / fs) * gain((a + i - 1) / fs) for i in max(1, 1 - a):last; init = 0.0)
    end
    return G
end

"""
    fit_band_decays(targets; iters = 500, floor = 1e-30) -> λ [filters, components]

The weights `λ ≥ 0` of each band's power envelopes whose expected band energies
``M_{bj} = \\sum_i Q_{ib} \\sum_c λ_{ic} G_{jci}`` match each `(E, Q, G)` in `targets`: energies
[bands, frames] with NaN for cells left out, the band kernel, and the energy of component `c` of
filter `i` in frame `j` ([`decay_weights`](@ref)), `G` [frames, components, filters]. The
likelihood is that of noise (energies scatter in proportion to their mean: Itakura–Saito), by
multiplicative updates, so a quiet frame says as much as a loud one and the floor is told from
the ring. A filter whose own band has no finite cell in any target is NaN.
"""
function fit_band_decays(targets; iters = 500, floor = 1e-30)
    nf = size(targets[1][2], 1); nc = size(targets[1][3], 2)
    # start: no component can give a frame more than it holds, so each at its least such bound
    λ = fill(Inf, nf, nc); seen = falses(nf)
    for (E, Q, G) in targets, i in 1:nf
        b = argmax(view(Q, i, :))
        for j in axes(E, 2)
            isfinite(E[b, j]) || continue
            seen[i] = true
            for c in 1:nc
                G[j, c, i] > 0 && (λ[i, c] = min(λ[i, c], E[b, j] / (Q[i, b] * G[j, c, i])))
            end
        end
    end
    λ .= ifelse.(isfinite.(λ), max.(λ, floor), 0.0)
    num = similar(λ); den = similar(λ)
    for _ in 1:iters
        num .= 0; den .= 0
        for (E, Q, G) in targets
            P = [sum(λ[i, c] * G[j, c, i] for c in 1:nc) for i in 1:nf, j in axes(E, 2)]
            M = max.(Q' * P, 1e-300)
            ok = isfinite.(E)
            A = Q * ifelse.(ok, E ./ M .^ 2, 0.0); B = Q * ifelse.(ok, 1 ./ M, 0.0)     # [filters, frames]
            for i in 1:nf, c in 1:nc, j in axes(E, 2)
                num[i, c] += A[i, j] * G[j, c, i]; den[i, c] += B[i, j] * G[j, c, i]
            end
        end
        λ .*= sqrt.(num ./ max.(den, 1e-300))
        λ[seen, :] .= max.(λ[seen, :], floor)
    end
    λ[.!seen, :] .= NaN
    return λ
end

"The grid powers [filters, points] of the decays `θ` [filters, rates], each from its onset in `delays`, at `step` s; the last point is silent."
function decay_power(θ, rates, step, npoints; delays = zeros(length(rates)))
    a = [sum(θ[i, k] * decayed(rates[k], (m - 1) * step - delays[k]) for k in eachindex(rates)) for i in axes(θ, 1), m in 1:npoints]
    a[:, end] .= 0
    return a
end

"The energy of each ring component over time (s) as the engine plays it: linear between the grid's points, silent from the last."
const RING_ENERGY = [ATTACK_STEP * (sum(a) - a[1] / 2) for a in (decay_power([1.0;;], [r], ATTACK_STEP, ATTACK_POINTS; delays = [d]) for (r, d) in zip(RING_RATES, RING_DELAYS))]

# Frames that follow the knock, centred from the strike on, and frames long enough to see between
# the bass strings' partials, which start at the strike (a line's onset inside a frame would
# spread over the gaps).
# The lowest bands are narrower than the 43 ms frames' bins: 171 ms there, where no partial is near.
const SHORT_FRAMES = ((win = 512, hop = 480, from_hz = 1000.0, to_hz = Inf), (win = 2048, hop = 480, from_hz = 90.0, to_hz = Inf),
                      (win = 8192, hop = 960, from_hz = 0.0, to_hz = 90.0))
const LONG_FRAMES = ((win = 4096, hop = 960, from_hz = 0.0, to_hz = Inf), (win = 8192, hop = 960, from_hz = 0.0, to_hz = Inf),
                     (win = 16384, hop = 960, from_hz = 0.0, to_hz = Inf), (win = 32768, hop = 960, from_hz = 0.0, to_hz = Inf))

"""
    ring_targets(filters, centres, fs; seconds) -> the kernels and weights `fit_ring` needs

Computed once per rate: per frame length the band kernel and the energies of [`RING_RATES`](@ref)
and [`FLOOR_RATES`](@ref) in its frames, the last ending `seconds` after the strike.
"""
function ring_targets(filters, centres, fs; seconds = 1.9)
    function one(fr, long)
        grid = (step = ATTACK_STEP, points = ATTACK_POINTS)
        start = long ? fr.win ÷ 2 : 0
        nfr = (round(Int, seconds * fs) - start - fr.win ÷ 2) ÷ fr.hop + 1
        w = long ? blackman_harris(fr.win) : hann(fr.win)      # strong lines beside weak noise: no sidelobes
        (; fr..., long, start, nfr, w, halfwidth = (long ? 4 : 2) * fs / fr.win,
         Q = band_kernel(filters, centres, fr.win, fs; oversample = fr.win > 4096 ? 2 : 8, w),
         ring = decay_weights(RING_RATES, nfr, start, fr.hop, fr.win, fs; w, grid, delays = RING_DELAYS),
         rest = decay_weights(FLOOR_RATES, nfr, start, fr.hop, fr.win, fs; w))
    end
    return [[one(fr, false) for fr in SHORT_FRAMES]; [one(fr, true) for fr in LONG_FRAMES]]
end

"""
    fit_ring(x, fs, on, centres, freqs, K; shape = nothing, contact = 0) -> (; θ, short)

The knock and ring in `x` (a note less its fitted partials, struck at sample `on`): the powers at
their onset `θ` [bands, [`RING_RATES`](@ref)] of each third-octave band's decaying exponentials, and
whether the `short` frames resolve the band. `freqs` are the partials' frequencies, `K` from
[`ring_targets`](@ref).

Only cells whose frames see between the partials count ([`gap_band_envelopes`](@ref)). Where the
short frames do, the exponentials are free. Where only long frames do (the bass), those hardly
see the first 50 ms, so the envelope's `shape` [bands, rates] is given and only its level is
fitted: the ring is the board's and decays alike whichever key is struck (T-012). Without
`shape`, or where no frame resolves the band, the band is NaN. `contact` (s) is the strike's hammer
contact, over which playback lets the noise rise; the envelope is the one before that rise.
"""
function fit_ring(x, fs, on, centres, freqs, K; shape = nothing, contact = 0.0, iters = 500)
    nb = length(centres); nr = length(RING_RATES)
    E = [gap_band_envelopes(x, fs, on + k.start, k.nfr, centres, freqs; k.hop, k.win, k.w, k.halfwidth) for k in K]
    for (e, k) in zip(E, K)
        e[(centres.<k.from_hz).|(centres.>=k.to_hz), :] .= NaN
    end
    has(e, b) = isfinite(e[b, 1])
    # the 43 ms frames are short enough to follow the ring; the 11 ms ones join where they resolve it too
    short = [any(has(e, b) for (e, k) in zip(E, K) if !k.long) for b in 1:nb]
    for b in 1:nb
        if short[b]
            foreach(((e, k),) -> k.long && (e[b, :] .= NaN), zip(E, K))
        else
            # the shortest long frames that resolve it, and the next
            l = [i for i in eachindex(K) if K[i].long && has(E[i], b)]
            used = shape === nothing || any(isnan, shape[b, :]) ? Int[] : l[1:min(2, end)]
            foreach(i -> i in used || (E[i][b, :] .= NaN), eachindex(K))
        end
    end
    nc = nr + length(FLOOR_RATES)
    # the engine lets the noise rise with the hammer contact (T-065): what its first instants lack
    lost(t) = 1 - (0.5 - 0.5cospi(t / contact))^2
    grid = (step = ATTACK_STEP, points = ATTACK_POINTS)
    played(k) = contact <= 0 ? k.ring :
                k.ring .- decay_weights(RING_RATES, k.nfr, k.start, k.hop, k.win, fs; k.w, grid, delays = RING_DELAYS, gain = lost, until = contact)
    targets = map(zip(E, K)) do (e, k)
        G = zeros(k.nfr, nc, nb); ring = played(k)
        for b in 1:nb
            if short[b]
                G[:, 1:nr, b] .= ring
            elseif shape !== nothing && !any(isnan, shape[b, :])
                G[:, 1, b] .= ring * shape[b, :]
            end
            G[:, nr+1:nc, b] .= k.rest
        end
        (e, k.Q, G)
    end
    λ = fit_band_decays(targets; iters)
    θ = λ[:, 1:nr]
    for b in 1:nb
        short[b] || (θ[b, :] .= shape === nothing ? NaN : λ[b, 1] .* shape[b, :])
    end
    return (; θ, short)
end

"""
    ring_shape(fits) -> shape [bands, rates]

The envelope shape the short-frame fits `fits` (from [`fit_ring`](@ref)) share: per band the mean
of their exponentials' powers, each fit scaled to unit energy over time. NaN where none resolves
the band.
"""
function ring_shape(fits)
    s = fill(NaN, size(first(fits).θ))
    for b in axes(s, 1)
        v = [f.θ[b, :] ./ sum(f.θ[b, :] .* RING_ENERGY) for f in fits if f.short[b] && !any(isnan, f.θ[b, :])]
        isempty(v) || (s[b, :] .= sum(v) ./ length(v))
    end
    return s
end

end
