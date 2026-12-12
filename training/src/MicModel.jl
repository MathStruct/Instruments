"""Stereo microphone geometry, causal fractional delay, and calibrated capsule colour."""
module MicModel

using Enzyme: Reverse, Active, Const, Duplicated, autodiff
using FFTW: rfft, irfft

export Scene, Capsule, ImageSource, coefficients, delay_kernel, colour_response,
       render, render_reference, parameter_gradient

const TAPS = 48
const LATENCY = TAPS ÷ 2
const SOUND_SPEED = 343.0
const MIN_DISTANCE = 0.05
const Point = NTuple{3,Float64}
const Colour = NTuple{4,NTuple{3,Float64}}
const Biquad = NTuple{5,Float64}
const FLAT = ntuple(_ -> (0.0, 0.0, 0.0), 4)

"""A capsule with angles in radians (azimuth from +y toward +x, elevation toward +z).

Colour sections are low shelf, two peaks, and high shelf, each given as raw
(frequency, gain, Q).
"""
struct Capsule
    position::Point
    azimuth::Float64
    elevation::Float64
    directivity::Float64
    colour::Colour
end
Capsule(position, azimuth, elevation, directivity) =
    Capsule(position, azimuth, elevation, directivity, FLAT)

struct ImageSource
    position::Point
    reflection::Float64
end

"""Geometry in metres, with an optional fixed reference distance.

With no explicit r0, use the shorter clamped direct path. An explicit r0 can
also specify a time origin for offline renders with negative path delays.
"""
struct Scene
    source::Point
    capsules::NTuple{2,Capsule}
    images::Vector{ImageSource}
    r0::Union{Nothing,Float64}
    rate::Float64
end
Scene(source, capsules; images = ImageSource[], r0 = nothing, rate = 48000.0) =
    Scene(source, capsules, images, r0, rate)

struct Path
    delay::Float64  # geometric delay in samples
    gain::Float64
end

struct Channel
    paths::Vector{Path}
    filters::NTuple{4,Biquad}
    normalisation::Float64
end

function sigmoid(x)
    if x >= 0
        return 1 / (1 + exp(-x))
    end
    e = exp(x)
    return e / (1 + e)
end

function distance(direction)
    x, y, z = direction
    return sqrt(x*x + y*y + z*z)
end

function path(position, capsule, reflection, r0, rate)
    direction = position .- capsule.position
    r = distance(direction)
    rd = max(r, MIN_DISTANCE)
    az, el = capsule.azimuth, capsule.elevation
    axis = (sin(az) * cos(el), cos(az) * cos(el), sin(el))
    x, y, z = direction
    cosine = r == 0 ? 0.0 : (axis[1]*x + axis[2]*y + axis[3]*z) / r
    alpha = sigmoid(capsule.directivity)
    return Path((rd - r0) / SOUND_SPEED * rate, reflection * (alpha + (1 - alpha)*cosine) * (r0 / rd))
end

function biquad(kind, raw, rate)
    u, w, q = raw
    f = 50 * (0.44 * rate / 50)^sigmoid(u)
    a = 10.0^(0.3 * tanh(w))  # RBJ A = 10^(dB/40), dB = 12 tanh(w)
    quality = 0.3 + 3.7 * sigmoid(q)
    omega = 2π * f / rate
    c = cos(omega)
    alpha = sin(omega) / (2 * quality)
    if kind == 2 || kind == 3
        b0, b1, b2 = 1 + alpha*a, -2c, 1 - alpha*a
        a0, a1, a2 = 1 + alpha/a, -2c, 1 - alpha/a
    else
        # RBJ shelf equations with alpha expressed using Q.
        plus, minus = a + 1, a - 1
        t = 2sqrt(a) * alpha
        if kind == 1
            b0, b1, b2 = a*(plus - minus*c + t), 2a*(minus - plus*c), a*(plus - minus*c - t)
            a0, a1, a2 = plus + minus*c + t, -2*(minus + plus*c), plus + minus*c - t
        else
            b0, b1, b2 = a*(plus + minus*c + t), -2a*(minus + plus*c), a*(plus + minus*c - t)
            a0, a1, a2 = plus - minus*c + t, 2*(minus - plus*c), plus - minus*c - t
        end
    end
    return (b0/a0, b1/a0, b2/a0, a1/a0, a2/a0)
end

function polynomial_power(b0, b1, b2, c, s)
    # Rotate by exp(iω) before evaluating to avoid a second pair of trig calls.
    return abs2(b1 + (b0 + b2)*c) + abs2((b0 - b2)*s)
end

function channel_coefficients(scene, capsule, r0)
    all(isfinite, capsule.position) && all(isfinite, (capsule.azimuth, capsule.elevation, capsule.directivity)) &&
        all(section -> all(isfinite, section), capsule.colour) ||
        throw(ArgumentError("non-finite capsule parameter"))
    paths = Vector{Path}(undef, 1 + length(scene.images))
    paths[1] = path(scene.source, capsule, 1.0, r0, scene.rate)
    for (i, image) in enumerate(scene.images)
        all(isfinite, image.position) && isfinite(image.reflection) ||
            throw(ArgumentError("non-finite image source parameter"))
        paths[i + 1] = path(image.position, capsule, sigmoid(image.reflection), r0, scene.rate)
    end
    for p in paths
        isfinite(p.gain) && abs(p.delay) < typemax(Int) ÷ 2 ||
            throw(ArgumentError("unrepresentable path"))
    end
    filters = ntuple(i -> biquad(i, capsule.colour[i], scene.rate), 4)
    omega = 2π * 1000 / scene.rate
    c, s = cos(omega), sin(omega)
    power = 1.0
    for (b0, b1, b2, a1, a2) in filters
        power *= polynomial_power(b0, b1, b2, c, s) / polynomial_power(1.0, a1, a2, c, s)
    end
    normalisation = inv(sqrt(power))
    isfinite(normalisation) && normalisation > 0 || throw(ArgumentError("unrepresentable capsule colour"))
    return Channel(paths, filters, normalisation)
