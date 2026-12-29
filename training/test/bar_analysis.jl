using InstrumentsTraining.BarPiano, InstrumentsTraining.BarAnalysis
using InstrumentsTraining.NoteAnalysis: find_onset, partial_envelopes
using Random: MersenneTwister

@testset "electric piano: bar, pickup, analysis" begin
    fs = 44_100.0
    level(x, f, a, b) = (y = x[round(Int, a * fs)+1:round(Int, b * fs)]; n = length(y);
        w = [sinpi(i / n)^2 for i in 0:n-1]; 4 / n * abs(sum(y .* w .* cispi.(-2f / fs .* (0:n-1)))))

    @testset "clamped bar" begin
        r, shape = clamped_bar(4)
        @test r ≈ [1, 6.2669, 17.5475, 34.3861] rtol = 1e-4       # textbook values
        @test shape(1, 0.0) == 0 && shape(2, 1.0) ≈ 1
        # Orthogonality of two shapes, by quadrature.
        z = (0.5:1:1999.5) ./ 2000
        @test abs(sum(shape.(1, z) .* shape.(2, z)) / 2000) < 1e-5
        # High shapes keep their values: free end without bending, 1 at the tip.
        _, high = clamped_bar(16)
        @test high(16, 1.0) ≈ 1 && abs(high(16, 0.0)) < 1e-9
        @test abs(high(16, 1.0) - 2high(16, 0.9999) + high(16, 0.9998)) < 1e-6
        # A mass at the tip raises the ratio (page 01: 7.11 needs about 0.23 bar masses).
        @test clamped_bar(2; tip_mass = 0.23)[1][2] ≈ 7.11 atol = 0.05
    end

    @testset "motion solves the mode's equation" begin
        key = BarKey(freq = [200.0], t60 = [0.5], amp = [1.0])
        h = 1e-6
        σ = 3log(10) / 0.5
        ω2 = (2π * 200)^2 + σ^2
        for t in (0.7e-3, 1.3e-3, 5e-3)                          # during and after the contact
            x, v = bar_motion(key, 1.0, [t - h, t, t + h])
            force = t < key.contact ? π / 2key.contact * sinpi(t / key.contact) : 0.0
            @test (x[3] - x[1]) / 2h ≈ v[2] rtol = 1e-5
            @test (v[3] - v[1]) / 2h + 2σ * v[2] + ω2 * x[2] ≈ force atol = 1e-2 * ω2 * 1e-3
        end
    end

    @testset "a damper changes only the decay" begin
        key = BarKey(freq = [200.0], t60 = [2.0], amp = [1.0])
        d = Damper(at = 0.0513, rate = 60.0)
        h = 1e-7
        x, v = bar_motion(key, 1.0, [d.at - h, d.at + h]; damper = d)
        @test x[1] ≈ x[2] rtol = 1e-3
        @test v[1] ≈ v[2] rtol = 1e-3
        σ = 3log(10) / 2
        ω2 = (2π * 200)^2 + σ^2
        x, v = bar_motion(key, 1.0, 0.06 .+ [-1e-6, 0, 1e-6]; damper = d)
        @test (v[3] - v[1]) / 2e-6 ≈ -2(σ + d.rate) * v[2] - ω2 * x[2] rtol = 1e-4
        @test_throws ArgumentError bar_motion(key, 1.0, [0.1]; damper = Damper(at = 1e-3, rate = 1.0))
    end

    @testset "the render has converged" begin
        high = BarKey(freq = [100_000.0], t60 = [1.0], amp = [1.0])
        @test_throws ArgumentError render_key(high, 1.0, fs, 0.01)
        @test_throws ArgumentError clamped_bar(101)
        for (f0, swing) in ((65.4, 5.0), (1046.5, 2.0), (2637.0, 0.5))
            one_ = BarKey(freq = [f0], t60 = [3.0], amp = [1.0], contact = 0.1 / f0)
            reach = maximum(abs, bar_motion(one_, 1.0, range(0, 3 / f0; length = 2000))[1])
            a, b = [render_key(one_, swing / reach, fs, 0.2; over) for over in (8, 16)]
            @test sqrt(sum(abs2, a - b) / sum(abs2, b)) < 1e-3
        end
    end

    @testset "upper modes: two of them, each once" begin
        # Their frequencies add up to a multiple of f0, which must not merge them.
        key = BarKey(freq = 220 .* [1, 6.2, 7.8], t60 = [5.0, 0.5, 0.5], amp = [1.0, 1.0, 1.0],
            contact = 2e-4, rest = 0.4)
        x = [zeros(500); render_key(key, 400.0, fs, 1.0)]
        m = upper_modes(x, fs, harmonic_lines(x, fs, 220.0))
        parts = sort([mod(p.f / 220, 1) for p in m[1:2]])
        @test parts ≈ [0.2, 0.8] atol = 0.01
        @test length(m) == 2 || m[3].level_db < m[2].level_db - 10
        @test !m[1].mirror && m[2].mirror                         # possibly one mode: say so
    end

    @testset "the pickup's harmonics" begin
        # At small swing harmonic k decays k times as fast as the fundamental.
        key = BarKey(freq = [220.0], t60 = [3.0], amp = [1.0], rest = 0.3)   # at 0.5 the bell's curvature is 0
        x = render_key(key, 60.0, fs, 1.5)
        for k in 1:3
            drop = 20log10(level(x, 220k, 0.2, 0.4) / level(x, 220k, 1.2, 1.4))
            @test drop ≈ k * 20 atol = 0.5
        end
        # Centred: the octave. Offset: the fundamental.
        ratio(rest) = (y = render_key(BarKey(key.freq, key.t60, key.amp, 2e-3, rest, 1.0, 1.0), 60.0, fs, 0.5);
            level(y, 440, 0.1, 0.4) / level(y, 220, 0.1, 0.4))
        @test ratio(0.0) > 100
        @test ratio(0.5) < 0.2
        # A steady sine through the curve, against the render.
        a = bar_motion(key, 400.0, 0.2:1e-5:0.21)[1]
        b = bell_harmonics(maximum(a), 0.3, 3)
        y = render_key(key, 400.0, fs, 0.5)
        @test level(y, 440, 0.15, 0.25) / level(y, 220, 0.15, 0.25) ≈ b[2] / b[1] rtol = 0.02
    end

    @testset "analysis finds what went in: $name" for (name, f0, t60, swing, rest) in (
        ("bass, loud", 65.4, 12.0, 2.5, 0.6), ("middle, loud", 261.6, 8.0, 1.5, 0.4),
        ("middle, soft", 261.6, 8.0, 0.5, 0.4), ("treble", 1046.5, 3.0, 0.8, 0.5))
        ratio = 7.11
        key = BarKey(freq = f0 .* [1, ratio], t60 = [t60, 0.4], amp = [1.0, 0.8], rest = rest,
            contact = 0.1 / f0)
        # Impulse for the wanted swing of the fundamental.
        one_ = BarKey(freq = [f0], t60 = [t60], amp = [1.0], rest = rest, contact = 0.1 / f0)
        reach = maximum(abs, bar_motion(one_, 1.0, range(0, 3 / f0; length = 2000))[1])
        x = [zeros(2000); render_key(key, swing / reach, fs, 4.0)]
        rng = MersenneTwister(15)
        x ./= maximum(abs, x)
        t = (0:length(x)-1) ./ fs
        x .+= 1e-4 .* randn(rng, length(x)) .+ 1e-4 .* sinpi.(100t) .+ 3e-5 .* sinpi.(300t)   # noise, hum
        l = harmonic_lines(x, fs, f0 * 2^(20 / 1200))
        @test abs(1200log2(l.f0 / f0)) < 0.5
        # Unknown gains stand for the equaliser of a recording.
        eq = [1.0 0.4 2.5 0.7 1.6]
        filtered = HarmonicLines(l.f0, l.onset, l.t, l.amp .* eq, l.floor .* vec(eq))
        for (lines, equalised) in ((l, false), (filtered, true))
            fit = fit_pickup(lines; equalised)
            @test fit.determined
            @test fit.swing ≈ swing rtol = 0.05
            @test fit.rest ≈ rest atol = 0.03
            @test fit.t60 ≈ t60 rtol = 0.02
            @test fit.rms_db < 1
        end
        # The strongest line belongs to the mode's family f ± j·f0; which member it is depends on
        # the swing.
        m = upper_modes(x, fs, l)[1]
        member = (m.f - ratio * f0) / f0
        @test abs(member - round(member)) < 0.01
        name == "treble" && @test round(member) == 0
    end

    @testset "a soft note after an equaliser determines nothing, and says so" begin
        key = BarKey(freq = [440.0], t60 = [5.0], amp = [1.0], rest = 0.3)
        x = [zeros(500); render_key(key, 150.0, fs, 3.0)]
        x .+= 1e-5 * maximum(abs, x) .* randn(MersenneTwister(1), length(x))
        fit = fit_pickup(harmonic_lines(x, fs, 440.0); equalised = true)
        @test !fit.determined
    end
end
