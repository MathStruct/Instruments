#!/usr/bin/env julia
using InstrumentsTraining: MicModel as Mic, RoomModel as Room, Wav
using Enzyme: Forward, Const, Duplicated, autodiff
using LinearAlgebra: BLAS, Diagonal, dot, norm
using Printf: @printf

const ROOT = normpath(joinpath(@__DIR__, "../.."))
const RESULTS = joinpath(ROOT, "training/results/t076")
const RATE = 48000.
const SEED = UInt64(76)
const DIMENSIONS = (9., 7., 4.5)
const CENTRES = (63, 125, 250, 500, 1000, 2000, 4000, 8000)
# Amplitude reflection coefficients, ordered x−, x+, y−, y+, z−, z+.
const REFLECTION = [
    0.93 0.92 0.91 0.89 0.88 0.85 0.81 0.77
    0.92 0.91 0.89 0.88 0.87 0.85 0.83 0.79
    0.90 0.89 0.87 0.84 0.82 0.79 0.76 0.72
    0.94 0.93 0.93 0.92 0.90 0.88 0.84 0.80
    0.94 0.94 0.93 0.92 0.91 0.89 0.86 0.82
    0.90 0.89 0.88 0.86 0.85 0.83 0.78 0.74
]
const SOURCE = (3.2, 2.5, 1.15)
function spaced_pair(midpoint, heading)
    dx, dy = 0.18cos(heading), 0.18sin(heading)
    x, y, z = midpoint
    return ((x - dx, y - dy, z), (x + dx, y + dy, z))
end
const PLACEMENTS = (spaced_pair((4.8, 4.1, 1.42), 0.2), spaced_pair((5.1, 3.65, 1.65), -0.4))

invsoft(x) = log(expm1(x))
logit(x) = log(x / (1 - x))
sigmoid(x) = inv(1 + exp(-x))
distance(a, b) = sqrt(sum(abs2, a .- b))

# Allen–Berkley images have coordinates 2Ln + (1−2p)s for parity p ∈ {0,1}.
# The lower and upper walls are hit |n−p| and |n| times respectively.
function axis_images(length_m, source_m, extent, lower, upper)
    bound = ceil(Int, extent / (2length_m)) + 1
    return [(2length_m*n + (1 - 2p)*source_m,
             ntuple(b -> lower[b]^abs(n - p) * upper[b]^abs(n), 8))
            for n in -bound:bound for p in 0:1]
end

# Independent fractional delay: local Blackman-windowed sinc, unit DC gain.
# Tabulate the integer phases of the window. Only the fractional phase changes
# per image, so each path uses one pair of trig calls per cosine term.
const BLACKMAN_PHASES = ntuple(i -> (sincospi((i - 24) / 24), sincospi((i - 24) / 12)), 48)
function reference_kernel(delay)
    centre = floor(Int, delay)
    fraction = delay - centre
    sm, cm = sincospi(fraction / 24)
    sh, ch = sincospi(fraction / 12)
    sine = sinpi(fraction)
    weights = ntuple(Val(48)) do i
        j = i - 24
        x = j - fraction
        abs(x) >= 24 && return 0.
        wave = iszero(x) ? 1. : (isodd(j) ? sine : -sine) / (π*x)
        ((sj, cj), (sk, ck)) = BLACKMAN_PHASES[i]
        window = 0.42 + 0.5(cj*cm + sj*sm) + 0.08(ck*ch + sk*sh)
        return wave * window
    end
    return centre - 23, weights ./ sum(weights)
end