end

function reference_distance(scene::Scene)
    isnothing(scene.r0) || return scene.r0
    return max(MIN_DISTANCE, min(distance(scene.source .- scene.capsules[1].position),
                                 distance(scene.source .- scene.capsules[2].position)))
end

function coefficients(scene::Scene)
    all(isfinite, scene.source) && isfinite(scene.rate) && scene.rate > 2000 ||
        throw(ArgumentError("invalid source or rate (must exceed 2 kHz)"))
    r0 = reference_distance(scene)
    isfinite(r0) && r0 > 0 || throw(ArgumentError("r0 must be finite and positive"))
    return (channel_coefficients(scene, scene.capsules[1], r0),
            channel_coefficients(scene, scene.capsules[2], r0))
end

function windowed_sinc(x)
    if abs(x) >= LATENCY
        return 0.0
    end
    # Reduce around the nearest integer to get exact zeros without a branch
    # that erases the derivative at the non-central integer taps.
    nearest = round(Int, x)
    if abs(x) < 1e-4
        z = (π*x)^2
        sinc = 1 - z/6 + z*z/120
    else
        sinc = (iseven(nearest) ? 1.0 : -1.0) * sin(π*(x - nearest)) / (π*x)
    end
    window = sin(π * (LATENCY - abs(x)) / TAPS)^2
    return sinc * window
end

"""Return the first integer lag and the 48 taps (including 24 samples of latency)."""
function delay_kernel(delay)
    base = floor(Int, delay)
    fraction = delay - base
    return base + 1, ntuple(i -> windowed_sinc(i - LATENCY - fraction), TAPS)
end

function render_channel!(output, ch, channel, input)
    n = length(input)
    for p in channel.paths
        start, taps = delay_kernel(p.delay)
        for k in eachindex(taps)
            lag = start + k - 1
            weight = p.gain * taps[k]
            # Do not skip zero taps: they can have a nonzero delay derivative.
            for i in max(1, 1 + lag):min(n, n + lag)
                output[i, ch] += weight * input[i - lag]
            end
        end
    end
    for (b0, b1, b2, a1, a2) in channel.filters
        s1, s2 = 0.0, 0.0
        for i in 1:n
            x = output[i, ch]
            y = b0*x + s1
            s1, s2 = b1*x - a1*y + s2, b2*x - a2*y
            output[i, ch] = y
        end
    end
    for i in 1:n
        output[i, ch] *= channel.normalisation
    end
    return nothing
end

"""Render an N×2 Float64 matrix. Samples outside the dry input are zero."""
function render(scene::Scene, input::AbstractVector)
    left, right = coefficients(scene)
    output = zeros(length(input), 2)
    render_channel!(output, 1, left, input)
    render_channel!(output, 2, right, input)
    return output
end

function colour_response(channel::Channel, omega)
    z = cis(-omega)
    z2 = z*z
    h = complex(channel.normalisation)
    for (b0, b1, b2, a1, a2) in channel.filters
        h *= (b0 + b1*z + b2*z2) / (1 + a1*z + a2*z2)
    end
    return h
end

"""Render on a long zero-padded FFT using exact delays and analytic IIR responses.

The result includes the same 24-sample time origin as the time-domain renderer.
At the unpaired Nyquist bin the real part is used to preserve a real signal.
"""
function render_reference(scene::Scene, input::AbstractVector)
    channels = coefficients(scene)
    isempty(input) && return zeros(0, 2)
    max_delay = maximum(abs(p.delay) for ch in channels for p in ch.paths)
    n = nextpow(2, 4 * (length(input) + ceil(Int, max_delay) + LATENCY))
    offset = n ÷ 4
    indices = offset .+ eachindex(input)
    padded = zeros(n)
    padded[indices] = input
    dry = rfft(padded)
    output = zeros(length(input), 2)
    for (c, channel) in enumerate(channels)
        wet = similar(dry)
        for k in eachindex(wet)
            omega = 2π * (k - 1) / n
            propagation = sum(p.gain * cis(-omega * (p.delay + LATENCY)) for p in channel.paths)
            wet[k] = dry[k] * colour_response(channel, omega) * propagation
        end
        wet[end] = real(wet[end])
        output[:, c] = irfft(wet, n)[indices]
    end
    return output
end

"""Differentiate a scalar loss through the time-domain renderer with Enzyme."""
function parameter_gradient(loss, parameters::Vector{Float64}, constants...)
    gradient = zeros(length(parameters))
    autodiff(Reverse, loss, Active, Duplicated(parameters, gradient), map(Const, constants)...)
    return gradient
end

end
