# Spec-driven tests of T-061 (InstrumentsTraining.Piano.PhysicalFit), written from the module
# specification before the implementation exists: this file has not been run against a
# passing implementation. It covers the frozen leakage-free split and its guard, the exact
# single-key forward (`render_single_note_trace` against `render_physical`) and the discrete
# reverse-mode adjoint (`backprop_single_note`) against central differences of every
# parameter, the multi-resolution STFT loss and its gradient, the soundboard forward pass and
# its gradient, the smooth keyboard parameterisation (PhysicalCurveParam: format-v8 box,
# passivity, pack/unpack, pullback, regularisation) and synthetic single-note refinement.
using Test
using InstrumentsTraining.Piano.PhysicalPiano
using InstrumentsTraining.Piano.PhysicalFit
using InstrumentsTraining.NoteFit
using InstrumentsTraining.EvalProtocol
using Random

@testset "T-061 PhysicalFit" begin

# --- fixtures -----------------------------------------------------------------------------

# Everything is synthetic and tiny: two or three strings, four or five partials, six board
# modes of which two couple back to the bridge, 800 samples at 16 kHz.
FS = 16_000.0
NS = 800
LAW = VelocityLaw(0.4, 5.0, 2.5)

# A key with explicit physical parameters. `felt_alpha` is non-zero so the Hunt-Crossley
# term is active; the damper rates are far apart so perturbing `sigma_int` stays legal.
function mkkey(; midi = 48, n_strings = 2, f0 = 110.0, B = 1.0e-4, n_partials = 4,
        sigma_int = 0.4, sigma_damped = 3.0, gamma_v = 40.0, gamma_h_ratio = 0.15,
        has_damper = false, detune_cents = nothing, pol_detune_cents = 1.0,
        hammer = HammerParams(felt_k = 2.0e9, felt_p = 2.8, felt_alpha = 0.15,
            strike_pos = 0.12, width_ratio = 0.012, pol_angle = 0.15, uc_felt_scale = 0.75))
    build_key_physical(midi = midi, n_strings = n_strings, f0_hz = f0, B = B,
        n_partials = n_partials, sigma_int = sigma_int, sigma_damped = sigma_damped,
        gamma_v = gamma_v, gamma_h_ratio = gamma_h_ratio, has_damper = has_damper,
        detune_cents = detune_cents, pol_detune_cents = pol_detune_cents, hammer = hammer)
end

# Six board modes at 140 Hz … 5.2 kHz; the first `n_coupled` couple to the bridge, the rest
# radiate only. Both output channels see a different radiation pattern.
function mkboard(; y0 = DEFAULT_BRIDGE_Y0, n_coupled = 2, mu = 0.2, gain = 3.0e-3,
        direct = [0.4, 0.25])
    freqs = [140.0, 380.0, 900.0, 1900.0, 3300.0, 5200.0]
    sigmas = [3.0, 5.0, 8.0, 14.0, 26.0, 40.0]
    m = length(freqs)
    SoundboardModal(y0, n_coupled, freqs, sigmas, [i <= n_coupled ? mu : 0.0 for i in 1:m],
        gain .* [1.0 -0.4 0.7 0.2 -0.6 0.3; -0.5 0.9 0.1 -0.8 0.4 0.6],
        gain .* [0.3 0.6 -0.2 0.5 0.9 -0.1; -0.7 0.2 0.8 -0.3 0.5 0.4], collect(direct))
end

# A whole keyboard: 88 keys, four partials each, six board modes of which two couple.
function smallpiano()
    keys = [build_key_physical(midi = k, n_strings = yamaha_c5_string_count(k),
                modal_mass_kg = yamaha_c5_modal_mass(k), f0_hz = 440.0 * 2.0^((k - 69) / 12),
                B = 1.0e-4, n_partials = 4, sigma_int = 0.4, sigma_damped = 1.5,
                gamma_v = 40.0, has_damper = k < 90,
                hammer = HammerParams(felt_k = 4.0e9, felt_p = 2.8, felt_alpha = 0.1,
                    strike_pos = 0.12, width_ratio = 0.01, pol_angle = 0.15,
                    uc_felt_scale = 0.75)) for k in 21:108]
    PhysicalPianoModel(keys, mkboard(), VelocityLaw(0.4, 5.0, 2.5))
end

keyat(m::PhysicalPianoModel, midi::Int) = m.keys[findfirst(k -> k.midi == midi, m.keys)]

# the reference audio of one note through the plain physical renderer
function refaudio(key, sb, law, vel, n, fs; soft = 0.0)
    events = soft > 0 ? [PhysicalEvent(1, PHYS_SOFT, 0, soft),
                         PhysicalEvent(1, PHYS_ON, key.midi, vel)] :
                        [PhysicalEvent(1, PHYS_ON, key.midi, vel)]
    render_physical(PhysicalPianoModel([key], sb, law), events, n, fs)
end

# the same note through the differentiable path
singletrace(key, sb, law, vel; n = NS, fs = FS, soft = 0.0, checkpoint = 1024) =
    render_single_note_trace(key, sb, law, vel, n, fs; soft = soft, checkpoint = checkpoint)

singlenote(key, sb, law, vel; kw...) = singletrace(key, sb, law, vel; kw...).audio

# L = Σ audio .* dy, the scalar whose gradient `backprop_single_note` returns
noteloss(key, sb, law, vel, dy; soft = 0.0, n = NS, fs = FS) =
    sum(singlenote(key, sb, law, vel; n = n, fs = fs, soft = soft) .* dy)

