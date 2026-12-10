"""Frozen T-022 splits, objective audio metrics and blinded listening-test analysis."""
module EvalProtocol

using FFTW: plan_rfft
using LinearAlgebra: dot, norm
using Printf: @printf, @sprintf
using Random: MersenneTwister, randperm
using ..NoteAnalysis: et_frequency, track_partials, partial_envelopes, median, quantile
using ..PerformanceError: note_spans
using ..Wav: write_wav

export SALAMANDER_VALID_KEYS, SALAMANDER_HELD_OUT_LAYERS, SALAMANDER_FITTED_LAYERS,
       SALAMANDER_HELD_OUT_KEYS, REGISTERS, register_of, mrstft_distance, partial_metrics,
       spectral_centroid, centroid_velocity_metrics, k_weight_filter, integrated_loudness_lufs,
       match_loudness, harmonic_anchor_note, harmonic_anchor_midi, json_encode, json_parse,
       build_blind_pack, binomial_p_value, clopper_pearson_ci, wilcoxon_signed_rank,
       score_abx, score_mushra, render_report_markdown

const SALAMANDER_VALID_KEYS = collect(21:3:105)
const SALAMANDER_HELD_OUT_LAYERS = [3, 6, 10, 14]
const SALAMANDER_FITTED_LAYERS = [1, 2, 4, 8, 12, 16]
const SALAMANDER_HELD_OUT_KEYS = [30, 51, 60, 69, 78]
const REGISTERS = [("A0-B1", 21, 35), ("C2-F#3", 36, 54),
                   ("A3-F#5", 57, 78), ("G5-C8", 79, 108)]

function register_of(key)
    for (name, lo, hi) in REGISTERS
        lo <= key <= hi && return name
    end
    throw(ArgumentError("key $key is outside the frozen registers"))
end

channels(x::AbstractVector) = reshape(x, :, 1)
channels(x::AbstractMatrix) = x
avg(x) = isempty(x) ? NaN : sum(x) / length(x)
power(x) = sum(abs2, x) / length(x)
db_amp(x) = 20log10(x)
cents(x) = 1200log2(x)
check_rate(fs) = isfinite(fs) && fs > 0 || throw(ArgumentError("invalid sample rate"))
hann(n) = [0.5 - 0.5cospi(2i / n) for i in 0:n-1]

function check_pair(ref, est, fs)
    check_rate(fs)
    size(channels(ref)) == size(channels(est)) && !isempty(ref) ||
        throw(ArgumentError("audio must have equal, nonempty shapes"))
    all(isfinite, ref) && all(isfinite, est) ||
        throw(ArgumentError("audio samples must be finite"))
end

# Reuse the FFT plan and accumulate channel power before taking any logarithms.
function frame_power!(out, buf, plan, x, start, w)
    fill!(out, 0)
    n = min(length(w), size(x, 1) - start + 1)
    for c in axes(x, 2)
        @inbounds for k in 1:n
            buf[k] = w[k] * x[start+k-1, c]
        end
        fill!(view(buf, n+1:length(buf)), 0)
        out .+= abs2.(plan * buf)
    end
    out ./= size(x, 2)
    return out
end

"""
    mrstft_distance(ref, est, fs; windows=(512,2048,8192), overlap=0.75, range_db=60)

Mean absolute dB error within a reference-defined dynamic range, equally weighted across
resolutions. Gain is the broadband RMS ratio over the entire input. Both distances
use the same reference-derived bin mask and floor.
"""
function mrstft_distance(ref, est, fs; windows = (512, 2048, 8192), overlap = 0.75, range_db = 60.0)
    check_pair(ref, est, fs)
    0 <= overlap < 1 && isfinite(range_db) && range_db > 0 ||
        throw(ArgumentError("invalid STFT overlap or range"))
    !isempty(windows) && all(w -> w isa Integer && w >= 2, windows) &&
        size(ref, 1) >= minimum(windows) || throw(ArgumentError("invalid STFT windows or clip too short"))
    r, e = channels(ref), channels(est)
    pr, pe = power(r), power(e)
    gain_db = pr > 0 && pe > 0 ? 10 * (log10(pr) - log10(pe)) : 0.0
    per_window = map(collect(windows)) do win
        hop = max(1, round(Int, win * (1 - overlap)))
        starts = 1:hop:max(1, size(r, 1) - win + 1)
        w, buf = hann(win), zeros(win)
        plan = plan_rfft(buf)
        a, b = zeros(win ÷ 2 + 1), zeros(win ÷ 2 + 1)
        peak = maximum(starts) do i
            maximum(frame_power!(a, buf, plan, r, i, w))
        end
        if peak == 0
            v = pe == 0 ? 0.0 : NaN
            return (; win, raw_db = v, aligned_db = v)
        end
        floor_db = 10log10(peak) - range_db
        raw = aligned = 0.0
        count_bins = 0
        for i in starts
            frame_power!(a, buf, plan, r, i, w)
            frame_power!(b, buf, plan, e, i, w)
            for k in eachindex(a, b)
                ref_db = 10log10(a[k])
                ref_db < floor_db && continue
                est_db = 10log10(b[k])
                aligned += abs(ref_db - max(floor_db, est_db + gain_db))
                raw += abs(ref_db - max(floor_db, est_db))
                count_bins += 1
            end
        end
        return (; win, raw_db = raw / count_bins, aligned_db = aligned / count_bins)
    end
    return (; raw_db = avg(getproperty.(per_window, :raw_db)),
            aligned_db = avg(getproperty.(per_window, :aligned_db)), gain_db, per_window)
