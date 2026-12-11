# Tests of the T-058 code (InstrumentsTraining.Piano.PhysicalPiano): constructors and validation,
# the hammer-force Newton solver, exact passivity of the delta-form trapezoidal integrator,
# Weinreich two-stage decay, una corda, coupled hammer physics, soundboard resonance (P-007),
# pedals and sympathetic resonance, edge cases, and synthetic hammer-parameter recovery.
using InstrumentsTraining.Piano.PhysicalPiano

@testset "PhysicalPiano" begin

# A small, fast key: few strings and partials, explicit physical parameters.
mkkey(; midi = 48, n_strings = 3, f0 = 130.81, B = 1e-4, n_partials = 3, sigma_int = 0.3,
        sigma_damped = 0.3, gamma_v = 40.0, gamma_h_ratio = 0.15, has_damper = false,
        detune_cents = zeros(n_strings), pol_detune_cents = 0.0, hammer = HammerParams()) =
    build_key_physical(midi = midi, n_strings = n_strings, f0_hz = f0, B = B,
        n_partials = n_partials, sigma_int = sigma_int, sigma_damped = sigma_damped,
        gamma_v = gamma_v, gamma_h_ratio = gamma_h_ratio, has_damper = has_damper,
        detune_cents = detune_cents, pol_detune_cents = pol_detune_cents, hammer = hammer)

# A tiny board: `modes` are (freq, sigma) pairs; the first `n_coupled` couple back to the bridge.
mkboard(; y0 = DEFAULT_BRIDGE_Y0, modes = [(120.0, 2.0)], n_coupled = 0, mu = 0.25,
        gain = 1e-3, direct = [0.0, 0.0]) =
    SoundboardModal(y0, n_coupled, [m[1] for m in modes], [m[2] for m in modes],
        [i <= n_coupled ? mu : 0.0 for i in 1:length(modes)],
        fill(gain, 2, length(modes)), zeros(2, length(modes)), collect(direct))

mklaw() = VelocityLaw(0.4, 6.0, 2.5)

# least-squares slope of log(y) against x
function fit_slope(xs, ys)
    n = length(xs)
    mx = sum(xs) / n
    ly = log.(ys)
    ml = sum(ly) / n
    num = den = 0.0
    for i in 1:n
        num += (xs[i] - mx) * (ly[i] - ml)
        den += (xs[i] - mx)^2
    end
    return num / den
end

# strike a key and sample its total mechanical energy every `stride` samples
function decay_curve(model, midi, fs, vel; stride = 240, nsamples = round(Int, 1.5 * fs))
    state = PhysicalState(model, fs)
    apply_event!(state, PhysicalEvent(1, PHYS_ON, midi, vel))
    ts = Float64[]
    Es = Float64[]
    for i in 1:nsamples
        step_sample!(state)
        if i % stride == 0
            push!(ts, i / fs)
            push!(Es, mechanical_energy(state))
        end
    end
    return ts, Es
end

# amplitude decay rate of the energy curve inside a time window
function window_rate(ts, Es, t0, t1)
    m = t0 .<= ts .<= t1
    return -fit_slope(ts[m], Es[m]) / 2
end

# stereo audio as a 2 x nsamples matrix, whichever way round it is stored
function as_channels(A, nsamples)
    size(A) == (2, nsamples) && return A
    size(A) == (nsamples, 2) && return permutedims(A)
    error("unexpected stereo audio shape $(size(A))")
end

# one-bin DFT amplitude of frequency f (Hz) in a signal sampled at fs
function dft_amp(x, f, fs)
    s = 0.0 + 0.0im
    for t in eachindex(x)
        s += x[t] * cis(-2pi * f * (t - 1) / fs)
    end
    return 2 * abs(s) / length(x)
end

@testset "constants, events and defaults" begin
    @test FIRST_KEY == 21 && NKEYS == 88 && MAX_STRINGS == 3 && NPOL == 2
    @test DEFAULT_BRIDGE_Y0 == 2.0e-3
    @test PHYS_ON == 1 && PHYS_OFF == 2 && PHYS_SUSTAIN == 3
    @test PHYS_SOFT == 4 && PHYS_SOSTENUTO == 5
    ev = PhysicalEvent(7, PHYS_SUSTAIN, 0, 0.5)
    @test ev.sample == 7 && ev.kind == PHYS_SUSTAIN && ev.key == 0 && ev.value == 0.5
    hp = HammerParams()
    @test hp.mass_kg == 0.008 && hp.felt_k == 1.0e9 && hp.felt_p == 3.0 && hp.felt_alpha == 0.0
    @test hp.strike_pos == 0.12 && hp.width_ratio == 0.01
    @test hp.pol_angle == 0.15 && hp.uc_felt_scale == 0.75
    m = PhysicalPianoModel([mkkey()], mkboard(), mklaw())
    @test m.half_pedal_start == 0.35 && m.half_pedal_end == 0.65
end

@testset "yamaha_c5 string counts and mass tables" begin
    @test yamaha_c5_string_count(21) == 1 && yamaha_c5_string_count(28) == 1
    @test yamaha_c5_string_count(29) == 2 && yamaha_c5_string_count(40) == 2
    @test yamaha_c5_string_count(41) == 3 && yamaha_c5_string_count(108) == 3
    @test_throws ArgumentError yamaha_c5_string_count(20)
    @test_throws ArgumentError yamaha_c5_string_count(109)
    mm = [yamaha_c5_modal_mass(m) for m in 21:108]
    hm = [yamaha_c5_hammer_mass(m) for m in 21:108]
    @test all(mm .> 0) && all(hm .> 0)
    @test all(diff(mm) .<= 0) && all(diff(hm) .<= 0)     # decreasing from bass to treble
    @test mm[1] > mm[end] && hm[1] > hm[end]
    @test 0.01 < mm[1] < 0.5                             # ~0.060 kg at A0
    @test 1e-5 < mm[end] < 1e-3                           # ~0.00012 kg at C8
    @test 0.003 < hm[1] < 0.05                            # ~0.011 kg at A0
    @test 0.001 < hm[end] < 0.02                          # ~0.0045 kg at C8