# central difference of L at x0 with step h
fdiff(L, x0, h) = (L(x0 + h) - L(x0 - h)) / (2h)

# a relative step for a parameter of size x0 (0.001 %, floored so tiny values still move)
relstep(x0) = 1.0e-5 * max(abs(x0), 1.0e-3)

# `A` with the entry at linear index `i` (or CartesianIndex) replaced by `v`
atindex(A, i, v) = (B = copy(A); B[i] = v; B)

# the model pieces with one thing replaced, rebuilt through the validating constructors
keywith(k::KeyPhysical; mass = k.modal_mass_kg, freq = k.freq_hz, sigma_int = k.sigma_int,
        bridge_gamma = k.bridge_gamma, hammer = k.hammer) =
    KeyPhysical(k.midi, k.n_strings, k.has_damper, mass, k.n_partials, freq, sigma_int,
        k.sigma_damped, bridge_gamma, hammer)

boardwith(sb::SoundboardModal; y0 = sb.y0, freq = sb.freq_hz, sigma = sb.sigma,
        mu = sb.bridge_mu, re = sb.out_re, im = sb.out_im, direct = sb.direct_gain) =
    SoundboardModal(y0, sb.n_coupled, freq, sigma, mu, re, im, direct)

lawwith(law::VelocityLaw; v_min = law.v_min, v_max = law.v_max, gamma = law.gamma) =
    VelocityLaw(v_min, v_max, gamma)

# `H` with the single field `s` set to `v`
function hammerwith(H::HammerParams, s::Symbol, v::Real)
    d = Dict{Symbol,Float64}(:mass_kg => H.mass_kg, :felt_k => H.felt_k, :felt_p => H.felt_p,
        :felt_alpha => H.felt_alpha, :strike_pos => H.strike_pos,
        :width_ratio => H.width_ratio, :pol_angle => H.pol_angle,
        :uc_felt_scale => H.uc_felt_scale)
    d[s] = v
    HammerParams(; d...)
end

# every field of a NoteGrad is (exactly) zero, scalars and arrays alike
allzero(g::NoteGrad) =
    all(f -> (x = getfield(g, f); x isa Number ? iszero(x) : all(iszero, x)),
        fieldnames(NoteGrad))

# … and every field is finite
allfinite(g::NoteGrad) =
    all(f -> (x = getfield(g, f); x isa Number ? isfinite(x) : all(isfinite, x)),
        fieldnames(NoteGrad))

# two gradients agree in every field
grads_agree(a::NoteGrad, b::NoteGrad; rtol = 1.0e-10, atol = 1.0e-13) =
    all(f -> isapprox(getfield(a, f), getfield(b, f); rtol = rtol, atol = atol),
        fieldnames(NoteGrad))

# a refusal of an invalid argument, whichever documented error type is used
function refusal(f)
    try
        f()
        return false
    catch e
        return e isa ArgumentError || e isa DimensionMismatch
    end
end

# the board's forward pass exactly as the engine runs it: an impulse train in, audio out
function boardref(sb, F, fs)
    bank = PhysicalPiano.BoardBank(sb, fs)
    a = zeros(length(F), 2)
    for t in eachindex(F)
        a[t, 1], a[t, 2] = PhysicalPiano.advance_board!(bank, F[t], sb.direct_gain)
    end
    a
end

# the format-v8 physical invariants the curve parameterisation must never leave
function physical_ok(m::PhysicalPianoModel)
    law = m.velocity_law
    ok = 0.10 <= law.v_min <= 0.80 && 2.5 <= law.v_max <= 7.0 &&
         0.40 <= law.gamma <= 2.50
    for k in m.keys
        H = k.hammer
        ok &= 1.8 <= H.felt_p <= 4.2 && 0.06 <= H.strike_pos <= 0.22 &&
              0.008 <= H.width_ratio <= 0.075 && 0.0 <= H.felt_alpha <= 0.4 &&
              0.02 <= H.pol_angle <= 0.60 && 4.0e-5 <= k.modal_mass_kg <= 0.25 &&
              H.felt_k > 0.0 && 0.0 < H.uc_felt_scale <= 1.0
        ok &= all(isfinite, k.freq_hz) && all(>(0.0), k.freq_hz) &&
              all(>(0.0), k.sigma_int) && all(k.sigma_int .<= k.sigma_damped) &&
              all(isfinite, k.sigma_damped) && all(>=(0.0), k.bridge_gamma)
    end
    sb = m.soundboard
    nc = sb.n_coupled
    ok &= sb.y0 > 0.0 && all(>(0.0), sb.sigma) && all(>=(0.0), sb.bridge_mu[1:nc]) &&
          all(iszero, sb.bridge_mu[(nc + 1):end])
    ok
end

# zero excitation: the total mechanical energy must never rise
function passive(m::PhysicalPianoModel; fs = FS, n = 500, midi = 45)
    st = PhysicalState(m, fs)
    key = m.keys[findfirst(k -> k.midi == midi, m.keys)]
    0.0 < key.freq_hz[1, 1, 1] < 0.49 * fs || return false   # the excited mode must exist
    set_mode_state!(st, midi, 1, 1, 1, 0.0, 0.01)
    E0 = mechanical_energy(st)
    E0 > 0.0 || return false
    prev = E0
    for _ in 1:n
        step_sample!(st)
        E = mechanical_energy(st)
        E <= prev + 1.0e-13 * E0 || return false
        prev = E
    end
    isfinite(prev) && prev <= E0
end

# --- 1. the frozen split ------------------------------------------------------------------

