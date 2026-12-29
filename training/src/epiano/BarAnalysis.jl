"""
    BarAnalysis

E-015: per-note analysis for bars with a nonlinear pickup (Electric piano 12, step 1). In such a
note the harmonics `k·f0` are made by the pickup, and only the inharmonic lines are modes of the
bar. On top of the shared `NoteAnalysis`:

1. [`harmonic_lines`](@ref): `f0` and the harmonics' levels over time.
2. [`fit_pickup`](@ref): the decaying note scans its pickup, so the way the harmonics change
   gives the swing and the rest position in units of the pickup's width.
3. [`upper_modes`](@ref): the strongest inharmonic lines of the attack. The pickup surrounds each
   mode with sidebands at multiples of `f0`; such a family is reported once.
"""
module BarAnalysis

using FFTW: rfft
using ..NoteAnalysis: find_onset, find_partial_peaks, partial_envelopes, levenberg_marquardt, median

export HarmonicLines, harmonic_lines, bell_harmonics, PickupFit, fit_pickup, upper_modes

"Levels (sinusoid amplitude) of the harmonics 1…K over time; `t` from the onset."
struct HarmonicLines
    f0::Float64
    onset::Int
    t::Vector{Float64}
    amp::Matrix{Float64}
    floor::Vector{Float64}
end

"""
    harmonic_lines(x, fs, f0_guess; harmonics = 5, dur = 1.0, stop = length(x)) -> HarmonicLines

`f0` is the median of `f_k / k` over the harmonics found in `dur` seconds after the onset: no
stretching is assumed, since the pickup's harmonics are exact multiples.
"""
function harmonic_lines(x::AbstractVector, fs, f0_guess; harmonics = 5, dur = 1.0, stop = length(x))
    onset = find_onset(x, fs)
    a = min(onset + round(Int, 0.05fs), length(x) - 1)
    b = min(stop, a + round(Int, dur * fs))
    K = min(harmonics, floor(Int, 0.45fs / f0_guess))
    k, f = find_partial_peaks(view(x, a:b), fs, f0_guess, K)
    near = [abs(1200log2(f[i] / k[i] / f0_guess)) < 100 for i in eachindex(k)]
    f0 = any(near) ? median((f./k)[near]) : f0_guess
    env = partial_envelopes(x, fs, onset, f0 .* (1:K), f0; stop)
    return HarmonicLines(f0, onset, env.t, env.amp, env.floor)
end

"""
    bell_harmonics(swing, rest, K) -> amplitudes of harmonics 1…K of dΦ/dt over ω

For a sinusoidal tip of peak `swing` around `rest`, both in widths of the bell
`(1 + u²)^(-3/2)`. Computed by a sum over one period, which converges geometrically.
"""
function bell_harmonics(swing, rest, K; points = 64 + 8ceil(Int, 4swing))
    y = [(1 + (rest + swing * cospi(2j / points))^2)^-1.5 for j in 0:points-1]
    return [k * abs(2 / points * sum(y[j+1] * cospi(2k * j / points) for j in 0:points-1)) for k in 1:K]
end

"""
Result of [`fit_pickup`](@ref): `swing` at the onset and `rest` in widths of the bell (the sign
of `rest` cannot be observed), the `t60` of the bar's motion, a gain per harmonic in dB relative
to the first one's, and the plain RMS error in dB over `points` values. `determined` is false if
a swing 1.5 times larger or smaller fits practically as well: then neither `swing` nor `rest`
means anything.
"""
struct PickupFit
    swing::Float64
    rest::Float64
    t60::Float64
    gain_db::Vector{Float64}
    rms_db::Float64
    points::Int
    determined::Bool
end

