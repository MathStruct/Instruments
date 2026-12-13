# Spec-driven tests of T-092: physical pianos with uncoupled strings (`strings = "uncoupled"`,
# model-file format v10): the format rules, the uncoupled string dynamics with a fitted
# two-stage decay, the self-term-subtracted sympathetic bridge, and the differentiable
# fitting path (InstrumentsTraining.Piano.PhysicalFit) on uncoupled models.
#
# Written from the task specification before the implementation exists: this file has not been
# run against a passing implementation. New API this file expects (choices of the spec):
# `PhysicalPianoModel(...; strings = :coupled)` with the field `m.strings`, the constants
# `SYMPATHETIC_PARTIALS` / `SYMPATHETIC_FMAX_HZ`, `set_sympathetic_amount!(st, x)` and the
# field `st.sympathetic_amount`, and a `strings` keyword of `render_single_note_trace`.
# Windows and tolerances the specification does not fix are choices of this file.
using Test
using Random
using InstrumentsTraining.Piano.PhysicalPiano
using InstrumentsTraining.Piano.PhysicalPiano: set_sympathetic_amount!,
    SYMPATHETIC_PARTIALS, SYMPATHETIC_FMAX_HZ
using InstrumentsTraining.Piano.PianoModelFile
using InstrumentsTraining.Piano.PhysicalFit

@testset "T-092 uncoupled strings" begin

# --- fixtures: keys, boards, models ---------------------------------------------------------

# A one-string key with explicit physical parameters.
umkkey(; midi = 48, n_strings = 1, f0 = 130.81, B = 1e-4, n_partials = 3, sigma_int = 0.4,
        sigma_damped = 2.0, gamma_v = 40.0, gamma_h_ratio = 0.15, has_damper = true,
        detune_cents = nothing, pol_detune_cents = 0.0, hammer = HammerParams()) =
    build_key_physical(midi = midi, n_strings = n_strings, f0_hz = f0, B = B,
        n_partials = n_partials, sigma_int = sigma_int, sigma_damped = sigma_damped,
        gamma_v = gamma_v, gamma_h_ratio = gamma_h_ratio, has_damper = has_damper,
        detune_cents = detune_cents, pol_detune_cents = pol_detune_cents, hammer = hammer)

# A key whose two polarisations decay at fitted, different rates: `q = 1` fast (the prompt
# sound), `q = 2` slow (the aftersound). `build_key_physical` cannot express per-polarisation
# rates, so the modal tables are rebuilt by hand.
function twostagekey(; fast = 8.0, slow = 0.3, damped = 40.0, hammer = HammerParams(pol_angle = 0.4),
        kw...)
    k = umkkey(; sigma_int = slow, sigma_damped = damped, hammer = hammer, kw...)
    si = copy(k.sigma_int)
    si[:, 1, :] .= fast
    KeyPhysical(k.midi, k.n_strings, k.has_damper, k.modal_mass_kg, k.n_partials,
        k.freq_hz, si, k.sigma_damped, k.bridge_gamma, k.hammer)
end

# `k` with its bridge coupling kept only where `keep(s, q, n)` holds.
function gammamask(k, keep)
    g = [keep(s, q, n) ? k.bridge_gamma[s, q, n] : 0.0
         for s in 1:k.n_strings, q in 1:2, n in 1:k.n_partials]
    KeyPhysical(k.midi, k.n_strings, k.has_damper, k.modal_mass_kg, k.n_partials,
        k.freq_hz, k.sigma_int, k.sigma_damped, g, k.hammer)
end

# A purely radiating board: no mode couples back to the bridge (`n_coupled = 0`, all mu 0).
umkboard(; y0 = DEFAULT_BRIDGE_Y0, modes = [(120.0, 2.0), (300.0, 4.0)], gain = 1e-3,
        direct = [0.0, 0.0]) =
    SoundboardModal(y0, 0, [m[1] for m in modes], [m[2] for m in modes],
        zeros(length(modes)), fill(gain, 2, length(modes)), zeros(2, length(modes)),
        collect(direct))

# A board that couples one mode back to the bridge (for the refusals).
ucoupledboard() = SoundboardModal(DEFAULT_BRIDGE_Y0, 1, [120.0], [2.0], [0.25],
    fill(1e-3, 2, 1), zeros(2, 1), [0.0, 0.0])

umklaw() = VelocityLaw(0.4, 6.0, 2.5)

# --- rendering helpers ----------------------------------------------------------------------

# stereo audio as a 2 x nsamples matrix, whichever way round the renderer stores it
function uchannels(A, n)
    size(A) == (2, n) && return A
    size(A) == (n, 2) && return permutedims(A)
    error("unexpected stereo audio shape $(size(A))")
end

# render `n` samples applying every event up front (this file's events are all at sample 1)
function urender(model, events, n, fs; sympathetic = 1.0)
    st = PhysicalState(model, fs)
    set_sympathetic_amount!(st, sympathetic)
    foreach(ev -> apply_event!(st, ev), events)
    A = zeros(n, 2)
    for t in 1:n
        A[t, 1], A[t, 2] = step_sample!(st)
    end
    uchannels(A, n)
end

urms(A) = sqrt(sum(abs2, A) / max(length(A), 1))

# least-squares slope of log(y) against x
function uslope(xs, ys)
    n, (mx, ml) = length(xs), (sum(xs) / length(xs), sum(log.(ys)) / length(ys))
    num = den = 0.0
    for i in 1:n
        num += (xs[i] - mx) * (log(ys[i]) - ml)
        den += (xs[i] - mx)^2
    end
    num / den
end

# the energy of key `midi` sampled every `stride` samples while `run!` steps the state
function key_energy(run!, model, fs, n, midi, stride)
    st = PhysicalState(model, fs)
    run!(st)
    Es = Float64[]
    for i in 1:n
        step_sample!(st)
        i % stride == 0 && push!(Es, sum(string_energies(st, midi)))
    end
    Es
end

# strike a key and record its total mechanical energy every `stride` samples
function strike_energy(model, fs, n, midi, vel, stride)
    key_energy(model, fs, n, midi, stride) do st
        apply_event!(st, PhysicalEvent(1, PHYS_ON, midi, vel))
    end
end

