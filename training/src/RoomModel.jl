"""Differentiable stereo room impulse response in the T-077 time and distance gauge."""
module RoomModel

using ..MicModel: MicModel
using FFTW: rfft, irfft

export splitmix64, crossover_bank, filter_bands, filtered_noise, decay_times, response_length,
       fade_in, late_components, late_response, OctaveImage, octave_reflections, render, schroeder, band_t60, c50

const CROSSOVERS = (88., 177., 354., 707., 1414., 2828., 5657.)
const FADE_SECONDS = 0.01
const MIN_FADE_SECONDS = 0.002
const REFLECTION_SETTLING_SECONDS = 0.25
const DEFAULT_SEED = UInt64(76)
const PARAMETER_COUNT = 17
const Biquad = NTuple{5,Float64}

"""Advance the SplitMix64 state and return the new state and output bits."""
function splitmix64(state::UInt64)
    state += 0x9e3779b97f4a7c15
    z = (state ⊻ (state >> 30)) * 0xbf58476d1ce4e5b9
    z = (z ⊻ (z >> 27)) * 0x94d049bb133111eb
    return state, z ⊻ (z >> 31)
end

function crossover(frequency, rate)
    ω = 2π * frequency / rate
    c = cos(ω)
    α = sin(ω) / sqrt(2.)
    a0 = 1 + α
    a1, a2 = -2c / a0, (1 - α) / a0
    low, high = (1 - c) / (2a0), (1 + c) / (2a0)
    # The sum of the two squared Butterworth sections reduces to this allpass.
    return ((low, 2low, low, a1, a2), (high, -2high, high, a1, a2),
            (a2, a1, 1., a1, a2))
end

"""Biquads for the eight branches of a phase-aligned LR4 crossover tree."""
function crossover_bank(rate)
    isfinite(rate) && rate > 2last(CROSSOVERS) ||
        throw(ArgumentError("sample rate must exceed twice the highest crossover"))
    crossovers = map(f -> crossover(f, rate), CROSSOVERS)
    bank = [Biquad[] for _ in 1:8]
    for b in 1:8, k in eachindex(crossovers)
        low, high, allpass = crossovers[k]
        if k < b
            push!(bank[b], high, high)
        elseif k == b
            push!(bank[b], low, low)
        else
            push!(bank[b], allpass)
        end
    end
    return bank
end

function filter_band!(column, sections)
    for (b0, b1, b2, a1, a2) in sections
        s1, s2 = 0., 0.
        @inbounds for i in eachindex(column)
            x = column[i]
            y = b0*x + s1
            s1, s2 = b1*x - a1*y + s2, b2*x - a2*y
            column[i] = y
        end
    end
    return column
end

filter_bands(input, rate) = filter_bands(input, crossover_bank(rate))

# Separate dispatch so callers can cache the coefficient bank across renders.
function filter_bands(input, bank::Vector{Vector{Biquad}})
    output = Matrix{Float64}(undef, length(input), 8)
    for b in 1:8
        column = view(output, :, b)
        column .= input
        filter_band!(column, bank[b])
    end
    return output
end

function filtered_noise(seed::UInt64, n, rate)
    output = Array{Float64}(undef, n, 8, 2)
    noise = zeros(n)
    bank = crossover_bank(rate)
    for c in 1:2
        state = seed + UInt64(c - 1)
        for i in eachindex(noise)
            state, bits = splitmix64(state)
            u = Float64(bits >> 11) * 0x1p-53
            noise[i] = sqrt(3.) * (2u - 1)
        end
        output[:, :, c] .= filter_bands(noise, bank)
    end
    return output
end

# Raw vector layout: [u_w, u_0, u_1 … u_8, v_1 … v_4, v_6 … v_8].
# -Inf is the exact zero-wet bypass. All seven free level parameters are active.
softplus(x) = x > 0 ? x + log1p(exp(-x)) : log1p(exp(x))
decay_time(raw, b) = 0.05 + softplus(raw[2 + b])
decay_times(raw) = ntuple(b -> decay_time(raw, b), 8)
band_level(raw, b) = b == 5 ? 0. : 12tanh(raw[10 + b - (b > 5)])
fade_seconds(raw) = length(raw) == 18 ? MIN_FADE_SECONDS + softplus(raw[18]) : FADE_SECONDS
response_length(raw, rate) =
    MicModel.LATENCY + ceil(Int, (softplus(raw[2]) + fade_seconds(raw) + 1.2maximum(decay_times(raw))) * rate)

function fade_in(t, seconds = FADE_SECONDS)
    t <= 0 && return 0.
    t >= seconds && return 1.
    return sin(π * t / (2seconds))^2
end

"""Individual enveloped octave signals, before stereo energy normalisation."""
function late_components(raw, noise, rate)
    length(raw) in (PARAMETER_COUNT, PARAMETER_COUNT + 1) ||
        throw(ArgumentError("expected 17 raw room parameters or 18 with fitted fade"))
    components = similar(noise)
    onset = softplus(raw[2])
    fade = fade_seconds(raw)
    for c in 1:2, b in 1:8
        slope = -3log(10.) / decay_time(raw, b)
        gain = exp(log(10.) * band_level(raw, b) / 20)
        @inbounds for i in axes(noise, 1)
            t = (i - 1 - MicModel.LATENCY) / rate - onset
            components[i, b, c] = t <= 0 ? 0. : gain * fade_in(t, fade) * exp(slope * t) * noise[i, b, c]
        end
    end
    return components
end