@testset "frozen leakage-free split and its guard" begin
    @test T061_HELD_OUT_KEYS == [30, 51, 60, 69, 78]
    @test T061_HELD_OUT_LAYERS == [3, 6, 10, 14]
    @test T061_HELD_OUT_KEYS == SALAMANDER_HELD_OUT_KEYS
    @test T061_HELD_OUT_LAYERS == SALAMANDER_HELD_OUT_LAYERS
    @test T061_TRAIN_LAYERS == [1, 2, 4, 8, 12, 16]
    @test length(T061_TRAIN_VELOCITIES) == length(T061_TRAIN_LAYERS)
    @test issorted(T061_TRAIN_VELOCITIES)
    @test all(v -> 0 < v <= 127, T061_TRAIN_VELOCITIES)
    @test length(T061_TRAIN_KEYS) == 24
    @test issorted(T061_TRAIN_KEYS)
    @test all(k -> k in 21:3:105, T061_TRAIN_KEYS)
    @test all(k -> 21 <= k <= 107, T061_TRAIN_KEYS)
    @test isempty(intersect(T061_TRAIN_KEYS, T061_HELD_OUT_KEYS))
    @test isempty(intersect(T061_TRAIN_LAYERS, T061_HELD_OUT_LAYERS))
    @test !(108 in T061_TRAIN_KEYS) && !(108 in T061_HELD_OUT_KEYS)
    @test 21 in T061_TRAIN_KEYS && 105 in T061_TRAIN_KEYS  # 24, 27 … 105 minus the held-out

    # the valid 24 × 6 set, and small valid sets, pass the guard
    @test assert_no_leakage(T061_TRAIN_KEYS, T061_TRAIN_LAYERS) === nothing
    @test assert_no_leakage([21], [1]) === nothing
    @test assert_no_leakage([21, 107], [1, 16]) === nothing
    # every held-out key is refused, alone and in an otherwise valid list
    for k in T061_HELD_OUT_KEYS
        @test_throws ArgumentError assert_no_leakage([k], [1])
        @test_throws ArgumentError assert_no_leakage([21, k, 24], [1, 2])
        @test_throws ArgumentError assert_no_leakage(vcat(T061_TRAIN_KEYS, k), T061_TRAIN_LAYERS)
    end
    # the mistuned key 108 and keys outside 21..107 are refused
    @test_throws ArgumentError assert_no_leakage([108], [1])
    for k in (0, 20, 110, -1)
        @test_throws ArgumentError assert_no_leakage([k], [1])
    end
    # every held-out layer is refused, and layers outside 1..16
    for l in T061_HELD_OUT_LAYERS
        @test_throws ArgumentError assert_no_leakage([21], [l])
        @test_throws ArgumentError assert_no_leakage([21, 24], [1, l])
    end
    for l in (0, 17, -2)
        @test_throws ArgumentError assert_no_leakage([21], [l])
    end
    # duplicates and empty lists
    @test_throws ArgumentError assert_no_leakage([21, 21], [1])
    @test_throws ArgumentError assert_no_leakage([21, 24], [1, 1])
    @test_throws ArgumentError assert_no_leakage(Int[], [1])
    @test_throws ArgumentError assert_no_leakage([21], Int[])
    @test_throws ArgumentError assert_no_leakage(Int[], Int[])
end

# --- 2. forward parity --------------------------------------------------------------------