# amplitude decay rate of an energy curve inside a time window (per physicalpiano.jl)
window_rate(ts, Es, t0, t1) = -uslope(ts[t0 .<= ts .<= t1], Es[t0 .<= ts .<= t1]) / 2

# --- 1. the format-v10 model file -----------------------------------------------------------

UK, US, UQ, UP, UM, UC = 88, 1, 2, 4, 8, 2

ucopy(x::AbstractDict) = Dict{String,Any}(k => ucopy(v) for (k, v) in x)
ucopy(x::AbstractVector) = map(ucopy, x)
ucopy(x::AbstractArray) = copy(x)
ucopy(x) = x

# A small one-string-per-key physical model: v10 by default, `strings` optional (the uncoupled
# variant needs `coupled_soundboard_modes = 0` and an all-zero bridge mu), optionally at
# another format version, with or without `[board_response]` / `attack.fitted_for_board`.
function v10_physical(; version = 10, strings = "uncoupled", n_coupled = 0,
        with_board_response = false, fitted_for_board = nothing)
    np = UInt16[k <= 40 ? 4 : 2 for k in 1:UK, _ in 1:US]
    f = zeros(Float32, UK, US, UQ, UP)
    si = zeros(Float32, UK, US, UQ, UP)
    sd = zeros(Float32, UK, US, UQ, UP)
    bg = zeros(Float32, UK, US, UQ, UP)
    breath = zeros(Float32, UK, US, UQ, UP)
    for k in 1:UK, s in 1:US, q in 1:UQ, p in 1:np[k, s]
        f0 = 27.5 * 2^((k - 1) / 12)
        f[k, s, q, p] = min(Float32(p * f0 + 0.1s + 0.05q), 20000.0f0)
        si[k, s, q, p] = Float32(q == 1 ? 6.0 + 0.05p : 0.4)     # fitted two-stage decay
        sd[k, s, q, p] = 30.0f0
        bg[k, s, q, p] = Float32(q == 1 ? 10.0 : 1.5)
        breath[k, s, q, p] = -200.0f0
    end
    t = Dict{String,Array}(
        "key.n_strings" => fill(UInt8(1), UK),
        "key.has_damper" => UInt8[k + 20 < 90 for k in 1:UK],
        "key.modal_mass_kg" => fill(0.01f0, UK),
        "key.hammer_mass_kg" => fill(0.008f0, UK),
        "key.felt_k" => fill(1.0f9, UK),
        "key.felt_p" => fill(2.5f0, UK),
        "key.felt_alpha" => fill(0.05f0, UK),
        "key.strike_pos" => fill(0.12f0, UK),
        "key.width_ratio" => fill(0.01f0, UK),
        "key.pol_angle" => fill(0.25f0, UK),
        "key.uc_felt_scale" => fill(0.75f0, UK),
        "string.n_partials" => np,
        "partial.freq_hz" => f,
        "partial.sigma_int" => si,
        "partial.sigma_damped" => sd,
        "partial.bridge_gamma" => bg,
        "soundboard.freq_hz" => Float32[50, 125, 300, 500, 900, 1500, 3000, 6000],
        "soundboard.sigma" => fill(12.0f0, UM),
        "soundboard.bridge_mu" => Float32[m <= n_coupled ? 0.25f0 : 0.0f0 for m in 1:UM],
        "soundboard.out_gain" => fill(0.1f0, UC, UM, 2),
        "attack.velocities" => Float32[40, 100],
        "attack.keys" => UInt8[36, 60, 96],
        "attack.band_hz" => Float32[100, 1000, 8000],
        "attack.power_db" => Float32[-40 - 3v - k - c - b - 2τ for v in 1:2, k in 1:3,
                                      c in 1:UC, b in 1:3, τ in 1:5],
        "noise.band_hz" => Float32[100, 1000, 8000],
        "noise.release_keys" => UInt8[36, 60, 96],
        "noise.release_power_db" => Float32[-50 - k - c - b - 2τ for k in 1:3, c in 1:UC,
                                            b in 1:3, τ in 1:4],
        "noise.pedal_down_power_db" => Float32[-55 - c - b - 2τ for c in 1:UC, b in 1:3, τ in 1:5],
        "noise.pedal_up_power_db" => Float32[-58 - c - b - 2τ for c in 1:UC, b in 1:3, τ in 1:4],
        "noise.pedal_breath_excite_db" => breath,
    )
    m = Dict{String,Any}(
        "format" => "piano-modal", "format_version" => version, "model" => "physical",
        "name" => "small-uncoupled", "model_version" => "2026-12-14", "units" => "SI",
        "reference_rate_hz" => 48000,
        "keys" => Dict("first_midi" => 21, "count" => 88),
        "max_strings" => US, "polarisations" => UQ, "max_partials" => UP,
        "channels" => UC, "channel_names" => ["l", "r"],
        "soundboard_modes" => UM, "coupled_soundboard_modes" => n_coupled,
        "velocity" => Dict("v_min" => 0.08, "v_max" => 19.0, "gamma" => 0.26),
        "bridge" => Dict("y0" => 0.002, "direct_gain" => [0.001, 0.002]),
        "damper" => Dict("placeholder" => false),
        "license" => "CC-BY-4.0",
        "sources" => [Dict("name" => "test", "license" => "CC0-1.0")],
        "fit" => Dict("commit" => "abc", "julia_manifest_sha256" => "def", "tasks" => ["T-092"]),
        "attack" => Dict("kind" => "noise_bands", "step_s" => 0.01,
                         "below_first_db_per_velocity" => 0.36),
        "noises" => Dict("kind" => "noise_bands", "step_s" => 0.01, "release_vel_track" => 0.82,
                         "release_hold_decay_db_per_s" => 2.0, "release_max_hold_decay_db" => 12.0,
                         "pedal_breath_rise_s" => 0.03),
    )
    strings === nothing || (m["strings"] = strings)
    if with_board_response
        m["board_response"] = Dict("rate_hz" => 48000, "seconds" => 0.01)
        t["board_response.ir"] = Float32[0.001f0 * exp(-Float32(i) / 48f0) for i in 0:479, _ in 1:2]
    end
    fitted_for_board === nothing || (m["attack"]["fitted_for_board"] = fitted_for_board)
    return t, m
end

