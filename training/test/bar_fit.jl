using InstrumentsTraining.BarAnalysis, InstrumentsTraining.BarFit, InstrumentsTraining.BarPiano
using Random: Xoshiro

@testset "electric piano: one fit of all strokes" begin
    fs = 44_100.0
    @test bell_levels(1.3, 0.4, 6; blur = 0) ≈ 20log10.(bell_harmonics(1.3, 0.4, 6)) atol = 1e-6

    # Six keys, three strokes each, saved at volumes that are lost, after an equaliser that is
    # unknown: a boost of 8 dB around 3 kHz and a dip of 6 dB around 300 Hz.
    eq(f) = 8exp(-(log2(f / 3000) / 1.2)^2) - 6exp(-(log2(f / 300) / 1.0)^2)
    truth = Dict(29 => (3.0, 0.9, 25.0), 40 => (2.0, 0.5, 28.0), 50 => (1.3, 0.3, 20.0), 59 => (0.9, 0.45, 16.0),
        65 => (0.7, 0.45, 14.0), 76 => (0.5, 0.6, 7.0))
    volume(key, layer) = Dict(1 => -9.0, 2 => -4.0, 3 => 2.0)[layer] + (key % 5) - 2
    strokes = Stroke[]
    for (key, (swing, rest, t60)) in truth, layer in 1:3
        f0 = 440 * 2^((key - 69) / 12)
        t = collect(range(0.1, min(12.0, 0.6t60); length = 40))
        σ = 3log(10) / t60
        h = reduce(vcat, [(bell_levels(swing * 0.5^(layer - 1) * exp(-σ * u), rest, 8; blur = 0) .+ eq.(f0 .* (1:8)) .+ volume(key, layer))' for u in t])
        h .+= 0.3 .* sin.(97 .* (1:length(t)) .* (1:8)' .+ key .+ layer)        # what a measurement adds
        h[h.<-75] .= NaN
        push!(strokes, Stroke(key, layer, f0, t, h))
    end
    held_out(s) = s.key == 59 && s.layer == 2
    fit = fit_keyboard(filter(!held_out, strokes))
    for (key, (swing, rest, t60)) in truth
        @test fit.rest[key] ≈ rest atol = 0.03
        @test fit.σ[key] ≈ 3log(10) / t60 rtol = 0.03
        @test fit.swing[(key, 1)] ≈ swing rtol = 0.06
    end
    # Volumes and equaliser share a constant.
    @test maximum(f -> equaliser(fit, f) - eq(f), 100:100:4000) - minimum(f -> equaliser(fit, f) - eq(f), 100:100:4000) < 2.5
    unseen = only(filter(held_out, strokes))
    one = fit_stroke(unseen, fit.rest[59], fit.σ[59], fit)
    @test one.swing ≈ 0.45 rtol = 0.06
    @test sqrt(sum(abs2, filter(!isnan, one.error)) / count(!isnan, one.error)) < 1.0
    @test held_cost(filter(!held_out, strokes), fit, (40, 1, 2.6)) > 2fit.cost
    # The analysis finds the same from sound, where the levels come from a rendered key.
    key = BarKey(freq = [110.0], t60 = [15.0], amp = [1.0], rest = 0.5)
    x = [zeros(4410); render_key(key, 1.5 * 2π * 110, fs, 6.0) ./ (2π * 110)]
    s = stroke(45, 1, harmonic_lines(x, fs, 110.0; harmonics = 6))
    @test maximum(abs, filter(!isnan, fit_stroke(s, 0.5, 3log(10) / 15, BarsFit(1.5, Dict(), Dict(), Dict(), Dict(), [5.0, 14.0], [0.0, 0.0], 0.0)).error[5:end, 1:3])) < 1.0

    # Two weak modes come back through their families of lines, though the pickup spreads each over
    # many, and so do their decays: 0.02 (-34 dB) and 0.005 (-46 dB) of the fundamental's swing.
    known(layer, swing) = BarsFit(1.5, Dict(45 => 0.5), Dict(45 => 3log(10) / 15), Dict((45, layer) => swing),
        Dict((45, layer) => 0.0), [5.0, 14.0], [0.0, 0.0], 0.0)
    function sound(swing, second, third; ratio = 7.3)
        k = BarKey(freq = 110 .* [1.0, 1.55, ratio], t60 = [15.0, 1.0, 2.0], amp = [1.0, 1.55second, ratio * third], rest = 0.5, contact = 1e-4)
        y = [zeros(4410); render_key(k, swing * 2π * 110, fs, 3.0) ./ (2π * 110)]
        return y, harmonic_lines(y, fs, 110.0)
    end
    for (swing, layer) in ((1.5, 1), (0.4, 2))
        y, lines = sound(swing, 0.02, 0.005)
        m = other_modes(y, fs, lines, known(layer, swing), 45, layer, [1.56, 7.29])
        @test m.ratios ≈ [1.55, 7.3] atol = 0.012
        @test m.level[1, 1] + 60m.t[1] ≈ 20log10(0.02) atol = 2.0
        @test m.level[2, 1] + 30m.t[1] ≈ 20log10(0.005) atol = 3.0
        @test m.level[1, 3] - m.level[1, 1] ≈ -60(m.t[3] - m.t[1]) atol = 1.5
        clear = sum(m.lines[:, 1])
        # r and 9 - r share all lines. Those that both modes feed do not count; a level that is
        # given all the same, from lines only one of them feeds, is right.
        y, lines = sound(swing, 0.02, 0.005; ratio = 7.45)
        m = other_modes(y, fs, lines, known(layer, swing), 45, layer, [1.55, 7.45])
        for (i, truth_db, rate) in ((1, 20log10(0.02), 60), (2, 20log10(0.005), 30)), j in 1:3
            @test isnan(m.level[i, j]) || abs(m.level[i, j] + rate * m.t[j] - truth_db) < 3.0
        end
        @test sum(m.lines[:, 1]) <= clear
        swing > 1 && @test sum(m.lines[:, 1]) < clear          # the soft stroke has few lines anyway
        # A mode that is not there gets no level.
        y, lines = sound(swing, 0.02, 0.0)
        m = other_modes(y .+ 1e-5 .* randn(Xoshiro(1), length(y)), fs, lines, known(layer, swing), 45, layer, [1.55, 7.25])
        @test count(isnan, m.level[2, :]) >= 7
    end
    @test other_modes(zeros(5000), fs, HarmonicLines(110.0, 4900, [0.1], zeros(1, 5), zeros(5)), known(1, 1.0), 45, 1, [1.6]) === nothing

    # What cannot be fitted is refused, not made up.
    silent = Stroke(29, 4, 43.65, [0.1, 0.2, 0.3], fill(NaN, 3, 8))
    @test_throws ArgumentError fit_keyboard([strokes; silent])
    @test_throws ArgumentError fit_stroke(silent, 0.5, 0.2, fit)
    given_swing = fit_stroke(unseen, fit.rest[59], fit.σ[59], one.swing, fit)
    @test given_swing.volume ≈ one.volume atol = 0.1

    @test polish(filter(!held_out, strokes), fit; rounds = 1).cost <= fit.cost

    # Given bars stay as they are.
    given = Dict(k => (v[2], 3log(10) / v[3]) for (k, v) in truth)
    again = fit_keyboard(strokes; bars = given)
    @test all(k -> again.rest[k] ≈ given[k][1] && again.σ[k] ≈ given[k][2], keys(given))
    @test again.swing[(29, 1)] ≈ 3.0 rtol = 0.05
end
