# Spec-driven tests of T-060 (phantom partials in the bass, format v8), written from the
# specification before the implementation exists: this file has not been run against a
# passing implementation. It covers the KeyPhantom / PhantomConfig constructors and
# set_phantom_amount!, the longitudinal-mode physics of InstrumentsTraining.Piano.PhysicalPiano
# (parity separation, quadratic drive, the DC blocker, alias freedom, passivity, per-string
# independence, neutral-phantom bit-identity), and the format-v8 [phantom] manifest/tensor
# validation of InstrumentsTraining.Piano.PianoModelFile.
using Test
using InstrumentsTraining.Piano.PhysicalPiano
using InstrumentsTraining.Piano.PianoModelFile

@testset "T-060 phantom partials (format v8)" begin

# A small key with explicit parameters; gamma_v = 0 by default so the transverse bridge
# force is exactly zero and only the phantom force radiates through the direct gain.
pmkkey(; midi = 21, n_strings = 1, f0 = 100.0, B = 0.0, n_partials = 4, sigma_int = 0.4,
        sigma_damped = 0.8, gamma_v = 0.0, gamma_h_ratio = 0.0, has_damper = false,
        detune_cents = nothing, pol_detune_cents = 0.0,
        hammer = HammerParams(strike_pos = 0.25, width_ratio = 0.001)) =
    build_key_physical(midi = midi, n_strings = n_strings, f0_hz = f0, B = B,
        n_partials = n_partials, sigma_int = sigma_int, sigma_damped = sigma_damped,
        gamma_v = gamma_v, gamma_h_ratio = gamma_h_ratio, has_damper = has_damper,
        detune_cents = detune_cents, pol_detune_cents = pol_detune_cents, hammer = hammer)

# A board with no modes at all: only the broadband direct gain radiates.
pmkboard(; direct = [1.0, 1.0], y0 = 0.0) =
    SoundboardModal(y0, 0, Float64[], Float64[], Float64[], zeros(2, 0), zeros(2, 0), collect(direct))

pmklaw() = VelocityLaw(0.4, 6.0, 2.5)

# one-bin Hann-windowed DFT amplitude of frequency f (Hz) in a signal sampled at fs
function pdft_amp(x, f, fs)
    n = length(x)
    s = 0.0 + 0.0im
    wsum = 0.0
    for t in 1:n
        w = 0.5 - 0.5 * cos(2pi * (t - 1) / (n - 1))
        s += w * x[t] * cis(-2pi * f * (t - 1) / fs)
        wsum += w
    end
    return 2 * abs(s) / wsum
end

# render nsamples with an optional state setup; returns (state, nsamples x 2 audio)
function prender(model, fs, nsamples; setup = nothing)
    st = PhysicalState(model, fs)
    setup !== nothing && setup(st)
    audio = zeros(nsamples, 2)
    for t in 1:nsamples
        audio[t, 1], audio[t, 2] = step_sample!(st)
    end
    return st, audio
end

rms(x) = sqrt(sum(abs2, x) / length(x))

# a phantom config for one key from lists of even- and odd-parity resonator frequencies
function pmphantom(midi, even_hz, odd_hz; max_partial_hz = 8000.0, dc_block_hz = 20.0)
    freq = [collect(even_hz); collect(odd_hz)]
    n = length(freq)
    KeyPhantom(freq, fill(1.0, n), fill(1.0, n),
        [fill(PHANTOM_EVEN, length(even_hz)); fill(PHANTOM_ODD, length(odd_hz))]) |>
        kp -> PhantomConfig(max_partial_hz, dc_block_hz, Dict(midi => kp))
end