function shoebox(source, pair, horizon, reflection, bank)
    speed = 343.
    rate = RATE
    reference_lag = 24
    r0 = minimum(distance(source, mic) for mic in pair)
    max_distance = r0 + speed * horizon
    nx, ny, nz = ntuple(3) do i
        axis_images(DIMENSIONS[i], source[i], max_distance,
                    view(reflection, 2i-1, :), view(reflection, 2i, :))
    end
    n = ceil(Int, (horizon + 0.12) * rate) + reference_lag
    buffers = zeros(n, 8, 2)
    for c in 1:2
        mx, my, mz = pair[c]
        for (x, rx) in nx, (y, ry) in ny
            horizontal = (x - mx)^2 + (y - my)^2
            horizontal <= max_distance^2 || continue
            for (z, rz) in nz
                squared = horizontal + (z - mz)^2
                squared <= max_distance^2 || continue
                r = sqrt(squared)
                lag, weights = reference_kernel(reference_lag + (r - r0) / speed * rate)
                inverse_distance = r0 / r
                for b in 1:8
                    gain = inverse_distance * rx[b] * ry[b] * rz[b]
                    # Reference latency and extra filter settling frames bound every tap.
                    @inbounds @simd for k in eachindex(weights)
                        buffers[lag + k, b, c] += gain * weights[k]
                    end
                end
            end
        end
    end
    output = zeros(n, 2)
    for c in 1:2, b in 1:8
        output[:, c] .+= Room.filter_band!(view(buffers, :, b, c), bank[b])
    end
    return output
end

function analyse(stereo, bank)
    bands = Array{Float64}(undef, size(stereo, 1), 8, 2)
    for c in 1:2
        bands[:, :, c] .= Room.filter_bands(view(stereo, :, c), bank)
    end
    return bands
end

# Part of the dry-source definition for calibration, scoring and the listening demo.
function source_highpass(rate)
    _, high, _ = Room.crossover(20., rate)
    return (high, high)
end

function condition_source!(stereo::AbstractMatrix, sections)
    for channel in eachcol(stereo)
        Room.filter_band!(channel, sections)
    end
    return stereo
end

function measured_reference(pair, bank, source_filter)
    # First measure actual slopes from rendered images. Re-render to 1.5 × that decay.
    horizon = 1.5
    for _ in 1:8
        reference = condition_source!(shoebox(SOURCE, pair, horizon, REFLECTION, bank), source_filter)
        bands = analyse(reference, bank)
        slowest = maximum(Room.band_t60(view(bands, :, b, c), RATE) for b in 1:8, c in 1:2)
        next_horizon = 1.5slowest
        @printf("Reference horizon %.4f s, measured slowest T60 %.4f s\n", horizon, slowest)
        flush(stdout)
        abs(next_horizon - horizon) < 0.001 && return reference, bands, horizon
        horizon = next_horizon
    end
    error("reference horizon did not converge")
end

function wall_position(source, wall, dimensions = DIMENSIONS)
    axis = (wall + 1) ÷ 2
    mirror = 2 * (isodd(wall) ? 0. : dimensions[axis]) - source[axis]
    return Base.setindex(source, mirror, axis)
end

# Construct model mirrors geometrically. The reference renderer enumerates the
# full tiling and never uses this list. Wall index zero means a single bounce.
function model_image_geometry(source, dimensions)
    images = [(position = wall_position(source, wall, dimensions), walls = (wall, 0))
              for wall in 1:6]
    for first_wall in 1:6, second_wall in first_wall+1:6
        (first_wall + 1) ÷ 2 == (second_wall + 1) ÷ 2 && continue
        first = wall_position(source, first_wall, dimensions)
        push!(images, (position = wall_position(first, second_wall, dimensions),
                       walls = (first_wall, second_wall)))
    end
    for axis in 1:3, direction in (-1, 1)
        position = Base.setindex(source, source[axis] + direction * 2dimensions[axis], axis)
        push!(images, (; position, walls = (2axis - 1, 2axis)))
    end
    return images
end

function reflection_gain(amplitudes, (first, second))
    return second == 0 ? amplitudes[first] : amplitudes[first] * amplitudes[second]
end

function scene_for(pair, raw_walls; rate = RATE)
    amplitudes = sigmoid.(raw_walls)
    images = [Mic.ImageSource(image.position, logit(reflection_gain(amplitudes, image.walls)))
              for image in model_image_geometry(SOURCE, DIMENSIONS)]
    return mic_scene(pair, images; rate)
