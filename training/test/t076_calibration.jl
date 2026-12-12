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
    @test Dict(image.position => image.walls for image in images if image.walls[2] != 0) == expected
    amplitudes = [0.2, 0.3, 0.4, 0.5, 0.6, 0.7]
    raws = logit.(amplitudes)
    for image in images
        j, k = image.walls
        want = amplitudes[j] * (k == 0 ? 1. : amplitudes[k])
        @test reflection_gain(amplitudes, image.walls) == want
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

end # module