@testset "constants and constructors" begin
    @test PHANTOM_EVEN == 0 && PHANTOM_ODD == 1
    @test PHANTOM_KIND == "longitudinal_modes"
    @test MAX_PHANTOM_MODES == 8
    @test MAX_PHANTOM_DC_BLOCK_HZ == 100.0
    @test PIANO_FORMAT_VERSION == 8

    # KeyPhantom: empty is fine, one mode is fine
    kp0 = KeyPhantom(Float64[], Float64[], Float64[], Int[])
    @test isempty(kp0.freq_hz) && isempty(kp0.sigma) && isempty(kp0.gain) && isempty(kp0.parity)
    kp1 = KeyPhantom([440.0], [0.5], [1.0], [PHANTOM_ODD])
    @test kp1.freq_hz == [440.0] && kp1.sigma == [0.5] && kp1.gain == [1.0] && kp1.parity == [1]
    # eight modes are fine
    kp8 = KeyPhantom(fill(100.0, 8), fill(1.0, 8), fill(0.5, 8), fill(PHANTOM_EVEN, 8))
    @test length(kp8.freq_hz) == 8
    # length mismatch
    @test_throws ArgumentError KeyPhantom([100.0, 200.0], [1.0], [1.0, 1.0], [0, 0])
    @test_throws ArgumentError KeyPhantom([100.0], [1.0, 2.0], [1.0], [0])
    @test_throws ArgumentError KeyPhantom([100.0], [1.0], [1.0], [0, 1])
    # nine modes refused
    @test_throws ArgumentError KeyPhantom(fill(100.0, 9), fill(1.0, 9), fill(1.0, 9), fill(0, 9))
    # frequency must be finite and > 0
    for bad in (0.0, -100.0, NaN, Inf)
        @test_throws ArgumentError KeyPhantom([bad], [1.0], [1.0], [0])
    end
    # sigma must be finite and > 0
    for bad in (0.0, -0.5, NaN, Inf)
        @test_throws ArgumentError KeyPhantom([100.0], [bad], [1.0], [0])
    end
    # gain must be finite and >= 0 (zero allowed)
    @test KeyPhantom([100.0], [1.0], [0.0], [0]).gain == [0.0]
    for bad in (-0.1, NaN, Inf)
        @test_throws ArgumentError KeyPhantom([100.0], [1.0], [bad], [0])
    end
    # parity must be 0 or 1
    for bad in (2, -1, 255)
        @test_throws ArgumentError KeyPhantom([100.0], [1.0], [1.0], [bad])
    end

    # PhantomConfig: a valid one, empty keys allowed
    pc0 = PhantomConfig(8000.0, 20.0, Dict{Int,KeyPhantom}())
    @test isempty(pc0.keys)
    pc = PhantomConfig(8000.0, 20.0, Dict(21 => kp1, 108 => kp0))
    @test pc.max_partial_hz == 8000.0 && pc.dc_block_hz == 20.0 && haskey(pc.keys, 21)
    # max_partial_hz must be finite and > 0
    for bad in (0.0, -1.0, NaN, Inf)
        @test_throws ArgumentError PhantomConfig(bad, 20.0, Dict{Int,KeyPhantom}())
    end
    # dc_block_hz must be finite and in (0, 100]
    @test PhantomConfig(8000.0, 100.0, Dict{Int,KeyPhantom}()).dc_block_hz == 100.0
    for bad in (0.0, -1.0, 100.5, 101.0, NaN, Inf)
        @test_throws ArgumentError PhantomConfig(8000.0, bad, Dict{Int,KeyPhantom}())
    end
    # keys must be on the keyboard
    for bad in (0, 20, 109, -5)
        @test_throws ArgumentError PhantomConfig(8000.0, 20.0, Dict(bad => kp1))
    end

    # PhysicalPianoModel takes the optional phantom config
    m0 = PhysicalPianoModel([pmkkey()], pmkboard(), pmklaw())
    @test m0.phantom === nothing
    m1 = PhysicalPianoModel([pmkkey()], pmkboard(), pmklaw(); phantom = pc)
    @test m1.phantom === pc
end

@testset "set_phantom_amount! clamping and scaling" begin
    fs = 48000.0
    model = PhysicalPianoModel([pmkkey()], pmkboard(), pmklaw();
        phantom = pmphantom(21, [200.0, 400.0], [100.0, 300.0]))
    setup = st -> begin
        set_mode_state!(st, 21, 1, 1, 1, 0.02, 0.0)
        set_mode_state!(st, 21, 1, 1, 2, 0.02, 0.0)
    end
    render_amount(amount) = prender(model, fs, 4800; setup = st -> begin
        setup(st)
        set_phantom_amount!(st, amount)
    end)[2]
    y0, y1, y2 = render_amount(0.0), render_amount(1.0), render_amount(2.0)
    # NaN maps to 0, negatives clamp to 0, values above 2 clamp to 2
    @test render_amount(NaN) == y0
    @test render_amount(-1.0) == y0
    @test render_amount(5.0) == y2
    # amount 2.0 doubles the phantom residual exactly (the radiation is linear in it)
    d1, d2 = y1 .- y0, y2 .- y0
    pk = maximum(abs, d1)
    @test pk > 0
    @test isapprox(d2, 2 .* d1; rtol = 1e-12, atol = 1e-15 * pk)
end

@testset "parity separation: even vs odd resonators (partials 1 & 2)" begin
    fs = 48000.0
    n = round(Int, fs)                       # one second
    setup12 = st -> begin
        set_mode_state!(st, 21, 1, 1, 1, 0.02, 0.0)
        set_mode_state!(st, 21, 1, 1, 2, 0.02, 0.0)
    end
    # f1 = 100, f2 = 200: even drive e has 2f1 = 200, 2f2 = 400; odd drive o has f1+f2 = 300, f2-f1 = 100
    even_model = PhysicalPianoModel([pmkkey()], pmkboard(), pmklaw(); phantom = pmphantom(21, [200.0, 400.0], Int[]))
    _, ya = prender(even_model, fs, n; setup = setup12)
    ch = vec(ya[:, 1])
    a200, a400, a300, a100 = pdft_amp(ch, 200.0, fs), pdft_amp(ch, 400.0, fs),
                             pdft_amp(ch, 300.0, fs), pdft_amp(ch, 100.0, fs)
    @test a200 > 1e-9 && a400 > 1e-9                      # peaks at 2f1 and 2f2
    @test a300 < 1e-4 * max(a200, a400)                   # ~0 at f1+f2 (odd parity)
    @test a100 < 1e-4 * max(a200, a400)                   # ~0 at f2-f1 (odd parity)

    odd_model = PhysicalPianoModel([pmkkey()], pmkboard(), pmklaw(); phantom = pmphantom(21, Int[], [100.0, 300.0]))
    _, yb = prender(odd_model, fs, n; setup = setup12)
    ch = vec(yb[:, 1])
    a300, a100, a200, a400 = pdft_amp(ch, 300.0, fs), pdft_amp(ch, 100.0, fs),
                             pdft_amp(ch, 200.0, fs), pdft_amp(ch, 400.0, fs)
    @test a300 > 1e-9 && a100 > 1e-9                      # peaks at f1+f2 and f2-f1
    @test a200 < 1e-4 * max(a300, a100)                   # ~0 at 2f1 and 2f2 (even parity)
    @test a400 < 1e-4 * max(a300, a100)
