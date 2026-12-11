# Tests of the T-038 code (InstrumentsTraining.Piano.TailFit): the envelope-domain fit of decay-law
# curves, its time weighting, and the STFT loss's span weights.
using InstrumentsTraining.NoteFit: NoteFit, STFTLoss, stft_loss, stft_loss_grad!, fit!
using InstrumentsTraining.Piano.KeyboardFit
using InstrumentsTraining.Piano.KeyboardFit: KeyboardFit, coef_index, dev_index, dev_indices, curve_devs, Penalised, ndevcoef
using InstrumentsTraining.NoteAnalysis: NoteAnalysis, Envelopes, et_frequency
using InstrumentsTraining.Piano.TailFit
using Random: Xoshiro

# Truth per note: shared rates from the laws, a beating slow pair, per-channel amplitudes.
function tail_truth(cfg, f0, laws; rng)
    θ = zeros(KeyboardFit.nparams(cfg))
    θ[1] = 12log2(f0); θ[2] = log(3e-4); θ[3:6] .= laws
    for c in 1:cfg.nch
        θ[joint_index(cfg, 0, :t0; ch = c)] = 2.0
        θ[joint_index(cfg, 0, :tau; ch = c)] = log(1.0)
    end
    for (i, n) in enumerate(cfg.ns)
        θ[joint_index(cfg, i, :fb)] = log(0.4 + 0.25n)
        for c in 1:cfg.nch
            g = c == 1 ? 0.0 : 0.5 * sin(2n)
            θ[joint_index(cfg, i, :ap; ch = c)] = log(0.3 / n) + g
            θ[joint_index(cfg, i, :as; ch = c)] = log(0.12 / n) - g
            θ[joint_index(cfg, i, :ab; ch = c)] = log(0.05 / n)
            for w in (:phip, :phis, :phib)
                θ[joint_index(cfg, i, w; ch = c)] = 2π * rand(rng)
            end
        end
    end
    return θ
end

law_curve(Θ, k) = curve_laws(Θ, k)
t60s(l, f) = (σs = exp(l[1]) + exp(l[2]) * f^2; σp = σs + exp(l[3]) + exp(l[4]) * f^2; (6.9078 / σs, 6.9078 / σp))