end

function mic_scene(pair, images; rate = RATE)
    capsules = map(p -> Mic.Capsule(p, 0., 0., 50.), pair)
    return Mic.Scene(SOURCE, capsules; rate, images)
end

impulse(n) = [1.; zeros(n - 1)]

function phase_align(stereo, bank)
    output = similar(stereo)
    for c in 1:2
        output[:, c] .= vec(sum(Room.filter_bands(view(stereo, :, c), bank); dims = 2))
    end
    return output
end

function early_error!(output, walls, direct_error, bases, wall_pairs)
    amplitudes = ntuple(i -> sigmoid(walls[i]), Val(6))
    for i in eachindex(output)
        value = direct_error[i]
        for j in eachindex(wall_pairs)
            value += reflection_gain(amplitudes, wall_pairs[j]) * bases[i, j]
        end
        output[i] = value
    end
    return nothing
end

function fit_early(pair, reference, bank, source_filter, onset)
    # The source high-pass and broadband crossover phase are the same for every basis.
    n = 24 + floor(Int, onset * RATE)
    dry = Room.filter_band!(impulse(n), source_filter)
    direct = Mic.render(mic_scene(pair, Mic.ImageSource[]), dry)
    base = phase_align(direct, bank)
    target = vec(base - reference[1:n, :])
    geometry = model_image_geometry(SOURCE, DIMENSIONS)
    wall_pairs = [image.walls for image in geometry]
    bases = Matrix{Float64}(undef, 2n, length(geometry))
    for (j, image) in enumerate(geometry)
        with_image = Mic.render(mic_scene(pair, [Mic.ImageSource(image.position, 0.)]), dry)
        bases[:, j] .= 2 .* vec(phase_align(with_image - direct, bank))
    end
    function residual(raw)
        out = similar(target)
        early_error!(out, raw, target, bases, wall_pairs)
        return out
    end
    function jacobian(raw)
        j = zeros(length(target), length(raw))
        for i in eachindex(raw)
            tangent = zeros(length(raw))
            tangent[i] = 1
            out, gout = similar(target), similar(target)
            autodiff(Forward, early_error!, Const, Duplicated(out, gout),
                     Duplicated(raw, tangent), Const(target), Const(bases), Const(wall_pairs))
            j[:, i] .= gout
        end
        return j
    end
    return least_squares(residual, jacobian, fill(logit(0.7), 6); iterations = 20).raw
end

# Solve the damped quadratic within the per-coordinate step bounds. Resolve
# coupled coordinates after a bound becomes active so a weak or saturated
# parameter cannot shrink all the other updates.
function bounded_step(curvature, gradient, lower, upper)
    step = clamp.(-(curvature \ gradient), lower, upper)
    slope = gradient + curvature * step
    for _ in 1:100
        movement = 0.
        for i in eachindex(step)
            next = clamp(step[i] - slope[i] / curvature[i, i], lower[i], upper)
            change = next - step[i]
            step[i] = next
            slope .+= change .* view(curvature, :, i)
            movement = max(movement, abs(change))
        end
        movement < 1e-8 && break
    end
    return step
end

function least_squares(residual, jacobian, initial; iterations, max_step = 0.6,
                       lower = fill(-Inf, length(initial)))
    raw = copy(initial)
    error = residual(raw)
    λ = 1e-2
    nonfinite_trials = 0
    result(termination, iteration) = (; raw, rms = norm(error) / sqrt(length(error)),
                                      termination, iteration, nonfinite_trials)
    for iteration in 1:iterations
        j = jacobian(raw)
        curvature = j' * j
        gradient = j' * error
        min_step = max.(lower - raw, -max_step)
        improved = false
        for _ in 1:9
            delta = bounded_step(curvature + λ * Diagonal(max.(diag_values(curvature), 1e-10)),
                                 gradient, min_step, max_step)
            candidate = max.(raw + delta, lower)
            trial = residual(candidate)
            nonfinite_trials += !all(isfinite, trial)
            if norm(trial) < norm(error)
                raw, error = candidate, trial
                λ = max(λ / 3, 1e-8)
                improved = true
                maximum(abs, delta) < 1e-5 && return result(:small_step, iteration)
                break
            end
            λ *= 5
        end
        improved || return result(:no_improvement, iteration)
    end
    return result(:iteration_cap, iterations)
