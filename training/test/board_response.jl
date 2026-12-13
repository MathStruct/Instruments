using FFTW: rfft, irfft
import InstrumentsTraining.Piano.BoardResponse as BR
using Test

@testset "T-070 board shaping" begin
    @testset "Correction clamps a ±40 dB residual" begin
        previous = zeros(3, 2)
        for residual in (-40.0, 40.0)
            measure = (; residual = fill(residual, 3, 2), gain = 0.0,
                       render_power = [fill(1 / 6, 3, 2)])
            # Matching a gain change of this size would exceed the correction bound.
            @test BR.update_correction(previous, measure, -residual) == fill(copysign(12.0, residual), 3, 2)
        end
    end

    @testset "Correction brings a +6 dB proposal back to the anchor" begin
        previous = zeros(3, 2)
        anchor_gain = 1.0
        measure = (; residual = fill(6 / 0.65, 3, 2), gain = 3.0,
                   render_power = [[0.10 0.20; 0.10 0.30; 0.10 0.20]])
        correction = BR.update_correction(previous, measure, anchor_gain)
        @test correction ≈ fill(2.0, 3, 2) atol=2e-6
        predicted_gain = measure.gain - 10log10(sum(only(measure.render_power) .* exp10.(correction ./ 10)))
        @test predicted_gain ≈ anchor_gain atol=2e-6
    end

    @testset "Zero-decay board impulse is bounded" begin
        board = BR.PP.SoundboardModal(0.0, 0, [123.0], [0.0], [0.0],
            reshape([1.0, 0.5], 2, 1), zeros(2, 1), [0.0, 0.0])
        ir = BR.feed_forward_board_ir(board, 1000)
        @test size(ir) == (10_000, 2)
        @test all(isfinite, ir)
        @test abs(ir[end, 1]) > 0
    end

    @testset "Minimum phase preserves magnitude and puts energy at the front" begin
        n = 512
        # The time-reversed FIR puts the same spectral amplitude at the end of its support.
        original = vcat(zeros(n - 2), 0.25, 1.0)
        magnitude = abs.(rfft(original))
        h = BR.minimum_phase_spectrum(log.(magnitude), n)
        @test abs.(h) ≈ magnitude atol=1e-12
        impulse = irfft(h, n)
        @test impulse[1:2] ≈ [1.0, 0.25] atol=1e-12
        @test sum(abs2, impulse[1:2]) > 0.999 * sum(abs2, impulse)
    end

    @testset "Stereo correction extends across the band" begin
        fs = 48000
        n = nextpow(2, fs)
        bands = [125.0, 1000.0, 4000.0, 16000.0]
        correction = [-2.0 -4.0; 0.0 2.0; 2.0 0.0; 2.0 -2.0]
        oracle = [1.0 0.5]
        taps = BR.shape_board_response(oracle, fs, bands, correction)
        h = rfft(vcat(taps, zeros(n - size(taps, 1), 2)), 1)
        for (i, hz) in enumerate(bands), c in 1:2
            bin = round(Int, hz * n / fs) + 1
            @test 20log10(abs(h[bin, c]) / oracle[1, c]) ≈ correction[i, c] atol=0.05
        end
        @test size(taps, 2) == 2
    end
end