@testset "single-note forward parity and refusals" begin
    key1 = mkkey(n_strings = 1, n_partials = 5,
        hammer = HammerParams(felt_k = 3.0e9, felt_p = 2.6, felt_alpha = 0.2,
            strike_pos = 0.10, width_ratio = 0.02))
    key3 = mkkey(n_strings = 3, n_partials = 4, detune_cents = [0.0, 1.7, -1.3],
        pol_detune_cents = 0.8,
        hammer = HammerParams(felt_k = 1.5e9, felt_p = 3.0, felt_alpha = 0.1,
            strike_pos = 0.13, width_ratio = 0.015))
    sb = mkboard()

    # 1- and 3-string keys, with and without the una corda pedal
    for key in (key1, key3), soft in (0.0, 0.7), vel in (40.0, 110.0)
        r = singletrace(key, sb, LAW, vel; soft = soft)
        @test size(r.audio) == (NS, 2)
        @test all(isfinite, r.audio)
        ref = refaudio(key, sb, LAW, vel, NS, FS; soft = soft)
        @test maximum(abs, ref) > 0                    # the fixture really sounds
        @test maximum(abs.(r.audio .- ref)) < 1e-12
    end
    # … and the soft pedal is not a no-op
    @test maximum(abs.(singlenote(key3, sb, LAW, 90.0) .-
                       singlenote(key3, sb, LAW, 90.0; soft = 0.7))) > 0

    # the checkpoint size never changes the forward signal
    a7 = singletrace(key3, sb, LAW, 90.0; checkpoint = 7).audio
    a1024 = singletrace(key3, sb, LAW, 90.0; checkpoint = 1024).audio
    @test maximum(abs.(a7 .- a1024)) < 1e-12

    # zero velocity: exact silence and an all-zero gradient
    rng = MersenneTwister(1)
    for key in (key1, key3), soft in (0.0, 0.5)
        r = singletrace(key, sb, LAW, 0.0; soft = soft)
        @test size(r.audio) == (NS, 2)
        @test all(iszero, r.audio)
        g = backprop_single_note(r.trace, randn(rng, NS, 2))
        @test allzero(g)
        @test size(g.dfreq_hz) == size(key.freq_hz)
        @test length(g.dsb_freq_hz) == length(sb.freq_hz)
    end

    # partials and board modes at or above 0.49 fs are culled, and the forward still matches
    keyhi = mkkey(midi = 76, n_strings = 1, f0 = 2000.0, B = 0.0, n_partials = 6,
        sigma_int = 0.5, sigma_damped = 2.0)
    @test all(n -> keyhi.freq_hz[1, 1, n] < 0.49 * FS, 1:3)
    @test all(n -> keyhi.freq_hz[1, 1, n] >= 0.49 * FS, 4:6)
    @test maximum(abs.(singlenote(keyhi, sb, LAW, 90.0) .-
                       refaudio(keyhi, sb, LAW, 90.0, NS, FS))) < 1e-12

    # one sample is enough
    @test size(render_single_note_trace(key1, sb, LAW, 90.0, 1, FS).audio) == (1, 2)

    # invalid arguments are refused
    @test_throws ArgumentError render_single_note_trace(key1, sb, LAW, 90.0, 0, FS)
    @test_throws ArgumentError render_single_note_trace(key1, sb, LAW, 90.0, -5, FS)
    for fs in (0.0, -16_000.0, NaN, Inf)
        @test_throws ArgumentError render_single_note_trace(key1, sb, LAW, 90.0, NS, fs)
    end
    for vel in (-0.5, 127.5, NaN, Inf)
        @test_throws ArgumentError render_single_note_trace(key1, sb, LAW, vel, NS, FS)
    end
    for soft in (-0.1, 1.1, NaN, Inf)
        @test_throws ArgumentError render_single_note_trace(key1, sb, LAW, 90.0, NS, FS;
            soft = soft)
    end
    for cp in (0, -3)
        @test_throws ArgumentError render_single_note_trace(key1, sb, LAW, 90.0, NS, FS;
            checkpoint = cp)
    end

    # a wrongly shaped or non-finite `dy` is refused
    tr = singletrace(key3, sb, LAW, 90.0).trace
    dy = randn(MersenneTwister(2), NS, 2)
    @test allfinite(backprop_single_note(tr, dy))
    @test refusal(() -> backprop_single_note(tr, randn(MersenneTwister(3), NS, 3)))
    @test refusal(() -> backprop_single_note(tr, randn(MersenneTwister(3), NS + 1, 2)))
    @test refusal(() -> backprop_single_note(tr, randn(MersenneTwister(3), NS)))
    badnan = copy(dy)
    badnan[3, 1] = NaN
    @test_throws ArgumentError backprop_single_note(tr, badnan)
    badinf = copy(dy)
    badinf[7, 2] = Inf
    @test_throws ArgumentError backprop_single_note(tr, badinf)
end

# --- 3. the exact adjoint ----------------------------------------------------------------

