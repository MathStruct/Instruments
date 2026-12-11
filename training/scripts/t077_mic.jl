#!/usr/bin/env julia

using InstrumentsTraining.MicModel
using Enzyme: Forward, Const, Duplicated, autodiff
using FFTW: rfft, irfft
using LinearAlgebra: BLAS, Diagonal, dot, norm
using Printf: @printf

const ROOT = normpath(joinpath(@__DIR__, "../.."))
const RATE = 48000.0
const N = 2048
const PULSE_CENTER = 128
const SOURCE = (0.12, -0.07, 0.94)
const FLOOR_IMAGE = (SOURCE[1], SOURCE[2], -SOURCE[3])

function golden()
    path = joinpath(ROOT, "crates/dsp/tests/data/t077_mic_golden.txt")
    mkpath(dirname(path))
    n = 1200
    impulse = [1.0; zeros(n - 1)]
    open(path, "w") do io
        println(io, "t077-mic-v1 6")
        for rate in (44100.0, 48000.0, 96000.0)
            neutral = Capsule((0.0, -1.0, 0.0), 0.0, 0.0, -0.5)
            a = Capsule((-0.15, -1.0, 0.1), -0.33, -0.13, 0.1,
                ((-1.6, 0.2, 0.1), (-0.75, -0.35, 0.9), (0.5, 0.23, -0.2), (1.0, -0.12, 0.1)))
            b = Capsule((0.22, -1.2, 0.02), 0.17, 0.12, -0.7,
                ((-2.0, -0.3, 0.2), (-0.5, 0.4, 0.0), (0.7, -0.1, 0.3), (0.8, 0.11, -0.4)))
            scenes = (
                ("neutral", Scene((0.0, 0.0, 0.0), (neutral, neutral); rate)),
                ("coloured", Scene((0.1, 0.05, 0.2), (a, b); rate, r0 = 0.8,
                    images = [ImageSource((0.1, 0.05, -1.2), -0.3)])),
            )
            for (name, scene) in scenes
                # Whitespace format: scene header, source, two capsules, images, L/R rows.
                println(io, join((name, rate, something(scene.r0, "auto"), length(scene.images), n), ' '))
                println(io, join(scene.source, ' '))
                for c in scene.capsules
                    println(io, join((c.position..., c.azimuth, c.elevation, c.directivity,
                                      Iterators.flatten(c.colour)...), ' '))
                end
                for image in scene.images
                    println(io, join((image.position..., image.reflection), ' '))
                end
                for (l, r) in eachrow(render(scene, impulse))
                    @printf(io, "%.10g %.10g\n", l, r)
                end
            end
        end
    end
    println("Golden: 6 scenes × $n samples per channel at 44.1, 48 and 96 kHz")
end

function geometry(midpoint, heading, yaw)
    # Pair spacing stays fixed at 36 cm. Vary incidence and floor-path separation.
    dx, dy = 0.18cos(heading), 0.18sin(heading)
    x, y, z = midpoint
    return (Capsule((x - dx, y - dy, z), π / 2 - yaw + 0.27, -0.20, 0.0),
            Capsule((x + dx, y + dy, z), π / 2 - yaw - 0.19, 0.13, 0.0))
end

const PLACEMENTS = (
    geometry((0.22, -1.43, 1.27), 0.24, 1.20),
    geometry((0.79, -0.99, 0.63), -0.36, 1.64),
    geometry((-0.81, -1.18, 1.40), 0.53, 1.06),
    geometry((-0.34, 1.24, 0.86), 0.71, -1.20),
    geometry((0.51, 1.37, 1.15), -0.39, -1.54),
)

function capsule_from_parameters(c, p, offset, position)
    colour = ntuple(j -> ntuple(k -> p[offset + 3(j - 1) + k], 3), 4)
    return Capsule(position, c.azimuth, c.elevation, p[25 + offset ÷ 12], colour)
end