end

@testset "hammer_speed velocity law" begin
    vl = mklaw()
    for v in (0.0, -1.0, -Inf, Inf, NaN)
        @test hammer_speed(vl, v) == 0.0
    end
    # the exact law v_min (v_max/v_min)^((clamp(vel,0,127)/127)^gamma)
    for vel in (1.7, 63.5, 120.0)
        @test isapprox(hammer_speed(vl, vel), 0.4 * (6.0 / 0.4)^((vel / 127.0)^2.5); rtol = 1e-13)
    end
    @test isapprox(hammer_speed(vl, 127.0), 6.0; rtol = 1e-13)
    vs = hammer_speed.(Ref(vl), [0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 40.0, 64.0, 100.0, 126.9, 127.0])
    @test all(vs .>= 0.4) && all(vs .<= 6.0)
    @test all(diff(vs) .> 0)                             # monotone across (0, 127]
    @test hammer_speed(vl, 127.0) == hammer_speed(vl, 200.0) == hammer_speed(vl, 1e6)
end

@testset "build_key_physical layout and validation" begin
    f0, B, P = 130.81, 1.0e-4, 4
    dc = [0.0, 2.0, -2.0]
    gv = [40.0, 36.0, 32.0, 28.0]
    k = build_key_physical(midi = 48, n_strings = 3, f0_hz = f0, B = B, n_partials = P,
        sigma_int = 0.3, sigma_damped = [0.3, 0.5, 0.5, 0.7], gamma_v = gv, gamma_h_ratio = 0.15,
        detune_cents = dc, pol_detune_cents = 1.5, has_damper = true)
    @test k.midi == 48 && k.n_strings == 3 && k.n_partials == P && k.has_damper
    @test k.modal_mass_kg == yamaha_c5_modal_mass(48)
    for s in 1:3, q in 1:2, n in 1:P
        f = n * f0 * sqrt(1 + B * n^2) * 2^(dc[s] / 1200) * (q == 2 ? 2^(1.5 / 1200) : 1.0)
        @test isapprox(k.freq_hz[s, q, n], f; rtol = 1e-13)
        @test k.sigma_int[s, q, n] == 0.3
        @test k.sigma_damped[s, q, n] == (n == 1 ? 0.3 : n == 4 ? 0.7 : 0.5)
        @test k.bridge_gamma[s, 1, n] == gv[n]
        @test isapprox(k.bridge_gamma[s, 2, n], 0.15 * gv[n]; rtol = 1e-14)
    end
    # scalar damping and coupling broadcast to every partial and string
    k2 = mkkey(sigma_int = 0.25, sigma_damped = 0.9, gamma_v = 33.0)
    @test all(k2.sigma_int .== 0.25) && all(k2.sigma_damped .== 0.9)
    @test all(k2.bridge_gamma[:, 1, :] .== 33.0)
    @test all(k2.bridge_gamma[:, 2, :] .≈ 0.15 * 33.0)
    # defaults: string count and damper from the yamaha_c5 tables
    d = (f0_hz = f0, B = B, n_partials = 2, sigma_int = 0.3, sigma_damped = 0.5, gamma_v = 20.0)
    @test build_key_physical(; midi = 48, d...).n_strings == 3
    @test build_key_physical(; midi = 25, d...).n_strings == 1
    @test build_key_physical(; midi = 48, d...).has_damper
    @test !build_key_physical(; midi = 95, d...).has_damper
    # refusals
    base = (midi = 48, f0_hz = f0, B = B, n_partials = 2, sigma_int = 0.3,
        sigma_damped = 0.5, gamma_v = 20.0)
    @test build_key_physical(; base...).n_partials == 2     # the base itself is valid
    refuse(kwargs) = @test_throws ArgumentError build_key_physical(; base..., kwargs...)
    refuse((n_strings = 0,)); refuse((n_strings = 4,))
    refuse((modal_mass_kg = 0.0,)); refuse((modal_mass_kg = -0.01,))
    refuse((n_partials = 0,))
    refuse((sigma_int = -0.1,)); refuse((sigma_int = [-0.1, 0.2],))
    refuse((sigma_damped = 0.1,))                            # below sigma_int
    refuse((sigma_damped = [0.5, 0.1],))
    @test_throws ArgumentError HammerParams(felt_p = 1.0); @test_throws ArgumentError HammerParams(felt_p = 0.5)
    @test_throws ArgumentError HammerParams(felt_k = 0.0); @test_throws ArgumentError HammerParams(felt_k = -1.0)
    @test_throws ArgumentError HammerParams(mass_kg = 0.0)
    @test_throws ArgumentError HammerParams(strike_pos = 0.0); @test_throws ArgumentError HammerParams(strike_pos = 0.5)
    @test_throws ArgumentError HammerParams(strike_pos = -0.1); @test_throws ArgumentError HammerParams(strike_pos = 0.6)
    # the open interval (0, 0.5) itself is accepted
    @test build_key_physical(; base..., hammer = HammerParams(strike_pos = 0.4999)).hammer.strike_pos == 0.4999
end

@testset "una_corda_weights" begin
    for s in (0.0, 0.5, 1.0)
        @test una_corda_weights(1, s) == [1.0]
    end
    @test una_corda_weights(2, 0.0) == [1.0, 1.0]
    @test una_corda_weights(2, 0.5) == [1.0, 0.5]
    @test una_corda_weights(2, 1.0) == [1.0, 0.0]
    @test una_corda_weights(3, 0.0) == [1.0, 1.0, 1.0]
    @test una_corda_weights(3, 0.5) == [1.0, 1.0, 0.5]
    @test una_corda_weights(3, 1.0) == [1.0, 1.0, 0.0]
    # out-of-range pedal travel is clamped
    @test una_corda_weights(3, -0.3) == una_corda_weights(3, 0.0)
    @test una_corda_weights(3, 2.0) == una_corda_weights(3, 1.0)
    @test una_corda_weights(2, -5.0) == una_corda_weights(2, 0.0)
end