@testset "exact adjoint against central differences" begin
    key = mkkey(n_strings = 2, n_partials = 4)
    sb = mkboard(n_coupled = 2, mu = 0.2)
    vel = 90.0
    soft = 0.6                    # keeps `uc_felt_scale` active in the felt stiffness
    rng = MersenneTwister(11)
    dy = randn(rng, NS, 2) ./ sqrt(NS)
    tr = render_single_note_trace(key, sb, LAW, vel, NS, FS; soft = soft)
    g = backprop_single_note(tr.trace, dy)
    @test allfinite(g)
    @test size(g.dfreq_hz) == (key.n_strings, 2, key.n_partials)
    @test size(g.dsigma_int) == size(key.freq_hz) == size(g.dbridge_gamma)
    @test length(g.ddirect_gain) == 2
    @test length(g.dsb_freq_hz) == length(sb.freq_hz)
    @test length(g.dsb_sigma) == length(sb.bridge_mu) == length(g.dsb_bridge_mu)
    @test size(g.dout_re) == size(sb.out_re) == size(g.dout_im)

    L = (k, b, l) -> noteloss(k, b, l, vel, dy; soft = soft)

    # velocity law
    h = relstep(LAW.v_min)
    @test g.dv_min ≈ fdiff(x -> L(key, sb, lawwith(LAW; v_min = x)), LAW.v_min, h) rtol = 1e-5 atol = 1e-7
    h = relstep(LAW.v_max)
    @test g.dv_max ≈ fdiff(x -> L(key, sb, lawwith(LAW; v_max = x)), LAW.v_max, h) rtol = 1e-5 atol = 1e-7
    h = relstep(LAW.gamma)
    @test g.dgamma ≈ fdiff(x -> L(key, sb, lawwith(LAW; gamma = x)), LAW.gamma, h) rtol = 1e-5 atol = 1e-7

    # every hammer parameter, `uc_felt_scale` and `felt_alpha` included
    H = key.hammer
    for (s, gv) in ((:mass_kg, g.dmass_kg), (:felt_k, g.dfelt_k), (:felt_p, g.dfelt_p),
                    (:felt_alpha, g.dfelt_alpha), (:strike_pos, g.dstrike_pos),
                    (:width_ratio, g.dwidth_ratio), (:pol_angle, g.dpol_angle),
                    (:uc_felt_scale, g.duc_felt_scale))
        x0 = getfield(H, s)
        f = x -> L(keywith(key; hammer = hammerwith(H, s, x)), sb, LAW)
        @test gv ≈ fdiff(f, x0, relstep(x0)) rtol = 1e-5 atol = 1e-7
    end
    @test !iszero(g.duc_felt_scale) && !iszero(g.dfelt_alpha)   # neither term is frozen

    # modal mass and the modal tables, on two modes of the first string and one of the second
    @test g.dmodal_mass_kg ≈
          fdiff(x -> L(keywith(key; mass = x), sb, LAW), key.modal_mass_kg,
              relstep(key.modal_mass_kg)) rtol = 1e-5 atol = 1e-7
    for (s, q, n) in ((1, 1, 1), (1, 2, 2), (2, 1, 3))
        i = LinearIndices(key.freq_hz)[s, q, n]
        x0 = key.freq_hz[i]
        @test g.dfreq_hz[i] ≈
              fdiff(x -> L(keywith(key; freq = atindex(key.freq_hz, i, x)), sb, LAW),
                  x0, relstep(x0)) rtol = 1e-5 atol = 1e-7
        x0 = key.sigma_int[i]
        @test g.dsigma_int[i] ≈
              fdiff(x -> L(keywith(key; sigma_int = atindex(key.sigma_int, i, x)), sb, LAW),
                  x0, relstep(x0)) rtol = 1e-5 atol = 1e-7
        x0 = key.bridge_gamma[i]
        @test g.dbridge_gamma[i] ≈
              fdiff(x -> L(keywith(key; bridge_gamma = atindex(key.bridge_gamma, i, x)), sb,
                      LAW), x0, relstep(x0)) rtol = 1e-5 atol = 1e-7
    end

    # the board: bridge admittance, radiating modes, coupled bridge masses, direct gain
    @test g.dy0 ≈ fdiff(x -> L(key, boardwith(sb; y0 = x), LAW), sb.y0, relstep(sb.y0)) rtol = 1e-5 atol = 1e-7
    for i in (1, 2, 5)                       # coupled modes 1 and 2, uncoupled mode 5
        x0 = sb.freq_hz[i]
        @test g.dsb_freq_hz[i] ≈
              fdiff(x -> L(key, boardwith(sb; freq = atindex(sb.freq_hz, i, x)), LAW), x0,
                  relstep(x0)) rtol = 1e-5 atol = 1e-7
        x0 = sb.sigma[i]
        @test g.dsb_sigma[i] ≈
              fdiff(x -> L(key, boardwith(sb; sigma = atindex(sb.sigma, i, x)), LAW), x0,
                  relstep(x0)) rtol = 1e-5 atol = 1e-7
    end
    for i in 1:sb.n_coupled
        x0 = sb.bridge_mu[i]
        @test g.dsb_bridge_mu[i] ≈
              fdiff(x -> L(key, boardwith(sb; mu = atindex(sb.bridge_mu, i, x)), LAW), x0,
                  relstep(x0)) rtol = 1e-5 atol = 1e-7
    end
    @test all(iszero, g.dsb_bridge_mu[(sb.n_coupled + 1):end])
    for (c, m) in ((1, 1), (2, 3), (1, 5))
        x0 = sb.out_re[c, m]
        @test g.dout_re[c, m] ≈
              fdiff(x -> L(key, boardwith(sb; re = atindex(sb.out_re, CartesianIndex(c, m), x)),
                      LAW), x0, relstep(x0)) rtol = 1e-5 atol = 1e-7
        x0 = sb.out_im[c, m]
        @test g.dout_im[c, m] ≈
              fdiff(x -> L(key, boardwith(sb; im = atindex(sb.out_im, CartesianIndex(c, m), x)),
                      LAW), x0, relstep(x0)) rtol = 1e-5 atol = 1e-7
    end
    for c in 1:2
        x0 = sb.direct_gain[c]
        @test g.ddirect_gain[c] ≈
              fdiff(x -> L(key, boardwith(sb; direct = atindex(sb.direct_gain, c, x)), LAW),
                  x0, relstep(x0)) rtol = 1e-5 atol = 1e-7
    end

    # a culled mode (>= 0.49 fs) gets exactly zero, a live one does not
    keyhi = mkkey(midi = 76, n_strings = 1, f0 = 2000.0, B = 0.0, n_partials = 6,
        sigma_int = 0.5, sigma_damped = 2.0)
    ghi = backprop_single_note(singletrace(keyhi, sb, LAW, 90.0).trace, dy)
    for n in 4:6
        @test ghi.dfreq_hz[1, 1, n] == 0.0
        @test ghi.dsigma_int[1, 1, n] == 0.0
        @test ghi.dbridge_gamma[1, 1, n] == 0.0
    end
    @test !iszero(ghi.dfreq_hz[1, 1, 1]) && !iszero(ghi.dsigma_int[1, 1, 1])

    # the gradient does not depend on the checkpoint size
    for cp in (13, 64)
        gp = backprop_single_note(
            render_single_note_trace(key, sb, LAW, vel, NS, FS; soft = soft,
                checkpoint = cp).trace, dy)
        @test grads_agree(gp, g)
    end
end

# --- 4. STFT loss ------------------------------------------------------------------------

