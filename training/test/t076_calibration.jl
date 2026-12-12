module TestRoomCalibration

using Test
include("../scripts/t076_room.jl")

@testset "Room calibration source and images" begin
    # Room (4,5,6), source (1,2,3). Wall index order is x−, x+, y−, y+, z−, z+.
    room = (4., 5., 6.)
    source = (1., 2., 3.)
    expected = Dict(
        (-1., -2., 3.) => (1,3), (-1., 8., 3.) => (1,4),
        (7., -2., 3.) => (2,3), (7., 8., 3.) => (2,4),
        (-1., 2., -3.) => (1,5), (-1., 2., 9.) => (1,6),
        (7., 2., -3.) => (2,5), (7., 2., 9.) => (2,6),
        (1., -2., -3.) => (3,5), (1., -2., 9.) => (3,6),
        (1., 8., -3.) => (4,5), (1., 8., 9.) => (4,6),
        (-7., 2., 3.) => (1,2), (9., 2., 3.) => (1,2),
        (1., -8., 3.) => (3,4), (1., 12., 3.) => (3,4),
        (1., 2., -9.) => (5,6), (1., 2., 15.) => (5,6),
    )
    images = model_image_geometry(source, room)
    @test length(images) == 24
    @test count(image -> image.walls[2] == 0, images) == 6
    @test Dict(image.position => image.walls[1:2] for image in images if image.walls[2] != 0) == expected
    amplitudes = [0.2, 0.3, 0.4, 0.5, 0.6, 0.7]
    raws = logit.(amplitudes)
    for image in images
        j, k = image.walls
        want = amplitudes[j] * (k == 0 ? 1. : amplitudes[k])
        @test reflection_gain(amplitudes, image.walls) == want
    end
    extended = model_image_geometry(source, room; third_order = true)
    @test length(extended) == 62
    @test length(unique(i.position for i in extended)) == 62
    @test extended[1:24] == images
    third = extended[25:end]
    want = Set([(x,y,z) for x in (-1.,7.) for y in (-2.,8.) for z in (-3.,9.)])
    union!(want, [(x,y,3.) for x in (-7.,9.) for y in (-2.,8.)])
    union!(want, [(x,2.,z) for x in (-7.,9.) for z in (-3.,9.)])
    union!(want, [(x,y,3.) for x in (-1.,7.) for y in (-8.,12.)])
    union!(want, [(1.,y,z) for y in (-8.,12.) for z in (-3.,9.)])
    union!(want, [(x,2.,z) for x in (-1.,7.) for z in (-9.,15.)])
    union!(want, [(1.,y,z) for y in (-2.,8.) for z in (-9.,15.)])
    union!(want, [(-9.,2.,3.),(15.,2.,3.),(1.,-12.,3.),(1.,18.,3.),(1.,2.,-15.),(1.,2.,21.)])
    @test length(want) == 38
    @test Set(i.position for i in third) == want
    products = Dict(i.position => reflection_gain(amplitudes, i.walls) for i in third)
    @test products[(-9.,2.,3.)] ≈ amplitudes[1]^2 * amplitudes[2]
    @test products[(15.,2.,3.)] ≈ amplitudes[1] * amplitudes[2]^2
    @test products[(1.,18.,3.)] ≈ amplitudes[3] * amplitudes[4]^2
    @test products[(1.,2.,-15.)] ≈ amplitudes[5]^2 * amplitudes[6]
    @test products[(-7.,-2.,3.)] ≈ amplitudes[1] * amplitudes[2] * amplitudes[3]
    @test products[(7.,8.,9.)] ≈ amplitudes[2] * amplitudes[4] * amplitudes[6]

    hits = [i.walls for i in extended]
    raw_bands = repeat(raws, 8)
    direction = zeros(48)
    direction[7] = 1.
    output = zeros(8length(hits) + 1)
    tangent = similar(output)
    autodiff(Forward, octave_path_weights!, Const, Duplicated(output, tangent),
             Duplicated(raw_bands, direction), Const(hits))
    plus, minus = similar(output), similar(output)
    h = 1e-6
    octave_path_weights!(plus, raw_bands + h*direction, hits)
    octave_path_weights!(minus, raw_bands - h*direction, hits)
    @test norm(tangent) > 0.1
    @test norm(tangent - (plus - minus) / (2h)) / norm(tangent) < 1e-4
    @test all(iszero, tangent[1:length(hits)])

    # Propagate the AD path-weight tangent through the band FIR and check it
    # against finite differences of the independently rendered waveform.
    pair = PLACEMENTS[1]
    direct_scene = mic_scene(pair, Mic.ImageSource[])
    model_image = first(model_image_geometry(SOURCE, DIMENSIONS))
    function one_image_response(walls)
        gains = ntuple(b -> walls[6(b - 1) + 1], 8)
        return Room.octave_reflections(direct_scene, [Room.OctaveImage(model_image.position, gains)])
    end
    numerical = (one_image_response(raw_bands + h*direction) -
                 one_image_response(raw_bands - h*direction)) / (2h)
    pulse = impulse(size(numerical, 1))
    unit_scene = mic_scene(pair, [Mic.ImageSource(model_image.position, 0.)])
    derivative = 2tangent[length(hits) + 1] .* (Mic.render(unit_scene, pulse) - Mic.render(direct_scene, pulse))
    for channel in eachcol(derivative)
        Room.filter_band!(channel, Room.crossover_bank(RATE)[2])
    end
    @test norm(numerical - derivative) / norm(numerical) < 1e-4
    @test minimum(distance(c, ab) for c in PLACEMENTS[3] for ab in (PLACEMENTS[1]..., PLACEMENTS[2]...)) >= 1.
    earlier_capsules = Iterators.flatten(PLACEMENTS[1:3])
    @test minimum(distance(d, other) for d in PLACEMENTS[4] for other in earlier_capsules) >= 1.
    distances = map(pair -> Mic.reference_distance(mic_scene(pair, Mic.ImageSource[])), PLACEMENTS)
    @test 3. <= distances[4] <= 5.
    @test minimum(abs.(distances[4] .- distances[1:2])) >= 1.
    final_pair = PLACEMENTS[5]
    @test all(p -> all(0 .< p .< DIMENSIONS), final_pair)
    @test distance(final_pair...) ≈ 0.36
    @test minimum(distance(e, other) for e in final_pair for other in Iterators.flatten(PLACEMENTS[1:4])) >= 1.
    @test minimum(abs.(distances[5] .- distances[1:4])) >= 0.5
    @test selection_key((passes = 39, c50 = 3.), (passes = 42, c50 = 2.)) <
          selection_key((passes = 43, c50 = 2.), (passes = 37, c50 = 2.))
    @test selection_key((passes = 39, c50 = 3.), (passes = 42, c50 = 2.)) <
          selection_key((passes = 43, c50 = 2.), (passes = 38, c50 = 4.))


    for rate in (44100., 48000., 96000.)
        broadband_scene = scene_for(PLACEMENTS[1], raws; rate, third_order = true)
        direct = mic_scene(PLACEMENTS[1], Mic.ImageSource[]; rate)
        options = RoomOptions(true, true, false)
        reflections = Room.octave_reflections(direct, octave_images(raw_bands, options))
        pulse = impulse(size(reflections, 1))
        images_only = Mic.render(broadband_scene, pulse) - Mic.render(direct, pulse)
        expected_octaves = phase_align(images_only, Room.crossover_bank(rate))
        @test maximum(abs, reflections - expected_octaves) < 1e-10
    end

    scene = scene_for(PLACEMENTS[1], raws)
    @test length(scene.images) == 24
    for (geometry, image) in zip(model_image_geometry(SOURCE, DIMENSIONS), scene.images)
        j, k = geometry.walls
        @test image.position == geometry.position
        @test sigmoid(image.reflection) ≈ amplitudes[j] * (k == 0 ? 1. : amplitudes[k])
    end

    windows = calibration_windows(PLACEMENTS[1])
    @test windows.first_order ≈ 0.024811237446855542 atol = 1e-12
    @test windows.second_order ≈ 0.0526430489578468 atol = 1e-12
    for window in windows
        @test Room.softplus(onset_lower_raw(window)) >= window
    end

    for rate in (44100., 48000., 96000.)
        highpass = source_highpass(rate)
        b0, b1, b2, a1, a2 = first(highpass)
        @test length(highpass) == 2 && highpass[1] == highpass[2]
        @test b0 + b1 + b2 == 0.
        response = Room.filter_band!(impulse(round(Int, rate)), highpass)
        magnitude(f) = abs(sum(response[i] * cis(-2π*f*(i-1)/rate) for i in eachindex(response)))
        @test abs(sum(response)) < 1e-8
        @test 20log10(magnitude(20)) ≈ -6.020599913 atol = 1e-7
        @test minimum(f -> 20log10(magnitude(f)), (80., 100., 500., 2000., 8000., rate/2)) ≥ -0.1
    end
