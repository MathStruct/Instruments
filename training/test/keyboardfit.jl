# Tests of the T-037 code (InstrumentsTraining.Piano.KeyboardFit): two-mic model, decimation, curves.
using InstrumentsTraining.NoteFit: NoteFit, measure_partials, fit!
using InstrumentsTraining.Piano.KeyboardFit
using InstrumentsTraining.Piano.KeyboardFit: KeyboardFit, coef_index
using Random: Xoshiro

# A synthetic two-channel note: shared rates and beats, per-channel amplitudes, phases, onsets.
function joint_truth(cfg; laws = (log(0.6), log(2e-7), log(5.0), log(4e-7)), f0 = 220.0, B = 4e-4,
                     rng = Xoshiro(5))
    θ = zeros(KeyboardFit.nparams(cfg))
    θ[1] = 12log2(f0); θ[2] = log(B); θ[3:6] .= laws
    for c in 1:cfg.nch
        θ[joint_index(cfg, 0, :t0; ch = c)] = 5.0 + 0.7(c - 1)
        θ[joint_index(cfg, 0, :tau; ch = c)] = log(2.0)
    end
    for (i, n) in enumerate(cfg.ns)
        θ[joint_index(cfg, i, :fb)] = log(0.8 + 0.35n)
        for c in 1:cfg.nch
            g = c == 1 ? 0.0 : 0.6 * sin(3n)              # mic 2 hears the partials differently
            θ[joint_index(cfg, i, :ap; ch = c)] = log(0.6 / n) + g
            θ[joint_index(cfg, i, :as; ch = c)] = log(0.3 / n) - g
            θ[joint_index(cfg, i, :ab; ch = c)] = log(0.15 / n) + 0.5g
            for w in (:phip, :phis, :phib)
                θ[joint_index(cfg, i, w; ch = c)] = 2π * rand(rng)
            end
        end
    end
    return θ
end

render(θ, cfg, c, n) = (y = zeros(n); render_joint!(y, θ, cfg, c); y)