@testset "solve_hammer_force: pure Chaigne-Askenfelt" begin
    h = 1.0 / 48000.0
    A = h^2 / (4.0 * 0.008)                # hammer compliance at 48 kHz, 8 g hammer
    Bh = 2.0 * A / h
    # no indentation: zero force, no iterations, converged
    for d in (0.0, -1e-9, -0.3)
        @test solve_hammer_force(d, 0.5, A, Bh, 1e9, 3.0, 0.0) == (0.0, 0, true)
    end
    # converged solutions satisfy the exact fixed point and stay inside [0, delta/A]
    cases = [(1e-4, 1e9, 3.0), (5e-3, 1e9, 3.0), (1e-4, 1e12, 4.0), (0.05, 1e12, 4.0),
             (1e-4, 1e6, 1.5), (0.02, 1e6, 1.5)]
    for (d, K, p) in cases
        F, iters, conv = solve_hammer_force(d, 0.5, A, Bh, K, p, 0.0)
        @test conv
        @test iters <= 30
        @test 0.0 <= F <= d / A * (1 + 1e-9)
        @test abs(F - K * (d - A * F)^p) < 1e-10 * max(1.0, F)
    end
    # monotone in indentation and in stiffness
    Fs = [solve_hammer_force(d, 0.5, A, Bh, 1e9, 3.0, 0.0)[1] for d in 1e-5:1e-5:1e-3]
    @test all(Fs .> 0) && all(diff(Fs) .> 0)
    FK = [solve_hammer_force(1e-4, 0.5, A, Bh, K, 3.0, 0.0)[1] for K in 10.0 .^ (6.0:0.5:11.0)]
    @test all(diff(FK) .> 0)
end

@testset "solve_hammer_force: Hunt-Crossley hysteresis" begin
    h = 1.0 / 48000.0
    A = h^2 / (4.0 * 0.008)
    Bh = 2.0 * A / h
    d, K, p = 1e-4, 1e9, 3.0
    # unloading (1 + alpha*v <= 0) releases the felt: zero force
    for v in (-150.0, -25.0, -1000.0)
        F, _, conv = solve_hammer_force(d, v, A, Bh, K, p, 0.05)
        @test F == 0.0
        @test conv
    end
    # loading adds force on top of the elastic solution, monotonically in alpha
    F0, _, _ = solve_hammer_force(d, 2.0, A, Bh, K, p, 0.0)
    prev = F0
    for a in (0.0, 0.01, 0.02, 0.05, 0.1)
        F, _, conv = solve_hammer_force(d, 2.0, A, Bh, K, p, a)
        @test conv
        @test F >= prev
        @test 0.0 <= F <= d / A * (1 + 1e-9)
        prev = F
    end
    @test prev > F0                    # strictly more force than alpha = 0 at the same delta
end

@testset "lossless energy conservation (44.1, 48, 96 kHz)" begin
    for fs in (44100.0, 48000.0, 96000.0)
        # coupled strings (gamma > 0) and coupled lossless board modes, no bridge resistor
        key = mkkey(sigma_int = 0.0, sigma_damped = 0.0, gamma_v = 50.0)
        board = mkboard(y0 = 0.0, modes = [(105.0, 0.0), (215.0, 0.0)], n_coupled = 2, mu = 0.3)
        model = PhysicalPianoModel([key], board, mklaw())
        state = PhysicalState(model, fs)
        set_mode_state!(state, 48, 1, 1, 1, 0.0, 0.012)
        set_mode_state!(state, 48, 2, 1, 2, 0.4, 0.0)
        set_mode_state!(state, 48, 3, 2, 1, 0.0, -0.008)
        E0 = mechanical_energy(state)
        @test E0 > 0
        worst = 0.0
        for _ in 1:round(Int, 0.25 * fs)
            step_sample!(state)
            worst = max(worst, abs(mechanical_energy(state) - E0))
        end
        @test worst <= 1e-10 * E0
    end
end

@testset "lossy passivity at every sample (44.1, 48, 96 kHz)" begin
    for fs in (44100.0, 48000.0, 96000.0)
        key = mkkey(sigma_int = 0.4, sigma_damped = 0.4, gamma_v = 50.0)
        board = mkboard(modes = [(110.0, 1.5), (260.0, 2.5)], n_coupled = 2, mu = 0.3)
        model = PhysicalPianoModel([key], board, mklaw())
        state = PhysicalState(model, fs)
        apply_event!(state, PhysicalEvent(1, PHYS_ON, 48, 100.0))
        disengaged = false
        for _ in 1:round(Int, 0.03 * fs)
            step_sample!(state)
            if !hammer_state(state, 48).in_contact
                disengaged = true
                break
            end
        end
        @test disengaged                   # hammer must leave the string (25 ms safety cap)
        E1 = mechanical_energy(state)
        @test E1 > 0
        Eprev = E1
        ok = true
        for _ in 1:round(Int, 0.5 * fs)
            step_sample!(state)
            E = mechanical_energy(state)
            E <= Eprev + 1e-13 * E1 || (ok = false)
            Eprev = E
        end
        @test ok                           # non-increasing at every single sample
        @test Eprev < E1                    # and the damping really dissipates
    end
end

@testset "frequency-compensated decay rate" begin
    fs = 48000.0
    for f0 in (100.0, 10000.0)             # low and high frequency, same sigma
        key = mkkey(n_strings = 1, f0 = f0, B = 0.0, n_partials = 1, sigma_int = 1.0,
            sigma_damped = 1.0, gamma_v = 0.0, gamma_h_ratio = 0.0)
        model = PhysicalPianoModel([key], mkboard(y0 = 0.0, n_coupled = 0), mklaw())
        state = PhysicalState(model, fs)
        set_mode_state!(state, 48, 1, 1, 1, 1.0, 0.0)
        for _ in 1:2000
            step_sample!(state)
        end
        E1 = mechanical_energy(state)
        for _ in 1:18000
            step_sample!(state)
        end
        E2 = mechanical_energy(state)
        rate = log(E1 / E2) / (2.0 * 18000 / fs)
        @test E2 < E1
        @test isapprox(rate, 1.0; rtol = 0.01)   # exact sigma_int at 100 Hz and 10 kHz
    end
end