function fitted_scene(p, placement, position)
    a, b = placement
    left = capsule_from_parameters(a, p, 0, position)
    right = capsule_from_parameters(b, p, 12, b.position)
    return Scene(SOURCE, (left, right); r0 = 0.6, images = [ImageSource(FLOOR_IMAGE, p[27])])
end

# Four smooth log-frequency bands are shared by all placements and channels.
function excitation(cutoff)
    centres = log2.((90.0, 380.0, 1700.0, 8000.0))
    hz = (0:N÷2) .* (RATE / N)
    weights = [exp(-0.5 * ((log2(max(f, 20.0)) - b) / 1.25)^2) for f in hz, b in centres]
    weights ./= sum(weights; dims = 2)
    base = [cis(-2π * k * PULSE_CENTER / N) * exp(-(f / cutoff)^10)
            for (k, f) in zip(0:N÷2, hz)]
    return (; base, weights)
end

function dry_spectrum(p, excitation)
    return excitation.base .* exp.(excitation.weights * p[28:31])
end

function render_fit(p, placement, position, dry)
    return render(fitted_scene(p, placement, position), dry)
end

struct FeatureView
    indices::UnitRange{Int}
    window::Vector{Float64}
    bins::UnitRange{Int}
    weight::Float64
end

function feature_views(band)
    return [FeatureView(1:n, n == N ? ones(n) : [sinpi((i - 0.5) / n)^2 for i in 1:n],
                        max(2, ceil(Int, 50 * n / RATE) + 1):floor(Int, band * n / RATE) + 1,
                        0.15)
            for n in (N, 384)]
end

# Vector of waveform samples and two log magnitude spectra for least squares.
# FFTs are linear, so a directional derivative uses the same FFT on the tangent.
function features(y, views, time_scale; tangent = nothing)
    signal = isnothing(tangent) ? y : tangent
    values = vec(signal .* time_scale)
    for view in views, c in axes(y, 2)
        z = rfft(y[view.indices, c] .* view.window)[view.bins]
        power = abs2.(z) .+ 1e-8
        scale = view.weight / sqrt(length(z))
        if isnothing(tangent)
            append!(values, (scale / 2) .* log.(power))
        else
            dz = rfft(tangent[view.indices, c] .* view.window)[view.bins]
            append!(values, scale .* real.(conj.(z) .* dz) ./ power)
        end
    end
    return values
end

function fit_dataset(placements, parameters, excitation, band)
    input = irfft(dry_spectrum(parameters, excitation), N)
    views = feature_views(band)
    return map(placements) do placement
        reference = render_reference(fitted_scene(parameters, placement, placement[1].position), input)
        time_scale = 1 / norm(reference)
        target = features(reference, views, time_scale)
        return (; placement, reference, views, time_scale, target)
    end
end

function fit_context(parameters, excitation)
    spectrum = dry_spectrum(parameters, excitation)
    dry = irfft(spectrum, N)
    tilts = [irfft(spectrum .* excitation.weights[:, i], N) for i in 1:4]
    return dry, tilts
end

function fit_residual(parameters, dataset, excitation)
    dry, tilts = fit_context(parameters, excitation)
    predictions = map(dataset) do d
        render_fit(parameters, d.placement, d.placement[1].position, dry)
    end
    parts = map(dataset, predictions) do d, y
        features(y, d.views, d.time_scale) - d.target
    end
    residual = vcat(parts...)
    function jacobian()
        jac = Matrix{Float64}(undef, length(residual), length(parameters))
        Threads.@threads for i in eachindex(parameters)
            dp = zeros(length(parameters))
            dp[i] = 1
            ddry = i > 27 ? tilts[i - 27] : zeros(N)
            offset = 0
            for (d, y) in zip(dataset, predictions)
                dy, = autodiff(Forward, render_fit, Duplicated(parameters, dp), Const(d.placement),
                               Const(d.placement[1].position), Duplicated(dry, ddry))
                column = features(y, d.views, d.time_scale; tangent = dy)
                jac[offset .+ eachindex(column), i] = column
                offset += length(column)
            end
        end
        return jac
    end
    return residual, jacobian