end

@testset "parity separation: partials 1 & 3 (all-odd excitation)" begin
    fs = 48000.0
    n = round(Int, fs)
    setup13 = st -> begin
        set_mode_state!(st, 21, 1, 1, 1, 0.02, 0.0)
        set_mode_state!(st, 21, 1, 1, 3, 0.02, 0.0)
    end
    # f1 = 100, f3 = 300: even drive has 2f1 = 200, 2f3 = 600, f1+f3 = 400, f3-f1 = 200;
    # the odd drive o = 2 S_even S_odd is exactly zero (no even partial excited)
    even_model = PhysicalPianoModel([pmkkey()], pmkboard(), pmklaw();
        phantom = pmphantom(21, [200.0, 400.0, 600.0], Int[]))
    _, ya = prender(even_model, fs, n; setup = setup13)
    ch = vec(ya[:, 1])
    a200, a400, a600 = pdft_amp(ch, 200.0, fs), pdft_amp(ch, 400.0, fs), pdft_amp(ch, 600.0, fs)
    @test a200 > 1e-9 && a400 > 1e-9 && a600 > 1e-9        # 2f1, f1+f3, 2f3 (f3-f1 = 2f1)
    @test pdft_amp(ch, 300.0, fs) < 1e-4 * max(a200, a400, a600)   # nothing at f3 itself

    odd_model = PhysicalPianoModel([pmkkey()], pmkboard(), pmklaw();
        phantom = pmphantom(21, Int[], [100.0, 300.0, 500.0]))
    _, yb = prender(odd_model, fs, n; setup = setup13)
    pk = maximum(abs, yb)
    @test pk < 1e-12                                      # odd output is exactly ~0
end

@testset "quadratic amplitude scaling (+12 dB when (u, p) double)" begin
    fs = 48000.0
    n = round(Int, fs)
    model = PhysicalPianoModel([pmkkey()], pmkboard(), pmklaw(); phantom = pmphantom(21, [200.0], Int[]))
    render_amp(a) = prender(model, fs, n; setup = st -> begin
        set_mode_state!(st, 21, 1, 1, 1, a, 0.0)
        set_mode_state!(st, 21, 1, 1, 2, a, 0.0)
    end)[2]
    y_small, y_big = render_amp(0.01), render_amp(0.02)
    r = pdft_amp(vec(y_big[:, 1]), 200.0, fs) / pdft_amp(vec(y_small[:, 1]), 200.0, fs)
    db = 20 * log10(r)
    @test isapprox(r, 4.0; rtol = 0.02)
    @test abs(db - 12.0) <= 0.1
end

@testset "zero DC offset in the phantom output" begin
    fs = 48000.0
    model = PhysicalPianoModel([pmkkey()], pmkboard(), pmklaw();
        phantom = pmphantom(21, [200.0, 400.0], [100.0, 300.0]))
    _, y = prender(model, fs, round(Int, 2fs); setup = st -> begin
        set_mode_state!(st, 21, 1, 1, 1, 0.02, 0.0)
        set_mode_state!(st, 21, 1, 1, 2, 0.02, 0.0)
    end)
    for c in 1:2                                       # even (DC-blocked) and odd channels
        late = @view y[round(Int, 1.5fs):end, c]
        @test abs(sum(late) / length(late)) < 0.05 * rms(late)
    end
end

@testset "alias freedom at 44.1, 48 and 96 kHz" begin
    for fs in (44100.0, 48000.0, 96000.0)
        # a single mode at 0.3 fs (kept: below 0.49 fs; excluded: at or above 0.24 fs)
        key = pmkkey(f0 = 0.3 * fs, n_partials = 1)
        model = PhysicalPianoModel([key], pmkboard(), pmklaw();
            phantom = pmphantom(21, [200.0], [100.0]; max_partial_hz = 0.49 * fs))
        _, y = prender(model, fs, round(Int, 0.2fs); setup = st -> set_mode_state!(st, 21, 1, 1, 1, 0.02, 0.0))
        @test all(iszero, y)                          # exact zero phantom output

        # a mode below 0.24 fs but above max_partial_hz contributes nothing either
        key = pmkkey(f0 = 6000.0, n_partials = 1)     # 6000 < 0.24 * 44100 = 10584
        model = PhysicalPianoModel([key], pmkboard(), pmklaw();
            phantom = pmphantom(21, [200.0], [100.0]; max_partial_hz = 5000.0))
        _, y = prender(model, fs, round(Int, 0.2fs); setup = st -> set_mode_state!(st, 21, 1, 1, 1, 0.02, 0.0))
        @test all(iszero, y)
    end
end