@testset "Nyquist culling" begin
    fs = 44100.0
    # partials 3 and 4 (24 and 32 kHz) and board mode 2 (23 kHz) exceed 0.49 fs and are culled
    key = mkkey(n_strings = 1, f0 = 8000.0, B = 0.0, n_partials = 4, sigma_int = 0.5,
        sigma_damped = 0.5, gamma_v = 30.0)
    board = mkboard(modes = [(7000.0, 2.0), (23000.0, 2.0)], n_coupled = 1, mu = 0.3)
    model = PhysicalPianoModel([key], board, mklaw())
    state = PhysicalState(model, fs)
    apply_event!(state, PhysicalEvent(1, PHYS_ON, 48, 100.0))
    finite = true
    for _ in 1:round(Int, 0.05 * fs)
        l, r = step_sample!(state)
        (isfinite(l) && isfinite(r) && isfinite(mechanical_energy(state))) || (finite = false)
    end
    @test finite
    @test !hammer_state(state, 48).in_contact
    # a mode exactly at the cull boundary 0.49 fs never rings; the hammer leaves via the cap
    key2 = mkkey(midi = 60, n_strings = 1, f0 = 0.49 * 48000.0, B = 0.0, n_partials = 1,
        sigma_int = 0.5, sigma_damped = 0.5, gamma_v = 30.0)
    model2 = PhysicalPianoModel([key2], mkboard(y0 = 0.0, n_coupled = 0), mklaw())
    state2 = PhysicalState(model2, 48000.0)
    apply_event!(state2, PhysicalEvent(1, PHYS_ON, 60, 100.0))
    for _ in 1:round(Int, 0.04 * 48000)
        step_sample!(state2)
    end
    @test all(iszero, string_energies(state2, 60))
    @test !hammer_state(state2, 60).in_contact
    @test isfinite(mechanical_energy(state2))
end

@testset "two-stage decay of a detuned 3-string unison" begin
    fs = 48000.0
    sigma = 0.3
    # three detuned strings on a resistive bridge: coherent motion leaks through y0 (prompt),
    # the decoherent aftersound decays at the intrinsic rate (Weinreich)
    key = mkkey(n_strings = 3, f0 = 130.81, B = 1e-4, n_partials = 3, sigma_int = sigma,
        sigma_damped = sigma, gamma_v = 58.0, gamma_h_ratio = 0.0, detune_cents = [0.0, 2.0, -2.0])
    model = PhysicalPianoModel([key], mkboard(n_coupled = 0), mklaw())
    ts, Es = decay_curve(model, 48, fs, 80.0)
    r_early = window_rate(ts, Es, 0.02, 0.2)
    r_late = window_rate(ts, Es, 0.5, 1.5)
    @test r_early > 3 * sigma               # prompt decay well above intrinsic
    @test r_early > 3 * r_late               # and measurably two-stage
    @test 0.5 * sigma < r_late < 1.75 * sigma   # aftersound approaches sigma_int
end

@testset "two-stage decay of a single bass string (V prompt, H aftersound)" begin
    fs = 48000.0
    sigma = 0.25
    # one string, strong vertical bridge coupling, weak horizontal: V dies fast, H lingers
    key = mkkey(midi = 33, n_strings = 1, f0 = 55.0, B = 1e-4, n_partials = 3,
        sigma_int = sigma, sigma_damped = sigma, gamma_v = 89.0, gamma_h_ratio = 0.1,
        pol_detune_cents = 1.5, hammer = HammerParams(pol_angle = 0.25))
    model = PhysicalPianoModel([key], mkboard(n_coupled = 0), mklaw())
    ts, Es = decay_curve(model, 33, fs, 80.0)
    r_early = window_rate(ts, Es, 0.02, 0.2)
    r_late = window_rate(ts, Es, 0.5, 1.5)
    @test r_early > 3 * r_late
    @test r_early > 3 * sigma
    @test 0.5 * sigma < r_late < 1.75 * sigma
end

@testset "una corda drive and aftersound" begin
    fs = 48000.0
    key = mkkey(n_strings = 3, f0 = 130.81, B = 1e-4, n_partials = 3, sigma_int = 0.3,
        sigma_damped = 0.3, gamma_v = 58.0, gamma_h_ratio = 0.0, detune_cents = [0.0, 2.0, -2.0])
    model = PhysicalPianoModel([key], mkboard(n_coupled = 0), mklaw())
    # string 3 gets no direct hammer drive at full soft pedal ...
    @test una_corda_weights(3, 1.0)[3] == 0.0
    # ... yet acquires energy purely through the shared bridge
    state = PhysicalState(model, fs)
    apply_event!(state, PhysicalEvent(1, PHYS_SOFT, 0, 1.0))
    apply_event!(state, PhysicalEvent(1, PHYS_ON, 48, 90.0))
    for _ in 1:round(Int, 0.03 * fs)
        step_sample!(state)
    end
    e = string_energies(state, 48)
    @test length(e) == 3
    @test e[3] > 0.0
    @test e[1] > e[3]
    @test !hammer_state(state, 48).in_contact
    # the soft onset is quieter, but its aftersound share is larger
    n = round(Int, 0.45 * fs)
    hard = simulate_physical(model, [PhysicalEvent(2, PHYS_ON, 48, 90.0)], n, fs;
        record_energy = true)
    soft = simulate_physical(model, [PhysicalEvent(1, PHYS_SOFT, 0, 1.0),
        PhysicalEvent(2, PHYS_ON, 48, 90.0)], n, fs; record_energy = true)
    Ah = as_channels(hard.audio, n)
    As = as_channels(soft.audio, n)
    n_early = round(Int, 0.10 * fs)
    n_late = round(Int, 0.40 * fs)
    @test maximum(abs, Ah) > 0
    @test maximum(abs, As) < maximum(abs, Ah)
    @test sqrt(sum(abs2, As[:, 1:n_early]) / length(As[:, 1:n_early])) <
          sqrt(sum(abs2, Ah[:, 1:n_early]) / length(Ah[:, 1:n_early]))
    @test soft.energy[n_late] / soft.energy[n_early] > hard.energy[n_late] / hard.energy[n_early]
    # moving the soft pedal after the strike leaves a ringing note bit-identical
    n2 = round(Int, 0.3 * fs)
    a = render_physical(model, [PhysicalEvent(1, PHYS_ON, 48, 90.0)], n2, fs)
    b = render_physical(model, [PhysicalEvent(1, PHYS_ON, 48, 90.0),
        PhysicalEvent(round(Int, 0.05 * fs), PHYS_SOFT, 0, 1.0),
        PhysicalEvent(round(Int, 0.15 * fs), PHYS_SOFT, 0, 0.3)], n2, fs)
    @test a == b