end

# Track the channel with the strongest broadband signal independently in each recording.
strongest(x) = view(x, :, argmax([sum(abs2, view(x, :, c)) for c in axes(x, 2)]))

function decay_rate(t, db)
    length(t) >= 3 || return NaN
    centered = t .- avg(t)
    return -dot(centered, db .- avg(db)) / sum(abs2, centered) * log(10) / 20
end

"""Track matching partial numbers and compare their frequencies, log envelopes and decay slopes."""
function partial_metrics(ref, est, fs, midi; min_snr_db = 10.0)
    check_pair(ref, est, fs)
    isfinite(min_snr_db) && min_snr_db >= 0 || throw(ArgumentError("invalid partial SNR"))
    r, e = strongest(channels(ref)), strongest(channels(est))
    length(r) >= 16 || throw(ArgumentError("clip too short to track partials"))
    guess = et_frequency(midi)
    skip = min(0.005, (length(r) - 16) / fs)
    rt, et = (track_partials(x, fs, 1, guess; skip) for x in (r, e))
    lookup = Dict(n => i for (i, n) in enumerate(et.n))
    rows = NamedTuple[]
    if any(n -> haskey(lookup, n), rt.n)
        re = partial_envelopes(r, fs, 1, rt.f, rt.f0)
        # Shared frame grid, with each spectrum sampled at its own tracked frequencies.
        ee = partial_envelopes(e, fs, 1, et.f, rt.f0)
        for (i, n) in enumerate(rt.n)
            j = get(lookup, n, 0)
            j == 0 && continue
            ra, ea = view(re.amp, :, i), view(ee.amp, :, j)
            floor = max(re.floor[i], floatmin(Float64))
            gate = floor * 10^(min_snr_db / 20)
            rd, ed = db_amp.(max.(ra, floor)), db_amp.(max.(ea, floor))
            function rates(lo, hi)
                good = (lo .<= re.t .< hi) .& (ra .>= gate) .& (ea .>= gate)
                a, b = decay_rate(re.t[good], rd[good]), decay_rate(re.t[good], ed[good])
                err = abs(a - b)
                return (; ref = a, est = b, err, rel = err / max(abs(a), 0.05))
            end
            function envelope(lo, hi)
                good = (lo .<= re.t .< hi) .& (ra .>= gate)
                return avg(abs.(rd[good] .- ed[good]))
            end
            push!(rows, (; n, ref_hz = rt.f[i], est_hz = et.f[j],
                freq_cents = cents(et.f[j] / rt.f[i]), early = rates(0.05, 0.5),
                mid = rates(0.5, 2.0), env_0_03_db = envelope(0, 0.3),
                env_03_2_db = envelope(0.3, 2.0)))
        end
    end
    freq = [p.freq_cents for p in rows]
    early = [p.early for p in rows if isfinite(p.early.err)]
    mid = [p.mid for p in rows if isfinite(p.mid.err)]
    return (; freq_mae_cents = avg(abs.(freq)), freq_median_cents = isempty(freq) ? NaN : median(freq),
        n_freq = length(freq), early_decay_rel_err = avg([p.rel for p in early]),
        early_decay_mae_inv_s = avg([p.err for p in early]), n_early = length(early),
        mid_decay_rel_err = avg([p.rel for p in mid]), mid_decay_mae_inv_s = avg([p.err for p in mid]),
        n_mid = length(mid), env_0_03_db = avg([p.env_0_03_db for p in rows if isfinite(p.env_0_03_db)]),
        env_03_2_db = avg([p.env_03_2_db for p in rows if isfinite(p.env_03_2_db)]), per_partial = rows)
end