@testset "exact passivity preserved with active phantom resonators" begin
    for fs in (44100.0, 48000.0, 96000.0)
        key = pmkkey(sigma_int = 0.4, sigma_damped = 0.4, gamma_v = 30.0, gamma_h_ratio = 0.15)
        board = SoundboardModal(0.0, 1, [120.0], [2.0], [0.3], fill(0.0, 2, 1), zeros(2, 1), [1.0, 1.0])
        model = PhysicalPianoModel([key], board, pmklaw();
            phantom = pmphantom(21, [200.0, 400.0], [100.0, 300.0]))
        st = PhysicalState(model, fs)
        # Zero external excitation (no hammer strike): initial string displacement only.
        set_mode_state!(st, 21, 1, 1, 1, 0.05, 0.0)
        set_mode_state!(st, 21, 1, 1, 2, 0.03, 0.0)
        E0 = mechanical_energy(st)
        @test isfinite(E0) && E0 > 0
        Eprev = E0
        ok = true
        for _ in 1:round(Int, fs)                    # one full second
            l, r = step_sample!(st)
            (isfinite(l) && isfinite(r)) || (ok = false)
            E = mechanical_energy(st)
            E <= Eprev + 1e-13 * E0 || (ok = false)
            Eprev = E
        end
        @test ok                                      # strictly non-increasing every sample
        @test Eprev < E0                              # and the damping really dissipates
        # the longitudinal output stays finite and decays to ~0 after damping
        key_d = pmkkey(sigma_int = 3.0, sigma_damped = 3.0, gamma_v = 0.0)
        kp_d = KeyPhantom([200.0, 300.0], [5.0, 5.0], [1.0, 1.0], [PHANTOM_EVEN, PHANTOM_ODD])
        model_d = PhysicalPianoModel([key_d], pmkboard(), pmklaw();
            phantom = PhantomConfig(8000.0, 20.0, Dict(21 => kp_d)))
        _, y = prender(model_d, fs, round(Int, 3fs); setup = st -> begin
            set_mode_state!(st, 21, 1, 1, 1, 0.05, 0.0)
            set_mode_state!(st, 21, 1, 1, 2, 0.05, 0.0)
        end)
        early = rms(@view y[1:round(Int, 0.3fs), 1])
        late = rms(@view y[end-round(Int, 0.5fs):end, 1])
        @test all(isfinite, y)
        @test late < 0.01 * early
    end
end

@testset "per-string independence and real una corda on a 2-string key" begin
    fs = 48000.0
    n = round(Int, 0.5fs)
    key2 = pmkkey(n_strings = 2, f0 = 100.0, n_partials = 2)
    model = PhysicalPianoModel([key2], pmkboard(), pmklaw();
        phantom = pmphantom(21, [200.0, 400.0], [100.0, 300.0]))
    ex1 = st -> begin
        set_mode_state!(st, 21, 1, 1, 1, 0.02, 0.0)
        set_mode_state!(st, 21, 1, 1, 2, 0.02, 0.0)
    end
    ex2 = st -> begin
        set_mode_state!(st, 21, 2, 1, 1, 0.02, 0.0)
        set_mode_state!(st, 21, 2, 1, 2, 0.02, 0.0)
    end
    ex12 = st -> begin
        ex1(st)
        ex2(st)
    end
    _, y1 = prender(model, fs, n; setup = ex1)
    _, y2 = prender(model, fs, n; setup = ex2)
    _, y12 = prender(model, fs, n; setup = ex12)
    pk = maximum(abs, y12)
    @test pk > 0
    # no cross-string s1*s2 terms: the outputs add linearly
    @test maximum(abs, y12 .- (y1 .+ y2)) <= 1e-9 * pk

    # a real strike: una corda changes the per-string weights and hence the phantom output
    strike(soft) = prender(model, fs, n; setup = st -> begin
        apply_event!(st, PhysicalEvent(1, PHYS_SOFT, 0, soft))
        apply_event!(st, PhysicalEvent(1, PHYS_ON, 21, 100.0))
    end)[2]
    yo, yc = strike(0.0), strike(1.0)
    @test maximum(abs, yo .- yc) > 1e-6 * maximum(abs, yo)
end

@testset "neutral phantom is bit-identical" begin
    fs = 48000.0
    key = pmkkey()
    plain = PhysicalPianoModel([key], pmkboard(), pmklaw())
    gain0 = PhysicalPianoModel([pmkkey()], pmkboard(), pmklaw();
        phantom = PhantomConfig(8000.0, 20.0, Dict(21 => KeyPhantom([200.0], [1.0], [0.0], [PHANTOM_EVEN]))))
    setup = st -> begin
        set_mode_state!(st, 21, 1, 1, 1, 0.02, 0.0)
        set_mode_state!(st, 21, 1, 1, 2, 0.02, 0.0)
    end
    _, a_plain = prender(plain, fs, 4800; setup)
    _, a_gain0 = prender(gain0, fs, 4800; setup)
    _, a_zero = prender(PhysicalPianoModel([pmkkey()], pmkboard(), pmklaw();
        phantom = pmphantom(21, [200.0], [300.0])), fs, 4800;
        setup = st -> begin setup(st); set_phantom_amount!(st, 0.0) end)
    @test a_plain == a_gain0 == a_zero
end

# ---------------------------------------------------------------------------------------------
# Format v8 ([phantom] on physical models only)
# ---------------------------------------------------------------------------------------------