end

function position_residual(x, parameters, dataset, excitation)
    dry = irfft(dry_spectrum(parameters, excitation), N)
    d = only(dataset)
    pos = (x[1], x[2], x[3])
    y = render_fit(parameters, d.placement, pos, dry)
    residual = features(y, d.views, d.time_scale) - d.target
    function jacobian()
        jac = Matrix{Float64}(undef, length(residual), 3)
        for i in 1:3
            dir = ntuple(j -> Float64(j == i), 3)
            dy, = autodiff(Forward, render_fit, Const(parameters), Const(d.placement),
                           Duplicated(pos, dir), Const(dry))
            jac[:, i] = features(y, d.views, d.time_scale; tangent = dy)
        end
        return jac
    end
    return residual, jacobian
end

function least_squares(residual_at, initial; iterations = 60, max_step = 0.35)
    x = copy(initial)
    residual, build_jacobian = residual_at(x)
    cost = sum(abs2, residual)
    damping = 0.01
    for _ in 1:iterations
        jac = build_jacobian()
        gram = jac' * jac
        slope = jac' * residual
        regulariser = Diagonal(max.(diag_elements(gram), 1e-8))
        accepted = false
        for _ in 1:10
            step = -(gram + damping * regulariser) \ slope
            # Keep weakly identified raw parameters from saturating their transforms.
            step .*= min(1.0, max_step / maximum(abs, step))
            trial = x + step
            trial_residual, trial_jacobian = residual_at(trial)
            trial_cost = sum(abs2, trial_residual)
            if trial_cost < cost
                improvement = cost - trial_cost
                x, cost = trial, trial_cost
                residual, build_jacobian = trial_residual, trial_jacobian
                damping = max(1e-8, damping / 3)
                accepted = true
                improvement < 1e-13 && return x, cost
                break
            end
            damping *= 5
        end
        accepted || break
    end
    return x, cost
end

diag_elements(matrix) = [matrix[i, i] for i in axes(matrix, 1)]

function arrival_error(reference, prediction, direct_delay, reflected_delay)
    # Cross-correlate the direct pulse only. Fit a parabola around the peak.
    centre = PULSE_CENTER + 1 + 24 + round(Int, direct_delay)
    radius = min(45, floor(Int, (reflected_delay - direct_delay) / 3))
    window = centre-radius:centre+radius
    lags = -6:6
    correlation = [dot(reference[window], prediction[window .+ lag]) for lag in lags]
    i = argmax(correlation)
    # A peak on the edge means the error exceeds the search range: report it as a failure.
    i in (firstindex(correlation), lastindex(correlation)) && return Inf
    a, b, c = correlation[i-1:i+1]
    return lags[i] + (a - c) / (2 * (a - 2b + c))
end

function octave_error(reference, prediction)
    ref = abs2.(rfft([reference; zeros(8192 - length(reference))]))
    fit = abs2.(rfft([prediction; zeros(8192 - length(prediction))]))
    errors = Float64[]
    for centre in (1000 * 2.0^(i / 3) for i in -13:12)
        lo = max(50, centre / 2.0^(1/6))
        hi = min(16000, centre * 2.0^(1/6))
        bins = ceil(Int, lo * 8192 / RATE) + 1:floor(Int, hi * 8192 / RATE) + 1
        isempty(bins) && continue
        push!(errors, 10log10(sum(fit[bins]) / sum(ref[bins])))
    end
    return norm(errors) / sqrt(length(errors))
end