end

@testset "velocity-dependent contact and brightness" begin
    fs = 44100.0
    key = mkkey(midi = 60, n_strings = 3, f0 = 261.63, B = 1e-4, n_partials = 8,
        sigma_int = 0.5, sigma_damped = 0.5, gamma_v = 30.0)
    board = mkboard(modes = [(30.0, 1.0)], n_coupled = 0, gain = 0.0, direct = [1.0, 1.0])
    model = PhysicalPianoModel([key], board, mklaw())
    durs = Float64[]
    peaks = Float64[]
    cents = Float64[]
    for vel in (30.0, 80.0, 127.0)
        state = PhysicalState(model, fs)
        apply_event!(state, PhysicalEvent(1, PHYS_ON, 60, vel))
        contact = 0
        peak = 0.0
        x = zeros(round(Int, 0.15 * fs))
        for i in eachindex(x)
            out = step_sample!(state)
            x[i] = out[1]
            hs = hammer_state(state, 60)
            peak = max(peak, hs.last_force)
            contact += hs.in_contact
        end
        push!(durs, contact)
        push!(peaks, peak)
        amps = [dft_amp(x, key.freq_hz[1, 1, np], fs) for np in 1:8]
        push!(cents, sum((1:8) .* amps) / sum(amps))
    end
    @test durs[1] > durs[2] > durs[3]       # harder strike, shorter contact
    @test peaks[1] < peaks[2] < peaks[3]     # ... and a sharper force peak
    @test cents[1] < cents[2] < cents[3]     # ... and a brighter partial mix
end

@testset "treble hammer rides the reflected waves" begin
    fs = 44100.0
    midi = 84                                   # C6: hammer far heavier than the string
    @test yamaha_c5_hammer_mass(midi) > 3 * yamaha_c5_modal_mass(midi)
    hp = HammerParams(mass_kg = yamaha_c5_hammer_mass(midi), felt_k = 5.0e11, felt_p = 2.5)
    key = mkkey(midi = midi, n_strings = 3, f0 = 1046.5, B = 1e-4, n_partials = 16,
        sigma_int = 0.8, sigma_damped = 0.8, gamma_v = 20.0, hammer = hp)
    model = PhysicalPianoModel([key], mkboard(n_coupled = 0), mklaw())
    state = PhysicalState(model, fs)
    apply_event!(state, PhysicalEvent(1, PHYS_ON, midi, 100.0))
    forces = Float64[]
    for _ in 1:round(Int, 0.05 * fs)
        step_sample!(state)
        push!(forces, hammer_state(state, midi).last_force)
    end
    @test !hammer_state(state, midi).in_contact        # clean disengagement
    @test all(isfinite, forces)
    @test maximum(forces) > 0
    lobes = 0                                         # force maxima from string reflections
    for i in 2:(length(forces) - 1)
        if forces[i] > 0 && forces[i] > forces[i-1] && forces[i] >= forces[i+1]
            lobes += 1
        end
    end
    @test lobes >= 2
end

@testset "simultaneous chord" begin
    fs = 48000.0
    keys = [mkkey(midi = m, n_strings = 3, f0 = 261.63 * 2^((m - 60) / 12), B = 1e-4,
        n_partials = 3, sigma_int = 0.4, sigma_damped = 0.4, gamma_v = 40.0) for m in (60, 64, 67)]
    model = PhysicalPianoModel(keys, mkboard(n_coupled = 1, mu = 0.3), mklaw())
    state = PhysicalState(model, fs)
    for m in (60, 64, 67)
        apply_event!(state, PhysicalEvent(1, PHYS_ON, m, 70.0))
    end
    for _ in 1:round(Int, 0.03 * fs)
        step_sample!(state)
    end
    @test !any(hammer_state(state, m).in_contact for m in (60, 64, 67))
    E1 = mechanical_energy(state)
    @test E1 > 0
    Eprev = E1
    ok = true
    finite = true
    for _ in 1:round(Int, 0.25 * fs)
        out = step_sample!(state)
        all(isfinite, out) || (finite = false)
        E = mechanical_energy(state)
        E <= Eprev + 1e-13 * E1 || (ok = false)
        Eprev = E
    end
    @test ok && finite
end

@testset "re-striking a ringing string" begin
    fs = 48000.0
    key = mkkey(sigma_int = 0.4, sigma_damped = 0.4, gamma_v = 40.0)
    model = PhysicalPianoModel([key], mkboard(n_coupled = 0), mklaw())
    state = PhysicalState(model, fs)
    apply_event!(state, PhysicalEvent(1, PHYS_ON, 48, 90.0))
    n1 = round(Int, 0.1 * fs)
    for _ in 1:n1
        step_sample!(state)
    end
    Ebefore = mechanical_energy(state)
    @test Ebefore > 0
    apply_event!(state, PhysicalEvent(1, PHYS_ON, 48, 90.0))
    for _ in 1:n1
        step_sample!(state)
    end
    @test !hammer_state(state, 48).in_contact
    Eafter = mechanical_energy(state)
    @test isfinite(Eafter) && Eafter > Ebefore       # the second strike added energy
    for _ in 1:round(Int, 0.2 * fs)
        l, r = step_sample!(state)
        @test isfinite(l) && isfinite(r)
    end
    @test isfinite(mechanical_energy(state))
end