@testset "STFT loss parity and gradient" begin
    key = mkkey(n_strings = 2, n_partials = 4)
    sb = mkboard()
    vel = 90.0
    ref = refaudio(key, sb, LAW, vel, NS, FS)
    rng = MersenneTwister(21)
    # the target is a quieter, slightly noisy note: then log|X| − log|T| never crosses zero
    # and the |d| kink of the STFT loss does not spoil the finite differences
    tgt = [0.6 .* ref[:, c] .+ 1.0e-3 .* randn(rng, NS) for c in 1:2]
    LL = STFTLoss(tgt[1]; nffts = (128, 256), floor_db = -60, fs = FS, noise_halfwidth = 60)
    LR = STFTLoss(tgt[2]; nffts = (128, 256), floor_db = -60, fs = FS, noise_halfwidth = 60)

    res = note_stft_loss_and_grad(key, sb, LAW, vel, LL, LR, FS)
    @test size(res.audio) == (NS, 2)
    @test all(isfinite, res.audio)
    @test res.loss > 0
    @test res.loss ≈ 0.5 * (stft_loss(LL, res.audio[:, 1]) +
                            stft_loss(LR, res.audio[:, 2])) rtol = 1e-12
    @test allfinite(res.grad)

    # the soft pedal is passed through to the render
    rs = note_stft_loss_and_grad(key, sb, LAW, vel, LL, LR, FS; soft = 0.5)
    @test maximum(abs.(rs.audio .- refaudio(key, sb, LAW, vel, NS, FS; soft = 0.5))) < 1e-12
    @test rs.loss ≈ 0.5 * (stft_loss(LL, rs.audio[:, 1]) +
                           stft_loss(LR, rs.audio[:, 2])) rtol = 1e-12
    @test rs.loss != res.loss

    Lstft = (k, b) -> note_stft_loss_and_grad(k, b, LAW, vel, LL, LR, FS).loss
    H = key.hammer
    x0 = H.felt_k
    @test res.grad.dfelt_k ≈
          fdiff(x -> Lstft(keywith(key; hammer = hammerwith(H, :felt_k, x)), sb), x0,
              relstep(x0)) rtol = 1e-5 atol = 1e-7
    x0 = H.strike_pos
    @test res.grad.dstrike_pos ≈
          fdiff(x -> Lstft(keywith(key; hammer = hammerwith(H, :strike_pos, x)), sb), x0,
              relstep(x0)) rtol = 1e-5 atol = 1e-7
    i = LinearIndices(key.bridge_gamma)[1, 1, 2]
    x0 = key.bridge_gamma[i]
    @test res.grad.dbridge_gamma[i] ≈
          fdiff(x -> Lstft(keywith(key; bridge_gamma = atindex(key.bridge_gamma, i, x)), sb),
              x0, relstep(x0)) rtol = 1e-5 atol = 1e-7
    x0 = sb.out_re[1, 2]
    @test res.grad.dout_re[1, 2] ≈
          fdiff(x -> Lstft(key, boardwith(sb; re = atindex(sb.out_re, CartesianIndex(1, 2), x))),
              x0, relstep(x0)) rtol = 1e-5 atol = 1e-7
end

# --- 5. soundboard forward and gradient ---------------------------------------------------

@testset "soundboard forward and gradient" begin
    sb = mkboard(n_coupled = 2, mu = 0.2)
    n = 400
    rng = MersenneTwister(31)
    F = 0.3 .* exp.(-(0:n-1) ./ 40) .* randn(rng, n)
    dy = randn(rng, n, 2) ./ sqrt(n)
    res = board_forward_and_grad(sb, F, dy, FS)
    @test size(res.audio) == (n, 2)
    @test all(isfinite, res.audio)
    @test maximum(abs, res.audio) > 0
    @test maximum(abs.(res.audio .- boardref(sb, F, FS))) < 1e-12

    Lb = (sbb, FF) -> sum(board_forward_and_grad(sbb, FF, dy, FS).audio .* dy)

    # the bridge force itself
    for i in (1, 5, n)
        x0 = F[i]
        @test res.dF_bridge[i] ≈ fdiff(x -> Lb(sb, atindex(F, i, x)), x0, relstep(x0)) rtol = 1e-5 atol = 1e-7
    end
    for c in 1:2
        x0 = sb.direct_gain[c]
        @test res.ddirect_gain[c] ≈
              fdiff(x -> Lb(boardwith(sb; direct = atindex(sb.direct_gain, c, x)), F), x0,
                  relstep(x0)) rtol = 1e-5 atol = 1e-7
    end
    for (c, m) in ((1, 1), (2, 4), (1, 6))
        x0 = sb.out_re[c, m]
        @test res.dout_re[c, m] ≈
              fdiff(x -> Lb(boardwith(sb; re = atindex(sb.out_re, CartesianIndex(c, m), x)), F),
                  x0, relstep(x0)) rtol = 1e-5 atol = 1e-7
        x0 = sb.out_im[c, m]
        @test res.dout_im[c, m] ≈
              fdiff(x -> Lb(boardwith(sb; im = atindex(sb.out_im, CartesianIndex(c, m), x)), F),
                  x0, relstep(x0)) rtol = 1e-5 atol = 1e-7
    end
    for i in (1, 2, 6)
        x0 = sb.freq_hz[i]
        @test res.dsb_freq_hz[i] ≈
              fdiff(x -> Lb(boardwith(sb; freq = atindex(sb.freq_hz, i, x)), F), x0,
                  relstep(x0)) rtol = 1e-5 atol = 1e-7
        x0 = sb.sigma[i]
        @test res.dsb_sigma[i] ≈
              fdiff(x -> Lb(boardwith(sb; sigma = atindex(sb.sigma, i, x)), F), x0,
                  relstep(x0)) rtol = 1e-5 atol = 1e-7
    end
    for i in 1:sb.n_coupled
        x0 = sb.bridge_mu[i]
        @test res.dsb_bridge_mu[i] ≈
              fdiff(x -> Lb(boardwith(sb; mu = atindex(sb.bridge_mu, i, x)), F), x0,
                  relstep(x0)) rtol = 1e-5 atol = 1e-7
    end
    # the uncoupled modes are fed forward only: no gradient through their bridge mass
    @test all(iszero, res.dsb_bridge_mu[(sb.n_coupled + 1):end])

    # refusals
    @test refusal(() -> board_forward_and_grad(sb, F[1:(n - 1)], dy, FS))
    @test refusal(() -> board_forward_and_grad(sb, F, dy[1:(n - 1), :], FS))
    @test refusal(() -> board_forward_and_grad(sb, F, reshape(dy[:, 1], n, 1), FS))
    @test refusal(() -> board_forward_and_grad(sb, F, dy, 0.0))
    @test refusal(() -> board_forward_and_grad(sb, F, dy, -FS))
    badF = copy(F)
    badF[4] = NaN
    @test refusal(() -> board_forward_and_grad(sb, badF, dy, FS))
    badd = copy(dy)
    badd[9, 2] = Inf
    @test refusal(() -> board_forward_and_grad(sb, F, badd, FS))