"""Power-weighted geometric centroid of the onset spectrum in the specified band."""
function spectral_centroid(x, fs; win_s = 0.5, fmin = 20.0, fmax = fs / 2)
    check_rate(fs)
    all(isfinite, x) || throw(ArgumentError("audio samples must be finite"))
    isfinite(win_s) && win_s > 0 && 0 < fmin < fmax <= Inf ||
        throw(ArgumentError("invalid centroid window or frequency band"))
    n = min(size(x, 1), round(Int, win_s * fs))
    (n < 2 || isempty(x)) && return NaN
    w, buf = hann(n), zeros(n)
    p = frame_power!(zeros(n ÷ 2 + 1), buf, plan_rfft(buf), channels(x), 1, w)
    f = (0:n÷2) .* (fs / n)
    bins = findall(fmin .<= f .<= fmax)
    return exp(dot(log.(f[bins]), p[bins]) / sum(p[bins]))
end

function ranks(x)
    order = sortperm(x)
    out = zeros(length(x))
    i = 1
    while i <= length(order)
        j = i
        while j < length(order) && x[order[j+1]] == x[order[i]]
            j += 1
        end
        out[order[i:j]] .= (i + j) / 2
        i = j + 1
    end
    return out
end

"""Compare two centroid curves, sorting by velocity before measuring monotonicity."""
function centroid_velocity_metrics(velocities, ref, est)
    length(velocities) == length(ref) == length(est) ||
        throw(ArgumentError("velocity and centroid lengths differ"))
    order = sortperm(velocities)
    order = filter(i -> isfinite(ref[i]) && isfinite(est[i]) && min(ref[i], est[i]) > 0, order)
    a, b = ref[order], est[order]
    d = cents.(b ./ a)
    ra, rb = ranks(a), ranks(b)
    ra .-= avg(ra)
    rb .-= avg(rb)
    return (; mae_cents = avg(abs.(d)), mae_hz = avg(abs.(b .- a)), bias_cents = avg(d),
        ref_monotonicity = avg(diff(a) .>= 0), est_monotonicity = avg(diff(b) .>= 0),
        spearman_r = dot(ra, rb) / (norm(ra) * norm(rb)))
end

function biquad!(x, b, a)
    for c in axes(x, 2)
        s1 = s2 = 0.0
        @inbounds for i in axes(x, 1)
            input = x[i, c]
            y = b[1] * input + s1
            s1 = b[2] * input - a[1] * y + s2
            s2 = b[3] * input - a[2] * y
            x[i, c] = y
        end
    end
    return x
end

"""BS.1770 K weighting, using the bilinear shelf and RLB stage at the given sample rate."""
function k_weight_filter(x, fs)
    check_rate(fs)
    all(isfinite, x) || throw(ArgumentError("audio samples must be finite"))
    fs > 2 * 1681.974450955533 || throw(ArgumentError("sample rate below K-weighting shelf"))
    k, q = tanpi(1681.974450955533 / fs), 0.7071752369554196
    vh = 10^(3.999843853973347 / 20)
    vb = vh^0.4996667741545416
    a0 = 1 + k / q + k^2
    b = (vh + vb*k/q + k^2, 2(k^2 - vh), vh - vb*k/q + k^2) ./ a0
    a = (2(k^2 - 1), 1 - k/q + k^2) ./ a0
    y = biquad!(Matrix{Float64}(channels(x)), b, a)
    k, q = tanpi(38.13547087602444 / fs), 0.5003270373238773
    a0 = 1 + k/q + k^2
    a = (2(k^2 - 1), 1 - k/q + k^2) ./ a0
    return biquad!(y, (1.0, -2.0, 1.0), a)
end

function loudness_blocks(x, fs)
    y = k_weight_filter(x, fs)
    n, nc = size(y)
    nc in 1:2 || throw(ArgumentError("loudness inputs must be mono or stereo"))
    n == 0 && return Float64[]
    block = min(n, round(Int, 0.4fs))
    hop = max(1, round(Int, 0.1fs))
    return [sum(abs2, view(y, i:i+block-1, :)) / block for i in 1:hop:n-block+1]
end

function gated_loudness(p, gain_db = 0.0)
    absolute = 10^((-70 + 0.691 - gain_db) / 10)
    above = filter(>=(absolute), p)
    isempty(above) && return -Inf
    relative = avg(above) / 10
    return 10log10(avg(filter(>=(relative), above))) - 0.691 + gain_db
end

"""Integrated BS.1770 loudness for mono/stereo, with a single block for short clips."""
integrated_loudness_lufs(x, fs) = gated_loudness(loudness_blocks(x, fs))

function gain_to_target(blocks, target)
    # Start with only the relative gate, then account for the absolute gate at target level.
    g = target - gated_loudness(blocks, 300.0) + 300.0
    for _ in 1:32
        measured = gated_loudness(blocks, g)
        abs(measured - target) < 1e-8 && return g
        g += target - measured
        isfinite(g) || break
    end
    throw(ArgumentError("loudness target cannot be reached with the absolute gate"))
end