# A small measured-modal model at v10 (for the `strings`-forbidden test).
function v10_measured()
    MS, MQ, MP, MV = 3, 1, 4, 2
    np = UInt16[k <= 20 ? 4 : (k <= 70 ? 3 : 2) for k in 1:UK, _ in 1:MS]
    f = zeros(Float32, UK, MS, MQ, MP)
    d = zeros(Float32, UK, MS, MQ, MP)
    dd = zeros(Float32, UK, MS, MP)
    E = zeros(Float32, MV, UK, MS, MQ, MP)
    G = zeros(Float32, UC, UK, MS, MQ, MP, 2)
    for k in 1:UK, s in 1:MS, p in 1:np[k, s]
        f0 = 27.5 * 2^((k - 1) / 12)
        f[k, s, 1, p] = p * f0 + 0.1s
        d[k, s, 1, p] = 0.5 + 0.1p + 0.2s
        dd[k, s, p] = max(23.0f0, d[k, s, 1, p])
        E[:, k, s, 1, p] .= [-20.0, -10.0] .- 3p
        G[:, k, s, 1, p, 1] .= [0.5, 0.4]
        G[:, k, s, 1, p, 2] .= [0.1, -0.2]
    end
    t = Dict{String,Array}(
        "key.has_damper" => UInt8[k + 20 < 90 for k in 1:UK],
        "string.n_partials" => np, "partial.freq_hz" => f, "partial.decay" => d,
        "partial.damped_decay" => dd, "partial.excite_db" => E, "partial.out_gain" => G,
        "velocity.layers" => Float32[40, 100],
        "key.contact_s" => Float32[0.0015 - 0.000005k + 0.0002v for v in 1:MV, k in 1:UK])
    m = Dict{String,Any}(
        "format" => "piano-modal", "format_version" => 10, "model" => "measured-modal",
        "name" => "small-v10", "model_version" => "2026-12-14", "units" => "SI",
        "reference_rate_hz" => 48000,
        "keys" => Dict("first_midi" => 21, "count" => 88),
        "max_strings" => MS, "polarisations" => MQ, "max_partials" => MP,
        "velocity_layers" => MV, "channels" => UC, "channel_names" => ["l", "r"],
        "components" => ["prompt", "slow", "slow_partner"],
        "excitation" => Dict("kind" => "hann_contact", "below_first_layer_db_per_velocity" => 0.36,
                             "below_first_layer_tilt_knots" => [36.0, 60.0, 90.0],
                             "below_first_layer_tilt_db_per_octave_per_velocity" => [0.1, 0.3, 0.0],
                             "below_first_layer_tilt_pivot_octaves" => 0.25),
        "output" => Dict("kind" => "re_complex_gain"),
        "damper" => Dict("placeholder" => true, "damped_t60_s" => 0.3),
        "license" => "CC-BY-4.0", "sources" => [Dict("name" => "test", "license" => "CC0-1.0")],
        "fit" => Dict("commit" => "abc", "julia_manifest_sha256" => "def", "tasks" => ["T-092"]))
    return t, m
end

# write and refuse: the error is an ArgumentError whose message contains every `why`,
# and nothing was written
function urefuse(t, m, whys...)
    mktempdir() do dir
        err = try
            write_piano_model(dir; tensors = t, manifest = m); nothing
        catch e
            e
        end
        @test err isa ArgumentError
        for why in whys
            @test err isa ArgumentError && occursin(why, err.msg)
        end
        @test isempty(readdir(dir))
    end
end

@testset "format v10" begin
    @test PIANO_FORMAT_VERSION == 10
    @test SYMPATHETIC_PARTIALS == 16
    @test SYMPATHETIC_FMAX_HZ == 4000.0

    @testset "versions 8, 9, 10 accepted; 7 and 11 refused" begin
        for v in (8, 9, 10)
            t, m = v10_physical(; version = v, strings = v >= 10 ? "uncoupled" : nothing)
            mktempdir() do dir
                write_piano_model(dir; tensors = t, manifest = m)
                r = validate_piano_model(dir)
                @test r.manifest["format_version"] == v
            end
        end
        for v in (7, 11)
            t, m = v10_physical(; version = v)
            m2 = ucopy(m)
            mktempdir() do dir
                err = try
                    write_piano_model(dir; tensors = t, manifest = m2); nothing
                catch e
                    e
                end
                @test err isa ArgumentError
                @test err isa ArgumentError && occursin("format_version must be", err.msg)
                @test err isa ArgumentError && occursin("got $v", err.msg)
                @test isempty(readdir(dir))
            end
        end
    end

    @testset "a valid uncoupled v10 model round-trips" begin
        t, m = v10_physical()
        mktempdir() do dir
            write_piano_model(dir; tensors = t, manifest = m)
            r = validate_piano_model(dir)
            @test r.manifest["format_version"] == 10
            @test r.manifest["model"] == "physical"
            @test r.manifest["strings"] == "uncoupled"
            @test r.manifest["coupled_soundboard_modes"] == 0
            for (k, v) in t
                @test r.tensors[k] == v && eltype(r.tensors[k]) == eltype(v)
            end
        end
        # an explicit `strings = "coupled"` and an absent field are both coupled v10 models
        for strings in ("coupled", nothing)
            t, m = v10_physical(; strings = strings)
            mktempdir() do dir
                write_piano_model(dir; tensors = t, manifest = m)
                r = validate_piano_model(dir)
                @test r.manifest["format_version"] == 10
                if strings === nothing
                    @test !haskey(r.manifest, "strings")
                else
                    @test r.manifest["strings"] == "coupled"
                end
            end
        end
    end

    @testset "`strings` refusals" begin
        # v8 and v9 predate the field; the refusal names the version the field needs
        for v in (8, 9)
            t, m = v10_physical(; version = v)
            urefuse(t, m, "strings", "10")
        end
        # forbidden on measured-modal, even at v10
        t, m = v10_measured()
        m["strings"] = "uncoupled"
        urefuse(t, m, "strings")
        # unknown values and wrong types
        for bad in ("", "free", "Coupled", 1, true)
            t, m = v10_physical()
            m["strings"] = bad
            urefuse(t, m, "strings")
        end
        # uncoupled needs coupled_soundboard_modes = 0 (and so an all-zero bridge mu)
        t, m = v10_physical(; n_coupled = 2)
        urefuse(t, m, "uncoupled")
    end

    @testset "[board_response] and attack.fitted_for_board across v8, v9, v10" begin
        for v in (9, 10)
            t, m = v10_physical(; version = v, strings = v == 10 ? "uncoupled" : nothing,
                with_board_response = true, fitted_for_board = "modal")
            mktempdir() do dir
                write_piano_model(dir; tensors = t, manifest = m)
                r = validate_piano_model(dir)
                @test r.manifest["format_version"] == v
                @test r.manifest["attack"]["fitted_for_board"] == "modal"
            end
        end
        t, m = v10_physical(; version = 8, strings = nothing, with_board_response = true)
        urefuse(t, m, "board_response")
        t, m = v10_physical(; version = 8, strings = nothing, fitted_for_board = "modal")
        urefuse(t, m, "fitted_for_board")
    end
