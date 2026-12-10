# Spec-driven tests of T-022's `InstrumentsTraining.EvalProtocol` (and the
# NoteAnalysis / PerformanceError / Wav modules it builds on), written from the
# specification before the implementation exists: this file has not been run against a
# passing implementation.
#
# `Statistics` is deliberately not a dependency of this project, so means are written
# as `sum(x) / length(x)` and medians come from `NoteAnalysis.median`.
using Test
using Random
using LinearAlgebra
using FFTW
using InstrumentsTraining.EvalProtocol
using InstrumentsTraining.NoteAnalysis
using InstrumentsTraining.PerformanceError
using InstrumentsTraining.Wav

mean_of(x) = sum(x) / length(x)
rms(x) = sqrt(sum(abs2, x) / length(x))

function sine(f, fs, dur; amp = 1.0)
    n = round(Int, dur * fs)
    return [amp * sin(2π * f * (t - 1) / fs) for t in 1:n]
end

stereo(x) = hcat(x, x)                       # N×2 matrix, identical channels

# Deterministic additive note: partial k at k*f0*sqrt(1+B*k^2), decaying as exp(-σ_k t).
function synth_note(f0, B, sigmas, amps, dur, fs)
    n = round(Int, dur * fs)
    t = [(i - 1) / fs for i in 1:n]
    x = zeros(n)
    for k in eachindex(sigmas, amps)
        fk = k * f0 * sqrt(1 + B * k^2)
        x .+= amps[k] .* exp.(-sigmas[k] .* t) .* sin.(2π * fk .* t)
    end
    return x
end

# Hann-windowed FFT peak near f_guess with parabolic interpolation, in Hz.
function peak_freq_near(x, fs, f_guess)
    n = length(x)
    w = 0.5 .- 0.5 .* cos.(2π .* (0:n-1) ./ (n - 1))
    mag = abs.(fft(x .* w))
    df = fs / n
    bin = max(2, round(Int, f_guess / df))
    lo = max(2, bin - 4)
    hi = min(div(n, 2), bin + 4)
    k = lo - 1 + argmax(mag[lo:hi])
    a, b, c = log(mag[k-1]), log(mag[k]), log(mag[k+1])
    δ = 0.5 * (a - c) / (a - 2b + c)
    return (k - 1 + δ) * df
end

cents_between(f_meas, f_target) = 1200 * log2(f_meas / f_target)

# Tail RMS over [t0, t1] seconds of a stereo signal.
function tail_rms(x, fs, t0, t1)
    i0 = floor(Int, t0 * fs) + 1
    i1 = min(size(x, 1), round(Int, t1 * fs))
    return rms(x[i0:i1, :])
end

# Steady-state (second half) gain in dB of the K-weighting filter at frequency f.
function kw_gain_db(f, fs)
    x = sine(f, fs, 1.0)
    y = k_weight_filter(x, fs)
    n = length(x)
    return 20 * log10(rms(y[div(n, 2)+1:end, 1]) / rms(x[div(n, 2)+1:end]))
end

# Every string value anywhere inside a parsed JSON structure.
function collect_strings(x)
    x isa AbstractString && return [x]
    x isa AbstractVector && return mapreduce(collect_strings, vcat, x; init = String[])
    x isa AbstractDict && return mapreduce(v -> collect_strings(v), vcat, values(x); init = String[])
    return String[]
end