# (not `const`: a testset body is a local scope, where `const` is invalid Julia)
K8, S8, Q8, P8, M8, MC8, C8, R8 = 88, 3, 2, 4, 8, 2, 2, 8

pcopy(x::AbstractDict) = Dict{String,Any}(k => pcopy(v) for (k, v) in x)
pcopy(x::AbstractVector) = map(pcopy, x)
pcopy(x::AbstractArray) = copy(x)
pcopy(x) = x

# the same small physical model as pianomodelfile.jl's, at format_version 8, optionally
# with a [phantom] section and its five tensors
function v8_physical(; with_phantom = true)
    nstr = UInt8[k <= 8 ? 1 : (k <= 20 ? 2 : 3) for k in 1:K8]
    np = UInt16[s <= nstr[k] ? (k <= 40 ? 4 : 2) : 0 for k in 1:K8, s in 1:S8]
    f = zeros(Float32, K8, S8, Q8, P8)
    si = zeros(Float32, K8, S8, Q8, P8)
    sd = zeros(Float32, K8, S8, Q8, P8)
    bg = zeros(Float32, K8, S8, Q8, P8)
    for k in 1:K8, s in 1:nstr[k], q in 1:Q8, p in 1:np[k, s]
        f0 = 27.5 * 2^((k - 1) / 12)
        f[k, s, q, p] = min(Float32(p * f0 + 0.1s + 0.05q), 20000.0f0)
        si[k, s, q, p] = Float32(0.2 + 0.05p)
        sd[k, s, q, p] = Float32(6.0 + 0.1p)
        bg[k, s, q, p] = Float32(q == 1 ? 10.0 : 1.5)
    end
    sbm = Float32[m <= MC8 ? 0.25f0 : 0.0f0 for m in 1:M8]
    t = Dict{String,Array}(
        "key.n_strings" => nstr,
        "key.has_damper" => UInt8[k + 20 < 90 for k in 1:K8],
        "key.modal_mass_kg" => fill(0.01f0, K8),
        "key.hammer_mass_kg" => fill(0.008f0, K8),
        "key.felt_k" => fill(1.0f9, K8),
        "key.felt_p" => fill(2.5f0, K8),
        "key.felt_alpha" => fill(0.05f0, K8),
        "key.strike_pos" => fill(0.12f0, K8),
        "key.width_ratio" => fill(0.01f0, K8),
        "key.pol_angle" => fill(0.25f0, K8),
        "key.uc_felt_scale" => fill(0.75f0, K8),
        "string.n_partials" => np,
        "partial.freq_hz" => f,
        "partial.sigma_int" => si,
        "partial.sigma_damped" => sd,
        "partial.bridge_gamma" => bg,
        "soundboard.freq_hz" => Float32[50, 125, 300, 500, 900, 1500, 3000, 6000],
        "soundboard.sigma" => fill(12.0f0, M8),
        "soundboard.bridge_mu" => sbm,
        "soundboard.out_gain" => fill(0.1f0, C8, M8, 2),
        "attack.velocities" => Float32[40, 100],
        "attack.keys" => UInt8[36, 60, 96],
        "attack.band_hz" => Float32[100, 1000, 8000],
        "attack.power_db" => Float32[-40 - 3v - k - c - b - 2τ for v in 1:2, k in 1:3, c in 1:C8, b in 1:3, τ in 1:5],
        "noise.band_hz" => Float32[100, 1000, 8000],
        "noise.release_keys" => UInt8[36, 60, 96],
        "noise.release_power_db" => Float32[-50 - k - c - b - 2τ for k in 1:3, c in 1:C8, b in 1:3, τ in 1:4],
        "noise.pedal_down_power_db" => Float32[-55 - c - b - 2τ for c in 1:C8, b in 1:3, τ in 1:5],
        "noise.pedal_up_power_db" => Float32[-58 - c - b - 2τ for c in 1:C8, b in 1:3, τ in 1:4],
        "noise.pedal_breath_excite_db" => Float32[p <= np[k, s] ? -200.0f0 : 0.0f0
                                                  for k in 1:K8, s in 1:S8, _ in 1:Q8, p in 1:P8],
    )
    m = Dict{String,Any}(
        "format" => "piano-modal", "format_version" => 8, "model" => "physical",
        "name" => "small-phys-v8", "model_version" => "2026-12-09", "units" => "SI",
        "reference_rate_hz" => 48000,
        "keys" => Dict("first_midi" => 21, "count" => 88),
        "max_strings" => S8, "polarisations" => Q8, "max_partials" => P8,
        "channels" => C8, "channel_names" => ["l", "r"],
        "soundboard_modes" => M8, "coupled_soundboard_modes" => MC8,
        "velocity" => Dict("v_min" => 0.08, "v_max" => 19.0, "gamma" => 0.26),
        "bridge" => Dict("y0" => 0.002, "direct_gain" => [0.001, 0.002]),
        "damper" => Dict("placeholder" => false),
        "license" => "CC-BY-4.0",
        "sources" => [Dict("name" => "test", "license" => "CC0-1.0")],
        "fit" => Dict("commit" => "abc", "julia_manifest_sha256" => "def", "tasks" => ["T-060"]),
        "golden" => Dict("rate_hz" => 48000, "seconds" => 0.01, "max_abs_error_rel_peak" => 1e-4,
                         "block_sizes" => [1, 64, 513]),
        "attack" => Dict("kind" => "noise_bands", "step_s" => 0.01, "below_first_db_per_velocity" => 0.36),
        "noises" => Dict("kind" => "noise_bands", "step_s" => 0.01, "release_vel_track" => 0.82,
                         "release_hold_decay_db_per_s" => 2.0, "release_max_hold_decay_db" => 12.0,
                         "pedal_breath_rise_s" => 0.03),
    )
    g = Dict{String,Array}(
        "events.sample" => UInt32[0, 10, 50, 100, 150, 200],
        "events.kind" => UInt8[6, 1, 5, 7, 2, 5],
        "events.key" => UInt8[0, 60, 0, 0, 60, 0],
        "events.velocity" => Float32[1.0, 80.0, 0.5, 1.0, 0.0, 0.0],
        "output" => zeros(Float32, 480, 2),
    )
    if with_phantom
        m["phantom"] = Dict{String,Any}("kind" => PHANTOM_KIND, "max_modes" => R8,
                                         "max_partial_hz" => 8000.0, "dc_block_hz" => 20.0)
        nm = UInt8[k <= 40 ? 2 : 0 for k in 1:K8]
        pf = zeros(Float32, K8, R8)
        ps = zeros(Float32, K8, R8)
        pg = zeros(Float32, K8, R8)
        pp = zeros(UInt8, K8, R8)
        for k in 1:K8, r in 1:nm[k]
            pf[k, r] = Float32(50k + 10r)
            ps[k, r] = Float32(0.5 + 0.1r)
            pg[k, r] = Float32(0.1r)
            pp[k, r] = UInt8(isodd(r) ? PHANTOM_EVEN : PHANTOM_ODD)
        end
        t["phantom.n_modes"] = nm
        t["phantom.freq_hz"] = pf
        t["phantom.sigma"] = ps
        t["phantom.gain"] = pg
        t["phantom.parity"] = pp
    end
    return t, m, g