end

# --- 2. uncoupled string dynamics -----------------------------------------------------------

@testset "uncoupled dynamics" begin
    fs = 48000.0

    @testset "model construction and the sympathetic amount" begin
        m = PhysicalPianoModel([umkkey()], umkboard(), umklaw())
        @test m.strings == :coupled                       # the default
        m = PhysicalPianoModel([umkkey()], umkboard(), umklaw(); strings = :uncoupled)
        @test m.strings == :uncoupled
        # invalid symbols and coupled boards are refused
        @test_throws ArgumentError PhysicalPianoModel([umkkey()], umkboard(), umklaw();
            strings = :both)
        @test_throws ArgumentError PhysicalPianoModel([umkkey()], ucoupledboard(), umklaw();
            strings = :uncoupled)
        # NaN -> 0, clamped to [0, 2], default 1.0
        st = PhysicalState(m, fs)
        @test st.sympathetic_amount == 1.0
        for (given, kept) in ((NaN, 0.0), (-1.0, 0.0), (0.5, 0.5), (3.0, 2.0))
            set_sympathetic_amount!(st, given)
            @test st.sympathetic_amount == kept
        end
    end

    @testset "the bridge admittance is irrelevant outside the sympathetic bridge" begin
        # one isolated key: the bridge cannot run, so y0 > 0 and y0 = 0 render identically,
        # at the default sympathetic amount and with the sympathetic bridge off
        for sympathetic in (1.0, 0.0)
            hi = urender(PhysicalPianoModel([umkkey()], umkboard(; y0 = 0.002), umklaw();
                strings = :uncoupled), [PhysicalEvent(1, PHYS_ON, 48, 90.0)],
                round(Int, 0.3fs), fs; sympathetic = sympathetic)
            lo = urender(PhysicalPianoModel([umkkey()], umkboard(; y0 = 0.0), umklaw();
                strings = :uncoupled), [PhysicalEvent(1, PHYS_ON, 48, 90.0)],
                round(Int, 0.3fs), fs; sympathetic = sympathetic)
            @test hi == lo
        end
    end

    @testset "no cross-key coupling without sympathetics" begin
        # the bridge needs two undamped keys: one held struck key leaves it off
        keys = [umkkey(; midi = 48), umkkey(; midi = 60, f0 = 261.63)]
        model = PhysicalPianoModel(keys, umkboard(), umklaw(); strings = :uncoupled)
        on48 = PhysicalEvent(1, PHYS_ON, 48, 90.0)
        for sympathetic in (1.0, 0.0)
            with = urender(model, [on48], round(Int, 0.2fs), fs; sympathetic = sympathetic)
            without = urender(model, [on48], round(Int, 0.2fs), fs; sympathetic = 0.0)
            @test with == without
        end
        # striking A and B in the same sample, inside hammer contact, is the exact sum of
        # A alone and B alone (no shared rounding beyond the linear output stages)
        on60 = PhysicalEvent(1, PHYS_ON, 60, 80.0)
        n = round(Int, 0.25fs)
        for sustained in (false, true)
            events = sustained ? [PhysicalEvent(1, PHYS_SUSTAIN, 0, 1.0)] : []
            both = urender(model, vcat(events, [on48, on60]), n, fs; sympathetic = 0.0)
            a = urender(model, vcat(events, [on48]), n, fs; sympathetic = 0.0)
            b = urender(model, vcat(events, [on60]), n, fs; sympathetic = 0.0)
            @test maximum(abs.(both .- (a .+ b))) <= 1e-10 * (urms(a) + urms(b))
            @test urms(both) > 0
        end
    end

    @testset "fitted two-stage decay of one string" begin
        # q = 1 fast (sigma 8), q = 2 slow (sigma 0.3): a prompt decay, then the aftersound
        key = twostagekey(; midi = 48, f0 = 130.81, n_partials = 2, gamma_v = 30.0,
            gamma_h_ratio = 0.5, has_damper = false)
        model = PhysicalPianoModel([key], umkboard(), umklaw(); strings = :uncoupled)
        ts = collect(240:240:round(Int, 1.5fs)) ./ fs
        Es = strike_energy(model, fs, round(Int, 1.5fs), 48, 90.0, 240)
        @test all(Es .> 0) && all(isfinite, Es)
        r_early = window_rate(ts, Es, 0.02, 0.2)
        r_late = window_rate(ts, Es, 0.6, 1.4)
        @test r_early > 3 * r_late                       # measurably two-stage
        @test r_early > 2.0
        @test 0.5 * 0.3 < r_late < 1.75 * 0.3            # the aftersound approaches sigma_slow
        # the hammer leaves the string and the tail is still audible
        st = PhysicalState(model, fs)
        apply_event!(st, PhysicalEvent(1, PHYS_ON, 48, 90.0))
        A = zeros(round(Int, 1.0fs), 2)
        for t in eachindex(axes(A, 1))
            A[t, 1], A[t, 2] = step_sample!(st)
        end
        @test !hammer_state(st, 48).in_contact
        @test urms(uchannels(A, size(A, 1))[:, round(Int, 0.8fs)+1:end]) > 0
    end

    @testset "una corda softens the felt, never the string count" begin
        key = umkkey(; midi = 60, f0 = 261.63, n_strings = 1)
        model = PhysicalPianoModel([key], umkboard(), umklaw(); strings = :uncoupled)
        n = round(Int, 0.4fs)
        open = urender(model, [PhysicalEvent(1, PHYS_ON, 60, 90.0)], n, fs)
        soft = urender(model, [PhysicalEvent(1, PHYS_SOFT, 0, 1.0),
            PhysicalEvent(1, PHYS_ON, 60, 90.0)], n, fs)
        @test urms(soft[:, 1:round(Int, 0.1fs)]) < urms(open[:, 1:round(Int, 0.1fs)])
        # with the felt scale neutralised the soft pedal does nothing at all
        plain = umkkey(; midi = 60, f0 = 261.63, n_strings = 1,
            hammer = HammerParams(uc_felt_scale = 1.0))
        pmodel = PhysicalPianoModel([plain], umkboard(), umklaw(); strings = :uncoupled)
        a = urender(pmodel, [PhysicalEvent(1, PHYS_ON, 60, 90.0)], n, fs)
        b = urender(pmodel, [PhysicalEvent(1, PHYS_SOFT, 0, 1.0),
            PhysicalEvent(1, PHYS_ON, 60, 90.0)], n, fs)
        @test a == b
    end

    @testset "edge cases" begin
        model = PhysicalPianoModel([umkkey()], umkboard(), umklaw(); strings = :uncoupled)
        n = 500
        # unusable note events are ignored
        for ev in (PhysicalEvent(1, PHYS_ON, 5, 80.0), PhysicalEvent(1, PHYS_ON, 200, 80.0),
                   PhysicalEvent(1, PHYS_ON, 48, 0.0), PhysicalEvent(1, PHYS_ON, 48, -3.0),
                   PhysicalEvent(1, PHYS_ON, 48, NaN))
            @test all(iszero, urender(model, [ev], n, fs))
        end
        @test all(iszero, urender(model, PhysicalEvent[], n, fs))
        # pedal events with NaN travel are clamped, not fatal
        A = urender(model, [PhysicalEvent(1, PHYS_SUSTAIN, 0, NaN),
            PhysicalEvent(1, PHYS_ON, 48, 80.0)], n, fs)
        @test all(isfinite, A) && urms(A) > 0
    end