@testset "P-007 coupled soundboard resonance" begin
    fs = 48000.0
    key = mkkey(n_strings = 1, f0 = 130.5, B = 1e-4, n_partials = 1, sigma_int = 0.2,
        sigma_damped = 0.2, gamma_v = 30.0)
    coupled = mkboard(modes = [(125.5, 8.5), (800.0, 4.0)], n_coupled = 1, mu = 1.0)
    flat = mkboard(modes = [(125.5, 8.5), (800.0, 4.0)], n_coupled = 0)
    tsc, Esc = decay_curve(PhysicalPianoModel([key], coupled, mklaw()), 48, fs, 90.0;
        nsamples = round(Int, 0.45 * fs))
    tsf, Esf = decay_curve(PhysicalPianoModel([key], flat, mklaw()), 48, fs, 90.0;
        nsamples = round(Int, 0.45 * fs))
    r_coupled = window_rate(tsc, Esc, 0.05, 0.4)
    r_flat = window_rate(tsf, Esf, 0.05, 0.4)
    @test r_coupled > 1.25 * r_flat          # the board mode drains the string faster
    # the energy really moves into the board only when it is coupled
    state = PhysicalState(PhysicalPianoModel([key], coupled, mklaw()), fs)
    apply_event!(state, PhysicalEvent(1, PHYS_ON, 48, 90.0))
    for _ in 1:round(Int, 0.1 * fs)
        step_sample!(state)
    end
    Etotal = mechanical_energy(state)
    @test Etotal - sum(string_energies(state, 48)) > 0
    state0 = PhysicalState(PhysicalPianoModel([key], flat, mklaw()), fs)
    apply_event!(state0, PhysicalEvent(1, PHYS_ON, 48, 90.0))
    for _ in 1:round(Int, 0.1 * fs)
        step_sample!(state0)
    end
    E0 = mechanical_energy(state0)
    @test E0 - sum(string_energies(state0, 48)) <= 1e-12 * E0
    # the bridge admittance is passive (real part >= y0) and resonant at the mode
    for f in (1.0, 10.0, 100.0, 125.5, 200.0, 1000.0, 20000.0)
        Y = board_admittance(coupled, f)
        @test isfinite(Y)
        @test real(Y) >= coupled.y0
    end
    grid = collect(100.0:0.05:150.0)
    fpeak = grid[argmax(abs.(board_admittance.(Ref(coupled), grid)))]
    @test abs(fpeak - 125.5) < 2.0
    for f in (1.0, 125.5, 1000.0, 20000.0)
        h1, h2 = board_transfer(coupled, f)
        @test isfinite(h1) && isfinite(h2)
    end
end

@testset "soundboard_from_t012" begin
    path = joinpath(@__DIR__, "..", "results", "salamander", "t012_modal.csv")
    sb = soundboard_from_t012(path)
    @test length(sb.freq_hz) == 334
    @test sb.y0 == DEFAULT_BRIDGE_Y0
    @test sb.n_coupled == count(<(500.0), sb.freq_hz)
    @test all(sb.freq_hz[1:sb.n_coupled] .< 500.0)
    @test all(sb.freq_hz[sb.n_coupled+1:end] .>= 500.0)
    @test all(sb.bridge_mu[1:sb.n_coupled] .== 0.25)
    @test all(iszero, sb.bridge_mu[sb.n_coupled+1:end])
    @test all(sb.sigma .> 0)
    @test all(isfinite, sb.out_re) && all(isfinite, sb.out_im)
    # a struck key renders to finite, non-silent stereo through the measured board
    key = mkkey(n_strings = 3, n_partials = 4, sigma_int = 0.5, sigma_damped = 0.5, gamma_v = 30.0)
    model = PhysicalPianoModel([key], sb, mklaw())
    n = round(Int, 0.1 * 48000)
    A = as_channels(render_physical(model, [PhysicalEvent(1, PHYS_ON, 48, 90.0)], n, 48000.0), n)
    @test all(isfinite, A)
    @test maximum(abs, A) > 0
    for f in (100.0, 250.0, 2000.0)
        h1, h2 = board_transfer(sb, f)
        @test isfinite(h1) && isfinite(h2)
    end
end

@testset "dampers, half pedal and sostenuto" begin
    fs = 48000.0
    spec = (n_strings = 1, B = 1e-4, n_partials = 3, sigma_int = 0.3, sigma_damped = 25.0,
        gamma_v = 30.0)
    damped = mkkey(midi = 60; spec..., f0 = 261.63, has_damper = true)
    undamped = mkkey(midi = 62; spec..., f0 = 293.66, has_damper = false)
    second = mkkey(midi = 64; spec..., f0 = 329.63, has_damper = true)
    model = PhysicalPianoModel([damped, undamped, second], mkboard(n_coupled = 0), mklaw())

    # run an event list (already in sample order) and return the energy of key `probes[sample]`
    function probes_at(events, probes)
        state = PhysicalState(model, fs)
        evs = collect(events)
        out = Dict{Int,Float64}()
        idx = 1
        for i in 1:maximum(keys(probes))
            while idx <= length(evs) && evs[idx].sample <= i
                apply_event!(state, evs[idx])
                idx += 1
            end
            step_sample!(state)
            if haskey(probes, i)
                m = probes[i]
                out[i] = m == 0 ? mechanical_energy(state) : sum(string_energies(state, m))
            end
        end
        return out
    end

    n_off = round(Int, 0.06 * fs)          # just after the key release
    n_end = round(Int, 0.30 * fs)
    on60 = PhysicalEvent(1, PHYS_ON, 60, 80.0)
    off60 = PhysicalEvent(round(Int, 0.05 * fs), PHYS_OFF, 60, 0.0)
    # PHYS_OFF damps a damped key
    p = probes_at([on60, off60], Dict(n_off => 60, n_end => 60))
    r_damped = p[n_end] / p[n_off]
    @test r_damped < 0.05
    # ... leaves an undamped key ringing
    p = probes_at([PhysicalEvent(1, PHYS_ON, 62, 80.0),
                   PhysicalEvent(round(Int, 0.05 * fs), PHYS_OFF, 62, 0.0)],
                  Dict(n_off => 62, n_end => 62))
    @test p[n_end] / p[n_off] > 0.5
    # ... and PHYS_SUSTAIN = 1.0 holds a released damped key
    p = probes_at([PhysicalEvent(1, PHYS_SUSTAIN, 0, 1.0), on60, off60],
                  Dict(n_off => 60, n_end => 60))
    r_sustain = p[n_end] / p[n_off]
    @test r_sustain > 0.5
    # half pedal 0.5 (inside [0.35, 0.65]) decays between free and fully damped
    p = probes_at([PhysicalEvent(1, PHYS_SUSTAIN, 0, 0.5), on60, off60],
                  Dict(n_off => 60, n_end => 60))
    r_half = p[n_end] / p[n_off]
    @test r_damped < r_half < r_sustain
    # sostenuto catches only keys held when it goes down
    n1 = round(Int, 0.35 * fs)
    n2 = round(Int, 0.6 * fs)
    sost_down = PhysicalEvent(round(Int, 0.05 * fs), PHYS_SOSTENUTO, 0, 0.8)
    off60_late = PhysicalEvent(round(Int, 0.055 * fs), PHYS_OFF, 60, 0.0)
    p = probes_at([on60, sost_down, off60_late], Dict(round(Int, 0.09 * fs) => 60, n1 => 60))
    @test p[n1] / p[round(Int, 0.09 * fs)] > 0.4          # caught and held
    p = probes_at([sost_down, PhysicalEvent(round(Int, 0.06 * fs), PHYS_ON, 64, 80.0),
                   PhysicalEvent(round(Int, 0.09 * fs), PHYS_OFF, 64, 0.0)],
                  Dict(round(Int, 0.095 * fs) => 64, n1 => 64))
    @test p[n1] / p[round(Int, 0.095 * fs)] < 0.02         # struck later: damped
    # releasing the sostenuto lets the caught key damp
    p = probes_at([on60, sost_down, off60_late, PhysicalEvent(n1, PHYS_SOSTENUTO, 0, 0.2)],
                  Dict(n1 => 60, n2 => 60))
    @test p[n2] / p[n1] < 0.01
