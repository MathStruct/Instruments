using InstrumentsTraining.BarPiano, InstrumentsTraining.PublishedPianos

@testset "electric piano: models from published values" begin
    fs = 44_100.0
    models = (tine_piano(), reed_piano())
    rel(a, b) = sqrt(sum(abs2, a - b) / sum(abs2, b))
    level(x, f, a, b) = (y = x[round(Int, a * fs)+1:round(Int, b * fs)]; n = length(y);
        w = [sinpi(i / n)^2 for i in 0:n-1]; 4 / n * abs(sum(y .* w .* cispi.(-2f / fs .* (0:n-1)))))

    @testset "motion in segments equals the closed form" begin
        key = BarKey(freq = [110.0, 700.0], t60 = [5.0, 0.3], amp = [1.0, 0.8])
        t = (0:4999) ./ 1e4
        d = Damper(at = 0.2003, rate = 50.0)
        x, v = bar_motion(key, 2.0, t; damper = d)
        a, b = strike_motion(key, [(0.0, 2.0, key.contact)], [(d.at, 1.0)], d.rate, 1e4, 5000)
        @test a ≈ x rtol = 1e-9
        @test b ≈ v rtol = 1e-9
        # A mode that dies out within the contact stays finite (exp(σt) alone would overflow).
        short = BarKey(freq = [110.0], t60 = [1e-5], amp = [1.0], contact = 5e-3)
        c, _ = bar_motion(short, 1.0, t)
        @test all(isfinite, c) && maximum(abs, c) > 0
        @test strike_motion(short, [(0.0, 1.0, 5e-3)], [], 0.0, 1e4, 5000)[1] ≈ c rtol = 1e-9
        # Two strikes on an undamped bar add up, whatever the phase.
        two = strike_motion(key, [(0.0, 2.0, 2e-3), (0.1, 1.0, 2e-3)], [], 0.0, 1e4, 5000)[1]
        late = bar_motion(key, 1.0, t .- 0.1)[1]
        @test two ≈ bar_motion(key, 2.0, t)[1] + late rtol = 1e-9
        @test_throws ArgumentError strike_motion(key, [(0.0, 1.0, 2e-3), (1e-3, 1.0, 2e-3)], [], 0.0, 1e4, 100)
        @test_throws ArgumentError strike_motion(key, [(0.0, 1.0, 2e-3)], [(1e-3, 1.0)], 9.0, 1e4, 100)
    end

    @testset "$(model.name): keys and values" for model in models
        @test all(v -> v.status in (:sourced, :derived, :estimate) && !isempty(v.source), model.values)
        @test count(v -> v.status == :estimate, model.values) > 0          # and says so
        for (i, key) in enumerate(model.keys)
            @test key.freq[1] ≈ 440 * 2^((model.first + i - 1 - 69) / 12)
            @test issorted(key.t60; rev = true) && all(>(0), key.t60)
        end
        # The hardest strike reaches the swing of the table; softer ones less, and touch longer.
        J, c = strike(model, model.first, 127)
        low = model.keys[1]
        reach = maximum(abs, bar_motion(BarKey(freq = low.freq[1:1], t60 = [1e9], amp = [1.0], contact = c),
            J, range(0, 0.1; length = 20_000))[1])
        @test reach ≈ (model.first == 28 ? 25 * 0.02^(7 / 87) / (5 * 0.4^(7 / 87)) : 2.5) rtol = 1e-3
        @test strike(model, 60, 40)[1] < strike(model, 60, 90)[1]
        @test strike(model, 60, 40)[2] > strike(model, 60, 90)[2]
        @test_throws ArgumentError strike(model, 20, 64)
        @test_throws ArgumentError strike(model, 60, 0)
        @test strike(model, 60, 0.5) == strike(model, 60, 1)
        # Contacts in periods stay clear of 1.5, where a half-sine pulse moves the mode not at all:
        # no softer strike swings wider, on any key.
        for (i, key) in enumerate(model.keys)
            m = model.first + i - 1
            @test strike(model, m, 1)[2] * key.freq[1] < 1.45
            @test issorted([(q = strike(model, m, v); q[1] * PublishedPianos.unit_swing(key.freq[1], q[2])) for v in 1:127])
        end
    end

    @testset "$(model.name): the render" for model in models
        lo, hi = model.first, model.first + length(model.keys) - 1
        # Converged at the hardest strike over the keyboard.
        for m in (lo, 60, hi)
            a, b = [render_notes(model, [PlayedNote(m, 127, 0.0, 1.0)], fs, 0.3; over) for over in (8, 16)]
            @test rel(a, b) < 1e-3
        end
        # Keys do not modulate each other.
        chord = [PlayedNote(k, 110, 0.0, 0.5) for k in (48, 52, 55)]
        @test render_notes(model, chord, fs, 0.8) ≈ sum(render_notes(model, [c], fs, 0.8) for c in chord) rtol = 1e-10
        # Louder is brighter, not only louder.
        harmonics(v) = (x = render_notes(model, [PlayedNote(48, v, 0.0, 2.0)], fs, 1.0); f = 440 * 2^(-21 / 12);
            [level(x, k * f, 0.3, 0.8) for k in 1:4])
        soft, loud = harmonics(30), harmonics(127)
        @test loud[1] > soft[1]
        @test loud[4] / loud[1] > 10 * soft[4] / soft[1]
    end

    @testset "a bar in step with the pulse" begin
        # Contact of half a period: the integral's closed form is 0/0 there.
        at(f) = PublishedPianos.unit_swing(f, 0.005)
        @test at(100.0) ≈ π / 4(2π * 100) rtol = 1e-9
        @test at(100.0) ≈ (at(99.99) + at(100.01)) / 2 rtol = 1e-6
    end

    @testset "scores at the edges" begin
        model = models[1]
        @test render_notes(model, PlayedNote[], fs, 0.1) == zeros(4410)
        @test_throws ArgumentError render_notes(model, [PlayedNote(96, 127, 0.0, 1.0)], 22_050, 0.1; over = 1)
        @test_throws ArgumentError render_notes(model, [PlayedNote(20, 90, 0.0, 1.0)], fs, 0.1)
        on_bar(notes, pedal) = PublishedPianos.damped_intervals(notes, fill(2e-3, length(notes)), pedal, 2.0)
        one = [PlayedNote(60, 80, 0.0, 0.3)]
        @test on_bar(one, []) == [(0.3, 2.0)]
        @test on_bar(one, [(0.0, 0.5)]) == [(0.5, 2.0)]
        @test on_bar(one, [(0.3, 0.5)]) == [(0.5, 2.0)]
        @test on_bar(one, [(0.4, 0.5)]) == [(0.3, 0.4), (0.5, 2.0)]
        # A pedal pressed at the moment it was lifted.
        @test on_bar(one, [(0.0, 0.5), (0.6, 0.7), (0.7, 0.9)]) == [(0.5, 0.6), (0.9, 2.0)]
        # Struck while held: the new note counts.
        @test on_bar([PlayedNote(60, 80, 0.0, 1.0), PlayedNote(60, 80, 0.2, 0.3)], []) == [(0.3, 2.0)]
    end

    @testset "dampers and pedal" begin
        model = models[1]
        rms(x, a, b) = sqrt(sum(abs2, x[round(Int, a * fs)+1:round(Int, b * fs)]))
        short = [PlayedNote(60, 90, 0.0, 0.3)]
        free = render_notes(model, [PlayedNote(60, 90, 0.0, 9.0)], fs, 1.5)
        @test rms(render_notes(model, short, fs, 1.5), 0.6, 0.7) < 1e-6 * rms(free, 0.6, 0.7)
        held = render_notes(model, short, fs, 1.5; pedal = [(0.1, 0.9)])
        @test held[1:round(Int, 0.88fs)] ≈ free[1:round(Int, 0.88fs)] rtol = 1e-3
        @test rms(held, 1.2, 1.3) < 1e-6 * rms(free, 1.2, 1.3)
        # A pedal pressed just after the key is up keeps what is left.
        caught = render_notes(model, short, fs, 1.5; pedal = [(0.32, 2.0)])
        @test 1e-3 * rms(free, 1.2, 1.3) < rms(caught, 1.2, 1.3) < 0.8 * rms(free, 1.2, 1.3)
        # Struck again while it sounds, and again after the damper fell.
        again = render_notes(model, [PlayedNote(60, 90, 0.0, 0.3), PlayedNote(60, 90, 0.8, 9.0)], fs, 1.5)
        @test rms(again, 1.2, 1.3) > 0.5 * rms(free, 0.4, 0.5)
    end
end