end

# a small measured-modal model at format_version 8 (for the [phantom]-forbidden test)
function v8_measured()
    np = UInt16[k <= 20 ? 4 : (k <= 70 ? 3 : 2) for k in 1:K8, _ in 1:S8]
    f = zeros(Float32, K8, S8, 1, P8); d = zeros(Float32, K8, S8, 1, P8); dd = zeros(Float32, K8, S8, P8)
    E = zeros(Float32, 2, K8, S8, 1, P8); G = zeros(Float32, C8, K8, S8, 1, P8, 2)
    for k in 1:K8, s in 1:S8, p in 1:np[k, s]
        f0 = 27.5 * 2^((k - 1) / 12)
        f[k, s, 1, p] = p * f0 + 0.1s
        d[k, s, 1, p] = 0.5 + 0.1p + 0.2s
        dd[k, s, p] = max(23.0, d[k, s, 1, p])
        E[:, k, s, 1, p] .= [-20.0, -10.0] .- 3p
        G[:, k, s, 1, p, 1] .= [0.5, 0.4]; G[:, k, s, 1, p, 2] .= [0.1, -0.2]
    end
    t = Dict{String,Array}(
        "key.has_damper" => UInt8[k + 20 < 90 for k in 1:K8],
        "string.n_partials" => np, "partial.freq_hz" => f, "partial.decay" => d,
        "partial.damped_decay" => dd, "partial.excite_db" => E, "partial.out_gain" => G,
        "velocity.layers" => Float32[40, 100],
        "key.contact_s" => Float32[0.0015 - 0.000005k + 0.0002v for v in 1:2, k in 1:K8],
        "curve.cents_et.knots" => Float32.(21:108), "curve.cents_et.values" => zeros(Float32, 88),
        "attack.keys" => UInt8[36, 60, 96], "attack.band_hz" => Float32[100, 1000, 8000],
        "attack.power_db" => Float32[-40 - 3v - k - c - b - 2τ for v in 1:2, k in 1:3, c in 1:C8, b in 1:3, τ in 1:5],
        "noise.band_hz" => Float32[100, 1000, 8000],
        "noise.release_keys" => UInt8[36, 60, 96],
        "noise.release_power_db" => Float32[-50 - k - c - b - 2τ for k in 1:3, c in 1:C8, b in 1:3, τ in 1:4],
        "noise.pedal_down_power_db" => Float32[-55 - c - b - 2τ for c in 1:C8, b in 1:3, τ in 1:5],
        "noise.pedal_up_power_db" => Float32[-58 - c - b - 2τ for c in 1:C8, b in 1:3, τ in 1:4],
        "noise.pedal_breath_excite_db" => Float32[p <= np[k, s] ? -200.0f0 : 0.0f0
                                                  for k in 1:K8, s in 1:S8, _ in 1:1, p in 1:P8])
    m = Dict{String,Any}(
        "format" => "piano-modal", "format_version" => 8, "model" => "measured-modal",
        "name" => "small-v8", "model_version" => "2026-12-09", "units" => "SI", "reference_rate_hz" => 48000,
        "keys" => Dict("first_midi" => 21, "count" => 88), "max_strings" => S8, "polarisations" => 1,
        "max_partials" => P8, "velocity_layers" => 2, "channels" => C8, "channel_names" => ["l", "r"],
        "components" => ["prompt", "slow", "slow_partner"],
        "excitation" => Dict("kind" => "hann_contact", "below_first_layer_db_per_velocity" => 0.36,
                             "below_first_layer_tilt_knots" => [36.0, 60.0, 90.0],
                             "below_first_layer_tilt_db_per_octave_per_velocity" => [0.1, 0.3, 0.0],
                             "below_first_layer_tilt_pivot_octaves" => 0.25),
        "output" => Dict("kind" => "re_complex_gain"),
        "damper" => Dict("placeholder" => true, "damped_t60_s" => 0.3),
        "license" => "CC-BY-4.0", "sources" => [Dict("name" => "test", "license" => "CC0-1.0")],
        "fit" => Dict("commit" => "abc", "julia_manifest_sha256" => "def", "tasks" => ["T-060"]),
        "golden" => Dict("rate_hz" => 48000, "seconds" => 0.01, "max_abs_error_rel_peak" => 1e-4,
                         "block_sizes" => [1, 64, 513]),
        "attack" => Dict("kind" => "noise_bands", "step_s" => 0.01),
        "noises" => Dict("kind" => "noise_bands", "step_s" => 0.01, "release_vel_track" => 0.82,
                         "release_hold_decay_db_per_s" => 2.0, "release_max_hold_decay_db" => 12.0,
                         "pedal_breath_rise_s" => 0.03))
    g = Dict{String,Array}(
        "events.sample" => UInt32[0, 0, 100, 200], "events.kind" => UInt8[3, 1, 2, 4],
        "events.key" => UInt8[0, 60, 60, 0], "events.velocity" => Float32[0, 64.5, 0, 0],
        "output" => zeros(Float32, 480, 2))
    return t, m, g