function calibrate()
    BLAS.set_num_threads(1)
    start = time()
    truth = [
        -1.65, 0.16, -0.23,  -0.82, -0.24, 0.29,  0.41, 0.25, 0.16,  1.22, -0.19, 0.02,
        -1.83, -0.19, 0.19,  -0.69, 0.22, -0.11,  0.55, -0.25, 0.21,  1.07, 0.24, -0.12,
        -0.63, 0.22, -0.57,  0.19, -0.14, 0.16, -0.21,
    ]
    initial = [
        -1.5, 0.04, 0.0,  -1.0, -0.07, 0.0,  0.25, 0.07, 0.0,  1.0, -0.05, 0.0,
        -1.5, -0.04, 0.0,  -1.0, 0.07, 0.0,  0.25, -0.07, 0.0,  1.0, 0.05, 0.0,
        0.0, 0.0, -1.0,  0.0, 0.0, 0.0, 0.0,
    ]
    broadband = excitation(18300.0)
    dataset = fit_dataset(PLACEMENTS, truth, broadband, 17500)
    train = dataset[1:4]
    fitted, loss = least_squares(p -> fit_residual(p, train, broadband), initial)
    held = dataset[5]
    scene = fitted_scene(fitted, held.placement, held.placement[1].position)
    prediction = render(scene, irfft(dry_spectrum(fitted, broadband), N))
    level = [20log10(norm(prediction[:, i]) / norm(held.reference[:, i])) for i in 1:2]
    arrivals = [arrival_error(held.reference[:, c], prediction[:, c], ch.paths[1].delay, ch.paths[2].delay)
                for (c, ch) in enumerate(coefficients(scene))]
    octaves = [octave_error(held.reference[:, c], prediction[:, c]) for c in 1:2]

    # One capsule, one placement, known source, orientation and colour. Start with
    # a low-band excitation for a wider time-alignment basin, then refine broadband.
    placement = PLACEMENTS[1]
    true_position = collect(placement[1].position)
    initial_position = true_position + [0.06, 0.08, 0.0]
    low = excitation(700.0)
    low_reference = fit_dataset((placement,), truth, low, 650)
    fit_low, _ = least_squares(x -> position_residual(x, truth, low_reference, low), initial_position)
    fitted_position, _ = least_squares(x -> position_residual(x, truth, (dataset[1],), broadband), fit_low)
    position_error = norm(fitted_position - true_position)
    elapsed = time() - start

    output = joinpath(ROOT, "training/results/t077")
    mkpath(output)
    open(joinpath(output, "parameters.csv"), "w") do io
        println(io, "parameter,initial,truth,fitted")
        names = ["$(c)_$(section)_$(parameter)" for c in ("left", "right")
                 for section in ("low_shelf", "peak_1", "peak_2", "high_shelf")
                 for parameter in ("frequency", "gain", "q")]
        append!(names, ["left_alpha", "right_alpha", "floor_reflection", "tilt_90", "tilt_380",
                        "tilt_1700", "tilt_8000"])
        append!(names, ["position_x", "position_y", "position_z"])
        for row in zip(names, [initial; initial_position], [truth; true_position], [fitted; fitted_position])
            println(io, join(row, ','))
        end
    end
    rows = (("level_left_db", abs(level[1]), 0.5), ("level_right_db", abs(level[2]), 0.5),
            ("interchannel_level_db", abs(level[1] - level[2]), 0.3),
            ("arrival_left_samples", abs(arrivals[1]), 0.05),
            ("arrival_right_samples", abs(arrivals[2]), 0.05),
            ("spectrum_left_db_rms", octaves[1], 1.0), ("spectrum_right_db_rms", octaves[2], 1.0),
            ("position_metres", position_error, 0.01))
    open(joinpath(output, "scores.csv"), "w") do io
        println(io, "metric,error,limit,pass")
        for (metric, error, limit) in rows
            println(io, join((metric, error, limit, error <= limit), ','))
        end
    end
    for (metric, error, limit) in rows
        @printf("%-26s %.7g / %.4g %s\n", metric, error, limit, error <= limit ? "PASS" : "FAIL")
    end
    @printf("Training loss %.7g | elapsed %.2f s | %d Julia threads\n", loss, elapsed, Threads.nthreads())
    return all(error <= limit for (_, error, limit) in rows)
end

if ARGS == ["golden"]
    golden()
elseif ARGS == ["calibrate"]
    calibrate() || exit(1)
else
    error("Usage: julia --project=training -t 8 training/scripts/t077_mic.jl calibrate|golden")
end