end

@testset "sympathetic resonance through the bridge" begin
    fs = 48000.0
    low = mkkey(midi = 48, n_strings = 1, f0 = 130.81, B = 1e-4, n_partials = 3,
        sigma_int = 0.3, sigma_damped = 0.3, gamma_v = 80.0, has_damper = true)
    high = mkkey(midi = 60, n_strings = 1, f0 = 261.63, B = 1e-4, n_partials = 3,
        sigma_int = 0.3, sigma_damped = 0.3, gamma_v = 80.0, has_damper = true)
    board = mkboard(modes = [(135.0, 1.0), (262.0, 1.0)], n_coupled = 2, mu = 0.4)
    model = PhysicalPianoModel([low, high], board, mklaw())
    state = PhysicalState(model, fs)
    apply_event!(state, PhysicalEvent(1, PHYS_SUSTAIN, 0, 1.0))   # lifts key 60's damper
    apply_event!(state, PhysicalEvent(1, PHYS_ON, 48, 90.0))
    @test sum(string_energies(state, 60)) == 0.0                 # silent start
    for _ in 1:round(Int, 0.25 * fs)
        step_sample!(state)
    end
    Eb1 = sum(string_energies(state, 60))
    @test Eb1 > 0.0                                               # driven via the bridge
    for _ in 1:round(Int, 0.45 * fs)
        step_sample!(state)
    end
    Eb2 = sum(string_energies(state, 60))
    @test Eb2 > Eb1                                               # and still growing
    @test Eb2 > 1e-7 * sum(string_energies(state, 48))
end

@testset "edge cases" begin
    fs = 48000.0
    model = PhysicalPianoModel([mkkey()], mkboard(n_coupled = 0), mklaw())
    n = 500
    @test mechanical_energy(PhysicalState(model, fs)) == 0.0
    @test all(iszero, string_energies(PhysicalState(model, fs), 48))
    # empty event list renders silence
    A = render_physical(model, PhysicalEvent[], n, fs)
    @test all(iszero, A) && all(isfinite, A)
    # zero samples: no crash, empty finite output
    @test all(iszero, render_physical(model, PhysicalEvent[], 0, fs))
    r0 = simulate_physical(model, PhysicalEvent[], 0, fs)
    @test all(iszero, r0.audio)
    # unusable note events are ignored
    for ev in (PhysicalEvent(1, PHYS_ON, 5, 80.0),         # below the keyboard
               PhysicalEvent(1, PHYS_ON, 200, 80.0),       # above it
               PhysicalEvent(1, PHYS_ON, 60, 80.0),        # not in this model
               PhysicalEvent(1, PHYS_ON, 48, 0.0),         # zero velocity
               PhysicalEvent(1, PHYS_ON, 48, -3.0),        # negative velocity
               PhysicalEvent(1, PHYS_ON, 48, NaN))          # NaN velocity
        @test all(iszero, render_physical(model, [ev], n, fs))
    end
    # pedal events with NaN travel are clamped, not fatal
    A = render_physical(model, [PhysicalEvent(1, PHYS_SUSTAIN, 0, NaN),
        PhysicalEvent(1, PHYS_SOFT, 0, NaN), PhysicalEvent(1, PHYS_SOSTENUTO, 0, NaN),
        PhysicalEvent(1, PHYS_ON, 48, 80.0)], n, fs)
    @test all(isfinite, A) && maximum(abs, A) > 0
    # PHYS_OFF on a key that never sounded
    @test all(iszero, render_physical(model, [PhysicalEvent(1, PHYS_OFF, 48, 0.0)], n, fs))
    # record flags return finite, well-shaped signals
    r = simulate_physical(model, [PhysicalEvent(1, PHYS_ON, 48, 80.0)], n, fs;
        record_energy = true, record_bridge = true, record_hammer = true)
    @test length(r.energy) >= n && all(isfinite, r.energy) && all(e -> e >= 0, r.energy)
    @test length(r.bridge_force) >= n && all(isfinite, r.bridge_force)
    @test all(v -> all(isfinite, v), values(r.hammer_force))
end

