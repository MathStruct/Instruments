# Tests of the T-063 code (InstrumentsTraining.Piano.Attack): the noise source, the band filters and
# the envelope fit.
using InstrumentsTraining.Piano.Attack
using InstrumentsTraining.Piano.Soundboard: band_envelopes, third_octaves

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
end
