using InstrumentsTraining.PipeOrgan
using Statistics: mean

# O-002/O-003: properties a pipe has whatever its voicing, checked against laws that did not
# choose the parameters.
@testset "pipe organ" begin
    P = PipeOrgan
    rate = 48000
    tuned(name, f; key = 60, rate = rate) = P.calibrate(P.VOICES[name], f, key, rate, 700.0)

    @testset "every voice speaks its fundamental, in tune, at both rates" begin
        for name in keys(P.VOICES), f in (65.4, 261.6, 1046.5), r in P.RATES
            pipe = tuned(name, f; rate = r)
            @test abs(pipe.cents) < 1
            @test pipe.purity > -14
        end
    end

    @testset "a stopped pipe has odd harmonics, an open one has all" begin
        spectrum(name) = begin
            pipe = tuned(name, 261.6)
            out, _, _ = P.render(P.VOICES[name], pipe.p, 0.6, rate; noise = false)
            20 .* log10.(P.harmonics(out, rate, 261.6, 4))
        end
        stopped, open_ = spectrum("gedackt"), spectrum("principal")
        @test stopped[2] < stopped[1] - 40 && stopped[2] < stopped[3] - 30
        @test open_[2] > open_[1] - 20
        # an open pipe's bore is about twice as long as a stopped pipe's (published: c/2L, c/4L)
        ratio = tuned("principal", 261.6).p[1] / tuned("gedackt", 261.6).p[1]
        @test 1.9 < ratio < 2.1
    end

    @testset "flue pipes sharpen slightly with wind pressure" begin
        for name in ("principal", "gedackt", "string")
            p = tuned(name, 261.6).p
            at(x) = P.pitch(P.flue(p, 0.8, rate; pressure = x, noise = false).wave, rate, 261.6)
            @test 0 < P.cents(at(770.0), at(700.0)) < 15
        end
    end

    @testset "no wind, no tone; the pipe dies away when the wind stops" begin
        p = tuned("principal", 261.6).p
        @test all(iszero, P.flue(p, 0.05, rate; pressure = 0.0, noise = false).out)
        # The ring-down after the wind has gone is the linear resonator's. Published Q of organ
        # pipes: a few tens to about a hundred (Fletcher & Rossing; Pipe organ 03).
        wave = P.flue(p, 1.0, rate; off = 0.5, noise = false).wave
        level(t) = (i = round(Int, t * rate); maximum(abs, @view wave[i:i+400]))
        decay = log(level(0.65) / level(0.85)) / 0.2          # 1/s
        @test 20 < pi * 261.6 / decay < 130
        reed = tuned("trumpet", 261.6).p
        r = P.reed(reed, 1.0, rate; off = 0.5)
        @test maximum(abs, r.out[end-2000:end]) < 1e-3 * maximum(abs, r.out)
        @test minimum(r.opening) < 0 < maximum(r.opening)     # the tongue beats
    end

    @testset "bounded far outside the nominal wind" begin
        for name in keys(P.VOICES), pressure in (50.0, 3000.0)
            pipe = tuned(name, 261.6)
            out, inner, _ = P.render(P.VOICES[name], pipe.p, 0.5, rate; pressure)
            @test all(isfinite, out) && maximum(abs, out) < 100
        end
    end

    @testset "disposition" begin
        ranks = [r for d in P.DIVISIONS for r in d.ranks]
        @test length(unique(r.stop for r in ranks)) == 15
        # mutations are pure, mixtures repeat and never run off the top
        quint = only(r for r in ranks if r.stop == "great_quint_2_2_3")
        @test P.pipe_hz(quint, 60) ≈ 3 * P.key_hz(60)
        @test all(P.pipe_hz(r, 91) < 6500 for r in ranks)
    end
end