end

# --- 6. the curve parameterisation --------------------------------------------------------

@testset "curve parameterisation: box, passivity, pack and unpack" begin
    base = smallpiano()
    param = PhysicalCurveParam(base; n_dev_partials = 4)
    nθ = nparams(param)
    @test nθ > 0
    θ0 = pack_physical_param(param)
    @test length(θ0) == nθ
    @test all(isfinite, θ0)
    @test unpack_physical_model(param, θ0) isa PhysicalPianoModel

    rng = MersenneTwister(41)
    # every finite θ, however extreme, stays inside the format-v8 box and the model is passive
    for θ in (zeros(nθ), fill(20.0, nθ), fill(-20.0, nθ), fill(0.5, nθ), randn(rng, nθ))
        m = unpack_physical_model(param, θ)
        @test length(m.keys) == length(base.keys)
        @test physical_ok(m)
        @test passive(m)
    end

    # wrong lengths and non-finite entries are refused
    @test_throws ArgumentError unpack_physical_model(param, zeros(nθ - 1))
    @test_throws ArgumentError unpack_physical_model(param, zeros(nθ + 1))
    bad = zeros(nθ); bad[1] = NaN
    @test_throws ArgumentError unpack_physical_model(param, bad)
    bad2 = zeros(nθ); bad2[end] = Inf
    @test_throws ArgumentError unpack_physical_model(param, bad2)
end

@testset "pullback to the curve parameters" begin
    base = smallpiano()
    param = PhysicalCurveParam(base; n_dev_partials = 4)
    nθ = nparams(param)
    rng = MersenneTwister(51)
    θ = 0.3 .* randn(rng, nθ)
    midis = [48, 67]
    vels = [45.0, 100.0]
    n = 400
    dys = [randn(rng, n, 2) ./ sqrt(n) for _ in 1:2]

    # L(θ) = Σ_note Σ audio(θ) .* dy, the scalar the pullback must differentiate
    function lossθ(θv)
        m = unpack_physical_model(param, θv)
        s = 0.0
        for (i, midi) in enumerate(midis)
            a = render_single_note_trace(keyat(m, midi), m.soundboard, m.velocity_law,
                vels[i], n, FS).audio
            s += sum(a .* dys[i])
        end
        s
    end

    m = unpack_physical_model(param, θ)
    grads = Tuple{Int,NoteGrad}[]
    for (midi, v, dy) in zip(midis, vels, dys)
        tr = render_single_note_trace(keyat(m, midi), m.soundboard, m.velocity_law, v, n, FS)
        push!(grads, (midi, backprop_single_note(tr.trace, dy)))
    end
    dθ = pullback_physical_param(param, θ, grads)
    @test length(dθ) == nθ
    @test all(isfinite, dθ)
    @test !all(iszero, dθ)

    h = 1.0e-4
    for i in unique([1, 7, nθ ÷ 2, nθ])
        e = zeros(nθ); e[i] = h
        @test dθ[i] ≈ (lossθ(θ .+ e) - lossθ(θ .- e)) / (2h) rtol = 1e-5 atol = 1e-7
    end
    dir = randn(rng, nθ)
    @test sum(dθ .* dir) ≈ (lossθ(θ .+ h .* dir) - lossθ(θ .- h .* dir)) / (2h) rtol = 1e-5 atol = 1e-7
end

@testset "regularisation loss and gradient" begin
    base = smallpiano()
    param = PhysicalCurveParam(base; n_dev_partials = 4)
    nθ = nparams(param)
    θ = 0.2 .* randn(MersenneTwister(61), nθ)
    reg = regularization_loss_and_grad(param, θ)
    @test reg.loss >= 0
    @test all(isfinite, reg.grad) && length(reg.grad) == nθ

    R = θv -> regularization_loss_and_grad(param, θv).loss
    h = 1.0e-5
    for i in unique([1, nθ ÷ 2, nθ])
        e = zeros(nθ); e[i] = h
        @test reg.grad[i] ≈ (R(θ .+ e) - R(θ .- e)) / (2h) rtol = 1e-5 atol = 1e-7
    end
    dir = randn(MersenneTwister(62), nθ)
    @test sum(reg.grad .* dir) ≈ (R(θ .+ h .* dir) - R(θ .- h .* dir)) / (2h) rtol = 1e-5 atol = 1e-7

    # each term alone is finite and non-negative
    for (ws, wd, wb) in ((1e-2, 0.0, 0.0), (0.0, 1e-2, 0.0), (0.0, 0.0, 1e-4))
        q = regularization_loss_and_grad(param, θ; w_smooth = ws, w_dev = wd, w_board = wb)
        @test q.loss >= 0
        @test all(isfinite, q.grad)
    end
    # zero weights switch it off exactly
    z = regularization_loss_and_grad(param, θ; w_smooth = 0.0, w_dev = 0.0, w_board = 0.0)
    @test z.loss == 0.0
    @test all(iszero, z.grad)