end

@testset "format v8: valid models round-trip" begin
    mktempdir() do dir                        # physical with [phantom]
        t, m, g = v8_physical(; with_phantom = true)
        write_piano_model(dir; tensors = t, manifest = m, golden = g)
        r = validate_piano_model(dir)
        @test r.manifest["format_version"] == 8
        @test r.manifest["model"] == "physical"
        @test r.manifest["phantom"]["kind"] == "longitudinal_modes"
        @test r.manifest["phantom"]["max_modes"] == R8
        for (k, v) in t
            @test r.tensors[k] == v && eltype(r.tensors[k]) == eltype(v)
        end
    end
    mktempdir() do dir                        # physical without [phantom]
        t, m, g = v8_physical(; with_phantom = false)
        write_piano_model(dir; tensors = t, manifest = m, golden = g)
        r = validate_piano_model(dir)
        @test r.manifest["format_version"] == 8
        @test !haskey(r.manifest, "phantom")
        @test !haskey(r.tensors, "phantom.n_modes")
    end
    mktempdir() do dir                        # measured-modal at v8, no phantom
        t, m, g = v8_measured()
        write_piano_model(dir; tensors = t, manifest = m, golden = g)
        r = validate_piano_model(dir)
        @test r.manifest["model"] == "measured-modal"
        @test !haskey(r.manifest, "phantom")
    end
end

@testset "format v8: versions 1-7 refused naming 8" begin
    for v in 1:7
        t, m, g = v8_physical()
        m2 = pcopy(m); m2["format_version"] = v
        mktempdir() do dir
            err = try
                write_piano_model(dir; tensors = t, manifest = m2, golden = g); nothing
            catch e
                e
            end
            @test err isa ArgumentError
            @test occursin("format_version must be 8", err.msg)
            @test isempty(readdir(dir))
        end
    end
end

