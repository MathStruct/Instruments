# Tests of the T-007 code (InstrumentsTraining.Piano.ReferencePiano): parameter expansion, the event
# renderer against the closed form, re-strikes, dampers, pedal, and the model-file export.
using InstrumentsTraining.Piano.ReferencePiano
using InstrumentsTraining.Piano.PianoModelFile: write_piano_model, validate_piano_model
using InstrumentsTraining.Piano.ReferencePiano: Curves, rates, f0_of, B_of, loglaws, logdevs, PianoTables,
    BELOW_FIRST_TILT_KNOTS, BELOW_FIRST_TILT_DB_PER_OCTAVE_PER_VELOCITY, BELOW_FIRST_TILT_PIVOT_OCTAVES, below_first_tilt
using InstrumentsTraining.Piano.KeyboardFit: KeyboardFit, JointConfig, joint_index, render_joint_closed!
using Random: Xoshiro

seg(c...) = [Dict("lo" => 0.0, "hi" => 45.0, "coeffs" => collect(c)), Dict("lo" => 45.0, "hi" => 128.0, "coeffs" => collect(c))]
function test_curves()
    tuning = Dict("cents_et" => Dict("segments" => seg(2.0, 1.0)), "log10_B" => Dict("segments" => seg(-3.6, 0.3)))
    laws = Dict("log_alpha_s" => Dict("segments" => seg(-1.5, 0.1)), "log_beta_s" => Dict("segments" => seg(-17.0)),
                "log_alpha_d" => Dict("segments" => seg(0.5, 0.2)), "log_beta_d" => Dict("segments" => seg(-15.0)),
                "dev_slow" => Dict("segments" => [seg(0.1 * (-1)^n, 0.05) for n in 1:8]),
                "dev_prompt" => Dict("segments" => [seg(-0.05n) for n in 1:8]))
    return Curves(tuning, laws)
end

const LAYERS = [4, 8, 12, 16]
const LVEL = [40.0, 60.5, 92.5, 124.0]

# A sample whose amplitudes factor exactly: E (layer, partial, component) × G (mic), with the
# same phases at the onset in every layer; laws, deviations, f0 and B from the curves.
function synth_sample(C, key, layer, m; t_on = 0.006)
    cfg = JointConfig(48000.0, collect(1:m), 2)
    θ = zeros(KeyboardFit.nparams(cfg))
    θ[1] = 12log2(f0_of(C, key)); θ[2] = log(B_of(C, key)); θ[3:6] .= loglaws(C, key)
    for c in 1:2
        θ[joint_index(cfg, 0, :t0; ch = c)] = 1000t_on + (c - 1) * 1.5
        θ[joint_index(cfg, 0, :tau; ch = c)] = log(1e-9)
    end
    lvl = log(layer / 8)                                     # layer offset (natural log)
    for n in 1:m
        ds, dp = logdevs(C, key, n)
        θ[joint_index(cfg, n, :ds)] = ds; θ[joint_index(cfg, n, :dp)] = dp
        fb = 0.3 + 0.1n + 0.01key
        θ[joint_index(cfg, n, :fb)] = log(fb)
        fn = n * f0_of(C, key) * sqrt(1 + B_of(C, key) * n^2)
        σs = (exp(θ[3]) + exp(θ[4]) * fn^2) * exp(ds)
        σp = σs + (exp(θ[5]) + exp(θ[6]) * fn^2) * exp(dp)
        for c in 1:2
            g = c == 1 ? 0.2 : -0.2 + 0.1n                     # mic ratio
            # amplitude and phase wanted at t_on, moved back to the window start
            for (a, φ, σ, f, base, ph) in ((:ap, :phip, σp, fn, log(0.3 / n), 0.3n + c),
                                           (:as, :phis, σs, fn, log(0.1 / n), 1.1n - c),
                                           (:ab, :phib, σs, fn + fb, log(0.04 / n), 0.7n))
                θ[joint_index(cfg, n, a; ch = c)] = base + g + lvl * (1 + 0.1n) + σ * t_on
                θ[joint_index(cfg, n, φ; ch = c)] = ph - 2π * f * t_on
            end
        end
    end
    return SampleFit(key, layer, θ), cfg, θ
end

function test_tables(; keys = (57, 60, 63), m = 5)
    C = test_curves()
    samples = [synth_sample(C, k, L, m)[1] for k in keys for L in LAYERS]
    T, resid = expand(samples, C; layers = LAYERS, layer_vel = LVEL)
    return C, samples, T, resid
end