@testset "TailFit" begin
    @testset "span weights" begin
        t = collect(0.01:0.02:9.99)
        w = span_weights(t)
        @test sum(w) ≈ 1
        @test sum(w[t .< 2]) ≈ 1 / 3 && sum(w[2 .<= t .< 6]) ≈ 1 / 3 && sum(w[t .>= 6]) ≈ 1 / 3
        @test sum(span_weights(t[t .< 4])[t[t .< 4] .< 2]) ≈ 1 / 2       # two spans present
        @test all(span_weights(t; edges = ()) .≈ 1 / length(t))
    end

    @testset "STFT loss with span weights: spans count alike, gradient checks" begin
        fs = 4000.0
        n = 4 * 4000
        rng = Xoshiro(2)
        tgt = [exp(-0.5k / fs) * cos(2π * 300k / fs) + 1e-3randn(rng) for k in 0:n-1]
        L = STFTLoss(tgt; nffts = (256, 512), fs, span_edges = (1.0, 3.0))
        for r in L.res
            m = size(r.target, 2)
            tc = [((j - 1) * r.hop + r.nfft / 2) / fs for j in 1:m]
            @test sum(r.frame_w) ≈ m
            @test sum(r.frame_w[tc .< 1]) ≈ sum(r.frame_w[tc .>= 3]) ≈ m / 3
        end
        y = [0.8exp(-0.7k / fs) * cos(2π * 300k / fs) for k in 0:n-1]
        dy = zero(y)
        stft_loss_grad!(dy, L, y)
        v = randn(Xoshiro(3), n)
        h = 1e-6
        fd = (stft_loss(L, y .+ h .* v) - stft_loss(L, y .- h .* v)) / 2h
        @test isapprox(sum(dy .* v), fd; rtol = 1e-2)
    end

    @testset "envelope fit recovers curves: beating slow pair, noise floor, non-decaying line" begin
        fs = 8000.0
        dur = 10.0
        keys = [50, 57, 64, 71]
        rng = Xoshiro(11)
        # true curves (segment 2): slow T60 ~ 14…25 s, prompt ~ 3…6 s at f0
        Θt = zeros(KeyboardFit.NCURVE)
        for (l, c) in enumerate(((log(0.25), -0.15, 0.0), (log(6e-8), 0.0, 0.0), (log(1.2), 0.0, 0.0), (log(1e-6), -0.2, 0.0)))
            for p in 0:2
                Θt[coef_index(l, 2, p)] = c[p+1]
            end
        end
        notes = EnvelopeProblem[]
        θts = Vector{Float64}[]
        for k in keys
            f0 = et_frequency(k)
            cfg = JointConfig(fs, [1, 2, 3], 2)
            θ = tail_truth(cfg, f0, law_curve(Θt, k); rng)
            push!(θts, θ)
            envs = map(1:2) do c
                y = zeros(round(Int, dur * fs)); render_joint_closed!(y, θ, cfg, c)
                y .+= 2e-5 .* randn(rng, length(y))                              # noise floor
                fl = (f0 * sqrt(1 + 3e-4) + 2 * f0 * sqrt(1 + 12e-4)) / 2            # halfway, partials 1–2
                y .+= [2e-4 * cos(2π * fl * j / fs + 1.0) for j in 0:length(y)-1]   # does not decay
                on = round(Int, 2e-3 * fs) + 1
                fr = [n * f0 * sqrt(1 + 3e-4 * n^2) for n in cfg.ns]
                measured_envelopes(y, fs, on, fr, f0)
            end
            push!(notes, EnvelopeProblem(cfg, envs, [2e-3, 2e-3]))
        end
        # start: curves off by 40 % in every law, amplitudes off by up to ±30 % (beat rates and
        # phases as found: in use they come from T-037's audio-domain fit)
        amps = [joint_index(JointConfig(fs, [1, 2, 3], 2), i, w; ch = c) for i in 1:3, w in (:ap, :as, :ab), c in 1:2]
        Θ = vcat(Θt .+ [p == 0 ? log(1.4) * (iseven(l) ? 1 : -1) : 0.0 for l in 1:4 for s in 1:2 for p in 0:2],
                 [θ .+ [0.3 * sin(7j) * (j in amps) for j in eachindex(θ)] for θ in θts]...)
        C = CurveProblem(notes, keys)
        l0 = NoteFit.loss(C, Θ)
        fit!(Θ, C; iters = 400, lr = 0.03)
        l1 = NoteFit.loss(C, Θ)
        @test l1 < 0.05l0
        for (j, k) in enumerate(keys)
            f0 = et_frequency(k)
            ts, tp = t60s(curve_laws(Θ, k), f0)
            rs, rp = t60s(curve_laws(Θt, k), f0)
            @test abs(ts / rs - 1) < 0.05
            @test abs(tp / rp - 1) < 0.10
            # the excess after 6 s is near zero at the truth and at the fit
            ex = filter(isfinite, vcat(partial_tail_excess(notes[j], note_view(C, Θ, j))...))
            @test all(abs.(ex) .< 1.0)
        end
    end

    @testset "time weighting: the attack keeps its say against a long tail" begin
        # one partial whose tail holds a third, slower decay the model cannot follow
        fs = 8000.0
        cfg = JointConfig(fs, [1], 1)
        f0 = 100.0
        t = collect(0.02:0.02:24.0)
        amp = @. sqrt((0.5exp(-3.0t))^2 + (0.1exp(-0.3t))^2 + (0.01exp(-0.06t))^2)
        env = Envelopes(t, reshape(amp, :, 1), [1e-6], 2048)
        θ0 = zeros(KeyboardFit.nparams(cfg))
        θ0[1] = 12log2(f0); θ0[2] = log(1e-4)
        θ0[3:6] .= (log(0.2), log(1e-6), log(1.0), log(1e-6))
        θ0[joint_index(cfg, 1, :fb)] = log(0.3)
        θ0[joint_index(cfg, 1, :ap)] = log(0.4); θ0[joint_index(cfg, 1, :as)] = log(0.2)
        θ0[joint_index(cfg, 1, :ab)] = log(1e-3)
        Pw = EnvelopeProblem(cfg, [env], [0.0])
        Pu = EnvelopeProblem(cfg, [env], [0.0]; edges = ())
        θw = copy(θ0); fit!(θw, Pw; iters = 600, lr = 0.03)
        θu = copy(θ0); fit!(θu, Pu; iters = 600, lr = 0.03)
        early(P, θ) = envelope_rms(P, θ; to = 2.0)[1][1]
        late(P, θ) = envelope_rms(P, θ; from = 6.0)[1][1]
        @test early(Pw, θw) < 0.5early(Pu, θu)            # unweighted gives up the attack
        @test late(Pu, θu) < late(Pw, θw)
    end
    @testset "fade start: found where the noise starts to fall, none without a fade" begin
        fs = 48000.0
        rng = Xoshiro(5)
        n = round(Int, 16fs)
        base = [0.3exp(-0.2k / fs) * cos(2π * 330k / fs) + 1e-3randn(rng) for k in 0:n-1]
        for lead in (2.0, 3.5, 4.5)                     # fade length before the end of the file
            a = n - round(Int, lead * fs)
            g = [k < a ? 1.0 : 10^(-40 * (k - a) / (n - a) / 20) for k in 1:n]   # 40 dB fade, linear in dB
            x = hcat(base .* g, base .* g)
            f = fade_start(x, fs)
            @test f !== nothing && -0.5 <= (f - a) / fs <= 0.05        # at or a little before the fade
        end
        @test fade_start(hcat(base, base), fs) === nothing
    end

    # Synthetic notes for the deviation tests: partials 1–3, laws from the curves Θt at each key,
    # per-partial log factors `dev[n, 1]` (slow), `dev[n, 2]` (prompt).
    function dev_notes(keys, Θt, dev; fs = 8000.0, dur = 10.0, rng = Xoshiro(21))
        notes = EnvelopeProblem[]; θts = Vector{Float64}[]
        for k in keys
            f0 = et_frequency(k)
            cfg = JointConfig(fs, [1, 2, 3], 2)
            θ = tail_truth(cfg, f0, law_curve(Θt, k); rng)
            for (i, n) in enumerate(cfg.ns)
                θ[joint_index(cfg, i, :ds)] = dev[n, 1]; θ[joint_index(cfg, i, :dp)] = dev[n, 2]
            end
            push!(θts, θ)
            envs = map(1:2) do c
                y = zeros(round(Int, dur * fs)); render_joint_closed!(y, θ, cfg, c)
                y .+= 2e-5 .* randn(rng, length(y))
                fr = [n * f0 * sqrt(1 + 3e-4 * n^2) for n in cfg.ns]
                measured_envelopes(y, fs, round(Int, 2e-3 * fs) + 1, fr, f0)
            end
            push!(notes, EnvelopeProblem(cfg, envs, [2e-3, 2e-3]))
        end
        return notes, θts
    end
    function law_truth()
        Θt = zeros(KeyboardFit.NCURVE)
        for (l, c) in enumerate(((log(0.25), -0.15, 0.0), (log(6e-8), 0.0, 0.0), (log(1.2), 0.0, 0.0), (log(1e-6), -0.2, 0.0)))
            for p in 0:2
                Θt[coef_index(l, 2, p)] = c[p+1]
            end
        end
        return Θt
    end

    @testset "Penalised: value, gradient, opens the mask of the penalised entries" begin
        notes, θts = dev_notes([60], law_truth(), zeros(3, 2))
        P = notes[1]
        idx = dev_indices(P.cfg, 2)
        @test length(idx) == 4 && all(P.mask[idx] .== 0)
        Q = Penalised(P, idx, 0.5)
        @test all(P.mask[idx] .== 1)
        θ = copy(θts[1]); θ[idx] .= [0.2, -0.1, 0.3, 0.05]
        @test NoteFit.loss(Q, θ) ≈ NoteFit.loss(P, θ) + 0.5 * sum(abs2, θ[idx])
        g = zero(θ)
        NoteFit.loss_and_grad!(g, Q, θ)
        h = 1e-6
        for i in idx
            e = zero(θ); e[i] = h
            @test isapprox(g[i], (NoteFit.loss(Q, θ .+ e) - NoteFit.loss(Q, θ .- e)) / 2h; rtol = 1e-4, atol = 1e-8)
        end
    end

    @testset "curves with per-partial deviations recover each partial's rates" begin
        keys = [50, 57, 64, 71]
        Θt = law_truth()
        dev = [0.3 0.0; -0.45 0.2; 0.25 -0.15]         # fundamental and 3rd slower, 2nd faster (as at C4)
        notes, θts = dev_notes(keys, Θt, dev)
        nd = 3
        Pn = [Penalised(P, dev_indices(P.cfg, nd), 1e-3) for P in notes]
        C = CurveProblem(Pn, keys; ndev = nd)
        @test length(C) == KeyboardFit.NCURVE + ndevcoef(nd) + sum(KeyboardFit.nparams(P.cfg) for P in notes)
        # start: laws off by 30 %, deviations 0, notes' amplitudes as true
        Θ = vcat(Θt .+ [p == 0 ? log(1.3) * (iseven(l) ? 1 : -1) : 0.0 for l in 1:4 for s in 1:2 for p in 0:2],
                 zeros(ndevcoef(nd)), θts...)
        fit!(Θ, C; iters = 500, lr = 0.03)
        for (j, k) in enumerate(keys)
            θ = note_view(C, Θ, j)
            d = curve_devs(Θ, k, nd)
            @test size(d) == (nd, 2)
            for (i, n) in enumerate(notes[j].cfg.ns)
                @test θ[joint_index(notes[j].cfg, i, :ds)] == d[n, 1]
                _, σp, σs = KeyboardFit.joint_partial(θ, 2, i, n, 1)
                _, τp, τs = KeyboardFit.joint_partial(θts[j], 2, i, n, 1)
                @test abs(τs / σs - 1) < 0.05              # T60 slow per partial within 5 %
                @test abs(τp / σp - 1) < 0.15
            end
        end
        # the fitted deviations keep the pattern: 2nd partial faster than 1st and 3rd
        d = curve_devs(Θ, 64, nd)
        @test d[2, 1] < d[1, 1] - 0.4 && d[2, 1] < d[3, 1] - 0.4
    end
end