# (what, mutate!(t, m, g)) — each must be refused
PHANTOM_BROKEN = [
    ("phantom tensors without [phantom]", "unexpected tensor `phantom.n_modes`",
        (t, m, g) -> delete!(m, "phantom")),
    ("[phantom] without tensors", "missing tensor `phantom.n_modes`",
        (t, m, g) -> foreach(k -> delete!(t, k),
            ("phantom.n_modes", "phantom.freq_hz", "phantom.sigma", "phantom.gain", "phantom.parity"))),
    ("missing one phantom tensor", "missing tensor `phantom.sigma`", (t, m, g) -> delete!(t, "phantom.sigma")),
    ("unknown field in [phantom]", "unknown field `phantom.extra`", (t, m, g) -> m["phantom"]["extra"] = 1),
    ("missing [phantom] field", "missing field `phantom.dc_block_hz`", (t, m, g) -> delete!(m["phantom"], "dc_block_hz")),
    ("wrong kind", "phantom.kind", (t, m, g) -> m["phantom"]["kind"] = "transverse_modes"),
    ("max_modes 0", "phantom.max_modes", (t, m, g) -> m["phantom"]["max_modes"] = 0),
    ("max_modes 9", "phantom.max_modes", (t, m, g) -> m["phantom"]["max_modes"] = 9),
    ("max_partial_hz 0", "phantom.max_partial_hz", (t, m, g) -> m["phantom"]["max_partial_hz"] = 0.0),
    ("max_partial_hz negative", "phantom.max_partial_hz", (t, m, g) -> m["phantom"]["max_partial_hz"] = -1.0),
    ("max_partial_hz NaN", "phantom.max_partial_hz", (t, m, g) -> m["phantom"]["max_partial_hz"] = NaN),
    ("max_partial_hz at Nyquist", "phantom.max_partial_hz", (t, m, g) -> m["phantom"]["max_partial_hz"] = 24000.0),
    ("dc_block_hz 0", "phantom.dc_block_hz", (t, m, g) -> m["phantom"]["dc_block_hz"] = 0.0),
    ("dc_block_hz above 100", "phantom.dc_block_hz", (t, m, g) -> m["phantom"]["dc_block_hz"] = 100.5),
    ("dc_block_hz NaN", "phantom.dc_block_hz", (t, m, g) -> m["phantom"]["dc_block_hz"] = NaN),
    ("n_modes wrong dtype", "phantom.n_modes", (t, m, g) -> t["phantom.n_modes"] = Float32.(t["phantom.n_modes"])),
    ("n_modes wrong shape", "`phantom.n_modes` has shape", (t, m, g) -> t["phantom.n_modes"] = zeros(UInt8, K8, 2)),
    ("freq_hz wrong shape", "`phantom.freq_hz` has shape", (t, m, g) -> t["phantom.freq_hz"] = zeros(Float32, K8, R8 - 1)),
    ("freq_hz wrong dtype", "phantom.freq_hz", (t, m, g) -> t["phantom.freq_hz"] = zeros(UInt8, K8, R8)),  # values > 255: a U8 view of them is not constructible
    ("n_modes above max_modes", "phantom.n_modes", (t, m, g) -> t["phantom.n_modes"][1] = 9),
    ("active freq 0", "phantom.freq_hz", (t, m, g) -> t["phantom.freq_hz"][1, 1] = 0.0f0),
    ("active freq negative", "phantom.freq_hz", (t, m, g) -> t["phantom.freq_hz"][1, 1] = -50.0f0),
    ("active freq at Nyquist", "phantom.freq_hz", (t, m, g) -> t["phantom.freq_hz"][1, 1] = 24000.0f0),
    ("active freq NaN", "phantom.freq_hz", (t, m, g) -> t["phantom.freq_hz"][1, 1] = NaN32),
    ("inactive freq non-zero", "phantom.freq_hz", (t, m, g) -> t["phantom.freq_hz"][41, 1] = 100.0f0),
    ("active sigma 0", "phantom.sigma", (t, m, g) -> t["phantom.sigma"][1, 1] = 0.0f0),
    ("active sigma NaN", "phantom.sigma", (t, m, g) -> t["phantom.sigma"][2, 2] = NaN32),
    ("inactive sigma non-zero", "phantom.sigma", (t, m, g) -> t["phantom.sigma"][41, 1] = 1.0f0),
    ("active gain negative", "phantom.gain", (t, m, g) -> t["phantom.gain"][1, 1] = -0.1f0),
    ("active gain NaN", "phantom.gain", (t, m, g) -> t["phantom.gain"][2, 1] = NaN32),
    ("inactive gain non-zero", "phantom.gain", (t, m, g) -> t["phantom.gain"][41, 1] = 0.5f0),
    ("active parity 2", "phantom.parity", (t, m, g) -> t["phantom.parity"][1, 1] = 2),
    ("inactive parity non-zero", "phantom.parity", (t, m, g) -> t["phantom.parity"][41, 1] = 1),
    ("parity wrong dtype", "phantom.parity", (t, m, g) -> t["phantom.parity"] = Float32.(t["phantom.parity"])),
]

@testset "format v8: refused: $what" for (what, why, mutate!) in PHANTOM_BROKEN
    t, m, g = v8_physical()
    t2, m2, g2 = pcopy(t), pcopy(m), pcopy(g)
    mutate!(t2, m2, g2)
    mktempdir() do dir
        err = try
            write_piano_model(dir; tensors = t2, manifest = m2, golden = g2); nothing
        catch e
            e
        end
        @test err isa ArgumentError
        err isa ArgumentError && (occursin(why, err.msg) || @warn "$what refused for another reason" err.msg)
        @test err isa ArgumentError && occursin(why, err.msg)
        @test isempty(readdir(dir))
    end
end

@testset "format v8: [phantom] on measured-modal refused" begin
    t, m, g = v8_measured()
    m["phantom"] = Dict{String,Any}("kind" => PHANTOM_KIND, "max_modes" => R8,
                                    "max_partial_hz" => 8000.0, "dc_block_hz" => 20.0)
    mktempdir() do dir
        err = try
            write_piano_model(dir; tensors = t, manifest = m, golden = g); nothing
        catch e
            e
        end
        @test err isa ArgumentError
        @test occursin("phantom", err.msg)
        @test isempty(readdir(dir))
    end
    # and phantom.* tensors on a measured-modal model are unexpected tensors
    t, m, g = v8_measured()
    t["phantom.n_modes"] = zeros(UInt8, K8)
    mktempdir() do dir
        err = try
            write_piano_model(dir; tensors = t, manifest = m, golden = g); nothing
        catch e
            e
        end
        @test err isa ArgumentError
        @test occursin("unexpected tensor `phantom.n_modes`", err.msg)
        @test isempty(readdir(dir))
    end
end

end
