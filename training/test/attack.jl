# Tests of the T-063 code (InstrumentsTraining.Piano.Attack): the noise source, the band filters and
# the envelope fit.
using InstrumentsTraining.Piano.Attack
using InstrumentsTraining.Piano.Soundboard: band_envelopes, gap_band_envelopes, masked_band_envelopes, quantile_mean_ratio, third_octaves
using Random: Xoshiro

@testset "Attack" begin
    fs = 48000.0

    @testset "noise source" begin
        @test xorshift32(UInt32(1)) == UInt32(270369)
        @test noise_value(typemax(UInt32)) ≈ sqrt(3) atol = 1e-8
        x = UInt32(12345); v = zeros(200_000)
        for i in eachindex(v)
            x = xorshift32(x); v[i] = noise_value(x)
        end
        @test abs(sum(v) / length(v)) < 0.01
        @test isapprox(sum(abs2, v) / length(v), 1.0; rtol = 0.01)
        seeds = [noise_seed(c, b) for c in 1:2, b in 1:28]
        @test allunique(seeds) && all(!=(0), seeds)
    end

    @testset "band filter: 0 dB peak shape, unit output power" begin
        for fc in (25.0, 1000.0, 16000.0)
            fl = band_filter(fc, fs)
            @test band_response2(fl, fc, fs) ≈ fl.scale^2 rtol = 1e-9
            fc < 10000 && @test band_response2(fl, fc * 2, fs) < 0.01 * band_response2(fl, fc, fs)
            st = zeros(4); x = noise_seed(1, 3); n = 400_000; e = 0.0
            for i in 1:n
                x = xorshift32(x); y = fl.scale * filter_step!(st, fl, noise_value(x))
                i > 48000 && (e += y * y)
            end
            @test isapprox(e / (n - 48000), 1.0; rtol = fc < 100 ? 0.15 : 0.05)
            # the response integrates to unit power: the mean of |H|² over 0 … fs/2
            @test isapprox(sum(band_response2(fl, f, fs) for f in range(0, fs / 2; length = 400_001)) / 400_001, 1.0; rtol = 0.01)
        end
        @test band_active(16000.0, 48000.0) && !band_active(20000.0, 48000.0)
    end

    @testset "expected band energies and fit_band_power" begin
        centres = third_octaves(200.0, 8000.0)
        F = [band_filter(fc, fs) for fc in centres]
        step = 0.01; np = 31
        t = (0:np-1) .* step
        # each band: a knock decaying at its own rate, quieter towards the top
        a = [10.0^(-(i - 1) / 10) * exp(-tt * (10 + 2i)) for i in eachindex(centres), tt in t]
        a[:, end] .= 0
        n = round(Int, 0.4fs)
        function synth(seedoff)
            y = zeros(n)
            st = [zeros(4) for _ in F]; xs = [noise_seed(1 + seedoff, i) for i in eachindex(F)]
            for k in 0:n-1
                u = k / fs / step; m = floor(Int, u); r = u - m
                m + 1 >= np && break
                for i in eachindex(F)
                    xs[i] = xorshift32(xs[i])
                    p = (1 - r) * a[i, m+1] + r * a[i, m+2]
                    y[k+1] += sqrt(p) * F[i].scale * filter_step!(st[i], F[i], noise_value(xs[i]))
                end
            end
            return y
        end
        hop = 480
        frames = ((2048, 31), (512, 31))
        K = [(band_kernel(F, centres, win, fs), frame_weights(nfr, hop, win, step, np, fs)) for (win, nfr) in frames]
        # the model of the frames' expected energies against the mean of 12 realisations
        for ((win, nfr), (Q, W)) in zip(frames, K)
            Ebar = sum(band_envelopes(synth(s), fs, 1, nfr, centres; hop, win) for s in 1:12) ./ 12
            M = expected_energy(a, Q, W)
            ok = isfinite.(Ebar) .& (Ebar .> 1e-2 .* maximum(filter(isfinite, Ebar); init = 0.0))
            d = 10log10.(M[ok] ./ Ebar[ok])
            # (short frames: one or two bins in the low bands, so 12 realisations still scatter)
            @test abs(sum(d) / length(d)) < 0.75
            @test sqrt(sum(abs2, d) / length(d)) < (win >= 2048 ? 1.5 : 3.0)
        end
        # from exact expected energies the fit finds an envelope that gives them again
        targets = [(expected_energy(a, Q, W), Q, W) for (Q, W) in K]
        ah = fit_band_power(targets; iters = 500)
        @test all(>=(0), ah) && all(==(0), ah[:, end])
        for (E, Q, W) in targets
            M = expected_energy(ah, Q, W)
            ok = E .> 1e-3 * maximum(E)
            @test sqrt(sum(abs2, 10log10.(M[ok] ./ E[ok])) / count(ok)) < 0.5
        end
        tot(x) = vec(sum(x[:, 1:end-1]; dims = 2))
        @test maximum(abs, 10log10.(tot(ah) ./ tot(a))) < 1.0
        # and from one realisation, the band totals within a few dB
        y = synth(0)
        t1 = [(band_envelopes(y, fs, 1, nfr, centres; hop, win), Q, W) for ((win, nfr), (Q, W)) in zip(frames, K)]
        a1 = fit_band_power(t1; iters = 400)
        dd = 10log10.(tot(a1) ./ tot(a))
        @test sort(abs.(dd))[length(dd) ÷ 2] < 1.5 && maximum(abs, dd) < 6
    end

    @testset "a bass string's misfit and phantoms are not noise (T-108)" begin
        centres = third_octaves(100.0, 4000.0)
        F = [band_filter(fc, fs) for fc in centres]
        n = round(Int, 2fs)
        p0 = [1e-6 * 10.0^(-(i - 1) / 10) for i in eachindex(centres)]
        rate = 70.0                                   # dB/s: the board's, the same under every key
        function ring(rng)
            y = 1e-5 .* randn(rng, n)                 # the recording's floor
            for i in eachindex(F)
                st = zeros(4)
                for k in 1:n
                    y[k] += sqrt(p0[i] * exp10(-rate * (k - 1) / fs / 10)) * F[i].scale * filter_step!(st, F[i], randn(rng))
                end
            end
            return y
        end
        # a note's leftover: misfit partials 8 dB above the ring in their band at the strike
        # (T-012: −13 to −20 dB of the note, the ring −16 to −29) and phantom lines between them
        partials(f0) = filter(<(5000), [f0 * m * sqrt(1 + 3e-4 * m^2) for m in 1:90])
        function lines(rng, f0)
            y = zeros(n)
            for (j, f) in enumerate(partials(f0)), (g, rel) in ((f, 0.0), (f + f0 / 3, -10.0))
                b = argmin(abs.(log.(centres ./ f)))
                inband = count(q -> abs(log2(q / centres[b])) < 1 / 6, partials(f0))
                A = sqrt(2p0[b] * exp10((8 + rel) / 10) / max(inband, 1))
                φ = 2π * rand(rng); σ = 2 + 0.02j
                for k in 1:n
                    t = (k - 1) / fs
                    y[k] += A * exp(-σ * t) * sin(2π * g * t + φ)
                end
            end
            return y
        end
        K = ring_targets(F, centres, fs)
        # few correlated bins: the corrected quantile of white noise is its mean
        for (win, w, lo) in ((2048, nothing, 8), (16384, K[end].w[1:2:end], 40))
            v = w === nothing ? [0.5 - 0.5cospi(2i / win) for i in 0:win-1] : w
            r = quantile_mean_ratio(lo:lo+3, 1, v)
            rng = Xoshiro(5)
            est = sum(minimum(abs2(sum(v[i] * x[i] * cispi(-2k * (i - 1) / win) for i in 1:win)) for k in lo-1:lo+2) / r
                      for x in (randn(rng, win) for _ in 1:300)) / 300
            @test abs(10log10(est / sum(abs2, v))) < 1
        end
        mid(v) = sort(v)[(length(v)+1)÷2]
        truth = [p * exp10(-rate * 0.01 * (m - 1) / 10) for p in p0, m in 1:51]
        err(θ) = 10log10.(vec(sum(decay_power(θ, RING_RATES, 0.01, 51; delays = RING_DELAYS); dims = 2)) ./ vec(sum(truth; dims = 2)))

        # the shape from keys whose partials the short frames keep apart
        refs = [fit_ring(ring(Xoshiro(s)), fs, 1, centres, Float64[], K) for s in 1:6]
        @test all(r -> all(r.short), refs)
        @test abs(mid(reduce(vcat, err(r.θ) for r in refs))) < 1
        shape = ring_shape(refs)
        for f0 in (27.5, 32.7, 65.4)
            rng = Xoshiro(108)
            noise, l = ring(rng), lines(rng, f0)
            r = fit_ring(noise .+ l, fs, 1, centres, partials(f0), K; shape)
            d = filter(isfinite, err(r.θ))
            @test !any(r.short) && length(d) >= length(centres) - 2
            @test abs(mid(d)) < 3.5
            # (below a few partials, one note has too few bins to tell one third octave from the next)
            hi = filter(isfinite, err(r.θ)[centres .> 4 * f0])
            @test maximum(hi) < 8                         # never a hiss …
            @test count(<(-8), hi) <= 1                   # … at most a band lost to its neighbour (the table's check)
            # strings alone give next to no ring
            @test mid(filter(isfinite, err(fit_ring(l, fs, 1, centres, partials(f0), K; shape).θ))) < -7
            # what T-063 did here: a band's full energy where its frames leave no gaps
            E = masked_band_envelopes(noise .+ l, fs, 1, 51, centres, partials(f0); hop = 480, win = 2048, halfwidth = 2fs / 2048)
            old = fit_band_power([(E, K[2].Q, frame_weights(51, 480, 2048, 0.01, 51, fs))])
            @test mid(10log10.(vec(sum(old; dims = 2)) ./ vec(sum(truth; dims = 2)))) > 10
        end
        # a knock that builds up before it decays keeps its time course: no loud first 20 ms, no hole after
        # (linear between the grid's points, as the engine plays it)
        point(m) = m < 2 ? 0.25 : m < 5 ? 1.0 : exp10(-150 * 0.01 * (m - 5) / 10)
        late(t) = (u = t / 0.01; m = floor(Int, u + 1e-9); point(m) * (1 - (u - m)) + point(m + 1) * (u - m))
        function knock(rng, course = late)
            y = 1e-6 .* randn(rng, n)
            for i in eachindex(F)
                st = zeros(4)
                foreach(_ -> filter_step!(st, F[i], randn(rng)), 1:9600)      # running: power 1 from the strike on
                for k in 1:n
                    y[k] += sqrt(p0[i] * course((k - 1) / fs)) * F[i].scale * filter_step!(st, F[i], randn(rng))
                end
            end
            return y
        end
        P = sum(decay_power(fit_ring(knock(Xoshiro(s)), fs, 1, centres, Float64[], K).θ, RING_RATES, 0.01, 51; delays = RING_DELAYS) ./ p0 for s in 1:6) ./ 6
        for span in (1:2, 3:5, 6:10, 11:20)
            @test abs(10log10(sum(P[:, span]) / length(p0) / sum(point(m - 1) for m in span))) < 1.5
        end
        # … point by point where the 11 ms frames follow it
        top = centres .>= 1000
        for m in 1:10
            @test abs(10log10(sum(P[top, m]) / count(top) / point(m - 1))) < 2.5
        end
        # energies as played, the rise over a 5 ms contact left out of the envelope: the gated knock fits alike
        @test RING_ENERGY[1] ≈ 0.01 * (sum(exp10(-40 * 0.01i / 10) for i in 0:49) - 0.5)
        gated(t) = late(t) * (t < 0.005 ? (0.5 - 0.5cospi(t / 0.005))^2 : 1.0)
        G1 = sum(decay_power(fit_ring(knock(Xoshiro(s), gated), fs, 1, centres, Float64[], K; contact = 0.005).θ, RING_RATES, 0.01, 51; delays = RING_DELAYS) ./ p0 for s in 1:6) ./ 6
        @test all(m -> abs(10log10(sum(G1[top, m]) / count(top) / point(m - 1))) < 2.5, 1:10)
        # no shape, no guess
        @test all(isnan, fit_ring(lines(Xoshiro(1), 32.7), fs, 1, centres, partials(32.7), K).θ)
    end
end
