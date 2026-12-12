"""Differentiable stereo room impulse response in the T-077 time and distance gauge."""
module RoomModel

using ..MicModel: MicModel
using FFTW: rfft, irfft

export splitmix64, crossover_bank, filter_bands, filtered_noise, decay_times, response_length,
       fade_in, late_components, late_response, render, schroeder, band_t60, c50

const CROSSOVERS = (88., 177., 354., 707., 1414., 2828., 5657.)
const FADE_SECONDS = 0.01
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
response_length(raw, rate) =
    MicModel.LATENCY + ceil(Int, (softplus(raw[2]) + FADE_SECONDS + 1.2maximum(decay_times(raw))) * rate)

function fade_in(t)
    t <= 0 && return 0.
    t >= FADE_SECONDS && return 1.
    return sin(π * t / (2FADE_SECONDS))^2
end

"""Individual enveloped octave signals, before stereo energy normalisation."""
function late_components(raw, noise, rate)
    length(raw) == PARAMETER_COUNT || throw(ArgumentError("expected 17 raw room parameters"))
    components = similar(noise)
    onset = softplus(raw[2])
    for c in 1:2, b in 1:8
        slope = -3log(10.) / decay_time(raw, b)
        gain = exp(log(10.) * band_level(raw, b) / 20)
        @inbounds for i in axes(noise, 1)
            t = (i - 1 - MicModel.LATENCY) / rate - onset
            components[i, b, c] = t <= 0 ? 0. : gain * fade_in(t) * exp(slope * t) * noise[i, b, c]
        end
    end
    return components
end

"""Wet-only stereo IR. Fixed-size prefiltered noise keeps the raw parameters differentiable."""
function late_response(raw, noise, rate)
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
        scale = softplus(raw[1]) / sqrt(energy / 2)
        @inbounds for i in eachindex(wet)
            wet[i] *= scale
        end
    end
    return wet
end

function late_response(raw, rate::Real; seed = DEFAULT_SEED, n = response_length(raw, rate))
    return late_response(raw, filtered_noise(seed, n, rate), rate)
end

"""Render the first length(input) frames, as in MicModel. Pad the input to retain the tail."""
function render(scene, input, raw; seed = DEFAULT_SEED, n = nothing)
    early = MicModel.render(scene, input)
    (isempty(input) || softplus(raw[1]) == 0) && return early
    samples = isnothing(n) ? response_length(raw, scene.rate) : n
    wet = late_response(raw, scene.rate; seed, n = samples)
    # Linear convolution for offline audio. Neither the IR nor the streaming Rust stage uses FFT.
    nfft = nextpow(2, length(input) + samples - 1)
    x = rfft([input; zeros(nfft - length(input))])
    first_live = findfirst(row -> any(!iszero, row), eachrow(wet))
    isnothing(first_live) && return early
    for c in 1:2
        h = rfft([wet[:, c]; zeros(nfft - samples)])
        indices = first_live:length(input)
        early[indices, c] .+= view(irfft(x .* h, nfft), indices)
    end
    return early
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