end

# --- 7. synthetic refinement --------------------------------------------------------------

@testset "synthetic single-note refinement" begin
    truthkey = mkkey(n_strings = 2, n_partials = 4, sigma_int = 0.4, sigma_damped = 2.0)
    truthsb = mkboard()
    vels = [45.0, 105.0]
    targets = [refaudio(truthkey, truthsb, LAW, v, NS, FS) for v in vels]
    @test all(t -> maximum(abs, t) > 0, targets)

    # start away from the truth: a stiffer hammer, a strike point and bridge coupling further
    # from the nut, a brighter and flatter board
    H = truthkey.hammer
    startkey = keywith(truthkey; bridge_gamma = 0.7 .* truthkey.bridge_gamma,
        hammer = hammerwith(hammerwith(H, :felt_k, 1.5 * H.felt_k), :strike_pos,
            H.strike_pos + 0.03))
    startsb = boardwith(truthsb; re = 1.3 .* truthsb.out_re, im = 0.7 .* truthsb.out_im)

    sqerr = (key, sb, law) -> sum(sum(abs2, refaudio(key, sb, law, v, NS, FS) .- targets[i])
                                  for (i, v) in enumerate(vels))
    err0 = sqerr(startkey, startsb, LAW)
    @test err0 > 0

    res = refine_single_note(startkey, startsb, LAW, vels, targets, FS;
        iters = 60, lr = 0.03, fit_board = true, fft_sizes = (128, 256))
    @test res.key isa KeyPhysical
    @test res.sb isa SoundboardModal
    @test res.law isa VelocityLaw
    @test !isempty(res.losses) && all(isfinite, res.losses)
    @test res.losses[1] >= 0
    @test res.losses[end] < 0.25 * res.losses[1]

    # the refined note really converges towards the target audio …
    @test sqerr(res.key, res.sb, res.law) < 0.25 * err0
    @test all(isfinite, refaudio(res.key, res.sb, res.law, 100.0, NS, FS))

    # … and stays a strictly passive physical model
    m = PhysicalPianoModel([res.key], res.sb, res.law)
    st = PhysicalState(m, FS)
    set_mode_state!(st, res.key.midi, 1, 1, 1, 0.0, 0.01)
    E0 = mechanical_energy(st)
    @test E0 > 0
    prev = E0
    ok = true
    for _ in 1:500
        step_sample!(st)
        E = mechanical_energy(st)
        E <= prev + 1.0e-13 * E0 || (ok = false)
        prev = E
    end
    @test ok
    @test prev <= E0
end

# ------------------------------------------------------------------------------------------
# 8. Review regression tests (L1: noise-floor conditioning of spans decay-rate gradient)
# ------------------------------------------------------------------------------------------

@testset "T-061 review regressions" begin
    # L1: when predicted partials fall into a comb notch / silence, spans decay-rate
    # gradients must stay bounded by the band noise floor and agree with central FD.
    mod = Module(:T061RegressionSandbox)
    Base.include(mod, joinpath(@__DIR__, "..", "scripts", "t061_refine.jl"))
    T61 = getfield(mod, :T061)
    rng = MersenneTwister(7)
    fs = 48_000.0
    n = 2 * 48_000
    t = (0:n-1) ./ fs
    ref = zeros(n, 2)
    for k in 1:6
        ref[:, 1] .+= (0.1 / k) .* exp.(-0.5 * k .* t) .* sin.(2π * 261.6 * k .* t)
        ref[:, 2] .+= (0.08 / k) .* exp.(-0.6 * k .* t) .* sin.(2π * 261.6 * k .* t .+ 0.3)
    end
    ref .+= 1.0e-4 .* randn(rng, n, 2)
    key = mkkey(midi = 60, n_strings = 3, f0 = 261.6, n_partials = 6)
    obj = ntuple(c -> STFTLoss(ref[:, c]; nffts = (512, 2048, 8192), fs = fs,
        noise_halfwidth = 60, max_hz = 12_000.0, span_edges = (0.3,)), 2)
    feat = Base.invokelatest(T61.feature_target, (; midi = 60, vel = 60.5, audio = ref), obj, key)
    @test !isempty(feat.spans)
    a = zeros(n, 2)
    a[:, 1] .= 0.1 .* exp.(-0.5 .* t) .* sin.(2π * 261.6 .* t) .+ 1.0e-10 .* randn(rng, n)
    a[:, 2] .= 0.08 .* exp.(-0.6 .* t) .* sin.(2π * 261.6 .* t) .+ 1.0e-10 .* randn(rng, n)
    dy = zeros(size(a))
    Base.invokelatest(T61.feature_loss_grad!, dy, a, feat; include_partials = true)
    v = randn(rng, size(a))
    h = 1.0e-6 * maximum(abs, a)
    Lp = Base.invokelatest(T61.feature_loss_grad!, zeros(size(a)), a .+ h .* v, feat; include_partials = true)
    Lm = Base.invokelatest(T61.feature_loss_grad!, zeros(size(a)), a .- h .* v, feat; include_partials = true)
    fd = (Lp - Lm) / (2h)
    an = sum(dy .* v)
    @test maximum(abs, dy) < 1.0
    @test isapprox(an, fd; rtol = 1.0e-5, atol = 1.0e-8)
end

end # T-061 PhysicalFit