"""Wet-only stereo IR, with energy `(softplus(raw[1]) * r0)^2`.

The raw wet gain is measured at 1 m. Fixed-size noise keeps the raw parameters differentiable.
"""
function late_response(raw, noise, rate, r0::Real = 1.)
    isfinite(r0) && r0 >= MicModel.MIN_DISTANCE ||
        throw(ArgumentError("late reference distance must be finite and at least 0.05 m"))
    components = late_components(raw, noise, rate)
    wet = zeros(size(noise, 1), 2)
    energy = 0.
    for c in 1:2
        @inbounds for i in axes(wet, 1)
            v = 0.
            for b in 1:8
                v += components[i, b, c]
            end
            wet[i, c] = v
            energy += v*v
        end
    end
    if energy > 0
        scale = (softplus(raw[1]) * r0) / sqrt(energy / 2)
        @inbounds for i in eachindex(wet)
            wet[i] *= scale
        end
    end
    return wet
end

function late_response(raw, rate::Real; seed = DEFAULT_SEED, n = response_length(raw, rate), r0 = 1.)
    return late_response(raw, filtered_noise(seed, n, rate), rate, r0)
end

"""A microphone image with eight raw pressure reflection logits in octave order."""
struct OctaveImage
    position::MicModel.Point
    reflection::NTuple{8,Float64}
end

"""Offline, images-only stereo FIR with T-077 gauge and latency.

Keep 250 ms of filter settling after the last fractional-delay kernel.
The scene supplies the source, capsules and gauge. Its images are ignored.
"""
function octave_reflections(scene, images)
    isempty(images) && return zeros(0, 2)
    responses = ntuple(8) do b
        band_images = [MicModel.ImageSource(i.position, i.reflection[b]) for i in images]
        band_scene = MicModel.Scene(scene.source, scene.capsules; images = band_images,
                                    r0 = scene.r0, rate = scene.rate)
        MicModel.coefficients(band_scene)
    end
    last_delay = maximum(p.delay for ch in responses[1] for p in ch.paths[2:end])
    n = floor(Int, last_delay) + MicModel.TAPS + 1 + ceil(Int, REFLECTION_SETTLING_SECONDS * scene.rate)
    dry = [1.; zeros(n - 1)]
    summed = zeros(n, 2)
    scratch = similar(summed)
    bank = crossover_bank(scene.rate)
    for (b, channels) in enumerate(responses)
        fill!(scratch, 0)
        for (c, ch) in enumerate(channels)
            reflected = MicModel.Channel(ch.paths[2:end], ch.filters, ch.normalisation)
            MicModel.render_channel!(scratch, c, reflected, dry)
            RoomModel.filter_band!(view(scratch, :, c), bank[b])
        end
        summed .+= scratch
    end
    return summed
end

function convolve_add!(output, input, kernel)
    (isempty(input) || isempty(kernel)) && return output
    samples = size(kernel, 1)
    nfft = nextpow(2, length(input) + samples - 1)
    x = rfft([input; zeros(nfft - length(input))])
    first_live = findfirst(row -> any(!iszero, row), eachrow(kernel))
    isnothing(first_live) && return output
    for c in 1:2
        h = rfft([kernel[:, c]; zeros(nfft - samples)])
        indices = first_live:length(input)
        output[indices, c] .+= view(irfft(x .* h, nfft), indices)
    end
    return output
end

"""Render length(input) frames. Pass the scene's reference distance as `r0` for its wet gauge.

The wet gauge defaults to 1 m. Supplying octave images replaces the scene's broadband images.
"""
function render(scene, input, raw; seed = DEFAULT_SEED, n = nothing, octave_images = nothing, r0 = 1.)
    direct = isnothing(octave_images) ? scene :
             MicModel.Scene(scene.source, scene.capsules; r0 = scene.r0, rate = scene.rate)
    early = MicModel.render(direct, input)
    if !isnothing(octave_images)
        convolve_add!(early, input, octave_reflections(direct, octave_images))
    end
    (isempty(input) || softplus(raw[1]) == 0) && return early
    samples = isnothing(n) ? response_length(raw, scene.rate) : n
    wet = late_response(raw, scene.rate; seed, n = samples, r0)
    return convolve_add!(early, input, wet)
end

"""Backward-integrated energy in dB. By default the first sample is the 0 dB reference."""
function schroeder(signal; normalised = true)
    curve = zeros(length(signal))
    energy = 0.
    @inbounds for i in reverse(eachindex(signal))
        energy += abs2(signal[i])
        curve[i] = energy
    end
    reference = normalised && !isempty(curve) && curve[1] > 0 ? curve[1] : 1.
    return 10 .* log10.(curve ./ reference)
end

"""Fit the Schroeder slope between −5 and −35 dB and extrapolate to −60 dB."""
function band_t60(signal, rate)
    db = schroeder(signal)
    first = findfirst(<=(-5.), db)
    last = findlast(>=(-35.), db)
    (isnothing(first) || isnothing(last) || last <= first) && return NaN
    centre = (first + last) / 2
    cross, power = 0., 0.
    for i in first:last
        t = i - centre
        cross += t * db[i]
        power += t*t
    end
    return -60power / (cross * rate)
end

"""Clarity in dB with the 50 ms window beginning at the channel's direct arrival."""
function c50(signal, rate; arrival = MicModel.LATENCY)
    split = clamp(ceil(Int, arrival + 0.05rate), 0, length(signal))
    return 10log10(sum(abs2, view(signal, 1:split)) /
                   sum(abs2, view(signal, split + 1:length(signal))))
end

end # module