@testset "fit_hammer_params recovers synthetic onsets" begin
    fs = 44100.0
    N = 2205                                        # 50 ms onset window
    truth = HammerParams(mass_kg = 0.008, felt_k = 2.0e9, felt_p = 2.8, felt_alpha = 0.0,
        strike_pos = 0.13, width_ratio = 0.012, pol_angle = 0.15, uc_felt_scale = 0.75)
    start = HammerParams(mass_kg = 0.008, felt_k = 5.0e8, felt_p = 2.3, felt_alpha = 0.0,
        strike_pos = 0.09, width_ratio = 0.020, pol_angle = 0.15, uc_felt_scale = 0.75)
    keyfor(h) = mkkey(n_strings = 3, f0 = 130.81, B = 1e-4, n_partials = 4, sigma_int = 1.0,
        sigma_damped = 1.0, gamma_v = 40.0, gamma_h_ratio = 0.15, hammer = h)
    # flat mic feedthrough: per-partial levels of either channel are the bridge force levels
    sb = mkboard(modes = [(30.0, 1.0)], n_coupled = 0, gain = 1e-6, direct = [1.0, 1.0])
    vl = mklaw()
    vels = [30.0, 80.0, 120.0]
    freqs = [keyfor(truth).freq_hz[1, 1, i] for i in 1:4]
    function onset_levels(model)
        L = Matrix{Float64}(undef, 3, 4)
        for (i, vel) in enumerate(vels)
            A = as_channels(render_physical(model, [PhysicalEvent(1, PHYS_ON, 48, vel)], N, fs), N)
            L[i, :] .= [20 * log10(dft_amp(A[1, :], f, fs) + 1e-30) for f in freqs]
        end
        return L
    end
    target = onset_levels(PhysicalPianoModel([keyfor(truth)], sb, vl))
    res = fit_hammer_params(keyfor(start), sb, vl, vels, target, fs; n_samples = N, max_evals = 200)
    @test isfinite(res.rms_db)
    @test res.rms_db < 1.5                          # spectra matched within 1.5 dB RMS
    @test abs(res.hammer.strike_pos - 0.13) < 0.03  # parameters recovered
    @test abs(res.hammer.felt_p - 2.8) < 0.35
    @test abs(log10(res.hammer.felt_k) - log10(2.0e9)) < 0.5
    @test res.hammer.width_ratio > 0 && isfinite(res.hammer.width_ratio)
    # the refitted hammer reproduces the target spectra (per-layer offset removed)
    refit = onset_levels(PhysicalPianoModel([keyfor(res.hammer)], sb, vl))
    for i in 1:3
        d = vec(refit[i, :]) .- vec(target[i, :])
        @test sqrt(sum(abs2, d .- sum(d) / length(d)) / length(d)) < 1.5
    end
end

@testset "review regression tests (GLM-5.3 P1c, P2b, P3a, P3d)" begin
    # P1c/P1d: zero-mu mode inside 1:n_coupled and soundboard_from_t012(mu_scale=0.0) stay passive
    fs = 48000.0
    key = mkkey(n_strings = 1, f0 = 130.0, B = 0.0, n_partials = 1,
        sigma_int = 0.0, sigma_damped = 0.0, gamma_v = 20.0)
    sb_mixed = SoundboardModal(0.0, 2, [125.0, 250.0], [0.0, 0.0], [0.4, 0.0],
        fill(1e-3, 2, 2), zeros(2, 2), [0.0, 0.0])
    st = PhysicalState(PhysicalPianoModel([key], sb_mixed, mklaw()), fs)
    set_mode_state!(st, 48, 1, 1, 1, 0.0, 0.012)
    E0 = mechanical_energy(st)
    Emax = E0
    for _ in 1:4000
        step_sample!(st)
        Emax = max(Emax, mechanical_energy(st))
    end
    @test abs(Emax - E0) <= 1e-10 * E0

    t012_path = joinpath(@__DIR__, "..", "results", "salamander", "t012_modal.csv")
    sb0 = soundboard_from_t012(t012_path; y0 = 0.0, mu_scale = 0.0)
    @test sb0.n_coupled == 0
    st0 = PhysicalState(PhysicalPianoModel([key], sb0, mklaw()), fs)
    set_mode_state!(st0, 48, 1, 1, 1, 0.0, 0.012)
    E0b = mechanical_energy(st0)
    for _ in 1:1000
        step_sample!(st0)
    end
    @test abs(mechanical_energy(st0) - E0b) <= 1e-10 * E0b

    # P2b: coupled high-frequency board mode discrete radiation matches board_transfer
    f_hi, sig_hi, mu_hi = 8000.0, 80.0, 0.25
    sb_hi = SoundboardModal(0.0, 1, [f_hi], [sig_hi], [mu_hi],
        fill(1.0 / mu_hi, 2, 1), zeros(2, 1), [0.0, 0.0])
    st_hi = PhysicalState(PhysicalPianoModel([key], sb_hi, mklaw()), fs)
    n_ir = 4096
    ir = zeros(n_ir)
    for t in 1:n_ir
        l, _ = PhysicalPiano.advance_board!(st_hi.board, t == 1 ? fs : 0.0, sb_hi.direct_gain)
        ir[t] = l
    end
    H_disc = sum(ir[t] * cis(-2pi * f_hi * (t - 1) / fs) for t in 1:n_ir) / fs
    H_ana = board_transfer(sb_hi, f_hi)[1]
    @test abs(20 * log10(abs(H_disc) / abs(H_ana))) < 0.1

    # P3a: solve_hammer_force rejects negative A/B and NaN inputs
    @test_throws ArgumentError solve_hammer_force(1e-3, 1.0, -1e-6, 1e-3, 1e9, 3.0, 0.0)
    @test_throws ArgumentError solve_hammer_force(1e-3, 1.0, 1e-6, -1e-3, 1e9, 3.0, 0.0)
    @test_throws ArgumentError solve_hammer_force(NaN, 1.0, 1e-6, 1e-3, 1e9, 3.0, 0.0)

    # P3d: simulate_physical rejects 0-based or negative sample indices
    @test_throws ArgumentError simulate_physical(
        PhysicalPianoModel([key], sb_mixed, mklaw()),
        [PhysicalEvent(0, PHYS_ON, 48, 80.0)], 64, fs)
end

end