end

@testset "Identifiable octave walls" begin
    bank = Room.crossover_bank(RATE)
    source_filter = source_highpass(RATE)
    pair = PLACEMENTS[1]
    window = calibration_windows(pair).second_order
    # The 2 ms margin includes all fractional kernels that can reach the early window.
    reference = condition_source!(shoebox(SOURCE, pair, window + 0.002, REFLECTION, bank), source_filter)
    for third_order in (false, true)
        broadband = fit_early(pair, reference, bank, source_filter, window; third_order)
        basis, hits = octave_early_basis(pair, reference, bank, source_filter, window; third_order)
        problem = octave_wall_problem(basis, hits, broadband)
        standard = fit_octave_walls(problem)
        longer = fit_octave_walls(problem; iterations = 2OCTAVE_WALL_ITERATIONS)
        smaller = fit_octave_walls(problem; max_step = 0.3)
        @test maximum(abs, standard.raw - longer.raw) < 1e-3
        @test maximum(abs, standard.raw - smaller.raw) < 1e-3
        for (fit, cap, step) in ((standard, OCTAVE_WALL_ITERATIONS, 0.6),
                                 (longer, 2OCTAVE_WALL_ITERATIONS, 0.6),
                                 (smaller, OCTAVE_WALL_ITERATIONS, 0.3))
            @test fit.termination == :small_step
            gradient = problem.jacobian(fit.raw)' * problem.residual(fit.raw)
            @test maximum(abs, gradient) < 1e-6
            @test maximum(abs, fit.raw - problem.centre) < cap * step - 1e-3
        end
    end

    # Synthetic reference with identical octave amplitudes. Both direct paths
    # sit exactly on the reference sample, isolating the wall amplitude recovery.
    position = SOURCE .+ (0., 2., 0.)
    synthetic_pair = (position, position)
    amplitude = 0.62
    raw = fill(logit(amplitude), 6)
    dry = Room.filter_band!(impulse(24 + ceil(Int, window * RATE)), source_filter)
    synthetic = phase_align(Mic.render(scene_for(synthetic_pair, raw), dry), bank)
    fitted = fit_octave_early(synthetic_pair, synthetic, bank, source_filter, window; third_order = false)
    @test maximum(abs, sigmoid.(fitted) .- amplitude) < 1e-5
end

end # module
