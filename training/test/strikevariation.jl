using Test, Random
using InstrumentsTraining.Piano.StrikeVariation

@testset "strike variation: known spreads are recovered (T-130)" begin
    rng = Xoshiro(130)
    make(common, own; noise = 0.0) = begin
        xs = StrikeLevel[]
        strike = 0
        for g in 1:300, _ in 1:5
            strike += 1
            u, c = rand(rng, 55:62), common * randn(rng)
            for n in 1:6
                r = 10^(-rand(rng) * 2 - 1)
                level = g + 3n + 0.3u + c + own * randn(rng) + sqrt(noise * r) * randn(rng)
                push!(xs, StrikeLevel(g, strike, n, u, level, r))
            end
        end
        strike_spread(strike_pairs(xs))
    end
    s = make(0.4, 0.8)
    @test s.slope ≈ 0.3 atol = 0.03
    @test s.common_db ≈ 0.4 atol = 0.06
    @test s.own_db ≈ 0.8 atol = 0.06
    # interference from other notes is not taken for variation
    s = make(0.4, 0.8; noise = 37.7)
    @test s.own_db ≈ 0.8 atol = 0.12
    @test s.interference ≈ 37.7 rtol = 0.15
    s = make(0.0, 0.0)
    @test s.common_db < 0.02 && s.own_db < 0.02
    @test isempty(strike_pairs(StrikeLevel[]))
    @test strike_spread(strike_pairs(StrikeLevel[])).n == 0
end
