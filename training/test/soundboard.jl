# Tests of the T-012 code (InstrumentsTraining.Piano.Soundboard): alignment, the best-case mode refit,
# span and band levels.
using InstrumentsTraining.Piano.Soundboard
using InstrumentsTraining.Piano.ReferencePiano: hann_rise
using Random: Xoshiro

@testset "Soundboard" begin
    fs = 48000.0
    # a struck note: two damped partials, a Hann contact of 96 samples, onset at a fractional sample
    note(t0; L = 96.0, n = 8000) = [let m = t - t0
        m < 0 ? 0.0 : hann_rise(m / L) * (exp(-3m / fs) * cos(2π * 440 * m / fs + 0.3) +
                                         0.5exp(-8m / fs) * sin(2π * 1330 * m / fs))
    end for t in 1:n]

    @testset "frac_shift delays by a fraction of a sample" begin
        # compared away from the end, where the cut-off note's step rings (callers render past the end)
        y = note(200.0); r = 1:6000
        @test maximum(abs, frac_shift(y, 37.25)[r] .- note(237.25)[r]) < 1e-3 * maximum(abs, y)
        @test maximum(abs, frac_shift(y, -12.5)[r] .- note(187.5)[r]) < 1e-3 * maximum(abs, y)
    end

    @testset "fine_shift finds a fractional delay" begin
        x = note(312.4); y = note(300.0)
        @test isapprox(fine_shift(x, y; maxlag = 48), 12.4; atol = 0.05)
        @test isapprox(fine_shift(y, x; maxlag = 48), -12.4; atol = 0.05)
    end

    @testset "mode_refit recovers amplitudes and leaves the noise" begin
        t0 = 100.3; L = 120.0; n = 24000
        freqs = [220.0, 220.0, 220.7, 661.0, 30000.0]        # prompt, slow, partner, a partial, one above Nyquist
        rates = [6.0, 0.8, 0.8, 2.0, 1.0]
        a = [0.5cis(0.4), 0.3cis(-1.0), 0.2cis(2.0), 0.1cis(0.1), 0.0im]
        x = zeros(n)
        for t in 1:n
            m = t - t0
            m < 0 && continue
            x[t] = sum(real(a[j] * hann_rise(m / L) * exp(complex(-rates[j], 2π * freqs[j]) * m / fs)) for j in 1:4)
        end
        noise = 1e-4 .* randn(Xoshiro(3), n)
        y, ah = mode_refit(x .+ noise, fs, freqs, rates, t0, L)
        @test maximum(abs, ah[1:4] .- a[1:4]) < 2e-3
        @test ah[5] == 0
        r = x .+ noise .- y
        @test isapprox(sqrt(sum(abs2, r) / n), 1e-4; rtol = 0.05)    # what is left is the noise
        @test all(==(0), y[1:100])                                   # nothing before the strike
    end

    @testset "partial_refit recovers frequencies, beats and rates from perturbed starts" begin
        # three partials of 110 Hz (slightly inharmonic), each prompt + slow + beating partner; 2 s
        n = 96000; t0 = 200.4; L = 150.0
        truth = [(110.13, 0.31, 6.0, 0.9), (220.71, 0.52, 8.0, 1.3), (332.02, 0.18, 11.0, 1.8)]
        amps = [(0.5cis(0.3), 0.3cis(-1.2), 0.15cis(2.0)), (0.3cis(1.0), 0.2cis(0.4), 0.1cis(-2.5)),
                (0.2cis(-0.7), 0.1cis(2.2), 0.08cis(0.9))]
        x = zeros(n)
        for t in 1:n
            m = t - t0
            m < 0 && continue
            τ = m / fs; g = hann_rise(m / L)
            for ((f, b, σp, σs), a) in zip(truth, amps)
                x[t] += g * real(a[1] * exp(complex(-σp, 2π * f) * τ) + a[2] * exp(complex(-σs, 2π * f) * τ) +
                                 a[3] * exp(complex(-σs, 2π * (f + b)) * τ))
            end
        end
        noise = 1e-4 .* randn(Xoshiro(5), n)
        # starts off as the curves are: frequency by 0.3 Hz (≈ 2–5 cents), beat and rates by 20–30 %
        starts = [PartialStart(f - 0.3, 1.25b, 0.8σp, 1.2σs) for (f, b, σp, σs) in truth]
        y, fits = partial_refit(x .+ noise, fs, t0, L, starts; halfwidth = 55.0)
        @test length(fits) == 3
        for (q, (f, b, σp, σs)) in zip(fits, truth)
            # the limit even from the exact start (noise, and the 3rd partial's beat under one cycle in 2 s)
            @test abs(q.f - f) < 0.02
            @test abs(q.beat - b) < 0.015
            @test isapprox(q.σp, σp; rtol = 0.02)
            @test isapprox(q.σs, σs; rtol = 0.02)
        end
        @test all(q -> abs(q.a[1] - amps[findfirst(==(q), fits)][1]) < 0.01, fits)
        r = x .- y
        @test span_db(r, 1:n) - span_db(x, 1:n) < -40                # the note is gone
        @test all(==(0), y[1:200])
        # a partial whose band reaches Nyquist is skipped
        _, f2 = partial_refit(x, fs, t0, L, [PartialStart(23990.0, 0.1, 1.0, 0.5)]; halfwidth = 55.0)
        @test isempty(f2)
    end

    @testset "fast_refit: a fourth, fast component with the other rates held (T-062)" begin
        n = 96000; t0 = 150.3; L = 120.0
        f, b, σp, σs, σf = 130.4, 0.45, 1.1, 0.26, 7.5
        a = (0.3cis(0.4), 0.5cis(-0.8), 0.2cis(1.9), 0.6cis(2.6))
        ss = (complex(-σp, 2π * f), complex(-σs, 2π * f), complex(-σs, 2π * (f + b)), complex(-σf, 2π * f))
        x = [let m = t - t0
            m < 0 ? 0.0 : hann_rise(m / L) * sum(real(a[j] * exp(ss[j] * m / fs)) for j in 1:4)
        end for t in 1:n]
        x .+= 1e-4 .* randn(Xoshiro(7), n)
        q = fast_refit(x, fs, t0, L, f, b, σp, σs; halfwidth = 65.0)
        @test isapprox(q.σf, σf; rtol = 0.01)
        @test all(abs(q.a[j] - a[j]) < 5e-3 for j in 1:4)
        @test q.resid_db < q.resid3_db - 30                       # the fast component is needed …
        q2 = fast_refit(x, fs, t0, L, f, b, σp, σs; halfwidth = 65.0, σf = σf)
        @test q2.σf == σf && all(abs(q2.a[j] - a[j]) < 5e-3 for j in 1:4)    # the ridge biases them by ~0.3 %
        # … and without one in the signal, its amplitude stays small and the gain is slight
        x3 = [let m = t - t0
            m < 0 ? 0.0 : hann_rise(m / L) * sum(real(a[j] * exp(ss[j] * m / fs)) for j in 1:3)
        end for t in 1:n] .+ 1e-4 .* randn(Xoshiro(8), n)
        q3 = fast_refit(x3, fs, t0, L, f, b, σp, σs; halfwidth = 65.0)
        @test abs(q3.a[4]) < 0.01
        @test q3.resid_db > q3.resid3_db - 3
        # the fast rate stays above the prompt's
        @test q3.σf > σp
        # with the frequency and beat free (maxdf): from a start 0.2 Hz and 30 % off, as a smooth tuning curve's
        q4 = fast_refit(x, fs, t0, L, f - 0.2, 1.3b, σp, σs; halfwidth = 65.0, maxdf = 0.5)
        @test abs(q4.f - f) < 0.005 && abs(q4.beat - b) < 0.01
        @test isapprox(q4.σf, σf; rtol = 0.02)
        @test all(abs(q4.a[j] - a[j]) < 0.01 for j in 1:4)
        @test q4.resid_db < q.resid_db + 1
        # held at the wrong frequency the same band is barely fitted
        @test fast_refit(x, fs, t0, L, f - 0.2, 1.3b, σp, σs; halfwidth = 65.0).resid_db > q4.resid_db + 10
        # a partner at (almost) the slow component's frequency: the ridge keeps the two from
        # cancelling at huge amplitudes (C2's second partial without it: both +48 dB)
        x5 = [let m = t - t0
            m < 0 ? 0.0 : hann_rise(m / L) * sum(real(a[j] * exp(ss[j] * m / fs)) for j in (1, 2, 4))
        end for t in 1:n] .+ 1e-4 .* randn(Xoshiro(9), n)
        q5 = fast_refit(x5, fs, t0, L, f, 0.002, σp, σs; halfwidth = 65.0, maxdf = 0.5)
        @test all(abs(q5.a[j]) < 2 for j in 1:4)
        @test abs(q5.a[2] + q5.a[3] - a[2]) < 0.05                   # together the slow pair is the slow component
        @test q5.resid_db < -40
    end

    @testset "partial_refit keeps a fast ring in its band out of the partial (D3′ bounds)" begin
        n = 48000; t0 = 100.0; L = 100.0
        f, b, σp, σs = 110.13, 0.31, 6.0, 0.9
        ring(m) = 0.4 * exp(-400m / fs) * cos(2π * 113.0 * m / fs)      # T60 17 ms, 3 Hz above the partial
        x = [let m = t - t0
            m < 0 ? 0.0 : hann_rise(m / L) * (real(0.5cis(0.3) * exp(complex(-σp, 2π * f) * m / fs) +
                0.3cis(-1.2) * exp(complex(-σs, 2π * f) * m / fs) + 0.1cis(2.0) * exp(complex(-σs, 2π * (f + b)) * m / fs)) + ring(m))
        end for t in 1:n]
        _, fits = partial_refit(x, fs, t0, L, [PartialStart(f, b, σp, σs)]; halfwidth = 55.0)
        q = only(fits)
        @test q.σp <= 3σp + 0.5 && q.σs <= 3σs + 0.2
        @test abs(q.f - f) <= 0.5
    end

    @testset "partial_refit keeps the frequency inside its fitted bins" begin
        # a strong tone 25 Hz below a weak start, with 10 cents (≈ 25 Hz at 4.25 kHz) wider than the
        # bins (±13.75 Hz): the fit must not move onto the tone and fit its leakage with a huge amplitude
        n = 96000; t0 = 100.0; L = 100.0
        x = [let m = t - t0
            m < 0 ? 0.0 : hann_rise(m / L) * (0.5 * exp(-2m / fs) * cos(2π * 4224.0 * m / fs) +
                                              1e-3 * exp(-3m / fs) * cos(2π * 4249.0 * m / fs))
        end for t in 1:n]
        y, fits = partial_refit(x, fs, t0, L, [PartialStart(4249.0, 0.0, 5.5, 2.9)]; halfwidth = 13.75)
        q = only(fits)
        @test abs(q.f - 4249.0) <= 13.75 / 2
        @test span_db(x .- y, 1:n) <= span_db(x, 1:n) + 0.1            # the residual is not louder
    end

    @testset "masked_band_levels sees the noise between the partials" begin
        n = 96000
        noise = 1e-3 .* randn(Xoshiro(3), n)
        freqs = 110.0 .* (1:40)
        x = noise .+ sum(sin.(2π * f .* (0:n-1) ./ fs) for f in freqs)
        c = third_octaves(300.0, 4000.0)                            # every band holds a partial
        m = masked_band_levels(x, fs, 1:n, c, freqs; halfwidth = 3.0)
        b = band_levels(noise, fs, 1:n, c)
        @test all(abs.(m .- b) .< 1.5)                               # the partials are gone
        @test all(band_levels(x, fs, 1:n, c) .- b .> 30)             # unmasked they are not
        @test all(isnan, masked_band_levels(x, fs, 1:n, [125.0], freqs; halfwidth = 30.0))
    end

    @testset "band_envelopes and envelope_error" begin
        n = 9600
        x = [t > 4800 ? sin(2π * 1000 * t / fs) : 0.0 for t in 1:n]
        c = third_octaves(100.0, 8000.0)
        E = band_envelopes(x, fs, 1, 20, c; hop = 480, win = 960)
        k = findfirst(==(1000.0), c)
        @test E[k, 15] > 1e6 * E[k, 5] + 1e-30
        @test argmax(replace(E[:, 15], NaN => 0.0)) == k
        @test envelope_error(E, E) == 0
        @test envelope_error(E, 4 .* E) ≈ 10log10(4)
        F = copy(E); F[k, :] .*= 4                                  # only the loud band off
        @test envelope_error(E, F; weighted = false) < envelope_error(E, F)
        @test envelope_error(E, zeros(size(E)); range_db = 50) <= 50          # an empty model costs at most the range
    end

    @testset "band_coherence: one source vs unrelated noise" begin
        n = 48000
        a = randn(Xoshiro(7), n)
        b = frac_shift([0.6a[t] + 0.3(t > 1 ? a[t-1] : 0.0) for t in 1:n], 5.3)[1:n]   # filtered, delayed
        c = third_octaves(200.0, 8000.0)
        coh, d = band_coherence(a, b, fs, 1001:n-1000, c; maxlag = 20)
        @test abs(d + 5.63) < 0.2                                    # b advanced by its delay (5.3 + the filter's 0.33)
        @test all(coh .> 0.95)
        coh2, _ = band_coherence(a, randn(Xoshiro(8), n), fs, 1001:n-1000, c; maxlag = 20)
        @test all(coh2 .< 0.2)
        # a sinusoid common to both dominates a band; left out, the bands are the noises' again
        u = randn(Xoshiro(9), n); v = randn(Xoshiro(10), n)
        tone = [10sin(2π * 1000.3 * t / fs) for t in 1:n]
        coh3, _ = band_coherence(u .+ tone, v .+ tone, fs, 1001:n-1000, [1000.0]; maxlag = 20)
        coh4, _ = band_coherence(u .+ tone, v .+ tone, fs, 1001:n-1000, [1000.0]; maxlag = 20, freqs = [1000.3], halfwidth = 5.0)
        @test only(coh3) > 0.9 && only(coh4) < 0.2
    end

    @testset "hann_pulse, resonator_bank, smooth_with_offsets" begin
        p = hann_pulse(48.3)
        @test length(p) == 49 && sum(p) ≈ 1 && p ≈ reverse(p)
        h = resonator_bank([440.0, 1000.0], [5.0, 20.0], [1.0, 0.5], [0.3, -1.0], 1000, fs)
        @test h[11] ≈ cos(2π * 440 * 10 / fs + 0.3) * exp(-5 * 10 / fs) + 0.5cos(2π * 1000 * 10 / fs - 1.0) * exp(-20 * 10 / fs)
        @test resonator_bank([440.0], [5.0], [1.0], [0.0], 1000, fs; drive = [0.0, 1.0])[2:end] ≈
              resonator_bank([440.0], [5.0], [1.0], [0.0], 999, fs)
        x = collect(range(0, 10; length = 200)); grp = repeat(1:4, 50)
        y = 2 .- 0.5 .* x .+ [0.0, 3.0, -1.0, 7.0][grp]
        s, o = smooth_with_offsets(x, y, grp, collect(0.0:2.0:10.0))
        @test o ≈ [0.0, 3.0, -1.0, 7.0] atol = 1e-8
        @test s ≈ 2 .- 0.5 .* (0.0:2.0:10.0) atol = 1e-8
    end

    @testset "masked_band_envelopes: the noise between the partials" begin
        n = 48000
        noise = 0.01 .* randn(Xoshiro(3), n)
        s = [0.02sin(2π * 1000 * t / fs) for t in 0:n-1] .+ noise
        c = third_octaves(500.0, 2000.0)
        E = masked_band_envelopes(s, fs, 24000, 3, c, [1000.0]; hop = 480, win = 2048, halfwidth = 75.0)    # past the Hann leakage
        En = band_envelopes(noise, fs, 24000, 3, c; hop = 480, win = 2048)
        # the tone is gone, the noise kept (to the scatter of a few bins per band)
        @test all(abs.(10log10.(sum(E; dims = 2) ./ sum(En; dims = 2))) .< 3)
        Ef = band_envelopes(s, fs, 24000, 3, c; hop = 480, win = 2048)
        @test maximum(10log10.(Ef ./ En)) > 15
        # a band the partials fill entirely: its full energy
        E2 = masked_band_envelopes(s, fs, 24000, 1, [1000.0], 900.0:10.0:1100.0; hop = 480, win = 2048, halfwidth = 50.0)
        @test E2[1, 1] ≈ band_envelopes(s, fs, 24000, 1, [1000.0]; hop = 480, win = 2048)[1, 1]
    end

    @testset "partial_share" begin
        s = [sin(2π * 440 * t / fs) + 0.01sin(2π * 1000 * t / fs) for t in 0:47999]
        @test partial_share(s, fs, 1:48000, [440.0]; halfwidth = 3.0) > 0.999
        @test partial_share(s, fs, 1:48000, [1000.0]; halfwidth = 3.0) < 1e-3
    end

    @testset "span_levels and band_levels" begin
        x = vcat(zeros(100), ones(4800), 0.1 .* ones(4800))
        l = span_levels(x, fs, 101, ((0.0, 0.1), (0.1, 0.2), (0.2, 0.3)))
        @test l[1] ≈ 10log10(4800)
        @test l[2] ≈ 10log10(48)
        @test isnan(l[3])
        c = third_octaves()
        @test all(25 .<= c .<= 16000) && any(x -> isapprox(x, 1000.0), c)
        s = [sin(2π * 1000 * t / fs) for t in 0:9599]
        b = band_levels(s, fs, 1:9600, c)
        @test c[argmax(b)] ≈ 1000.0
        @test maximum(b) - partialsort(b, 2; rev = true) > 30         # the energy is in one band
    end
end
