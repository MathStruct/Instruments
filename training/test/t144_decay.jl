using Test
include("../scripts/t144_decay.jl")

@testset "T-144 validation only" begin
    # Effective losses (Bensa et al., 2003, Eq. 37), angular wave number in rad/m.
    @test T144.effective(100.0, 0.5, 2) ≈ 0.4 + 0.00011 * (4π)^2
    @test T144.band(999.99) == 0
    @test T144.band.([1000, 2000, 4000, 8000]) == [1, 2, 4, 0]
    rows = T144.observations()
    @test !isempty(rows)
    @test all(r -> r.midi in (36, 48, 72, 84, 96) && r.prompt > 0 && r.slow > 0, rows)
    @test length(unique((r.midi, r.n, r.channel) for r in rows)) == length(rows)
    @test all(r -> r.prompt >= r.slow, rows)
end

@testset "T-144 report reproduces the matched comparison" begin
    actual = split(chomp(sprint(T144.report)), '\n')
    expected = readlines(joinpath(@__DIR__, "../results/salamander/t144_decay.csv"))
    @test length(actual) == length(expected) == 16
    @test first(actual) == first(expected)
    for (a, b) in zip(actual[2:end], expected[2:end])
        x, y = split(a, ','), split(b, ',')
        @test x[1:4] == y[1:4]
        @test parse.(Float64, x[5:end]) ≈ parse.(Float64, y[5:end]) atol=0.0002
    end
end