end
diag_values(a) = [a[i, i] for i in axes(a, 1)]

function wet!(output, raw, noise, rate)
    wet = Room.late_response(raw, noise, rate)
    for i in eachindex(output)
        output[i] = wet[i]
    end
    return nothing
end

function curve_windows(reference_bands; step = 1)
    return [begin
        db = Room.schroeder(view(reference_bands, :, b, c); normalised = false)
        finish = findlast(>=(db[1] - 50), db)
        indices = 1:step:finish
        (; indices, target = db[indices], floor = db[1] - 80)
    end for b in 1:8, c in 1:2]
end

# Backward-integrate energy and its directional derivative through the same linear
# octave analysis. The AD work only needs to pass through the fixed-size late renderer.
function curve_residual(bands, windows; tangent = nothing)
    errors = Float64[]
    for c in 1:2, b in 1:8
        (; indices, target, floor) = windows[b, c]
        result = similar(target)
        energy = derivative = 0.
        k = length(indices)
        scale = inv(sqrt(k))
        @inbounds for i in reverse(axes(bands, 1))
            signal = bands[i, b, c]
            energy += signal^2
            if !isnothing(tangent)
                derivative += 2signal * tangent[i, b, c]
            end
            if i == indices[k]
                db = 10log10(energy)
                result[k] = if isnothing(tangent)
                    scale * (max(db, floor) - target[k])
                else
                    db > floor ? scale * (10 / log(10.)) * derivative / energy : 0.
                end
                k -= 1
                k == 0 && break
            end
        end
        append!(errors, result)
    end
    return errors
end

function onset_lower_raw(early_window)
    raw = invsoft(early_window)
    while Room.softplus(raw) < early_window
        raw = nextfloat(raw)
    end
    return raw
end

function fit_late(reference_bands, early, bank, source_filter, initial, onset_window)
    n = size(early, 1)
    noise = Room.filtered_noise(SEED, n, RATE)
    windows = curve_windows(reference_bands; step = 96)
    function residual(raw)
        if Room.softplus(raw[2]) < onset_window
            return fill(Inf, sum(length(window.indices) for window in windows))
        end
        late = Room.late_response(raw, noise, RATE)
        return curve_residual(analyse(condition_source!(early + late, source_filter), bank), windows)
    end
    function jacobian(raw)
        j = Matrix{Float64}(undef, sum(length(window.indices) for window in windows), length(raw))
        bands = analyse(condition_source!(early + Room.late_response(raw, noise, RATE), source_filter), bank)
        for i in eachindex(raw)
            direction = zeros(length(raw))
            direction[i] = 1
            out, tangent = similar(early), similar(early)
            autodiff(Forward, wet!, Const, Duplicated(out, tangent), Duplicated(raw, direction),
                     Const(noise), Const(RATE))
            j[:, i] .= curve_residual(bands, windows; tangent = analyse(condition_source!(tangent, source_filter), bank))
        end
        return j
    end
    lower = fill(-Inf, length(initial))
    lower[2] = onset_lower_raw(onset_window)
    return least_squares(residual, jacobian, max.(initial, lower); iterations = 24, lower)
end