end

# --- 3. the self-term-subtracted sympathetic bridge ------------------------------------------

@testset "sympathetic bridge" begin
    fs = 48000.0

    @testset "exact passivity at 44.1, 48 and 96 kHz" begin
        # three undamped keys with huge bridge_gamma: the 0.9 passivity cap is always active
        keys = [twostagekey(; midi = m, f0 = f, fast = 1.2, slow = 0.35, damped = 30.0,
                n_partials = 2, gamma_v = 1e4, gamma_h_ratio = 0.5, has_damper = false)
            for (m, f) in ((36, 65.4), (43, 98.0), (48, 130.81))]
        model = PhysicalPianoModel(keys, umkboard(; y0 = 0.002), umklaw(); strings = :uncoupled)
        for rate in (44100.0, 48000.0, 96000.0), amount in (0.0, 1.0, 2.0)
            st = PhysicalState(model, rate)
            set_sympathetic_amount!(st, amount)
            apply_event!(st, PhysicalEvent(1, PHYS_ON, 36, 100.0))   # one key active/in contact
            set_mode_state!(st, 43, 1, 1, 1, 0.0, 0.008)              # two more undamped keys ring
            set_mode_state!(st, 48, 1, 1, 1, 0.0, 0.006)
            engaged = false
            for _ in 1:round(Int, 0.03rate)
                step_sample!(st)
                hammer_state(st, 36).in_contact || (engaged = true; break)
            end
            @test engaged
            E1 = mechanical_energy(st)
            @test E1 > 0
            ok = true
            Eprev = E1
            for _ in 1:round(Int, 2.0rate)
                step_sample!(st)
                E = mechanical_energy(st)
                (isfinite(E) && E <= Eprev + 1e-13 * E1) || (ok = false)
                Eprev = E
            end
            @test ok                       # non-increasing at every single sample
            @test Eprev < E1               # and the damping really dissipates
        end
    end

    @testset "a single ringing mode keeps its uncoupled decay" begin
        # key 45: one bridge-coupled mode (q = 1, n = 1); key 50 rings far off resonance and
        # is held silently undamped -- the self-term cancels, so 45 decays as if uncoupled
        a = umkkey(; midi = 45, f0 = 110.0, n_partials = 1, gamma_v = 30.0,
            gamma_h_ratio = 0.0, has_damper = false)
        b = umkkey(; midi = 50, f0 = 2200.0, n_partials = 1, gamma_v = 30.0,
            gamma_h_ratio = 0.0, has_damper = false)
        model = PhysicalPianoModel([a, b], umkboard(; y0 = 0.002), umklaw(); strings = :uncoupled)
        n = round(Int, 0.6fs)
        ts = collect(240:240:n) ./ fs
        E0 = strike_energy(model, fs, n, 45, 90.0, 240)   # the sympathetic bridge is on
        # the same strike with the sympathetic bridge off
        st0 = PhysicalState(model, fs)
        set_sympathetic_amount!(st0, 0.0)
        apply_event!(st0, PhysicalEvent(1, PHYS_ON, 45, 90.0))
        Eoff = Float64[]
        for i in 1:n
            step_sample!(st0)
            i % 240 == 0 && push!(Eoff, sum(string_energies(st0, 45)))
        end
        @test length(E0) == length(Eoff)
        @test maximum(abs.(E0 .- Eoff)) <= 1e-6 * E0[1]
        r_on = window_rate(ts, E0, 0.05, 0.55)
        r_off = window_rate(ts, Eoff, 0.05, 0.55)
        @test abs(r_on - r_off) <= 1e-3 * r_off
    end

    @testset "sympathetic excitation of held keys" begin
        # C3 struck, C4 held silently undamped: C4's fundamental matches C3's second partial
        low = umkkey(; midi = 48, f0 = 130.81, n_partials = 3, gamma_v = 5.0,
            gamma_h_ratio = 0.0, has_damper = true)
        high = umkkey(; midi = 60, f0 = 261.63, n_partials = 3, gamma_v = 5.0,
            gamma_h_ratio = 0.0, has_damper = true)
        model = PhysicalPianoModel([low, high], umkboard(; y0 = 0.002), umklaw();
            strings = :uncoupled)
        energy_at = function (amount, seconds)
            st = PhysicalState(model, fs)
            set_sympathetic_amount!(st, amount)
            apply_event!(st, PhysicalEvent(1, PHYS_SUSTAIN, 0, 1.0))   # lifts C4's damper
            apply_event!(st, PhysicalEvent(1, PHYS_ON, 48, 100.0))
            for _ in 1:round(Int, seconds * fs)
                step_sample!(st)
            end
            sum(string_energies(st, 60))
        end
        @test energy_at(0.0, 0.25) == 0.0           # strictly silent with the bridge off
        @test energy_at(0.0, 0.5) == 0.0
        e1a, e1b = energy_at(1.0, 0.25), energy_at(1.0, 0.5)
        @test e1a > 0                                # driven through the bridge
        @test e1b > e1a                              # and still growing
        @test energy_at(2.0, 0.5) > e1b              # more bridge coupling, more energy
        # the bridge stays off without the bridge admittance
        flat = PhysicalPianoModel([low, high], umkboard(; y0 = 0.0), umklaw();
            strings = :uncoupled)
        st = PhysicalState(flat, fs)
        apply_event!(st, PhysicalEvent(1, PHYS_SUSTAIN, 0, 1.0))
        apply_event!(st, PhysicalEvent(1, PHYS_ON, 48, 100.0))
        for _ in 1:round(Int, 0.5fs)
            step_sample!(st)
        end
        @test sum(string_energies(st, 60)) == 0.0
    end

    @testset "only string 1, polarisation 1, partial <= 16, freq < 4 kHz, gamma > 0" begin
        # A struck C3 drives the bridge only through its q = 1 modes; every silent key below
        # would resonate strongly with C3's second partial (261.6 Hz) if the bridge included
        # any of its modes, so each exclusion is observable as exact silence.
        struck = umkkey(; midi = 48, f0 = 130.81, n_partials = 3, gamma_v = 5.0,
            gamma_h_ratio = 0.0, has_damper = false)
        included = umkkey(; midi = 60, f0 = 261.63, n_partials = 3, gamma_v = 5.0,
            gamma_h_ratio = 0.0, has_damper = false)
        q2only = umkkey(; midi = 61, f0 = 261.63, n_partials = 3, gamma_v = 5.0,
            gamma_h_ratio = 1.0, has_damper = false)
        q2only = gammamask(q2only, (s, q, n) -> q == 2)               # wrong polarisation
        p17 = umkkey(; midi = 62, f0 = 200.0, n_partials = 20, gamma_v = 5.0,
            has_damper = false)
        p17 = gammamask(p17, (s, q, n) -> n == 17)                    # 3400 Hz: partial 17
        hi = umkkey(; midi = 64, f0 = 5000.0, n_partials = 1, gamma_v = 5.0,
            has_damper = false)                                       # 5 kHz: above fmax
        g0 = umkkey(; midi = 67, f0 = 261.63, n_partials = 3, gamma_v = 0.0,
            has_damper = false)                                       # no bridge coupling
        s2 = umkkey(; midi = 69, f0 = 261.63, n_strings = 2, n_partials = 3,
            gamma_v = 5.0, has_damper = false)
        s2 = gammamask(s2, (s, q, n) -> s == 2)                       # wrong string
        model = PhysicalPianoModel([struck, included, q2only, p17, hi, g0, s2],
            umkboard(; y0 = 0.002), umklaw(); strings = :uncoupled)
        st = PhysicalState(model, fs)
        set_sympathetic_amount!(st, 1.0)
        apply_event!(st, PhysicalEvent(1, PHYS_ON, 48, 100.0))
        for _ in 1:round(Int, 0.5fs)
            step_sample!(st)
        end
        @test sum(string_energies(st, 60)) > 0          # the positive control rings
        for midi in (61, 62, 64, 67, 69)
            @test sum(string_energies(st, midi)) == 0.0 # every excluded key is exactly silent
        end
    end