@testset "KeyboardFit" begin
    @testset "joint model: renderers agree, channels differ, layout" begin
        cfg = JointConfig(16_000.0, [1, 2, 3, 5], 2)
        θ = joint_truth(cfg)
        @test length(θ) == 10 + 15 * 4
        @test joint_index(cfg, 2, :fb) == 10 + 15 + 1
        @test joint_index(cfg, 2, :ap; ch = 2) == 10 + 15 + 3 + 6 + 1
        for c in 1:2
            y1 = render(θ, cfg, c, 6_000)
            y2 = zeros(6_000); render_joint_closed!(y2, θ, cfg, c)
            @test maximum(abs.(y1 .- y2)) < 1e-9 * maximum(abs.(y1))
        end
        y1, y2 = render(θ, cfg, 1, 6_000), render(θ, cfg, 2, 6_000)
        @test all(iszero, y1[1:80]) && all(iszero, y2[1:91])          # onsets 5 and 5.7 ms
        @test maximum(abs.(y1 .- y2)) > 0.1
        m = law_mask_joint(cfg; fix_B = true)
        @test m[2] == 0 && m[joint_index(cfg, 3, :ds)] == 0 && m[joint_index(cfg, 3, :dp)] == 0
        @test sum(m) == length(m) - 9
    end

    @testset "decimation keeps what is below the new Nyquist" begin
        fs = 48_000.0
        n = 48_000
        D = 6                                            # to 8 kHz
        tone(f) = [cos(2π * f * k / fs + 0.3) for k in 0:n-1]
        y = decimate(tone(1000.0), D)
        @test length(y) == n ÷ D
        mid = 2_000:6_000                                # away from the ends
        ref = [cos(2π * 1000 * (k - 1) * D / fs + 0.3) for k in eachindex(y)]
        @test maximum(abs.(y[mid] .- ref[mid])) < 1e-3   # level, frequency and timing
        y28 = decimate(tone(2800.0), D)                  # 0.7 of the new Nyquist: the limit used
        @test maximum(abs.(y28[mid])) ≈ 1 atol = 1e-3
        @test maximum(abs.(decimate(tone(4500.0), D)[mid])) < 1e-3    # above it: gone
        @test decimate(tone(1000.0), 1) == tone(1000.0)
    end

    @testset "STFT loss limited to max_hz" begin
        fs = 8_000.0
        t = 0:7_999
        low = [cos(2π * 500 * k / fs) for k in t]
        high = [0.5cos(2π * 3000 * k / fs) for k in t]
        L = NoteFit.STFTLoss(low .+ high; nffts = (256, 512), fs, max_hz = 2000)
        @test L.res[1].nbins == floor(Int, 2000 * 256 / fs) + 1
        @test NoteFit.stft_loss(L, low) < 1e-6             # the tone above max_hz is not judged (leakage only)
        @test NoteFit.stft_loss(NoteFit.STFTLoss(low .+ high; nffts = (256, 512)), low) > 0.1
        dy = zeros(length(t))
        # away from the kinks of |d| and of |X| at X = 0 (these tones sit on bins: exact zeros)
        y = 1.3 .* low .+ 0.1 .* high .+ 1e-3 .* randn(Xoshiro(2), length(t))
        NoteFit.stft_loss_grad!(dy, L, y)
        h = 1e-7
        for k in (10, 4_000)
            e = zeros(length(t)); e[k] = h
            @test dy[k] ≈ (NoteFit.stft_loss(L, y .+ e) - NoteFit.stft_loss(L, y .- e)) / 2h rtol = 1e-3 atol = 1e-9
        end
        @test_throws ArgumentError NoteFit.STFTLoss(low; max_hz = 100)
    end

    @testset "Enzyme gradient matches finite differences (two channels)" begin
        cfg = JointConfig(8_000.0, [1, 2, 4], 2)
        θt = joint_truth(cfg)
        targets = [render(θt, cfg, c, 3_000) for c in 1:2]
        θ = θt .+ 0.05 .* sin.(1:length(θt))
        n, f = measure_partials(targets[1], cfg.fs, 222.0, 4)
        mask = law_mask_joint(cfg)
        P = NoteProblem(targets, cfg; nffts = (128, 256), peaks = (n, f), fs = cfg.fs,
                        noise_halfwidth = 50, mask)
        g = zero(θ)
        NoteFit.loss_and_grad!(g, P, θ)
        h = 1e-6
        for i in eachindex(θ)
            e = zero(θ); e[i] = h
            fd = (NoteFit.loss(P, θ .+ e) - NoteFit.loss(P, θ .- e)) / 2h
            @test g[i] ≈ mask[i] * fd rtol = 1e-3 atol = 1e-7
        end
        P0 = NoteProblem(targets, cfg; nffts = (128, 256))           # no floor: exact at the truth
        @test sum(channel_losses(P0, θt)) < 1e-6 * sum(channel_losses(P0, θ))
    end

    @testset "two-mic recovery: shared rates, per-mic amplitudes and onsets" begin
        fs = 8_000.0
        cfg = JointConfig(fs, collect(1:5), 2)
        θt = joint_truth(cfg)
        targets = [render(θt, cfg, c, round(Int, 2.5fs)) .+ 1e-4 .* randn(Xoshiro(c), round(Int, 2.5fs))
                   for c in 1:2]
        n, f = measure_partials(targets[1], fs, 222.0, 5)
        P = NoteProblem(targets, cfg; nffts = (128, 256, 512, 1024, 2048), peaks = (n, f), fs,
                        noise_halfwidth = 60, mask = law_mask_joint(cfg))
        θ = copy(θt)
        θ[1] += 0.1; θ[2] += log(1.5); θ[3:6] .+= log(1.3)
        for i in eachindex(cfg.ns)
            θ[joint_index(cfg, i, :fb)] += log(1.05)
            for c in 1:2, (w, d) in ((:ap, 0.3), (:as, -0.3), (:phis, 0.3), (:phib, -0.4))
                θ[joint_index(cfg, i, w; ch = c)] += d * cos(i + c)
            end
        end
        hist = fit!(θ, P; iters = 300, lr = 0.03)
        @test hist[end][1] < 0.3 * hist[1][1]
        @test abs(100 * (θ[1] - θt[1])) < 0.5                              # cents
        @test exp(θ[2] - θt[2]) ≈ 1 rtol = 0.05
        σs(θ, f) = exp(θ[3]) + exp(θ[4]) * f^2
        σp(θ, f) = σs(θ, f) + exp(θ[5]) + exp(θ[6]) * f^2
        for fr in (220.0, 1100.0)
            @test σs(θ, fr) ≈ σs(θt, fr) rtol = 0.1
            @test σp(θ, fr) ≈ σp(θt, fr) rtol = 0.1
        end
        for i in eachindex(cfg.ns)
            @test exp(θ[joint_index(cfg, i, :fb)] - θt[joint_index(cfg, i, :fb)]) ≈ 1 rtol = 0.01
            for c in 1:2, w in (:ap, :as, :ab)
                k = joint_index(cfg, i, w; ch = c)
                @test abs(20 / log(10) * (θ[k] - θt[k])) < 1.0              # dB
            end
        end
    end

    @testset "curves over the keys: gradient and recovery" begin
        # true curves: laws as quadratics in x on both sides of key 45
        Θc = zeros(NCURVE)
        for (l, base) in enumerate((log(0.6), log(1e-6), log(5.0), log(8e-6))), s in 1:2   # β f² matters
            Θc[coef_index(l, s, 0)] = base + 0.1(s - 1)
            Θc[coef_index(l, s, 1)] = 0.3 - 0.1l
            Θc[coef_index(l, s, 2)] = 0.05
        end
        keys = [36, 42, 48, 57, 66]
        fs = 4_000.0
        notes = []
        truths = Vector{Float64}[]
        for (j, k) in enumerate(keys)
            f0 = 440 * 2^((k - 69) / 12)
            cfg = JointConfig(fs, [1, 2, 3], 2)
            θ = joint_truth(cfg; f0, laws = Tuple(curve_laws(Θc, k)), rng = Xoshiro(j))
            targets = [render(θ, cfg, c, round(Int, 1.5fs)) for c in 1:2]
            push!(notes, NoteProblem(targets, cfg; nffts = (128, 256, 512), freq_weight = 0,
                                     mask = law_mask_joint(cfg)))
            push!(truths, θ)
        end
        C = CurveProblem(notes, keys)
        Θtrue = vcat(Θc, truths...)
        @test length(C) == length(Θtrue)
        @test NoteFit.loss(C, Θtrue) < 1e-3
        Θ = Θtrue .+ 0.03 .* cos.(1:length(Θtrue))
        G = zero(Θ)
        NoteFit.loss_and_grad!(G, C, Θ)
        h = 1e-6
        for i in vcat(1:NCURVE, NCURVE .+ (1:4), C.offsets[3] .+ (3:8))
            e = zero(Θ); e[i] = h
            fd = (NoteFit.loss(C, Θ .+ e) - NoteFit.loss(C, Θ .- e)) / 2h
            @test G[i] ≈ fd rtol = 1e-3 atol = 1e-8   # a note's own law entries: both 0
        end
        @test all(iszero, G[C.offsets[2].+(3:6)])
        # recovery: curves 20 % off at the start, the notes' other parameters at their truth
        Θ = copy(Θtrue)
        Θ[1:NCURVE] .+= 0.2 .* (isodd.(1:NCURVE) .- 0.5) .* (mod.(0:NCURVE-1, 3) .== 0)
        # what is identifiable: both rates at each key's partials (log error)
        function rate_err(Θ)
            e = 0.0
            for k in keys, n in 1:3
                f = n * 440 * 2^((k - 69) / 12)
                a, b = exp.(curve_laws(Θ, k)), exp.(curve_laws(Θc, k))
                σ(l) = (l[1] + l[2] * f^2, l[1] + l[2] * f^2 + l[3] + l[4] * f^2)
                e = max(e, maximum(abs.(log.(σ(a)) .- log.(σ(b)))))
            end
            return e
        end
        before = rate_err(Θ)
        fit!(Θ, C; iters = 150, lr = 0.02)
        @test before > 0.05
        @test rate_err(Θ) < 0.03                    # both rates at every key's partials within 3 %
    end
end