function score(reference, prediction, arrival, b, c)
    a, p = view(reference, :, b, c), view(prediction, :, b, c)
    t_a, t_p = Room.band_t60(a, RATE), Room.band_t60(p, RATE)
    c_a, c_p = Room.c50(a, RATE; arrival), Room.c50(p, RATE; arrival)
    ca, cp = Room.schroeder(a), Room.schroeder(p)
    finish = findlast(>=(-50.), ca)
    rms = norm(view(cp, 1:finish) - view(ca, 1:finish)) / sqrt(finish)
    return (; t_a, t_p, t_error = 100abs(t_p / t_a - 1),
             c_a, c_p, c_error = abs(c_p - c_a), rms)
end

function write_parameters(walls, raw)
    names = ("u_w", "u_0", ("u_$hz" for hz in CENTRES)...,
             ("v_$hz" for hz in CENTRES if hz != 1000)...)
    physical = (Room.softplus(raw[1]), Room.softplus(raw[2]), Room.decay_times(raw)...,
                (Room.band_level(raw, b) for b in 1:8 if b != 5)...)
    open(joinpath(RESULTS, "parameters.csv"), "w") do io
        println(io, "parameter,raw,physical")
        for (i, label) in enumerate(("x_min", "x_max", "y_min", "y_max", "z_min", "z_max"))
            println(io, "rho_$label,$(walls[i]),$(sigmoid(walls[i]))")
        end
        for (label, u, value) in zip(names, raw, physical)
            println(io, "$label,$u,$value")
        end
    end
end

function score_placement(label, filename, reference, pair, walls, raw, bank, source_filter)
    scene = scene_for(pair, walls)
    estimate = Room.render(scene, impulse(size(reference, 1)), raw; seed = SEED)
    predicted = analyse(condition_source!(estimate, source_filter), bank)
    fitted_mic = Mic.coefficients(scene)
    passes = 0
    open(joinpath(RESULTS, filename), "w") do io
        println(io, "channel,band_hz,reference_t60_s,model_t60_s,t60_error_pct,t60_pass,reference_c50_db,model_c50_db,c50_error_db,c50_pass,curve_rms_db,curve_pass")
        for c in 1:2, band in 1:8
            arrival = 24 + fitted_mic[c].paths[1].delay
            s = score(reference, predicted, arrival, band, c)
            flags = (s.t_error <= 10, s.c_error <= 1, s.rms <= 1.5)
            passes += count(identity, flags)
            println(io, join((c, CENTRES[band], s.t_a, s.t_p, s.t_error, flags[1],
                              s.c_a, s.c_p, s.c_error, flags[2], s.rms, flags[3]), ','))
            @printf("%s %s %4d Hz: T60 %.3f%% %s | C50 %.3f dB %s | curve %.3f dB %s\n",
                    label, ("L", "R")[c], CENTRES[band], s.t_error, flags[1] ? "PASS" : "FAIL",
                    s.c_error, flags[2] ? "PASS" : "FAIL", s.rms, flags[3] ? "PASS" : "FAIL")
        end
    end
    return passes
end

function calibration_windows(pair)
    # The direct path comes first in MicCoeffs, followed by the six first-order
    # images and then the second-order paths, in model_image_geometry order.
    paths = Mic.coefficients(scene_for(pair, zeros(6)))
    first = maximum(p.delay for ch in paths for p in view(ch.paths, 1:7))
    second = maximum(p.delay for ch in paths for p in ch.paths)
    return (; first_order = (first + Mic.TAPS) / RATE, second_order = (second + Mic.TAPS) / RATE)
end