end

# --- 4. differentiable fitting on uncoupled models -------------------------------------------

@testset "differentiable fitting" begin
    FS = 16_000.0
    NS = 800
    LAW = VelocityLaw(0.4, 5.0, 2.5)

    ufitkey(; kw...) = umkkey(; n_partials = 4, sigma_int = 0.4, sigma_damped = 2.0,
        gamma_v = 40.0, gamma_h_ratio = 0.15,
        hammer = HammerParams(felt_k = 2.0e9, felt_p = 2.8, felt_alpha = 0.15,
            strike_pos = 0.12, width_ratio = 0.012, pol_angle = 0.15, uc_felt_scale = 0.75),
        kw...)

    # six radiating modes, no two-way bridge coupling
    function ufitboard(; y0 = DEFAULT_BRIDGE_Y0, gain = 3.0e-3, direct = [0.4, 0.25])
        freqs = [140.0, 380.0, 900.0, 1900.0, 3300.0, 5200.0]
        sigmas = [3.0, 5.0, 8.0, 14.0, 26.0, 40.0]
        SoundboardModal(y0, 0, freqs, sigmas, zeros(length(freqs)),
            gain .* [1.0 -0.4 0.7 0.2 -0.6 0.3; -0.5 0.9 0.1 -0.8 0.4 0.6],
            gain .* [0.3 0.6 -0.2 0.5 0.9 -0.1; -0.7 0.2 0.8 -0.3 0.5 0.4], collect(direct))
    end

    # a whole 88-key uncoupled piano with fitted two-stage rates
    upiano() = PhysicalPianoModel(
        [twostagekey(; midi = k, f0 = 440.0 * 2.0^((k - 69) / 12), fast = 1.2, slow = 0.35,
            damped = 30.0, n_partials = 2, gamma_v = 40.0, has_damper = k < 90) for k in 21:108],
        ufitboard(), LAW; strings = :uncoupled)

    keyat(m, midi) = m.keys[findfirst(k -> k.midi == midi, m.keys)]

    utrace(key, sb, law, vel; n = NS, fs = FS, soft = 0.0, checkpoint = 1024) =
        render_single_note_trace(key, sb, law, vel, n, fs; strings = :uncoupled,
            soft = soft, checkpoint = checkpoint)

    unote(key, sb, law, vel; kw...) = utrace(key, sb, law, vel; kw...).audio

    uref(key, sb, law, vel, n, fs; soft = 0.0) = render_physical(
        PhysicalPianoModel([key], sb, law; strings = :uncoupled),
        soft > 0 ? [PhysicalEvent(1, PHYS_SOFT, 0, soft), PhysicalEvent(1, PHYS_ON, key.midi, vel)] :
                   [PhysicalEvent(1, PHYS_ON, key.midi, vel)], n, fs)

    noteloss(key, sb, law, vel, dy; soft = 0.0) =
        sum(unote(key, sb, law, vel; soft = soft) .* dy)

    fdiff(L, x0, h) = (L(x0 + h) - L(x0 - h)) / (2h)
    relstep(x0) = 1.0e-5 * max(abs(x0), 1.0e-3)
    atindex(A, i, v) = (B = copy(A); B[i] = v; B)

    keywith(k::KeyPhysical; mass = k.modal_mass_kg, freq = k.freq_hz, sigma_int = k.sigma_int,
            bridge_gamma = k.bridge_gamma, hammer = k.hammer) =
        KeyPhysical(k.midi, k.n_strings, k.has_damper, mass, k.n_partials, freq, sigma_int,
            k.sigma_damped, bridge_gamma, hammer)

    boardwith(sb::SoundboardModal; y0 = sb.y0, freq = sb.freq_hz, sigma = sb.sigma,
            mu = sb.bridge_mu, re = sb.out_re, im = sb.out_im, direct = sb.direct_gain) =
        SoundboardModal(y0, 0, freq, sigma, mu, re, im, direct)

    lawwith(law; v_min = law.v_min, v_max = law.v_max, gamma = law.gamma) =
        VelocityLaw(v_min, v_max, gamma)

    function hammerwith(H::HammerParams, s::Symbol, v::Real)
        d = Dict{Symbol,Float64}(:mass_kg => H.mass_kg, :felt_k => H.felt_k,
            :felt_p => H.felt_p, :felt_alpha => H.felt_alpha, :strike_pos => H.strike_pos,
            :width_ratio => H.width_ratio, :pol_angle => H.pol_angle,
            :uc_felt_scale => H.uc_felt_scale)
        d[s] = v
        HammerParams(; d...)
    end

    allzero(g::NoteGrad) =
        all(f -> (x = getfield(g, f); x isa Number ? iszero(x) : all(iszero, x)),
            fieldnames(NoteGrad))
    allfinite(g::NoteGrad) =
        all(f -> (x = getfield(g, f); x isa Number ? isfinite(x) : all(isfinite, x)),
            fieldnames(NoteGrad))

    @testset "the differentiable path is the uncoupled engine" begin
        key = ufitkey()
        sb = ufitboard()
        for vel in (40.0, 110.0), soft in (0.0, 0.7)
            r = utrace(key, sb, LAW, vel; soft = soft)
            @test size(r.audio) == (NS, 2)
            @test all(isfinite, r.audio)
            ref = uref(key, sb, LAW, vel, NS, FS; soft = soft)
            @test maximum(abs, ref) > 0
            @test maximum(abs.(r.audio .- permutedims(uchannels(ref, NS)))) < 1e-12
        end
        # the checkpoint size never changes the forward signal
        @test maximum(abs.(unote(key, sb, LAW, 90.0; checkpoint = 7) .-
                           unote(key, sb, LAW, 90.0; checkpoint = 1024))) < 1e-12
        # zero velocity: exact silence and an all-zero gradient
        rng = MersenneTwister(1)
        r = utrace(key, sb, LAW, 0.0)
        @test all(iszero, r.audio)
        @test allzero(backprop_single_note(r.trace, randn(rng, NS, 2)))
    end

    @testset "the exact adjoint against central differences" begin
        key = ufitkey()
        sb = ufitboard()
        vel, soft = 90.0, 0.6
        rng = MersenneTwister(11)
        dy = randn(rng, NS, 2) ./ sqrt(NS)
        tr = render_single_note_trace(key, sb, LAW, vel, NS, FS; strings = :uncoupled,
            soft = soft)
        g = backprop_single_note(tr.trace, dy)
        @test allfinite(g)
        @test size(g.dsigma_int) == size(key.sigma_int) == size(g.dbridge_gamma)

        L = (k, b, l) -> noteloss(k, b, l, vel, dy; soft = soft)

        # the uncoupled path: no gradient through the bridge admittance or the bridge masses
        @test g.dy0 == 0.0
        @test all(iszero, g.dsb_bridge_mu)

        # the velocity law
        h = relstep(LAW.v_min)
        @test g.dv_min ≈ fdiff(x -> L(key, sb, lawwith(LAW; v_min = x)), LAW.v_min, h) rtol = 1e-5 atol = 1e-7
        h = relstep(LAW.v_max)
        @test g.dv_max ≈ fdiff(x -> L(key, sb, lawwith(LAW; v_max = x)), LAW.v_max, h) rtol = 1e-5 atol = 1e-7
        h = relstep(LAW.gamma)
        @test g.dgamma ≈ fdiff(x -> L(key, sb, lawwith(LAW; gamma = x)), LAW.gamma, h) rtol = 1e-5 atol = 1e-7

        # the hammer
        H = key.hammer
        for (s, gv) in ((:mass_kg, g.dmass_kg), (:felt_k, g.dfelt_k), (:felt_p, g.dfelt_p),
                        (:felt_alpha, g.dfelt_alpha), (:strike_pos, g.dstrike_pos),
                        (:width_ratio, g.dwidth_ratio), (:pol_angle, g.dpol_angle),
                        (:uc_felt_scale, g.duc_felt_scale))
            x0 = getfield(H, s)
            f = x -> L(keywith(key; hammer = hammerwith(H, s, x)), sb, LAW)
            @test gv ≈ fdiff(f, x0, relstep(x0)) rtol = 1e-5 atol = 1e-7
        end

        # the modal tables: both polarisations, both stages
        @test g.dmodal_mass_kg ≈
              fdiff(x -> L(keywith(key; mass = x), sb, LAW), key.modal_mass_kg,
                  relstep(key.modal_mass_kg)) rtol = 1e-5 atol = 1e-7
        for (s, q, n) in ((1, 1, 1), (1, 1, 2), (1, 2, 1), (1, 2, 3))
            i = LinearIndices(key.freq_hz)[s, q, n]
            x0 = key.freq_hz[i]
            @test g.dfreq_hz[i] ≈
                  fdiff(x -> L(keywith(key; freq = atindex(key.freq_hz, i, x)), sb, LAW), x0,
                      relstep(x0)) rtol = 1e-5 atol = 1e-7
            x0 = key.sigma_int[i]
            @test g.dsigma_int[i] ≈
                  fdiff(x -> L(keywith(key; sigma_int = atindex(key.sigma_int, i, x)), sb, LAW),
                      x0, relstep(x0)) rtol = 1e-5 atol = 1e-7
            x0 = key.bridge_gamma[i]
            @test g.dbridge_gamma[i] ≈
                  fdiff(x -> L(keywith(key; bridge_gamma = atindex(key.bridge_gamma, i, x)), sb,
                          LAW), x0, relstep(x0)) rtol = 1e-5 atol = 1e-7
        end
        # the fast (q = 1) and slow (q = 2) stages both carry gradient
        @test !iszero(g.dsigma_int[1, 1, 1]) && !iszero(g.dsigma_int[1, 2, 1])

        # the feed-forward soundboard
        for i in (1, 3)
            x0 = sb.freq_hz[i]
            @test g.dsb_freq_hz[i] ≈
                  fdiff(x -> L(key, boardwith(sb; freq = atindex(sb.freq_hz, i, x)), LAW), x0,
                      relstep(x0)) rtol = 1e-5 atol = 1e-7
            x0 = sb.sigma[i]
            @test g.dsb_sigma[i] ≈
                  fdiff(x -> L(key, boardwith(sb; sigma = atindex(sb.sigma, i, x)), LAW), x0,
                      relstep(x0)) rtol = 1e-5 atol = 1e-7
        end
        for (c, m) in ((1, 1), (2, 3))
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
    end

    @testset "curve parameterisation: separate fast and slow decay" begin
        base = upiano()
        param = PhysicalCurveParam(base; n_dev_partials = 2)
        nθ = nparams(param)
        @test nθ > 0
        θ0 = pack_physical_param(param)
        @test length(θ0) == nθ
        @test all(isfinite, θ0)
        rng = MersenneTwister(92)
        # every finite θ, however extreme, keeps 0 < sigma_int < sigma_damped on both stages
        for θ in (zeros(nθ), fill(20.0, nθ), fill(-20.0, nθ), randn(rng, nθ))
            m = unpack_physical_model(param, θ)
            @test m.strings == :uncoupled
            @test length(m.keys) == 88
            for k in m.keys
                @test all(>(0.0), k.sigma_int)
                @test all(k.sigma_int .< k.sigma_damped)
            end
        end
        # wrong lengths and non-finite entries are refused
        @test_throws ArgumentError unpack_physical_model(param, zeros(nθ - 1))
        @test_throws ArgumentError unpack_physical_model(param, zeros(nθ + 1))
        bad = zeros(nθ); bad[1] = NaN
        @test_throws ArgumentError unpack_physical_model(param, bad)

        # q = 1 and q = 2 are parameterised separately: some θ move only the fast rates and
        # some only the slow ones, so the two stages can be fitted independently
        m0 = unpack_physical_model(param, θ0)
        s10, s20 = copy(keyat(m0, 60).sigma_int[:, 1, :]), copy(keyat(m0, 60).sigma_int[:, 2, :])
        h = 1.0e-2
        q1_only, q2_only = Int[], Int[]
        for i in 1:nθ
            e = zeros(nθ); e[i] = h
            k = keyat(unpack_physical_model(param, θ0 .+ e), 60)
            d1 = maximum(abs, k.sigma_int[:, 1, :] .- s10)
            d2 = maximum(abs, k.sigma_int[:, 2, :] .- s20)
            d1 > 1e-9 && d2 <= 1e-9 && push!(q1_only, i)
            d2 > 1e-9 && d1 <= 1e-9 && push!(q2_only, i)
        end
        @test !isempty(q1_only)
        @test !isempty(q2_only)
    end

    @testset "pullback to the curve parameters" begin
        base = upiano()
        param = PhysicalCurveParam(base; n_dev_partials = 2)
        nθ = nparams(param)
        rng = MersenneTwister(93)
        θ = 0.3 .* randn(rng, nθ)
        midis, vels, n = [48, 67], [45.0, 100.0], 400
        dys = [randn(rng, n, 2) ./ sqrt(n) for _ in 1:2]

        # L(θ) = Σ_note Σ audio(θ) .* dy, the scalar the pullback must differentiate
        function lossθ(θv)
            m = unpack_physical_model(param, θv)
            s = 0.0
            for (i, midi) in enumerate(midis)
                a = render_single_note_trace(keyat(m, midi), m.soundboard, m.velocity_law,
                    vels[i], n, FS; strings = :uncoupled).audio
                s += sum(a .* dys[i])
            end
            s
        end

        m = unpack_physical_model(param, θ)
        grads = Tuple{Int,NoteGrad}[]
        for (i, midi) in enumerate(midis)
            tr = render_single_note_trace(keyat(m, midi), m.soundboard, m.velocity_law,
                vels[i], n, FS; strings = :uncoupled)
            push!(grads, (midi, backprop_single_note(tr.trace, dys[i])))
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
end