onset_sample(θ) = round(Int, ReferencePiano.onset_s(θ) * 48000)

@testset "ReferencePiano" begin
    C, samples, T, resid = test_tables()

    @testset "amplitudes at the onset" begin
        s, cfg, θ = synth_sample(C, 60, 8, 3)
        A, fb = s.A, s.fb
        @test abs(A[1, 1, 2]) ≈ 0.3 / 2 * exp(0.2)
        @test angle(A[2, 2, 1]) ≈ rem2pi(1.1 - 2, RoundNearest)
        @test fb[2] ≈ 0.3 + 0.2 + 0.6
    end

    @testset "expansion at sampled keys" begin
        @test all(abs(r[1]) < 1e-9 for r in vcat(values(resid)...))       # the synthetic samples factor exactly
        i = 60 - 20
        @test T.npart[i] == 5
        @test T.freq[i, 1, 3] ≈ 3 * f0_of(C, 60) * sqrt(1 + 9B_of(C, 60))
        @test T.freq[i, 3, 2] - T.freq[i, 1, 2] ≈ 0.3 + 0.2 + 0.6
        @test T.damped[i, 2, 1] ≈ log(1000) / DAMPED_T60
        @test !T.has_damper[90-20] && T.has_damper[89-20]
        # the reference struck at a layer's velocity is the sample itself, after the onset
        for (L, v) in zip(LAYERS, LVEL)
            _, _, θs = synth_sample(C, 60, L, 5)
            k0 = onset_sample(θs)
            y = render_events(T, [Event(k0, ON, 60, v)], 4000)
            yc = zeros(4000)
            cfg = JointConfig(48000.0, collect(1:5), 2)
            render_joint_closed!(yc, θs, cfg, 1)
            @test maximum(abs.(y[k0+2:end, 1] .- yc[k0+2:end])) < 1e-9 * maximum(abs, yc)   # the gate is 0 at t0 itself
        end
    end

    @testset "renderer = closed form (any key, velocity, rate)" begin
        for (key, vel, fs) in ((58, 70.0, 48000.0), (61, 20.0, 48000.0), (93, 110.0, 44100.0))
            k0 = 37
            y = render_events(T, [Event(k0, ON, key, vel)], 6000; fs)
            θ, cfg = joint_theta(T, C, key, vel, k0 / fs; fs)
            for c in 1:2
                yc = zeros(6000)
                render_joint_closed!(yc, θ, cfg, c)
                @test maximum(abs.(y[:, c] .- yc)) < 1e-9 * maximum(abs, yc)
            end
        end
    end

    @testset "interpolation over keys and velocities" begin
        e57, e60 = T.excite_db[:, 57-20, :, :], T.excite_db[:, 60-20, :, :]
        @test T.excite_db[:, 58-20, :, :] ≈ (2 .* e57 .+ e60) ./ 3
        @test T.out_gain[:, 59-20, :, :] ≈ T.out_gain[:, 60-20, :, :]     # responses of the nearer key
        @test T.excite_db[:, 40, 1, :] == T.excite_db[:, 40, 2, :]        # one excitation per partial
        # factor = :component: |G| per mic and component interpolated in dB, phases of the nearer key
        Tc, _ = expand(samples, C; layers = LAYERS, layer_vel = LVEL, factor = :component)
        @test abs.(Tc.out_gain[:, 59-20, :, :]) ≈ exp10.((log10.(abs.(Tc.out_gain[:, 57-20, :, :])) .+
                                                          2 .* log10.(abs.(Tc.out_gain[:, 60-20, :, :]))) ./ 3)
        @test angle.(Tc.out_gain[:, 59-20, :, :]) ≈ angle.(Tc.out_gain[:, 60-20, :, :])
        @test excitation_db(T, 60, (LVEL[2] + LVEL[3]) / 2) ≈ (T.excite_db[2, 40, :, :] .+ T.excite_db[3, 40, :, :]) ./ 2
        @test excitation_db(T, 60, 40.0) == T.excite_db[1, 40, :, :]
        @test excitation_db(T, 60, 127.0) == T.excite_db[4, 40, :, :]
        # T-035 D1: below the first layer also a tilt per octave of partial number about the pivot c,
        # its slope a curve over the keys (linear between the knots, held outside, never negative)
        let c = BELOW_FIRST_TILT_PIVOT_OCTAVES, kn = BELOW_FIRST_TILT_KNOTS, sv = BELOW_FIRST_TILT_DB_PER_OCTAVE_PER_VELOCITY
            P = size(T.excite_db, 4)
            @test below_first_tilt(kn[1] - 10) == sv[1]
            @test below_first_tilt(kn[end] + 5) == sv[end]
            @test below_first_tilt((kn[1] + kn[2]) / 2) ≈ (sv[1] + sv[2]) / 2
            @test all(>=(0), sv) && issorted(kn) && 0 <= c <= log2(P)
            for v in (0.0, 13.5, 20.0, 39.0), key in (21, 60, 72, 100)
                i = key - 20
                @test excitation_db(T, key, v) ≈ T.excite_db[1, i, :, :] .+ 0.36 * (v - 40.0) .+
                                                  below_first_tilt(key) * (v - 40.0) .* (log2.(1:P) .- c)'
            end
            @test below_first_tilt(60) > 0.2                     # the middle darkens …
            E = excitation_db(T, 60, 13.5) .- T.excite_db[1, 40, :, :]
            @test E[1, 4] ≈ E[1, 1] - 2 * below_first_tilt(60) * 26.5   # partial 4 is two octaves above 1
            @test excitation_db(T, 60, 40.0) == T.excite_db[1, 40, :, :]   # … and nothing changes at the first layer
        end
        # keys beyond the sampled ones take the nearest
        @test T.excite_db[:, 21-20, :, :] ≈ e57
    end

    @testset "frequency deviation (T-109)" begin
        D = FreqDeviation([30, 36], [[0.0, 12.0, -24.0], [0.0, 0.0]])
        @test dev_cents(nothing, 30, 2) == 0
        @test dev_cents(D, 30, 2) == 12 && dev_cents(D, 25, 2) == 12       # held below the first key
        @test dev_cents(D, 33, 2) ≈ 6 && dev_cents(D, 33, 3) ≈ -12         # linear between the keys
        @test dev_cents(D, 30, 9) == -24                                   # the last value beyond the vector
        @test dev_cents(D, 36, 2) == 0 && dev_cents(D, 37, 2) == 0         # 0 above the last key
        @test_throws ArgumentError FreqDeviation([36, 30], [[0.0], [0.0]])
        @test_throws ArgumentError FreqDeviation([30, 30], [[0.0], [0.0]])
        @test_throws ArgumentError FreqDeviation([30], [Float64[]])
        C0 = C; k = 60
        C1 = Curves(C0.tuning, C0.laws, FreqDeviation([k, k + 1], [[0.0, 100.0], [0.0]]))
        @test partial_freq(C0, k, 2) === mode_freq(f0_of(C0, k), B_of(C0, k), 2)
        @test partial_freq(C1, k, 1) === partial_freq(C0, k, 1)
        @test partial_freq(C1, k, 2) ≈ partial_freq(C0, k, 2) * exp2(1 / 12)
        T0, _ = expand(samples, C0; layers = LAYERS, layer_vel = LVEL); T1, _ = expand(samples, C1; layers = LAYERS, layer_vel = LVEL); i = k - 20
        @test T1.freq[i, 1, 2] ≈ T0.freq[i, 1, 2] * exp2(1 / 12)
        @test T1.freq[i, 3, 2] - T1.freq[i, 1, 2] ≈ T0.freq[i, 3, 2] - T0.freq[i, 1, 2]     # the beat stays
        @test T1.decay[i, 2, 2] == rates(C1, k, 2)[2] > T0.decay[i, 2, 2]  # the law at the true frequency
        @test T1.freq[i+1:end, :, :] == T0.freq[i+1:end, :, :] && T1.excite_db == T0.excite_db && T1.out_gain == T0.out_gain
        @test_throws ArgumentError joint_theta(T1, C1, k, 80, 0.0)
    end

    @testset "missing layers and partials" begin
        C2 = test_curves()
        ss = [synth_sample(C2, k, L, k == 60 && L == 4 ? 3 : 5)[1] for k in (57, 60) for L in LAYERS if !(k == 57 && L == 4)]
        T2, _ = expand(ss, C2; layers = LAYERS, layer_vel = LVEL)
        # 57 v4 = 57 v8 + (60 v4 − 60 v8) on the partials 60 v4 has
        d = T2.excite_db[1, 40, :, 1:3] .- T2.excite_db[2, 40, :, 1:3]
        @test T2.excite_db[1, 37, :, 1:3] ≈ T2.excite_db[2, 37, :, 1:3] .+ d
        # 60 v4 partials 4–5 follow v8 shifted by the mean difference on the top common partials
        @test T2.npart[40] == 5
        @test all(isfinite, T2.excite_db[1, 40, :, 4:5])
        @test all(T2.excite_db[1, 40, :, 4:5] .< T2.excite_db[2, 40, :, 4:5])
    end

    @testset "re-strike adds to the ringing state" begin
        a = render_events(T, [Event(10, ON, 60, 80.0)], 5000)
        b = render_events(T, [Event(2000, ON, 60, 50.0)], 5000)
        ab = render_events(T, [Event(10, ON, 60, 80.0), Event(2000, ON, 60, 50.0)], 5000)
        @test maximum(abs.(ab .- a .- b)) < 1e-12
    end

    @testset "dampers and pedal" begin
        fs = 48000
        n = round(Int, 0.8fs)
        rms(y, t) = sqrt(sum(abs2, y[round(Int, t * fs):round(Int, (t + 0.02) * fs), 1]) / (0.02fs))
        for key in (60, 93)
            held = render_events(T, [Event(0, ON, key, 80.0)], n)
            off = render_events(T, [Event(0, ON, key, 80.0), Event(round(Int, 0.2fs), OFF, key)], n)
            ped = render_events(T, [Event(0, PEDAL_DOWN), Event(0, ON, key, 80.0), Event(round(Int, 0.2fs), OFF, key)], n)
            @test off[1:round(Int, 0.2fs), :] == held[1:round(Int, 0.2fs), :]
            @test ped == held                                    # the pedal holds the dampers up
            if key == 60
                @test 20log10(rms(off, 0.5) / rms(held, 0.5)) < -50   # T60 0.3 s after the release
                up = render_events(T, [Event(0, PEDAL_DOWN), Event(0, ON, key, 80.0), Event(round(Int, 0.2fs), OFF, key),
                                Event(round(Int, 0.3fs), PEDAL_UP)], n)
                @test up[1:round(Int, 0.3fs), :] == held[1:round(Int, 0.3fs), :]
                @test 20log10(rms(up, 0.6) / rms(held, 0.6)) < -50
            else
                @test off == held                                # no damper above F#6
            end
        end
    end

    @testset "hammer contact (T-042)" begin
        @test hann_rise(0.0) == 0 && hann_rise(1.0) == 1 && hann_rise(0.5) ≈ 0.5
        @test isapprox(hann_rise(0.2589), 0.1; atol = 1e-3) && isapprox(hann_rise(0.7411), 0.9; atol = 1e-3)   # 10–90 % in 0.48 T_c
        # the shares reproduce C: the pending part after step k is 1 − C((k+1)/L)
        for L in (1.0, 7.3, 48.0, 96.5)
            rem = 1.0
            for k in 0:ceil(Int, L) + 2
                rem *= 1 - contact_share(k, L)
                @test rem ≈ 1 - hann_rise((k + 1) / L) atol = 1e-12
            end
        end
        cont = [0.004 - 0.00002 * (i - 1) + 0.0005 * (4 - v) for v in 1:4, i in 1:88]
        Tc = with_contact(T, cont)
        @test contact_s(Tc, 60, LVEL[2]) == cont[2, 40]
        @test contact_s(Tc, 60, (LVEL[2] + LVEL[3]) / 2) ≈ (cont[2, 40] + cont[3, 40]) / 2
        @test contact_s(Tc, 60, 10.0) == cont[1, 40] && contact_s(Tc, 60, 127.0) == cont[4, 40]

        # one strike: every mode of the key rises along C, so the output is the impulse's times C
        for (key, vel, fs) in ((60, 70.0, 48000.0), (93, 110.0, 44100.0), (21, 30.0, 48000.0))
            t0 = 37
            y0 = render_events(T, [Event(t0, ON, key, vel)], 3000; fs)
            y = render_events(Tc, [Event(t0, ON, key, vel)], 3000; fs)
            L = contact_s(Tc, key, vel) * fs
            g = [hann_rise((t - 1 - t0) / L) for t in 1:3000]
            @test maximum(abs.(y .- g .* y0)) < 1e-12 * maximum(abs, y0)
            @test y[t0+1, :] == [0.0, 0.0]                                   # silent at the note-on
            @test y[t0+ceil(Int, L)+1:end, :] ≈ y0[t0+ceil(Int, L)+1:end, :] rtol = 1e-12
        end

        # a re-strike inside the contact: what is still pending follows the new pulse
        t1 = 37 + 60
        ya = render_events(T, [Event(37, ON, 60, 70.0)], 3000)
        yb = render_events(T, [Event(t1, ON, 60, 110.0)], 3000)
        y = render_events(Tc, [Event(37, ON, 60, 70.0), Event(t1, ON, 60, 110.0)], 3000)
        L1 = contact_s(Tc, 60, 70.0) * 48000; L2 = contact_s(Tc, 60, 110.0) * 48000
        @test t1 - 37 < L1
        c1 = hann_rise((t1 - 37) / L1)
        yc = [t - 1 < t1 ? hann_rise((t - 1 - 37) / L1) * ya[t, c] :
              c1 * ya[t, c] + hann_rise((t - 1 - t1) / L2) * ((1 - c1) * ya[t, c] + yb[t, c]) for t in 1:3000, c in 1:2]
        @test maximum(abs.(y .- yc)) < 1e-12 * maximum(abs, yc)

        # a release during the contact damps both parts, without a step
        fs = 48000
        held = render_events(Tc, [Event(0, ON, 60, 80.0)], 4000)
        off = render_events(Tc, [Event(0, ON, 60, 80.0), Event(50, OFF, 60)], 4000)
        @test off[1:50, :] == held[1:50, :]
        steps(y, r) = maximum(abs.(diff(y[r, 1])))
        Lr = contact_s(Tc, 60, 80.0) * fs
        @test steps(off, 1:ceil(Int, Lr)) <= steps(held, ceil(Int, Lr):4000)
        @test sum(abs2, off[2000:end, :]) < sum(abs2, held[2000:end, :])
    end

    @testset "export and golden vectors" begin
        T = with_contact(T, fill(0.002, 4, 88))
        d = piano_tensors(T, C)
        @test d["key.contact_s"] == fill(0.002f0, 4, 88)
        @test size(d["partial.freq_hz"]) == (88, 3, 1, 5)
        @test size(d["partial.excite_db"]) == (4, 88, 3, 1, 5)
        @test size(d["partial.out_gain"]) == (2, 88, 3, 1, 5, 2)
        @test d["string.n_partials"][40, 2] == 5
        ev = golden_events()
        y = render_events(T, ev, 96000)
        @test all(isfinite, y) && maximum(abs, y) > 0
        dir = mktempdir()
        man = piano_manifest(T; name = "test", model_version = "0", channel_names = ["a", "b"],
                             license = "CC-BY-4.0", sources = [Dict("name" => "test", "license" => "CC0-1.0")],
                             fit = Dict("commit" => "x", "julia_manifest_sha256" => "y", "tasks" => ["T-007"]),
                             golden = Dict("rate_hz" => 48000, "seconds" => 2.0, "max_abs_error_rel_peak" => 1e-4,
                                           "block_sizes" => [1, 64, 513]))
        write_piano_model(dir; tensors = d, manifest = man, golden = golden_tensors(ev, y))
        r = validate_piano_model(dir)
        @test r.manifest["format_version"] == 8
        # review (Codex): a manifest does not share the law's arrays with the renderer
        let m1 = InstrumentsTraining.Piano.ReferencePiano.piano_manifest(T; name = "a", model_version = "x", channel_names = ["l", "r"],
                                                                     license = "CC-BY-4.0", sources = [], fit = Dict())
            E = excitation_db(T, 30, 10.0)
            m1["excitation"]["below_first_layer_tilt_db_per_octave_per_velocity"][1] = 0.9
            m1["excitation"]["below_first_layer_tilt_knots"][1] = 21.0
            @test excitation_db(T, 30, 10.0) == E
        end
        @test r.manifest["excitation"]["below_first_layer_db_per_velocity"] == 0.36
        @test r.manifest["excitation"]["kind"] == "hann_contact"
        @test r.tensors["partial.out_gain"] == d["partial.out_gain"]
        @test r.golden["events.sample"] == UInt32[e.t for e in ev]
        @test r.golden["events.velocity"] == Float32[e.vel for e in ev]
        @test r.golden["output"] == Float32.(y)
    end

    @testset "fast fourth component (T-062)" begin
        RP = InstrumentsTraining.Piano.ReferencePiano
        σf(k, n) = 6.0 + n
        s4 = map(samples) do s
            A = zeros(ComplexF64, 2, 4, size(s.A, 3))
            A[:, 1:3, :] .= s.A
            A[:, 4, 1:2] .= 0.8 .* s.A[:, 2, 1:2] .* cis(0.7)
            SampleFit(s.key, s.layer, A, s.fb)
        end
        @test_throws ArgumentError expand(s4, C; layers = LAYERS, layer_vel = LVEL)
        T4, _ = expand(s4, C; layers = LAYERS, layer_vel = LVEL, fast_rate = σf)
        i = 60 - 20
        @test RP.ncomp(T4) == 4 && RP.ncomp(T) == 3
        @test T4.decay[i, 4, 1] == 7.0 && T4.decay[i, 4, 2] == 8.0
        @test T4.freq[i, 4, 2] == T4.freq[i, 1, 2]
        @test T4.freq[i, 4, 3] == 0 && T4.out_gain[1, i, 4, 3] == 0 && T4.excite_db[2, i, 4, 3] == RP.DB_FLOOR
        @test T4.decay[i, 1:3, :] == T.decay[i, :, :] && T4.freq[i, 1:3, :] == T.freq[i, :, :]
        @test RP.npart_of(T4, i, 4) == 2 && RP.npart_of(T4, i, 3) == 5
        # at the reference layer (8) the four components play the sample's amplitudes: the
        # difference to the three-component tables is the fast component alone
        k0 = 10; N = 3000
        y3 = render_events(with_contact(T, zeros(4, 88)), [Event(k0, ON, 60, LVEL[2])], N)   # impulses, as T4
        y4 = render_events(T4, [Event(k0, ON, 60, LVEL[2])], N)
        s8 = s4[findfirst(s -> s.key == 60 && s.layer == 8, s4)]
        for c in 1:2
            d = [sum(real(s8.A[c, 4, n] * exp(complex(-σf(60, n), 2π * T4.freq[i, 4, n]) * m / 48000)) for n in 1:2) for m in 0:N-k0-1]
            @test maximum(abs.(y4[k0+1:end, c] .- y3[k0+1:end, c] .- d)) < 1e-9 * maximum(abs, d)
        end
        @test_throws ArgumentError joint_theta(T4, C, 60, 60.0, 0.001)
        T4 = with_contact(T4, fill(0.002, 4, 88))
        d4 = piano_tensors(T4, C)
        @test d4["string.n_partials"][i, :] == UInt16[5, 5, 5, 2]
        @test all(==(0), d4["partial.excite_db"][:, i, 4, 1, 3:end]) && all(==(0), d4["partial.freq_hz"][i, 4, 1, 3:end])
        man = piano_manifest(T4; name = "t", model_version = "0", channel_names = ["a", "b"], license = "CC-BY-4.0",
                             sources = [Dict("name" => "t", "license" => "CC0-1.0")],
                             fit = Dict("commit" => "x", "julia_manifest_sha256" => "y", "tasks" => ["T-062"]))
        @test man["max_strings"] == 4 && man["components"] == ["prompt", "slow", "slow_partner", "fast"]
        dir = mktempdir()
        write_piano_model(dir; tensors = d4, manifest = man)
        @test validate_piano_model(dir).manifest["max_strings"] == 4
    end

    @testset "parametric attack (T-063)" begin
        RP = InstrumentsTraining.Piano.ReferencePiano
        AT = InstrumentsTraining.Piano.Attack
        Tn = 6; step = 0.002
        P = [-40.0 - 3v - 0.5k - 2c - 4b - 3(t - 1) for v in 1:4, k in 1:2, c in 1:2, b in 1:2, t in 1:Tn]
        P[:, :, :, :, Tn] .= -200
        A = AttackTable([57, 63], [1000.0, 4000.0], step, P)
        T0 = with_contact(T, zeros(4, 88))
        Ta = with_attack(T0, A)
        @test with_contact(Ta, fill(0.001, 4, 88)).attack === A
        # over the keys, then the velocity, in dB; below the first layer the excitation's slope
        @test attack_db(Ta, 60, LVEL[2]) ≈ (P[2, 1, :, :, :] .+ P[2, 2, :, :, :]) ./ 2
        @test attack_db(Ta, 50, 1000.0) == P[4, 1, :, :, :]
        @test attack_db(Ta, 57, (LVEL[1] + LVEL[2]) / 2) ≈ (P[1, 1, :, :, :] .+ P[2, 1, :, :, :]) ./ 2
        @test attack_db(Ta, 63, 20.0) ≈ P[1, 2, :, :, :] .+ 0.36 * (20 - LVEL[1])
        # the attack adds the band noise, from the strike, with the generators' own sequence
        fs = 48000.0; N = 2000
        function manual(notes)                    # notes: (sample, key, vel); the generators run only while one sounds
            y = zeros(N, 2)
            F = [AT.band_filter(fc, fs) for fc in A.bands]
            rng = [AT.noise_seed(c, b) for c in 1:2, b in 1:2]; st = zeros(4, 2, 2)
            nend = (Tn - 1) * step * fs
            pw = Dict(k => exp10.(attack_db(Ta, k, v) ./ 10) for (_, k, v) in notes)
            for t in 0:N-1
                live = [(t - t0, k) for (t0, k, _) in notes if 0 <= t - t0 < nend]
                isempty(live) && continue
                for c in 1:2, b in 1:2
                    rng[c, b] = AT.xorshift32(rng[c, b])
                    z = AT.filter_step!(view(st, :, c, b), F[b], AT.noise_value(rng[c, b]))
                    p = sum(let u = n / (step * fs), m = floor(Int, u), r = u - m
                                (1 - r) * pw[k][c, b, m+1] + r * pw[k][c, b, m+2]
                            end for (n, k) in live)
                    y[t+1, c] += sqrt(p) * F[b].scale * z
                end
            end
            return y
        end
        for notes in ([(30, 60, 70.0)], [(30, 60, 70.0), (100, 57, 110.0)], [(10, 60, 70.0), (1500, 63, 30.0)])
            ev = [Event(t0, ON, k, v) for (t0, k, v) in notes]
            d = render_events(Ta, ev, N) .- render_events(T0, ev, N)
            m = manual(notes)
            @test maximum(abs, m) > 1e-4
            @test maximum(abs.(d .- m)) < 1e-12
        end
        # a re-strike restarts the key's voice
        ev = [Event(10, ON, 60, 70.0), Event(200, ON, 60, 70.0)]
        d = render_events(Ta, ev, N) .- render_events(T0, ev, N)
        @test maximum(abs, d[201:end, :]) > 0 && all(isfinite, d)
        # T-065: the voice rises with the key's hammer contact: C(n/L) times the voice without
        # contact, silent at the strike's sample, the same from the contact's end on
        Tc = with_contact(T0, fill(0.002, 4, 88))
        L = RP.contact_s(Tc, 60, 70.0) * fs
        ev = [Event(30, ON, 60, 70.0)]
        d0 = render_events(Ta, ev, N) .- render_events(T0, ev, N)
        dc = render_events(with_attack(Tc, A), ev, N) .- render_events(Tc, ev, N)
        g = [RP.hann_rise((t - 31) / L) for t in 1:N]
        @test all(dc[31, :] .== 0) && maximum(abs, d0[31, :]) > 0
        @test maximum(abs.(dc .- g .* d0)) < 1e-12
        @test maximum(abs.(dc[31+ceil(Int, L):end, :] .- d0[31+ceil(Int, L):end, :])) < 1e-12
        # a re-strike of the sounding key rises over its own contact (review: not the first strike's)
        Tv = with_contact(T0, repeat([0.004, 0.003, 0.002, 0.001], 1, 88))
        ev = [Event(30, ON, 60, 50.0), Event(300, ON, 60, 120.0)]
        L2 = RP.contact_s(Tv, 60, 120.0) * fs
        @test L2 < RP.contact_s(Tv, 60, 50.0) * fs - 10
        d0 = render_events(Ta, ev, N) .- render_events(T0, ev, N)
        dv = render_events(with_attack(Tv, A), ev, N) .- render_events(Tv, ev, N)
        g2 = [RP.hann_rise((t - 301) / L2) for t in 301:N]
        @test maximum(abs.(dv[301:end, :] .- g2 .* d0[301:end, :])) < 1e-12
    end

    @testset "mechanical noises (T-057)" begin
        RP = InstrumentsTraining.Piano.ReferencePiano
        AT = InstrumentsTraining.Piano.Attack
        fs = 48000.0
        bands = [250.0, 1000.0]
        step = 0.002
        Tr, Tpd, Tpu = 5, 6, 5
        Prel = [-45.0 - 2k - c - 3b - 4(t - 1) for k in 1:2, c in 1:2, b in 1:2, t in 1:Tr]
        Prel[:, :, :, end] .= -200.0
        Ppd = [-48.0 - c - 3b - 3(t - 1) for c in 1:2, b in 1:2, t in 1:Tpd]
        Ppd[:, :, end] .= -200.0
        Ppu = [-52.0 - c - 3b - 3(t - 1) for c in 1:2, b in 1:2, t in 1:Tpu]
        Ppu[:, :, end] .= -200.0
        S_n, P_n = RP.ncomp(T), RP.pmax(T)
        Ebreath = fill(-200.0, 88, S_n, 1, P_n)
        for k in 1:88, s in 1:S_n
            Ebreath[k, s, 1, RP.npart_of(T, k, s)+1:end] .= 0.0
        end
        # Put a measurable breath excitation on C2 (key index 16 = MIDI 36), partial 1, prompt+slow
        Ebreath[16, 1:2, 1, 1] .= -40.0
        NT = NoisesTable(bands, [48, 72], step, Prel, Ppd, Ppu, Ebreath, 0.82, 2.0, 12.0, 0.005)
        T0 = with_contact(T, fill(0.002, 4, 88))
        Tn = with_noises(T0, NT)

        # release_db interpolates over release_keys in dB, scales with velocity track and hold decay (capped)
        @test release_db(Tn, 60, 127.0, 0.0) ≈ (Prel[1, :, :, :] .+ Prel[2, :, :, :]) ./ 2
        @test release_db(Tn, 30, 127.0, 0.0) == Prel[1, :, :, :]
        @test release_db(Tn, 90, 127.0, 0.0) == Prel[2, :, :, :]
        # hold decay: 2 dB/s capped at 12 dB
        @test release_db(Tn, 48, 127.0, 3.0) ≈ Prel[1, :, :, :] .- 6.0
        @test release_db(Tn, 48, 127.0, 20.0) ≈ Prel[1, :, :, :] .- 12.0
        # velocity scaling: amp = (1 - 0.82) + 0.82*(v/127)^2
        @test release_db(Tn, 48, 0.0, 0.0) ≈ Prel[1, :, :, :] .+ 20log10(0.18)

        # Release fires on NoteOff of held key (even under sustain pedal), not on duplicate NoteOff
        ev_rel = [Event(10, ON, 60, 100.0), Event(500, OFF, 60)]
        d_rel = render_events(Tn, ev_rel, 2000) .- render_events(T0, ev_rel, 2000)
        @test maximum(abs, d_rel[1:500, :]) == 0.0
        @test maximum(abs, d_rel[501:900, :]) > 1e-4
        # Duplicate NoteOff adds nothing
        ev_dup = [Event(10, ON, 60, 100.0), Event(500, OFF, 60), Event(1200, OFF, 60)]
        d_dup = render_events(Tn, ev_dup, 2000) .- render_events(T0, ev_dup, 2000)
        @test d_dup == d_rel

        # Pedal down fires thump + physical string breath; pedal up chokes thump, fires up-thump, and damps breath
        ev_pd = [Event(100, PEDAL_DOWN)]
        y_pd = render_events(Tn, ev_pd, 6000)
        @test maximum(abs, y_pd[1:100, :]) == 0.0
        @test maximum(abs, y_pd[101:600, :]) > 1e-4          # thump + breath onset
        @test maximum(abs, y_pd[2000:6000, :]) > 1e-4        # physical string breath rings past 0.04 s noise!
        ev_pdu = [Event(100, PEDAL_DOWN), Event(1500, PEDAL_UP)]
        y_pdu = render_events(Tn, ev_pdu, 6000)
        @test sum(abs2, y_pdu[4000:6000, :]) < 0.2 * sum(abs2, y_pd[4000:6000, :]) # breath damped by pedal up

        # Shared filterbank with Attack: export & validate v6 round-trip
        Pa = [-40.0 - 2v - k - c - b - 2(t - 1) for v in 1:4, k in 1:2, c in 1:2, b in 1:2, t in 1:5]
        Pa[:, :, :, :, end] .= -200.0
        Tan = with_noises(with_attack(T0, AttackTable([48, 72], bands, step, Pa)), NT)
        ev = golden_events()
        y_an = render_events(Tan, ev, 96000)
        @test all(isfinite, y_an) && maximum(abs, y_an) > 0
        dir = mktempdir()
        d = piano_tensors(Tan, C)
        man = piano_manifest(Tan; name = "test", model_version = "0", channel_names = ["a", "b"],
                             license = "CC-BY-4.0", sources = [Dict("name" => "test", "license" => "CC0-1.0")],
                             fit = Dict("commit" => "x", "julia_manifest_sha256" => "y", "tasks" => ["T-057"]),
                             golden = Dict("rate_hz" => 48000, "seconds" => 2.0, "max_abs_error_rel_peak" => 1e-4,
                                           "block_sizes" => [1, 64, 513]))
        write_piano_model(dir; tensors = d, manifest = man, golden = golden_tensors(ev, y_an))
        r = validate_piano_model(dir)
        @test r.manifest["format_version"] == 8
        @test haskey(r.manifest, "noises") && haskey(r.manifest, "attack")
        @test r.tensors["noise.release_keys"] == UInt8[48, 72]
    end
end