function fit_placement_a(reference, bands, bank, source_filter; wall_window, onset_window)
    pair = PLACEMENTS[1]
    walls = fit_early(pair, reference, bank, source_filter, wall_window)
    @printf("Placement A early fitting window ends %.6f s after the reference arrival\n", wall_window)
    @printf("Placement A late onset lower bound: %.6f s after the reference arrival\n", onset_window)
    println("Placement A fitted wall amplitudes: ", round.(sigmoid.(walls); digits = 4))
    flush(stdout)
    t_init = [sum(Room.band_t60(view(bands, :, b, c), RATE) for c in 1:2) / 2 for b in 1:8]
    onset = max(0.045, onset_window)
    initial = [invsoft(0.8); invsoft(onset); invsoft.(max.(t_init .- 0.05, 0.05)); zeros(7)]
    early = Mic.render(scene_for(pair, walls), impulse(size(reference, 1)))
    fit = fit_late(bands, early, bank, source_filter, initial, onset_window)
    isfinite(fit.rms) || error("nonfinite calibration objective at placement A")
    println("Placement A weighted curve residual norm: ", fit.rms * sqrt(sum(length(w.indices)
            for w in curve_windows(bands; step = 96))))
    println("Placement A optimizer: ", fit.termination, " at iteration ", fit.iteration,
            ", ", fit.nonfinite_trials, " nonfinite trials")
    @printf("Placement A fitted late onset: %.6f s after the reference arrival\n", Room.softplus(fit.raw[2]))
    flush(stdout)
    return walls, fit.raw
end

function calibrate()
    BLAS.set_num_threads(1)
    mkpath(RESULTS)
    bank = Room.crossover_bank(RATE)
    source_filter = source_highpass(RATE)
    a, bands_a, horizon_a = measured_reference(PLACEMENTS[1], bank, source_filter)
    println("Placement A reference horizon: ", round(horizon_a; digits = 4), " s")
    windows = calibration_windows(PLACEMENTS[1])
    wall_window = windows.second_order
    onset_window = windows.first_order
    walls, raw = fit_placement_a(a, bands_a, bank, source_filter; wall_window, onset_window)
    write_parameters(walls, raw)

    passes_a = score_placement("A", "scores_A.csv", bands_a, PLACEMENTS[1], walls, raw, bank, source_filter)
    println("Fit placement: $passes_a/48 limits met")

    # B is first rendered after fitting A. Only B's known geometry enters the predictor.
    _, bands_b, horizon_b = measured_reference(PLACEMENTS[2], bank, source_filter)
    passes = score_placement("B", "scores.csv", bands_b, PLACEMENTS[2], walls, raw, bank, source_filter)
    open(joinpath(RESULTS, "README.md"), "w") do io
        println(io, """
        # T-076 synthetic room calibration

        Placement A met **$passes_a of 48** limits and held-out B met **$passes of 48**
        (T60 ≤ 10%, C50 ≤ 1 dB and Schroeder curve RMS ≤ 1.5 dB per octave per channel).
        See `scores_A.csv` and `scores.csv` for every check.

        The 9 × 7 × 4.5 m reference follows the [Allen–Berkley image method](https://doi.org/10.1121/1.382599).
        Reflection coefficients are pressure amplitudes and vary per wall and octave.
        The shoebox image renderer uses its own geometry and Blackman-windowed sinc.
        Fitting and scoring use the same fixed 20 Hz LR4 source high-pass on both
        the model and reference.
        Image horizons are $(round(horizon_a; digits = 4)) s (A) and
        $(round(horizon_b; digits = 4)) s (B), obtained by iterating 1.5 times the
        slowest measured octave decay. Both pairs are spaced 36 cm.
        Room size, material values, placement coordinates and seed are declared in the driver.

        The two-stage fit uses placement A only. Six broadband wall amplitudes
        fit the direct path plus six first-order and eighteen second-order images.
        Each second-order amplitude is the product of its two walls' amplitudes.
        The wall fit uses a time-domain window ending $(round(wall_window; digits = 6)) s
        after the reference arrival. The crossover allpass aligns the T-077 basis
        with the reference for that fit. The wall amplitudes are then fixed.
        The late onset is bounded by the last first-order fractional-delay kernel,
        $(round(onset_window; digits = 6)) s after the reference arrival. This lets
        diffuse energy overlap sparse second-order arrivals. The late fit
        uses fixed-length late noise and magnitude-calibrated Schroeder energy curves
        in each octave and channel, sampled every 2 ms through −50 dB relative to the
        corresponding reference energy. Enzyme forward mode supplies the Jacobians.
        The damped least-squares step respects individual parameter step bounds
        and enforces the onset bound directly.
        Placement B uses the same fitted parameters and its own known geometry.
        Scoring measures the full response using the same octave analysis on both renders.
        Curves are individually normalised for scoring and compared at every sample
        through the reference's −50 dB point. C50 is anchored to each capsule's direct arrival.

        Reproduce with `julia --project=training training/scripts/t076_room.jl calibrate`.
        """)
    end
    println("Held-out: $passes/48 limits met")
