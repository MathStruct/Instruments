using InstrumentsTraining.TonewheelOrgan

# H-004: the reference against results that need no computer.
@testset "tonewheel organ reference" begin
    T = TonewheelOrgan

    @testset "nodal analysis gives textbook circuits" begin
        divider = [T.Source(1, 0), T.R(1, 2, 3e3), T.R(2, 0, 1e3)]
        @test response(divider, 50.0)[2] ≈ 0.25
        low = [T.Source(1, 0), T.R(1, 2, 1e3), T.C(2, 0, 1e-6)]
        @test response(low, 1000 / 2pi)[2] ≈ 1 / (1 + 1im)
        resonance = [T.Source(1, 0), T.R(1, 2, 50), T.L(2, 3, 1e-3), T.C(3, 0, 1e-6)]
        @test abs(response(resonance, 1 / (2pi * sqrt(1e-9)))[3]) ≈ sqrt(1e-3 / 1e-6) / 50
        inverting = [T.Source(1, 0), T.R(1, 2, 1e3), T.R(2, 3, 5e3), T.Amp(2, 3, -1e9)]
        @test response(inverting, 1.0)[3] ≈ -5 rtol = 1e-6
    end

    @testset "neighbouring taps obey the ladder's difference equation" begin
        for hz in (300.0, 3000.0), chorus in (false, true)
            # The rail's own voltage falls out of the difference of taps.
            d = diff(T.line_taps(hz; chorus)[7:18])
            @test d[1:end-2] .+ d[3:end] ≈ (2 - (2pi * hz)^2 * 0.5 * 4e-9) .* d[2:end-1]
        end
        @test abs(T.line_taps(8000.0; chorus = false)[19]) < 0.01
    end

    @testset "a source that stands still is a plain delay" begin
        still = (0.0, 0.15, 1e12, (1.0, 1.0))
        mic = [1.15, 0.0]
        wave = T.rotor(still, 1000.0, 48_000; mic, near = 0.0, paths = T.PATHS[1:1])
        want = [sinpi(2000 * ((n - 1) / 48_000 - 1 / T.SOUND)) for n in T.ROTOR_TIMES]
        @test wave ≈ want rtol = 1e-6
    end

    @testset "a stage passes small signals and its harmonics converge" begin
        small = T.stage(T.STAGES[1], 1e-4)
        @test small[1] ≈ 1e-4 rtol = 1e-3
        coarse, fine = T.stage(T.STAGES[2], 2.0; rate = 16 * 48_000), T.stage(T.STAGES[2], 2.0)
        @test coarse ≈ fine rtol = 1e-3
    end
end
