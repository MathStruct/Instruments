# Optional integration test. Requires the Salamander V3 samples and release renderer.
# julia --project=training training/test/t144_bands.jl
using Test
include("../scripts/t144_bands.jl")

@testset "T-144 stereo power and amplitude decay" begin
    t = (0:47999) ./ 48000
    tones = hcat(sinpi.(3000t) + sinpi.(12000t), sinpi.(6000t))
    @test T144Bands.metrics(tones)[1:6] ≈ fill(-10log10(3), 6) atol=1e-6
    @test T144Bands.metrics(tones .* exp.(-2t))[7:9] ≈ [2,2,2] atol=1e-6
end

@testset "T-144 development renders" begin
    actual = split(chomp(sprint(T144Bands.report)), '\n')
    expected = readlines(joinpath(@__DIR__, "../results/salamander/t144_development.csv"))
    @test length(actual) == length(expected) == 261
    @test first(actual) == first(expected)
    for (a, b) in zip(actual[2:end], expected[2:end])
        x, y = split(a, ','), split(b, ',')
        @test x[1:3] == y[1:3]
        # Compare each dB or inverse-second entry separately, below reporting precision.
        @test all(isapprox.(parse.(Float64, x[4:end]), parse.(Float64, y[4:end]); atol=0.001))
    end
end