"""Match loudness per item and apply a shared headroom reduction when required."""
function match_loudness(clips, fs; target_lufs = -23.0, peak_ceiling_dbfs = -1.0)
    !isempty(clips) && isfinite(target_lufs) && target_lufs > -70 &&
        isfinite(peak_ceiling_dbfs) || throw(ArgumentError("invalid loudness matching parameters"))
    blocks = [loudness_blocks(x, fs) for x in clips]
    all(p -> any(>(0), p), blocks) || throw(ArgumentError("cannot loudness-match a silent clip"))
    gains_db = [gain_to_target(p, target_lufs) for p in blocks]
    peaks = [db_amp(maximum(abs, x)) for x in clips]
    shift = min(0.0, peak_ceiling_dbfs - maximum(peaks .+ gains_db))
    # If the shared reduction changes the absolute gate, anchor the target to the
    # quietest peak-safe clip and find new gains for the resulting common loudness.
    achieved = gated_loudness.(blocks, gains_db .+ shift)
    if maximum(achieved) - minimum(achieved) >= 0.05
        target = minimum(gated_loudness.(blocks, peak_ceiling_dbfs .- peaks))
        gains_db = [gain_to_target(p, target) - shift for p in blocks]
    end
    gains_db .+= shift
    return (; clips = [Float64.(x) .* 10^(g / 20) for (x, g) in zip(clips, gains_db)],
        gains_db, achieved_lufs = gated_loudness.(blocks, gains_db), headroom_shift_db = shift)
end

# Render only the requested portion of a voice. The phase and envelope remain relative
# to note-on, so a MIDI excerpt can start in the middle of a sounding note.
function add_harmonics!(out, key, velocity, fs, age, rolloff)
    f0 = et_frequency(key)
    # Angle addition keeps only a pair of oscillator states per partial.
    for n in 1:ceil(Int, 0.45fs / f0)-1
        amplitude = velocity / n^rolloff
        step = 2n * f0 / fs
        ds, dc = sincospi(step)
        s, c = sincospi(step * age)
        @inbounds for i in eachindex(out)
            out[i] += amplitude * s
            s, c = s * dc + c * ds, c * dc - s * ds
        end
    end
    return out
end

function anchor_envelope!(out, fs, age, release, decay, release_decay)
    @inbounds for i in eachindex(out)
        t = (age + i - 1) / fs
        out[i] *= exp(-decay * t - release_decay * max(0, t - release))
    end
    return out
end

function check_anchor_decay(rolloff, decay, release_decay)
    isfinite(rolloff) && rolloff >= 0 && isfinite(decay) && decay > 0 &&
        isfinite(release_decay) && release_decay > 0 || throw(ArgumentError("invalid anchor envelope"))
end

function harmonic_anchor_note(midi, velocity, duration_s, fs;
                              release_s = Inf, rolloff = 2.0, decay = 1.5, release_decay = 18.0)
    check_rate(fs)
    21 <= midi <= 108 && 0 <= velocity <= 127 && isfinite(duration_s) &&
        duration_s >= 0 && release_s >= 0 || throw(ArgumentError("invalid anchor note"))
    x = zeros(round(Int, duration_s * fs))
    check_anchor_decay(rolloff, decay, release_decay)
    add_harmonics!(x, midi, velocity / 127, fs, 0, rolloff)
    anchor_envelope!(x, fs, 0, midi < 89 ? release_s : Inf, decay, release_decay)
    return hcat(x, x)
end

function harmonic_anchor_midi(events, duration_s, fs;
                              start_s = 0.0, rolloff = 2.0, decay = 1.5, release_decay = 18.0)
    check_rate(fs)
    isfinite(duration_s) && duration_s >= 0 && isfinite(start_s) ||
        throw(ArgumentError("invalid anchor time interval"))
    check_anchor_decay(rolloff, decay, release_decay)
    first_sample = round(Int, start_s * fs)
    x = zeros(round(Int, duration_s * fs))
    order = sort(events; by = e -> e.t)
    strikes = [ev for ev in order if ev.kind === :on]
    for (span, strike) in zip(note_spans(order), strikes)
        on = round(Int, span.on * fs)
        release = span.key < 89 ? span.damped - span.on : Inf
        # The omitted tail is below -156 dB even before velocity and roll-off.
        lo = max(1, on - first_sample + 1)
        tail = min(18 / decay, release + 18 / release_decay)
        hi = min(length(x), on - first_sample + ceil(Int, tail * fs))
        lo > hi && continue
        age = first_sample + lo - 1 - on
        voice = zeros(hi - lo + 1)
        add_harmonics!(voice, span.key, strike.value, fs, age, rolloff)
        anchor_envelope!(voice, fs, age, release, decay, release_decay)
        view(x, lo:hi) .+= voice
    end
    return hcat(x, x)
end

include("EvalProtocolJSON.jl")
include("EvalProtocolListening.jl")

end # module