end

function golden()
    path = joinpath(ROOT, "crates/dsp/tests/data/t076_room_golden.txt")
    raw = [invsoft(0.4); invsoft(0.023); invsoft.([0.25, 0.23, 0.21, 0.19, 0.17, 0.16, 0.145, 0.13] .- 0.05);
           [0.12, -0.15, 0.09, 0.2, -0.25, 0.08, -0.09]]
    open(path, "w") do io
        println(io, "t076-room-v1")
        println(io, join((SEED, raw...), ' '))
        for rate in (44100., 48000., 96000.)
            left = Mic.Capsule((0., -1., 0.), 0., 0., 0.)
            right = Mic.Capsule((0.18, -1.1, 0.09), 0., 0., 0.)
            scene = Mic.Scene((0., 0., 0.), (left, right); rate,
                              images = [Mic.ImageSource((0., 0., -1.6), 0.25)])
            n = Room.response_length(raw, rate)
            y = Room.render(scene, impulse(n), raw; seed = SEED)
            # Retain the complete early/transition window, stride 8 thereafter,
            # and the final eight frames to pin the length and endpoint.
            full = min(n, 24 + ceil(Int, 0.034rate))
            indices = sort!(unique!([collect(1:full); collect(full+1:8:n); collect(n-7:n)]))
            println(io, join((rate, n, length(indices)), ' '))
            for i in indices
                @printf(io, "%d %.10g %.10g\n", i - 1, y[i, 1], y[i, 2])
            end
        end
    end
    println("Golden: 3 rates, ", filesize(path), " bytes")
end

function demo()
    path = get(ENV, "T076_DEMO_INPUT", "/home/daniel/Code/Instruments/data/t067/bench_measured/wav/ballad.wav")
    y, rate = Wav.read_wav(path)
    n = min(size(y, 1), round(Int, 20rate))
    mono = vec(sum(view(y, 1:n, :); dims = 2)) ./ size(y, 2)
    Room.filter_band!(mono, source_highpass(rate))
    dry = hcat(mono, mono)
    rms(x) = norm(x) / sqrt(length(x))
    directory = mkpath(joinpath(ROOT, "data/t076"))
    # Use the placement-A room, including early images, with two independently chosen gains.
    rows = split.(readlines(joinpath(RESULTS, "parameters.csv"))[2:end], ',')
    parameters = parse.(Float64, getindex.(rows, 2))
    wall, raw = parameters[1:6], parameters[7:end]
    scene = scene_for(PLACEMENTS[1], wall; rate)
    Wav.write_wav(joinpath(directory, "ballad_dry.wav"), dry, rate; float = true, bits = 32)
    for (name, gain) in (("subtle", 0.25), ("wet", 0.65))
        raw[1] = invsoft(gain)
        wet = Room.render(scene, mono, raw; seed = SEED)
        wet .*= rms(dry) / rms(wet)
        Wav.write_wav(joinpath(directory, "ballad_$name.wav"), wet, rate; float = true, bits = 32)
        @printf("Demo %s: %.3f s, w=%.2f, RMS %.8f (dry %.8f), peak %.5f\n",
                name, n / rate, gain, rms(wet), rms(dry), maximum(abs, wet))
    end
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) == 1 || error("usage: t076_room.jl calibrate | golden | demo")
    command = only(ARGS)
    if command == "calibrate"
        calibrate()
    elseif command == "golden"
        golden()
    elseif command == "demo"
        demo()
    else
        error("unknown command: $command")
    end
end