@testset "T-022 EvalProtocol spec" begin

    @testset "frozen Salamander split constants" begin
        @test SALAMANDER_VALID_KEYS == collect(21:3:105)
        @test length(SALAMANDER_VALID_KEYS) == 29
        @test !(108 in SALAMANDER_VALID_KEYS)
        @test SALAMANDER_HELD_OUT_LAYERS == [3, 6, 10, 14]
        @test SALAMANDER_FITTED_LAYERS == [1, 2, 4, 8, 12, 16]
        @test isempty(intersect(SALAMANDER_HELD_OUT_LAYERS, SALAMANDER_FITTED_LAYERS))
        @test SALAMANDER_HELD_OUT_KEYS == [30, 51, 60, 69, 78]
        @test all(k -> k in SALAMANDER_VALID_KEYS, SALAMANDER_HELD_OUT_KEYS)
        @test REGISTERS == [("A0-B1", 21, 35), ("C2-F#3", 36, 54),
                             ("A3-F#5", 57, 78), ("G5-C8", 79, 108)]
    end

    @testset "register_of" begin
        @test register_of(21) == "A0-B1"
        @test register_of(35) == "A0-B1"
        @test register_of(36) == "C2-F#3"
        @test register_of(54) == "C2-F#3"
        @test register_of(57) == "A3-F#5"
        @test register_of(78) == "A3-F#5"
        @test register_of(79) == "G5-C8"
        @test register_of(108) == "G5-C8"
        @test_throws ArgumentError register_of(20)
        @test_throws ArgumentError register_of(109)
    end

    @testset "mrstft_distance" begin
        fs = 48000
        x = sine(1000.0, fs, 1.0; amp = 0.5)

        m = mrstft_distance(x, copy(x), fs)
        @test Set(keys(m)) >= Set((:raw_db, :aligned_db, :gain_db, :per_window))
        @test m.raw_db ≈ 0.0 atol = 1e-9
        @test m.aligned_db ≈ 0.0 atol = 1e-9
        @test m.gain_db ≈ 0.0 atol = 1e-9
        @test length(m.per_window) == 3           # default windows (512, 2048, 8192)
        @test all(p -> Set(keys(p)) >= Set((:win, :raw_db, :aligned_db)), m.per_window)

        xs = stereo(x)
        ms = mrstft_distance(xs, copy(xs), fs)
        @test ms.raw_db ≈ 0.0 atol = 1e-9
        @test ms.aligned_db ≈ 0.0 atol = 1e-9
        @test ms.gain_db ≈ 0.0 atol = 1e-9

        # +6 dB level scaling: raw sees it, alignment removes it, gain reports it.
        est6 = x .* 10^(6 / 20)
        m6 = mrstft_distance(x, est6, fs)
        @test abs(m6.raw_db - 6.0) < 0.2
        @test m6.aligned_db < 1e-6
        @test abs(m6.gain_db - (-6.0)) < 0.05

        # Positive scaling invariance of aligned_db, gain_db shifts by -20*log10(c).
        est0 = x .+ 0.1 .* sine(1500.0, fs, 1.0)
        m0 = mrstft_distance(x, est0, fs)
        for c in (0.03, 17.0)
            mc = mrstft_distance(x, est0 .* c, fs)
            @test abs(mc.aligned_db - m0.aligned_db) < 1e-6
            @test abs(mc.gain_db - (m0.gain_db - 20 * log10(c))) < 1e-6
        end

        # Spectral perturbation: positive aligned_db, strictly growing with the perturbation.
        ref = sine(440.0, fs, 1.0) .+ 0.5 .* sine(880.0, fs, 1.0) .+ 0.25 .* sine(1320.0, fs, 1.0)
        est_weak = sine(440.0, fs, 1.0) .+ 0.5 .* sine(880.0, fs, 1.0) .+ 0.25 .* 0.5 .* sine(1320.0, fs, 1.0)
        est_weaker = sine(440.0, fs, 1.0) .+ 0.5 .* sine(880.0, fs, 1.0) .+ 0.25 .* 0.1 .* sine(1320.0, fs, 1.0)
        mw = mrstft_distance(ref, est_weak, fs)
        mww = mrstft_distance(ref, est_weaker, fs)
        @test mw.aligned_db > 0.0
        @test mww.aligned_db > mw.aligned_db

        # Silent reference: no throw, no Inf.
        mz = mrstft_distance(zeros(4800), zeros(4800), fs)
        @test !isinf(mz.raw_db) && !isinf(mz.aligned_db) && !isinf(mz.gain_db)

        # Invalid inputs.
        @test_throws ArgumentError mrstft_distance(x, stereo(x), fs)      # channel mismatch
        @test_throws ArgumentError mrstft_distance(x, copy(x), 0)         # fs <= 0
        @test_throws ArgumentError mrstft_distance(x, copy(x), -48000)
        @test_throws ArgumentError mrstft_distance(x, copy(x), fs; overlap = -0.1)
        @test_throws ArgumentError mrstft_distance(x, copy(x), fs; overlap = 1.0)
        @test_throws ArgumentError mrstft_distance(x, copy(x), fs; range_db = 0.0)
        @test_throws ArgumentError mrstft_distance(x, copy(x), fs; range_db = -60.0)
        @test_throws ArgumentError mrstft_distance(zeros(100), zeros(100), fs)  # < minimum(windows)
    end

    @testset "partial_metrics" begin
        fs = 48000
        midi = 60
        f0 = 261.6256
        B = 3e-4
        dur = 2.5
        sigmas = [0.7 + 0.1 * n for n in 1:8]
        amps = [1.0 / n for n in 1:8]
        ref = synth_note(f0, B, sigmas, amps, dur, fs)
        refs = stereo(ref)

        fields = (:freq_mae_cents, :freq_median_cents, :n_freq,
                  :early_decay_rel_err, :early_decay_mae_inv_s, :n_early,
                  :mid_decay_rel_err, :mid_decay_mae_inv_s, :n_mid,
                  :env_0_03_db, :env_03_2_db, :per_partial)
        pm = partial_metrics(refs, copy(refs), fs, midi)
        @test Set(keys(pm)) >= Set(fields)
        @test pm.n_freq >= 6
        @test pm.freq_mae_cents < 0.2
        @test pm.early_decay_mae_inv_s < 0.05
        @test pm.mid_decay_mae_inv_s < 0.05
        @test pm.env_0_03_db < 0.1
        @test pm.env_03_2_db < 0.1

        # +15 cents detune is measured as ≈ +15 cents.
        f_est = f0 * 2^(15 / 1200)
        est = stereo(synth_note(f_est, B, sigmas, amps, dur, fs))
        pmd = partial_metrics(refs, est, fs, midi)
        @test abs(pmd.freq_mae_cents - 15.0) < 1.0
        @test abs(pmd.freq_median_cents - 15.0) < 1.0

        # 2× faster decay: absolute error ≈ σ_ref, relative error ≈ 1.0.
        sig_ref = fill(0.8, 8)
        sig_est = fill(1.6, 8)
        ref2 = stereo(synth_note(f0, B, sig_ref, amps, dur, fs))
        est2 = stereo(synth_note(f0, B, sig_est, amps, dur, fs))
        pmf = partial_metrics(ref2, est2, fs, midi)
        @test pmf.n_early >= 4
        @test abs(pmf.early_decay_mae_inv_s - 0.8) < 0.15
        @test abs(pmf.early_decay_rel_err - 1.0) < 0.2
        @test abs(pmf.mid_decay_mae_inv_s - 0.8) < 0.15
        @test abs(pmf.mid_decay_rel_err - 1.0) < 0.2

        # Mono Vector input works too.
        pmm = partial_metrics(ref, copy(ref), fs, midi)
        @test pmm.n_freq >= 6
        @test pmm.freq_mae_cents < 0.2
    end

    @testset "spectral_centroid" begin
        fs = 48000
        @test abs(spectral_centroid(sine(1000.0, fs, 1.0), fs) - 1000.0) < 5.0
        mix = sine(400.0, fs, 1.0) .+ sine(1600.0, fs, 1.0)
        @test abs(spectral_centroid(mix, fs) - 800.0) < 10.0     # geometric mean
        @test isnan(spectral_centroid(zeros(4800), fs))
        x = sine(1000.0, fs, 0.5)
        @test_throws ArgumentError spectral_centroid(x, 0)
        @test_throws ArgumentError spectral_centroid(x, -1)
        @test_throws ArgumentError spectral_centroid(x, fs; win_s = 0.0)
        @test_throws ArgumentError spectral_centroid(x, fs; fmin = 0.0)
        @test_throws ArgumentError spectral_centroid(x, fs; fmin = 100.0, fmax = 100.0)
        @test_throws ArgumentError spectral_centroid(x, fs; fmin = 200.0, fmax = 100.0)
    end

    @testset "centroid_velocity_metrics" begin
        vels = [90, 30, 120, 60]                  # deliberately unsorted
        ref_c = [700.0, 400.0, 900.0, 500.0]      # matching vels order
        m = centroid_velocity_metrics(vels, ref_c, copy(ref_c))
        @test Set(keys(m)) >= Set((:mae_cents, :mae_hz, :bias_cents,
                                  :ref_monotonicity, :est_monotonicity, :spearman_r))
        @test m.mae_cents ≈ 0.0 atol = 1e-9
        @test m.mae_hz ≈ 0.0 atol = 1e-9
        @test m.spearman_r ≈ 1.0 atol = 1e-9

        m2 = centroid_velocity_metrics(vels, ref_c, 2 .* ref_c)
        @test m2.mae_cents ≈ 1200.0 atol = 1e-6
        @test m2.bias_cents ≈ 1200.0 atol = 1e-6

        inc = centroid_velocity_metrics([30, 60, 90], [1.0, 2.0, 3.0], [2.0, 4.0, 6.0])
        @test inc.est_monotonicity == 1.0
        @test inc.ref_monotonicity == 1.0
        dec = centroid_velocity_metrics([30, 60, 90], [1.0, 2.0, 3.0], [6.0, 4.0, 2.0])
        @test dec.est_monotonicity == 0.0

        @test_throws ArgumentError centroid_velocity_metrics([1, 2], [1.0, 2.0, 3.0], [1.0, 2.0, 3.0])
    end

    @testset "k_weight_filter" begin
        fs = 48000
        x = sine(1000.0, fs, 1.0)
        y = k_weight_filter(x, fs)
        @test y isa Matrix{Float64}
        @test size(y) == (length(x), 1)
        ys = k_weight_filter(stereo(x), fs)
        @test size(ys, 2) == 2
        @test_throws ArgumentError k_weight_filter(x, 0)
        @test_throws ArgumentError k_weight_filter(x, -44100)

        g1k = kw_gain_db(1000.0, fs)
        g4k = kw_gain_db(4000.0, fs)
        g20 = kw_gain_db(20.0, fs)
        # BS.1770-4 Annex 1 Tables 1–2, evaluated at 1 kHz.
        z = cis(-2π * 1000 / fs)
        shelf = (1.53512485958697 - 2.69169618940638z + 1.19839281085285z^2) /
                (1 - 1.69065929318241z + 0.73248077421585z^2)
        rlb = (1 - 2z + z^2) / (1 - 1.99004745483398z + 0.99007225036621z^2)
        @test g1k ≈ 20log10(abs(shelf * rlb)) atol = 1e-6
        @test 3.0 <= g4k <= 4.5
        @test g20 < -5.0
        for fs2 in (44100, 96000)
            @test abs(kw_gain_db(1000.0, fs2) - g1k) <= 0.5
            @test abs(kw_gain_db(4000.0, fs2) - g4k) <= 0.5
        end
    end

    @testset "integrated_loudness_lufs" begin
        fs = 48000
        @test integrated_loudness_lufs(zeros(4800), fs) == -Inf
        x = sine(1000.0, fs, 1.0; amp = 0.5)
        l1 = integrated_loudness_lufs(x, fs)
        l2 = integrated_loudness_lufs(2 .* x, fs)
        @test abs((l2 - l1) - 6.0206) < 0.05
        # The -0.691 LKFS offset cancels K gain near 997 Hz (Annex 1 Note 1).
        @test abs(l1 - 20log10(0.5 / sqrt(2))) < 0.02
        short = integrated_loudness_lufs(sine(1000.0, fs, 0.15; amp = 0.5), fs)
        @test isfinite(short)
    end

    @testset "match_loudness" begin
        fs = 48000
        @test_throws ArgumentError match_loudness(Matrix{Float64}[], fs)
        clips = [stereo(sine(1000.0, fs, 1.0; amp = a)) for a in (0.02, 0.2, 0.8)]
        r = match_loudness(clips, fs)
        @test Set(keys(r)) >= Set((:clips, :gains_db, :achieved_lufs, :headroom_shift_db))
        @test length(r.clips) == 3
        @test length(r.gains_db) == 3
        @test all(abs.(r.achieved_lufs .- (-23.0)) .< 0.05)
        @test all(abs(r.achieved_lufs[i] - r.achieved_lufs[j]) < 0.05 for i in 1:3, j in 1:3)
        @test r.headroom_shift_db == 0.0

        # High-crest clip next to a normal one: headroom shift engages, peaks respect the
        # ceiling, and the clips stay loudness-matched to each other.
        spike = stereo(sine(1000.0, fs, 1.0; amp = 0.05))
        spike[1, 1] = 1.0                        # sharp 1-sample spike
        normal = stereo(sine(1000.0, fs, 1.0; amp = 0.3))
        r2 = match_loudness([spike, normal], fs)
        @test r2.headroom_shift_db < 0
        ceiling = 10^(-1.0 / 20) + 1e-6
        for c in r2.clips
            @test maximum(abs, c) <= ceiling
        end
        @test abs(r2.achieved_lufs[1] - r2.achieved_lufs[2]) <= 0.05
    end

    @testset "harmonic_anchor_note" begin
        fs = 48000
        a = harmonic_anchor_note(60, 80, 1.0, fs)
        @test a isa Matrix{Float64}
        @test size(a) == (round(Int, 1.0 * fs), 2)
        @test all(isfinite, a)

        # Strictly harmonic (B = 0): partials land within 5 cents of n*f0.
        f0 = NoteAnalysis.et_frequency(60)
        for n in 1:6
            f_meas = peak_freq_near(a[:, 1], fs, n * f0)
            @test abs(cents_between(f_meas, n * f0)) < 5.0
        end

        # Higher velocity → strictly higher RMS.
        @test rms(harmonic_anchor_note(60, 120, 1.0, fs)) > rms(harmonic_anchor_note(60, 30, 1.0, fs))

        # release_s damps the tail of a damped note (C4) but not of a high undamped one.
        held = harmonic_anchor_note(60, 80, 1.0, fs)
        rel = harmonic_anchor_note(60, 80, 1.0, fs; release_s = 0.2)
        @test tail_rms(rel, fs, 0.5, 1.0) < tail_rms(held, fs, 0.5, 1.0)
        held96 = harmonic_anchor_note(96, 80, 1.0, fs)
        rel96 = harmonic_anchor_note(96, 80, 1.0, fs; release_s = 0.2)
        @test tail_rms(rel96, fs, 0.5, 1.0) >= 0.9 * tail_rms(held96, fs, 0.5, 1.0)
    end

    @testset "harmonic_anchor_midi" begin
        fs = 48000
        empty = harmonic_anchor_midi(PerformanceError.PerfEvent[], 0.5, fs)
        @test size(empty) == (round(Int, 0.5 * fs), 2)
        @test all(==(0.0), empty)

        on_off = [PerformanceError.PerfEvent(0.0, :on, 60, 0.8),
                  PerformanceError.PerfEvent(0.5, :off, 60, 0.0)]
        with_sustain = [PerformanceError.PerfEvent(0.0, :on, 60, 0.8),
                        PerformanceError.PerfEvent(0.5, :off, 60, 0.0),
                        PerformanceError.PerfEvent(0.0, :sustain, -1, 1.0)]
        plain = harmonic_anchor_midi(on_off, 1.0, fs)
        sustained = harmonic_anchor_midi(with_sustain, 1.0, fs)
        @test tail_rms(sustained, fs, 0.8, 1.0) > tail_rms(plain, fs, 0.8, 1.0)
    end

    @testset "json_encode / json_parse" begin
        obj = Dict{String,Any}(
            "name" => "a\"b\\c\nd\teé",
            "list" => Any[1, -2, 3.5, -1.25e-4, 0.0, true, false, nothing],
            "nested" => Dict{String,Any}("x" => [1, 2, 3],
                                         "y" => Dict{String,Any}("z" => "café")),
        )
        back = json_parse(json_encode(obj))
        @test back == obj
        @test json_parse(json_encode(nothing)) === nothing
        @test json_parse(json_encode(true)) === true
        @test json_parse(json_encode(-1.25e-4)) ≈ -1.25e-4
        for bad in ("", "{bad", "[1,2", "tru", "{} 1")
            @test_throws ArgumentError json_parse(bad)
        end
    end

    @testset "build_blind_pack" begin
        systems = ["sys_measured_secret", "sys_physical_secret", "reference", "anchor"]
        mktempdir() do dir1
            mktempdir() do dir2
                build_blind_pack(dir1, systems; run_id = "run-1", abx_trials = 6,
                                 mushra_trials = 3, seed = 42)
                build_blind_pack(dir2, systems; run_id = "run-1", abx_trials = 6,
                                 mushra_trials = 3, seed = 42)
                # Deterministic: byte-identical outputs for the same seed.
                @test read(joinpath(dir1, "manifest.json")) == read(joinpath(dir2, "manifest.json"))
                @test read(joinpath(dir1, "answer_key.json")) == read(joinpath(dir2, "answer_key.json"))

                manifest_text = read(joinpath(dir1, "manifest.json"), String)
                # The public manifest leaks no ground-truth system name.
                for secret in ("measured-modal", "physical", "reference", "anchor",
                               "sys_measured_secret", "sys_physical_secret")
                    @test !occursin(secret, manifest_text)
                end

                manifest = json_parse(manifest_text)
                key = json_parse(read(joinpath(dir1, "answer_key.json"), String))
                # The answer key maps each item's blinded labels bijectively.
                @test Set(keys(key["mushra"])) == Set(b["id"] for b in manifest["mushra"])
                for b in manifest["mushra"]
                    mapping = key["mushra"][b["id"]]["systems"]
                    labels = unique(filter(s -> haskey(mapping, s), collect_strings(b)))
                    @test sort(labels) == sort(collect(keys(mapping)))
                    @test sort(collect(values(mapping))) == sort(systems)
                end
                @test Set(keys(key["abx"])) == Set(t["id"] for t in manifest["abx"])
                for t in manifest["abx"]
                    # No public aliases identify which stimulus X matches.
                    @test length(Set(t[k] for k in ("a", "b", "x"))) == 3
                    @test !haskey(t, "choice")
                end
            end
        end
    end

    @testset "binomial_p_value" begin
        @test binomial_p_value(0, 16) ≈ 1.0
        @test binomial_p_value(16, 16) ≈ 2.0^-16
        @test binomial_p_value(12, 16) ≈ 0.0384063720703125
        @test binomial_p_value(8, 16) ≈ 0.5981903076171875
        @test_throws ArgumentError binomial_p_value(-1, 16)
        @test_throws ArgumentError binomial_p_value(17, 16)
        @test_throws ArgumentError binomial_p_value(0, -1)
        @test_throws ArgumentError binomial_p_value(0, 16; p0 = 0.0)
        @test_throws ArgumentError binomial_p_value(0, 16; p0 = 1.0)
    end

    @testset "clopper_pearson_ci" begin
        r0 = clopper_pearson_ci(0, 16)
        @test r0.lo == 0.0
        @test r0.hi ≈ 1 - 0.025^(1 / 16)
        rn = clopper_pearson_ci(16, 16)
        @test rn.hi == 1.0
        @test rn.lo ≈ 0.025^(1 / 16)
        r8 = clopper_pearson_ci(8, 16)
        @test abs(r8.lo + r8.hi - 1.0) < 1e-6
        @test abs(r8.lo - 0.2465) < 0.002
        @test abs(r8.hi - 0.7535) < 0.002
        @test_throws ArgumentError clopper_pearson_ci(-1, 16)
        @test_throws ArgumentError clopper_pearson_ci(17, 16)
        @test_throws ArgumentError clopper_pearson_ci(0, -1)
        @test_throws ArgumentError clopper_pearson_ci(0, 16; alpha = 0.0)
        @test_throws ArgumentError clopper_pearson_ci(0, 16; alpha = 1.0)
    end

    @testset "wilcoxon_signed_rank" begin
        r = wilcoxon_signed_rank([1.0, 2.0, 3.0], [1.0, 2.0, 3.0])
        @test r.n_nonzero == 0
        @test r.p_value == 1.0
        @test r.median_diff == 0.0

        x = collect(1.0:10.0)
        y = x .- 1.0                            # all differences strictly positive
        rp = wilcoxon_signed_rank(x, y)
        @test abs(rp.p_value - 2 / 1024) < 1e-9
        @test rp.median_diff > 0

        # Ties and a larger sample (n = 25): still a finite, valid p-value.
        xt = [collect(1.0:24.0); 5.0]           # one tied difference
        rt = wilcoxon_signed_rank(xt, zeros(25))
        @test isfinite(rt.p_value)
        @test 0 < rt.p_value <= 1

        @test_throws ArgumentError wilcoxon_signed_rank([1.0, 2.0], [1.0])
    end

    @testset "score_abx / score_mushra / render_report_markdown" begin
        fs = 48000
        mktempdir() do dir
            systems = ["sys_measured_secret", "sys_physical_secret", "reference", "anchor"]
            build_blind_pack(dir, systems; run_id = "run-e2e", abx_trials = 8,
                             mushra_trials = 2, seed = 7)
            manifest = json_parse(read(joinpath(dir, "manifest.json"), String))
            key = json_parse(read(joinpath(dir, "answer_key.json"), String))
            correct_choice(t) = key["abx"][t["id"]]["choice"]
            ref_label(id) = only(k for (k, v) in key["mushra"][id]["systems"] if v == "reference")

            # Manifest shape assumed from the spec: abx trials carry id/register/a/b/x
            # labels; mushra blocks carry id and a clip label list.
            trials = manifest["abx"]
            @test length(trials) == 8

            # All-correct listener: every trial a hit, per register and overall.
            correct = [(listener = "L1", trial = t["id"],
                        choice = correct_choice(t)) for t in trials]
            abx = score_abx(dir, correct)
            @test abx.total_trials == length(trials)
            @test abx.total_hits == length(trials)
            expected = Dict{String,Int}()
            for t in trials
                expected[t["register"]] = get(expected, t["register"], 0) + 1
            end
            @test Set(keys(abx.per_register)) == Set(keys(expected))
            for (reg, n) in expected
                @test abx.per_register[reg].hits == n
                @test abx.per_register[reg].trials == n
            end

            # All-wrong listener: zero hits.
            wrong = [(listener = "L1", trial = t["id"],
                      choice = (correct_choice(t) == "a" ? "b" : "a")) for t in trials]
            abxw = score_abx(dir, wrong)
            @test abxw.total_hits == 0
            @test abxw.total_trials == length(trials)

            # MUSHRA: one block rated with the hidden reference at 75 (< 90) triggers the
            # hidden-reference warning; rating it 100 does not.
            blocks = manifest["mushra"]
            @test length(blocks) == 2
            function mushra_responses(ref_score)
                return [(listener = "L1", block = b["id"],
                         ratings = Dict(l => (l == ref_label(b["id"]) ? ref_score : 80.0)
                                           for l in b["clips"])) for b in blocks]
            end
            mush = score_mushra(dir, mushra_responses(75.0))
            @test any(w -> occursin("reference", lowercase(w)) || occursin("hidden", lowercase(w)),
                      mush.warnings)
            mush_ok = score_mushra(dir, mushra_responses(100.0))
            @test !any(w -> occursin("reference", lowercase(w)) || occursin("hidden", lowercase(w)),
                       mush_ok.warnings)

            # Per-block medians / means / CIs with a single listener equal that listener's
            # ratings, and pairwise Wilcoxon entries are present and valid.
            for (i, b) in enumerate(mush.blocks)
                for l in blocks[i]["clips"]
                    expected_score = (l == ref_label(b.id) ? 75.0 : 80.0)
                    @test b.medians[l] == expected_score
                    @test b.means[l] == expected_score
                    @test b.cis[l].lo <= expected_score <= b.cis[l].hi
                end
            end
            @test !isempty(mush.pairwise)
            @test all(p -> 0 < p.p_value <= 1, mush.pairwise)

            # Markdown report: YAML front matter with a title, ABX and MUSHRA tables.
            md = render_report_markdown(dir, abx, mush)
            @test md isa AbstractString
            @test startswith(md, "---")
            @test occursin("title:", md)
            @test occursin("ABX", md)
            @test occursin("MUSHRA", md)
            @test occursin("|", md)               # markdown table rows
        end
    end

    @testset "review regression tests (D1 silent ref, D2 non-finite audio)" begin
        fs = 48000
        tone = [0.2 * sin(2π * 440.0 * (i - 1) / fs) for i in 1:9000]
        silence = zeros(9000)

        # D1: silent reference against a non-zero estimate must not report 0.0 dB error;
        # silent reference against silent estimate still reports 0.0.
        r_loud = mrstft_distance(silence, tone, fs)
        @test isnan(r_loud.raw_db)
        @test isnan(r_loud.aligned_db)
        r_both = mrstft_distance(silence, silence, fs)
        @test r_both.raw_db == 0.0
        @test r_both.aligned_db == 0.0

        # D2: non-finite audio samples must throw ArgumentError loudly instead of propagating NaN.
        bad_nan = copy(tone); bad_nan[100] = NaN
        bad_inf = copy(tone); bad_inf[100] = Inf
        @test_throws ArgumentError mrstft_distance(tone, bad_nan, fs)
        @test_throws ArgumentError mrstft_distance(bad_inf, tone, fs)
        @test_throws ArgumentError partial_metrics(tone, bad_nan, fs, 60)
        @test_throws ArgumentError spectral_centroid(bad_nan, fs)
        @test_throws ArgumentError k_weight_filter(bad_nan, fs)
        @test_throws ArgumentError integrated_loudness_lufs(bad_inf, fs)
    end

end