"""
    fit_pickup(lines; equalised = false, from = 0.1, margin_db = 10, frames = 60)

Fits `A(t) = swing·e^(-σt)` and `rest` to the levels of all harmonics that stand `margin_db`
above their floor. With `equalised = true` every harmonic has a gain of its own, for recordings
after an unknown linear filter; then only the *change* of the levels counts, and a note that
never leaves the nearly linear part of the curve determines nothing. `nothing` if too little is
left to fit.
"""
function fit_pickup(l::HarmonicLines; equalised = false, from = 0.1, margin_db = 10, frames = 60)
    K = size(l.amp, 2)
    pick = findall(>=(from), l.t)
    length(pick) < 8 && return nothing
    pick = pick[unique(round.(Int, range(1, length(pick); length = min(frames, length(pick)))))]
    use = [(i, k) for k in 1:K for i in pick if l.amp[i, k] > l.floor[k] * 10^(margin_db / 20)]
    present = sort(unique(last.(use)))
    (length(present) < 2 || length(use) < 16) && return nothing
    level = [20log10(l.amp[i, k]) for (i, k) in use]
    gains = equalised ? length(present) : 1
    slot = Dict(k => (equalised ? j : 1) for (j, k) in enumerate(present))
    times = unique(first.(use))
    # p = log swing, rest, log σ, gains
    function raw(p)
        at = Dict(i => bell_harmonics(min(exp(p[1] - exp(p[3]) * l.t[i]), 50.0), p[2], K) for i in times)
        [20log10(at[i][k] + 1e-12) + p[3+slot[k]] - y for ((i, k), y) in zip(use, level)]
    end
    # A harmonic passes through zero at some swings. There the level says little and the
    # window blurs it, so one value counts for at most 6 dB.
    soft(e) = e / sqrt(1 + (e / 6)^2)
    cost(p) = sum(abs2, soft.(raw(p)))
    function with_gains(p0)
        r = raw([p0; zeros(gains)])
        [p0; [-median([r[j] for j in eachindex(use) if slot[use[j][2]] == s]) for s in 1:gains]]
    end
    # The late decay of the lowest harmonic starts σ; several starts for swing and rest.
    σ0 = let i = [i for (i, k) in use if k == present[1]], t = l.t[i], y = log.(l.amp[i, present[1]])
        h = length(t) ÷ 2 + 1
        s = length(t) > 4 ? -(y[end] - y[h]) / max(t[end] - t[h], 1e-3) : 1.0
        clamp(s, 0.05, 50.0)
    end
    rests = (0.1, 0.4, 0.7, 1.2)
    best = (Inf, Float64[])
    for swing in (0.2, 0.5, 1.2, 2.5, 5.0), rest in rests
        p, _ = levenberg_marquardt(p -> soft.(raw(p)), with_gains([log(swing), rest, log(σ0)]); iters = 60)
        e = cost(p)
        isfinite(e) && e < best[1] && (best = (e, p))
    end
    isempty(best[2]) && return nothing
    p = best[2]
    # The best fit with the swing held 1.5 times off, whatever rest, decay and gains it takes.
    function held(s)
        starts = [with_gains([s, r, p[3]])[2:end] for r in rests]
        push!(starts, p[2:end])
        minimum(starts) do q0
            q, _ = levenberg_marquardt(q -> soft.(raw([s; q])), q0; iters = 40)
            cost([s; q])
        end
    end
    determined = min(held(p[1] + log(1.5)), held(p[1] - log(1.5))) > 1.25 * best[1]
    g = [p[3+slot[k]] - p[3+slot[present[1]]] for k in present]
    rms = sqrt(sum(abs2, raw(p)) / length(use))
    return PickupFit(exp(p[1]), abs(p[2]), 3log(10) / exp(p[3]), g, rms, length(use), determined)
end

"""
    upper_modes(x, fs, lines; count = 3, dur = max(0.12, 42 / f0), min_db = -60)
        -> [(; f, level_db, mirror)]

Inharmonic lines within `dur` seconds of the onset, strongest first, in dB of the strongest
harmonic. Lines closer than the window can separate count as one. The default `dur` separates lines a tenth of `f0` from a harmonic. Of the family `f ± j·f0` only the strongest line is
kept; at a large swing that need not be the mode itself. `mirror` marks a line whose sum with a
stronger one is a multiple of `f0`: it may be the same mode, folded at 0 Hz, or another one.
"""
function upper_modes(x::AbstractVector, fs, l::HarmonicLines; count = 3, dur = max(0.12, 42 / l.f0), min_db = -60)
    n = min(round(Int, dur * fs), length(x) - l.onset)
    y = x[l.onset:l.onset+n-1] .* [0.35875 - 0.48829cospi(2k / n) + 0.14128cospi(4k / n) - 0.01168cospi(6k / n) for k in 0:n-1]
    N = nextpow(2, 4n)
    mag = abs.(rfft([y; zeros(N - n)]))
    hz = fs / N
    half = 4.2fs / n                                          # the window's main lobe and a little
    top = maximum(mag)
    off(f) = abs(f / l.f0 - round(f / l.f0)) * l.f0
    peaks = [(f = (i - 1) * hz, level_db = 20log10(mag[i] / top)) for i in 2:length(mag)-1
             if mag[i-1] < mag[i] >= mag[i+1] && mag[i] > top * 10^(min_db / 20)]
    filter!(p -> off(p.f) > min(half, 0.35l.f0) && p.f > 1.5l.f0, peaks)
    sort!(peaks; by = p -> -p.level_db)
    kept = @NamedTuple{f::Float64, level_db::Float64, mirror::Bool}[]
    for p in peaks
        same(q) = abs(p.f - q.f) < half || off(p.f - q.f) < half / 2
        any(same, kept) || push!(kept, (; p..., mirror = any(q -> off(p.f + q.f) < half / 2, kept)))
        length(kept) == count && break
    end
    return kept
end

end