@testset "review regressions" begin
    # Tiny y0 + zero sigma must not produce 0/0 NaN in sympathetic_coefficients!
    k1 = umkkey(; midi = 48, f0 = 130.81, n_partials = 2, sigma_int = 0.0, gamma_v = 10.0)
    k2 = umkkey(; midi = 60, f0 = 261.63, n_partials = 2, sigma_int = 0.0, gamma_v = 10.0)
    m = PhysicalPianoModel([k1, k2], umkboard(; y0 = 1e-320), umklaw(); strings = :uncoupled)
    st = PhysicalState(m, 48000.0)
    apply_event!(st, PhysicalEvent(1, PHYS_SUSTAIN, 0, 1.0))
    apply_event!(st, PhysicalEvent(1, PHYS_ON, 48, 100.0))
    for _ in 1:64
        l, r = step_sample!(st)
        @test isfinite(l) && isfinite(r)
    end

    # Board IR integer-product wrap check (rate_hz * seconds in Float64, matching Rust)
    t, mf = v10_physical(; version = 10, strings = "uncoupled", with_board_response = true)
    mf["board_response"] = Dict("rate_hz" => 4, "seconds" => 4611686018427387905)
    t["board_response.ir"] = zeros(Float32, 4, 2)
    mktempdir() do dir
        @test_throws ArgumentError write_piano_model(dir; tensors = t, manifest = mf)
    end
end

end # T-092 uncoupled strings
