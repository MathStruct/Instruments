# Tests of the T-039 code (InstrumentsTraining.Piano.ReleaseFit): damping onset, damped rates per
# partial, the damper law over keys and frequencies, and its use in ReferencePiano.expand.
using InstrumentsTraining.Piano.ReleaseFit
using InstrumentsTraining.Piano.ReleaseFit: huber_line
using InstrumentsTraining.NoteAnalysis: partial_envelopes
using Random: Xoshiro

"A held note that is damped at `t0`: free rate `σf` before, `σd` after, a residual at `res_db`."
function synth_release(; fs = 48000, f0 = 220.0, n = 6, t0 = 0.25, σf = 0.5, σd = [8.0 + 3k for k in 1:6],
                       res_db = -45.0, dur = 2.0, noise = 1e-5, rng = Xoshiro(1))
    t = (0:round(Int, dur * fs)-1) ./ fs
    x = zeros(length(t))
    for k in 1:n
        a = 0.3 / k
        f = k * f0
        for (j, tj) in enumerate(t)
            env = tj < t0 ? exp(-σf * tj) : exp(-σf * t0 - σd[k] * (tj - t0))
            env = max(env, exp10(res_db / 20) * exp(-σf * tj))   # a residual the damper misses
            x[j] += a * env * sin(2π * f * tj + k)
        end
    end
    return x .+ noise .* randn(rng, length(x)), fs
end

@testset "ReleaseFit" begin
    @testset "damping onset of the broadband level" begin
        for t0 in (0.1, 0.25, 0.4)
            x, fs = synth_release(; t0)
            t, L = level_db(x, fs)
            o = damping_onset(t, L)
            @test abs(o.t0 - t0) <= 0.01
            @test o.slope_after < -50              # dB/s
            @test abs(o.slope_before) < 10
        end
    end

    @testset "damped rate per partial" begin
        σd = [8.0 + 3k for k in 1:6]
        x, fs = synth_release(; σd)
        f0 = 220.0
        freqs = [k * f0 for k in 1:6]
        t, L = level_db(x, fs)
        o = damping_onset(t, L)
        e = partial_envelopes(x, fs, 1, freqs, f0; periods = 6)
        for k in 1:6
            r = damped_rate(e.t, 20log10.(e.amp[:, k]), 20log10(e.floor[k]), o.t0; window_s = e.window / fs)
            @test isapprox(r.sigma, σd[k]; rtol = 0.05)
            @test r.npoints >= 5
        end
        # too close to the floor: no rate
        r = damped_rate(collect(0:0.01:1), fill(-80.0, 101), -82.0, 0.2; window_s = 0.04)
        @test isnan(r.sigma)
    end

    @testset "robust line and the damper law" begin
        rng = Xoshiro(3)
        x = collect(range(4.0, 9.0; length = 60))
        y = 0.5 .+ 0.3 .* x .+ 0.05 .* randn(rng, 60)
        y[[5, 20, 41]] .-= 3                       # barely damped partials
        a, b = huber_line(x, y)
        @test isapprox(a, 0.5; atol = 0.1) && isapprox(b, 0.3; atol = 0.02)

        keys_ = [21, 33, 45, 57]
        A = [1.0, 1.4, 1.8, 2.0]; Bs = [0.30, 0.25, 0.20, 0.15]
        pts = [(k, f, exp(A[i] + Bs[i] * log(f)) * exp(0.05randn(rng))) for (i, k) in enumerate(keys_)
               for f in exp.(range(log(50.0), log(3000.0); length = 20))]
        push!(pts, (33, 400.0, 0.2))               # an outlier
        law = fit_damper_law(first.(pts), getindex.(pts, 2), last.(pts); shared_b = false)
        @test law.keys == keys_
        @test all(isapprox.(law.a, A; atol = 0.15)) && all(isapprox.(law.b, Bs; atol = 0.03))
        # one slope for all keys
        ptsb = [(k, f, exp(A[i] + 0.1 * log(f)) * exp(0.05randn(rng))) for (i, k) in enumerate(keys_)
                for f in exp.(range(log(50.0), log(3000.0); length = 20))]
        push!(ptsb, (45, 400.0, 0.2))
        lawb = fit_damper_law(first.(ptsb), getindex.(ptsb, 2), last.(ptsb))
        @test all(isapprox.(lawb.a, A; atol = 0.1)) && all(isapprox.(lawb.b, 0.1; atol = 0.01)) && allequal(lawb.b)
        # linear between sampled keys, held outside
        @test damper_rate(law, 27, 100.0) ≈ exp((law.a[1] + law.a[2]) / 2 + (law.b[1] + law.b[2]) / 2 * log(100.0))
        @test damper_rate(law, 70, 500.0) ≈ damper_rate(law, 57, 500.0)
        @test damper_rate(law, 10, 500.0) ≈ damper_rate(law, 21, 500.0)
        # held beyond the measured frequencies
        @test damper_rate(law, 33, 20.0) ≈ damper_rate(law, 33, 50.0)
        @test damper_rate(law, 33, 9000.0) ≈ damper_rate(law, 33, 3000.0)
        @test law.fmin ≈ fill(50.0, 4) && law.fmax ≈ fill(3000.0, 4)
        # round trip through TOML
        law2 = DamperLaw(damper_law_dict(law))
        @test law2.keys == law.keys && law2.a ≈ law.a && law2.b ≈ law.b && law2.fmin ≈ law.fmin && law2.fmax ≈ law.fmax
    end

    @testset "expand with the fitted law" begin
        C, samples, T0, _ = test_tables()
        law = DamperLaw([21, 60, 87], [1.0, 1.5, 2.0], [0.2, 0.2, 0.2])
        T, _ = expand(samples, C; layers = LAYERS, layer_vel = LVEL, damped_rate = (k, f) -> damper_rate(law, k, f))
        @test T.decay == T0.decay && T.freq == T0.freq && T.excite_db == T0.excite_db
        for i in 1:88, s in 1:3, n in 1:T.npart[i]
            σ = T.decay[i, s, n]
            want = T.has_damper[i] ? max(σ, damper_rate(law, 20 + i, T.freq[i, 1, n])) : σ
            @test T.damped[i, s, n] ≈ want
        end
        # all components of a partial share the damped rate where the damper dominates (H4)
        i = 60 - 20
        @test T.damped[i, 1, 1] == T.damped[i, 2, 1] == T.damped[i, 3, 1]
    end
end
