# Tests of the v8, v9 and v10 piano model file (T-015, T-042, T-050, T-035, T-063, T-057, T-060, InstrumentsTraining.Piano.PianoModelFile): a small valid
# model round-trips; every validation rule refuses one broken fixture and writes nothing.
using InstrumentsTraining.Piano.PianoModelFile
using InstrumentsTraining.Piano.PhysicalPiano: PHANTOM_EVEN, PHANTOM_ODD
using InstrumentsTraining: write_model, read_model
using TOML: TOML

const K_, S_, Q_, P_, V_, C_ = 88, 3, 1, 4, 2, 2

function small_piano()
    np = UInt16[k <= 20 ? 4 : (k <= 70 ? 3 : 2) for k in 1:K_, _ in 1:S_]
    f = zeros(Float32, K_, S_, Q_, P_); d = zeros(Float32, K_, S_, Q_, P_); dd = zeros(Float32, K_, S_, P_)
    E = zeros(Float32, V_, K_, S_, Q_, P_); G = zeros(Float32, C_, K_, S_, Q_, P_, 2)
    for k in 1:K_, s in 1:S_, p in 1:np[k, s]
        f0 = 27.5 * 2^((k - 1) / 12)
        f[k, s, 1, p] = p * f0 + 0.1s
        d[k, s, 1, p] = 0.5 + 0.1p + 0.2s
        dd[k, s, p] = max(23.0, d[k, s, 1, p])
        E[:, k, s, 1, p] .= [-20.0, -10.0] .- 3p
        G[:, k, s, 1, p, 1] .= [0.5, 0.4]; G[:, k, s, 1, p, 2] .= [0.1, -0.2]
    end
    t = Dict{String,Array}(
        "key.has_damper" => UInt8[k + 20 < 90 for k in 1:K_],
        "string.n_partials" => np, "partial.freq_hz" => f, "partial.decay" => d,
        "partial.damped_decay" => dd, "partial.excite_db" => E, "partial.out_gain" => G,
        "velocity.layers" => Float32[40, 100],
        "key.contact_s" => Float32[0.0015 - 0.000005k + 0.0002v for v in 1:V_, k in 1:K_],
        "curve.cents_et.knots" => Float32.(21:108), "curve.cents_et.values" => zeros(Float32, 88),
        "attack.keys" => UInt8[36, 60, 96], "attack.band_hz" => Float32[100, 1000, 8000],
        "attack.power_db" => Float32[-40 - 3v - k - c - b - 2τ for v in 1:V_, k in 1:3, c in 1:C_, b in 1:3, τ in 1:5],
        "noise.band_hz" => Float32[100, 1000, 8000],
        "noise.release_keys" => UInt8[36, 60, 96],
        "noise.release_power_db" => Float32[-50 - k - c - b - 2τ for k in 1:3, c in 1:C_, b in 1:3, τ in 1:4],
        "noise.pedal_down_power_db" => Float32[-55 - c - b - 2τ for c in 1:C_, b in 1:3, τ in 1:5],
        "noise.pedal_up_power_db" => Float32[-58 - c - b - 2τ for c in 1:C_, b in 1:3, τ in 1:4],
        "noise.pedal_breath_excite_db" => Float32[p <= np[k, s] ? (k <= 20 && p == 1 ? -65.0f0 : -200.0f0) : 0.0f0
                                                  for k in 1:K_, s in 1:S_, _ in 1:Q_, p in 1:P_])
    m = Dict{String,Any}(
        "format" => "piano-modal", "format_version" => 8, "model" => "measured-modal",
        "name" => "small", "model_version" => "2026-12-01", "units" => "SI", "reference_rate_hz" => 48000,
        "keys" => Dict("first_midi" => 21, "count" => 88), "max_strings" => S_, "polarisations" => Q_,
        "max_partials" => P_, "velocity_layers" => V_, "channels" => C_, "channel_names" => ["l", "r"],
        "components" => ["prompt", "slow", "slow_partner"],
        "excitation" => Dict("kind" => "hann_contact", "below_first_layer_db_per_velocity" => 0.36,
                             "below_first_layer_tilt_knots" => [36.0, 60.0, 90.0],
                             "below_first_layer_tilt_db_per_octave_per_velocity" => [0.1, 0.3, 0.0],
                             "below_first_layer_tilt_pivot_octaves" => 0.25),
        "output" => Dict("kind" => "re_complex_gain"),
        "damper" => Dict("placeholder" => true, "damped_t60_s" => 0.3),
        "license" => "CC-BY-4.0", "sources" => [Dict("name" => "test", "license" => "CC0-1.0")],
        "fit" => Dict("commit" => "abc", "julia_manifest_sha256" => "def", "tasks" => ["T-015"]),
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

dcopy(x::AbstractDict) = Dict{String,Any}(k => dcopy(v) for (k, v) in x)
dcopy(x::AbstractVector) = map(dcopy, x)
dcopy(x::AbstractArray) = copy(x)
dcopy(x) = x

# (what, mutate!(t, m, g)) — each must be refused
const BROKEN = [
    ("missing tensor", "missing tensor `partial.decay`", (t, m, g) -> delete!(t, "partial.decay")),
    ("wrong dtype", "`key.has_damper` has dtype F32", (t, m, g) -> t["key.has_damper"] = Float32.(t["key.has_damper"])),
    ("wrong shape", "`velocity.layers` has shape [3], expected [2]", (t, m, g) -> t["velocity.layers"] = Float32[40, 80, 100]),
    ("unexpected tensor", "unexpected tensor `partial.extra`", (t, m, g) -> t["partial.extra"] = zeros(Float32, 3)),
    ("curve without values", "curve `cents_et` needs both", (t, m, g) -> delete!(t, "curve.cents_et.values")),
    ("wrong format", "format must be", (t, m, g) -> m["format"] = "piano"),
    ("wrong version", "format_version must be 8", (t, m, g) -> m["format_version"] = 0),
    ("version 1 (impulse)", "format_version must be 8", (t, m, g) -> m["format_version"] = 1),
    ("version 2 (per-decade slope)", "format_version must be 8", (t, m, g) -> m["format_version"] = 2),
    ("version 3 (no tilt)", "format_version must be 8", (t, m, g) -> m["format_version"] = 3),
    ("version 4 (no attack)", "format_version must be 8", (t, m, g) -> m["format_version"] = 4),
    ("version 5 (no noises)", "format_version must be 8", (t, m, g) -> m["format_version"] = 5),
    ("version 6 (no physical)", "format_version must be 8", (t, m, g) -> m["format_version"] = 6),
    ("version 7 (no phantom)", "format_version must be 8", (t, m, g) -> m["format_version"] = 7),
    # T-057: mechanical noises
    ("noises table without tensors", "missing tensor `noise.release_power_db`", (t, m, g) -> delete!(t, "noise.release_power_db")),
    ("noises tensors without table", "without [noises] in the manifest", (t, m, g) -> delete!(m, "noises")),
    ("noises kind", "noises.kind", (t, m, g) -> m["noises"]["kind"] = "sample"),
    ("noises step 0", "noises.step_s", (t, m, g) -> m["noises"]["step_s"] = 0.0),
    ("noises step too long", "noises.step_s", (t, m, g) -> m["noises"]["step_s"] = 0.5),
    ("noises unknown field", "unknown field `noises.extra`", (t, m, g) -> m["noises"]["extra"] = 1),
    ("noises vel_track > 1", "noises.release_vel_track", (t, m, g) -> m["noises"]["release_vel_track"] = 1.5),
    ("noises vel_track < 0", "noises.release_vel_track", (t, m, g) -> m["noises"]["release_vel_track"] = -0.1),
    ("noises hold_decay > 20", "noises.release_hold_decay_db_per_s", (t, m, g) -> m["noises"]["release_hold_decay_db_per_s"] = 25.0),
    ("noises max_hold_decay > 60", "noises.release_max_hold_decay_db", (t, m, g) -> m["noises"]["release_max_hold_decay_db"] = 61.0),
    ("noises breath_rise > 0.2", "noises.pedal_breath_rise_s", (t, m, g) -> m["noises"]["pedal_breath_rise_s"] = 0.5),
    ("noises band mismatch with attack", "noise.band_hz must equal attack.band_hz", (t, m, g) -> t["noise.band_hz"][2] = 1200.0),
    ("noises band at Nyquist", "noise.band_hz", (t, m, g) -> (delete!(m, "attack"); foreach(k -> delete!(t, k), ("attack.keys", "attack.band_hz", "attack.power_db")); t["noise.band_hz"][3] = 24000)),
    ("noises release keys unsorted", "noise.release_keys must be strictly increasing", (t, m, g) -> t["noise.release_keys"][2] = 36),
    ("noises release key off keyboard", "noise.release_keys must be strictly increasing", (t, m, g) -> t["noise.release_keys"][1] = 20),
    ("noises release shape", "noise.release_power_db has shape", (t, m, g) -> t["noise.release_power_db"] = zeros(Float32, 2, C_, 3, 4)),
    ("noises release one point", "noise.release_power_db has shape", (t, m, g) -> t["noise.release_power_db"] = zeros(Float32, 3, C_, 3, 1)),
    ("noises pedal_down shape", "noise.pedal_down_power_db has shape", (t, m, g) -> t["noise.pedal_down_power_db"] = zeros(Float32, C_, 2, 5)),
    ("noises pedal_up one point", "noise.pedal_up_power_db has shape", (t, m, g) -> t["noise.pedal_up_power_db"] = zeros(Float32, C_, 3, 1)),
    ("noises release NaN", "noise.release_power_db must be finite", (t, m, g) -> t["noise.release_power_db"][1, 1, 1, 1] = NaN),
    ("noises pedal_down too loud", "noise.pedal_down_power_db must be finite", (t, m, g) -> t["noise.pedal_down_power_db"][1, 1, 1] = 61),
    ("noises pedal_up too loud", "noise.pedal_up_power_db must be finite", (t, m, g) -> t["noise.pedal_up_power_db"][1, 1, 1] = 61),
    ("noises breath shape", "noise.pedal_breath_excite_db has shape", (t, m, g) -> t["noise.pedal_breath_excite_db"] = zeros(Float32, K_, S_, Q_, P_ - 1)),
    ("noises breath NaN", "noise.pedal_breath_excite_db", (t, m, g) -> t["noise.pedal_breath_excite_db"][1, 1, 1, 1] = NaN),
    ("noises breath too loud", "noise.pedal_breath_excite_db", (t, m, g) -> t["noise.pedal_breath_excite_db"][1, 1, 1, 1] = 61),
    ("noises breath non-zero invalid partial", "noise.pedal_breath_excite_db", (t, m, g) -> t["noise.pedal_breath_excite_db"][88, 1, 1, 4] = -50),
    # T-063: the attack
    ("attack table without tensors", "missing tensor `attack.power_db`", (t, m, g) -> delete!(t, "attack.power_db")),
    ("attack tensors without table", "without [attack] in the manifest", (t, m, g) -> delete!(m, "attack")),
    ("attack kind", "attack.kind", (t, m, g) -> m["attack"]["kind"] = "sample"),
    ("attack step 0", "attack.step_s", (t, m, g) -> m["attack"]["step_s"] = 0.0),
    ("attack step too long", "attack.step_s", (t, m, g) -> m["attack"]["step_s"] = 0.5),
    ("attack unknown field", "unknown field `attack.seed`", (t, m, g) -> m["attack"]["seed"] = 1),
    ("attack shape", "attack.power_db has shape", (t, m, g) -> t["attack.power_db"] = zeros(Float32, V_, 2, C_, 3, 5)),
    ("attack one point", "attack.power_db has shape", (t, m, g) -> t["attack.power_db"] = zeros(Float32, V_, 3, C_, 3, 1)),
    ("attack keys dtype", "attack.keys must be", (t, m, g) -> t["attack.keys"] = Float32[36, 60, 96]),
    ("attack keys not increasing", "attack.keys must be strictly increasing", (t, m, g) -> t["attack.keys"][2] = 36),
    ("attack key off the keyboard", "attack.keys must be strictly increasing", (t, m, g) -> t["attack.keys"][1] = 20),
    ("attack band at Nyquist", "attack.band_hz", (t, m, g) -> t["attack.band_hz"][3] = 24000),
    ("attack bands not increasing", "attack.band_hz", (t, m, g) -> t["attack.band_hz"][2] = 100),
    ("attack NaN", "attack.power_db must be finite", (t, m, g) -> t["attack.power_db"][1, 2, 1, 2, 3] = NaN),
    ("attack too loud", "attack.power_db must be finite", (t, m, g) -> t["attack.power_db"][2, 1, 2, 1, 1] = 61),
    ("v3 manifest without the tilt", "missing field `excitation.below_first_layer_tilt_knots`", (t, m, g) -> delete!(m["excitation"], "below_first_layer_tilt_knots")),
    ("soft excitation overflow", "excitation exceeds the f32 amplitude limit", (t, m, g) -> begin
        m["excitation"]["below_first_layer_tilt_db_per_octave_per_velocity"] .= 10.0
        m["excitation"]["below_first_layer_tilt_pivot_octaves"] = 2.0
        t["velocity.layers"][1] = 80.0
    end),
    ("negative tilt", "below_first_layer_tilt_db_per_octave_per_velocity", (t, m, g) -> m["excitation"]["below_first_layer_tilt_db_per_octave_per_velocity"][2] = -0.01),
    ("NaN tilt", "below_first_layer_tilt_db_per_octave_per_velocity", (t, m, g) -> m["excitation"]["below_first_layer_tilt_db_per_octave_per_velocity"][1] = NaN),
    ("tilt values not one per knot", "below_first_layer_tilt_db_per_octave_per_velocity", (t, m, g) -> pop!(m["excitation"]["below_first_layer_tilt_db_per_octave_per_velocity"])),
    ("no tilt knots", "below_first_layer_tilt_knots", (t, m, g) -> (m["excitation"]["below_first_layer_tilt_knots"] = Float64[]; m["excitation"]["below_first_layer_tilt_db_per_octave_per_velocity"] = Float64[])),
    ("tilt knots not increasing", "below_first_layer_tilt_knots", (t, m, g) -> m["excitation"]["below_first_layer_tilt_knots"][2] = 36.0),
    ("tilt knot outside the keyboard", "below_first_layer_tilt_knots", (t, m, g) -> m["excitation"]["below_first_layer_tilt_knots"][3] = 109.0),
    # review (Codex, 2026-12-04): the real v3 manifest is refused for its version, not a missing field;
    # a float version is refused as in Rust; values large enough to overflow f32 in the engine are refused
    ("real v3 manifest", "format_version must be 8", (t, m, g) -> (m["format_version"] = 3; foreach(k -> delete!(m["excitation"], k),
        ["below_first_layer_tilt_knots", "below_first_layer_tilt_db_per_octave_per_velocity", "below_first_layer_tilt_pivot_octaves"]))),
    ("float version", "format_version must be 8", (t, m, g) -> m["format_version"] = 8.0),
    ("huge tilt", "below_first_layer_tilt_db_per_octave_per_velocity", (t, m, g) -> m["excitation"]["below_first_layer_tilt_db_per_octave_per_velocity"][2] = 1e40),
    ("huge level slope", "below_first_layer_db_per_velocity", (t, m, g) -> m["excitation"]["below_first_layer_db_per_velocity"] = 1e40),
    ("pivot beyond the partials", "below_first_layer_tilt_pivot_octaves", (t, m, g) -> m["excitation"]["below_first_layer_tilt_pivot_octaves"] = 30.0),
    ("negative pivot", "below_first_layer_tilt_pivot_octaves", (t, m, g) -> m["excitation"]["below_first_layer_tilt_pivot_octaves"] = -0.5),
    ("Inf pivot", "below_first_layer_tilt_pivot_octaves", (t, m, g) -> m["excitation"]["below_first_layer_tilt_pivot_octaves"] = Inf),
    ("negative slope below the first layer", "below_first_layer_db_per_velocity", (t, m, g) -> m["excitation"]["below_first_layer_db_per_velocity"] = -0.1),
    ("old slope field", "excitation", (t, m, g) -> (delete!(m["excitation"], "below_first_layer_db_per_velocity"); m["excitation"]["below_first_layer_db_per_decade"] = 40.0)),
    ("impulse excitation", "excitation.kind must be \"hann_contact\"", (t, m, g) -> m["excitation"]["kind"] = "impulse"),
    ("no contact table", "missing tensor `key.contact_s`", (t, m, g) -> delete!(t, "key.contact_s")),
    ("contact shape", "`key.contact_s` has shape [88, 2]", (t, m, g) -> t["key.contact_s"] = zeros(Float32, 88, 2)),
    ("contact 0", "key.contact_s must be in", (t, m, g) -> t["key.contact_s"][1, 5] = 0),
    ("contact too long", "key.contact_s must be in", (t, m, g) -> t["key.contact_s"][2, 5] = 0.02),
    ("contact NaN", "key.contact_s must be in", (t, m, g) -> t["key.contact_s"][2, 7] = NaN),
    ("wrong model kind", "model must be", (t, m, g) -> m["model"] = "waveguide"),
    ("unknown field", "unknown field `manifest.status`", (t, m, g) -> m["status"] = "draft"),
    ("unknown sub-field", "unknown field `damper.rule`", (t, m, g) -> m["damper"]["rule"] = "prose"),
    ("missing field", "missing field `manifest.fit`", (t, m, g) -> delete!(m, "fit")),
    ("wrong key count", "keys must be", (t, m, g) -> m["keys"]["count"] = 87),
    ("components count", "components must name", (t, m, g) -> m["components"] = ["a", "b"]),
    ("excitation kind", "excitation.kind", (t, m, g) -> m["excitation"]["kind"] = "pulse"),
    ("no licence", "license", (t, m, g) -> m["license"] = ""),
    ("n_partials 0", "string.n_partials", (t, m, g) -> t["string.n_partials"][5, 1] = 0),
    ("n_partials > P", "string.n_partials", (t, m, g) -> t["string.n_partials"][5, 1] = 5),
    ("NaN gain", "partial.out_gain at key 23, string 1, partial 1", (t, m, g) -> t["partial.out_gain"][1, 3, 1, 1, 1, 2] = NaN),
    ("Inf excitation", "partial.excite_db at key 23, string 1, partial 1", (t, m, g) -> t["partial.excite_db"][2, 3, 1, 1, 1] = Inf),
    ("decay ≤ 0", "partial.decay at key 30, string 2, partial 1", (t, m, g) -> t["partial.decay"][10, 2, 1, 1] = 0),
    ("damped below free", "partial.damped_decay at key 30, string 2, partial 1", (t, m, g) -> t["partial.damped_decay"][10, 2, 1] = 0.1),
    ("frequency at Nyquist", "partial.freq_hz at key 108, string 1, partial 1", (t, m, g) -> t["partial.freq_hz"][88, 1, 1, 1] = 24000),
    ("non-zero invalid partial", "invalid partial at key 108, string 1, partial 4", (t, m, g) -> t["partial.excite_db"][1, 88, 1, 1, 4] = -3),
    ("layers not increasing", "velocity.layers", (t, m, g) -> t["velocity.layers"] .= Float32[100, 40]),
    ("layer above 127", "velocity.layers", (t, m, g) -> t["velocity.layers"] .= Float32[40, 128]),
    ("has_damper 2", "key.has_damper", (t, m, g) -> t["key.has_damper"][1] = 2),
    ("golden kind", "has kind 8", (t, m, g) -> g["events.kind"][2] = 8),
    ("golden key", "has key 10", (t, m, g) -> g["events.key"][2] = 10),
    ("golden velocity", "note-on 2 has velocity", (t, m, g) -> g["events.velocity"][2] = 0),
    ("golden order", "time order", (t, m, g) -> g["events.sample"] .= UInt32[0, 300, 100, 200]),
    ("golden old dtype", "`events.sample` must be U32", (t, m, g) -> g["events.sample"] = Float32.(g["events.sample"])),
    ("golden output shape", "output must be [480, 2]", (t, m, g) -> g["output"] = zeros(Float32, 479, 2)),
    ("golden without table", "without a [golden] table", (t, m, g) -> delete!(m, "golden")),
]

@testset "PianoModelFile v8" begin
    t, m, g = small_piano()
    @testset "valid measured model round-trips" begin
        mktempdir() do dir
            write_piano_model(dir; tensors = t, manifest = m, golden = g)
            r = validate_piano_model(dir)
            @test r.manifest["format_version"] == 8
            @test r.manifest["tensors"]["partial.out_gain"]["shape"] == [C_, K_, S_, Q_, P_, 2]
            for (k, v) in t
                @test r.tensors[k] == v && eltype(r.tensors[k]) == eltype(v)
            end
            for (k, v) in g
                @test r.golden[k] == v && eltype(r.golden[k]) == eltype(v)
            end
        end
        mktempdir() do dir                       # without golden file and table
            m2 = dcopy(m); delete!(m2, "golden")
            write_piano_model(dir; tensors = t, manifest = m2)
            @test validate_piano_model(dir).golden === nothing
        end
        mktempdir() do dir                       # without an attack (T-063: optional), with noises
            t2, m2 = Dict{String,Array}(k => copy(v) for (k, v) in t), dcopy(m); delete!(m2, "attack")
            foreach(k -> delete!(t2, k), ("attack.keys", "attack.band_hz", "attack.power_db"))
            write_piano_model(dir; tensors = t2, manifest = m2, golden = g)
            r = validate_piano_model(dir)
            @test !haskey(r.manifest, "attack") && haskey(r.manifest, "noises")
        end
        mktempdir() do dir                       # without noises (T-057: optional), with attack
            t2, m2 = Dict{String,Array}(k => copy(v) for (k, v) in t), dcopy(m); delete!(m2, "noises")
            foreach(k -> delete!(t2, k), ("noise.band_hz", "noise.release_keys", "noise.release_power_db",
                                          "noise.pedal_down_power_db", "noise.pedal_up_power_db", "noise.pedal_breath_excite_db"))
            write_piano_model(dir; tensors = t2, manifest = m2, golden = g)
            r = validate_piano_model(dir)
            @test haskey(r.manifest, "attack") && !haskey(r.manifest, "noises")
        end
    end

    @testset "refused: $what" for (what, why, mutate!) in BROKEN
        t2, m2, g2 = dcopy(t), dcopy(m), dcopy(g)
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

    @testset "refused on disk: manifest [tensors] table differs from the file" begin
        mktempdir() do dir
            write_piano_model(dir; tensors = t, manifest = m, golden = g)
            path = joinpath(dir, "manifest.toml")
            man = TOML.parsefile(path)
            man["tensors"]["velocity.layers"]["shape"] = [3]
            open(io -> TOML.print(io, man; sorted = true), path, "w")
            @test_throws ArgumentError validate_piano_model(dir)
        end
    end

    @testset "physical model round-trip and refusals" begin
        S_p, Q_p, P_p, M_p, Mc_p, C_p = 3, 2, 4, 8, 2, 2
        nstr = UInt8[k <= 8 ? 1 : (k <= 20 ? 2 : 3) for k in 1:K_]
        np = UInt16[s <= nstr[k] ? (k <= 40 ? 4 : 2) : 0 for k in 1:K_, s in 1:S_p]
        f = zeros(Float32, K_, S_p, Q_p, P_p)
        si = zeros(Float32, K_, S_p, Q_p, P_p)
        sd = zeros(Float32, K_, S_p, Q_p, P_p)
        bg = zeros(Float32, K_, S_p, Q_p, P_p)
        for k in 1:K_, s in 1:nstr[k], q in 1:Q_p, p in 1:np[k, s]
            f0 = 27.5 * 2^((k - 1) / 12)
            f[k, s, q, p] = min(Float32(p * f0 + 0.1s + 0.05q), 20000.0f0)
            si[k, s, q, p] = Float32(0.2 + 0.05p)
            sd[k, s, q, p] = Float32(6.0 + 0.1p)
            bg[k, s, q, p] = Float32(q == 1 ? 10.0 : 1.5)
        end
        sbm = Float32[m <= Mc_p ? 0.25f0 : 0.0f0 for m in 1:M_p]
        tp = Dict{String,Array}(
            "key.n_strings" => nstr,
            "key.has_damper" => UInt8[k + 20 < 90 for k in 1:K_],
            "key.modal_mass_kg" => fill(0.01f0, K_),
            "key.hammer_mass_kg" => fill(0.008f0, K_),
            "key.felt_k" => fill(1.0f9, K_),
            "key.felt_p" => fill(2.5f0, K_),
            "key.felt_alpha" => fill(0.05f0, K_),
            "key.strike_pos" => fill(0.12f0, K_),
            "key.width_ratio" => fill(0.01f0, K_),
            "key.pol_angle" => fill(0.25f0, K_),
            "key.uc_felt_scale" => fill(0.75f0, K_),
            "string.n_partials" => np,
            "partial.freq_hz" => f,
            "partial.sigma_int" => si,
            "partial.sigma_damped" => sd,
            "partial.bridge_gamma" => bg,
            "soundboard.freq_hz" => Float32[50, 125, 300, 500, 900, 1500, 3000, 6000],
            "soundboard.sigma" => fill(12.0f0, M_p),
            "soundboard.bridge_mu" => sbm,
            "soundboard.out_gain" => fill(0.1f0, C_p, M_p, 2),
            "attack.velocities" => Float32[40, 100],
            "attack.keys" => UInt8[36, 60, 96],
            "attack.band_hz" => Float32[100, 1000, 8000],
            "attack.power_db" => Float32[-40 - 3v - k - c - b - 2τ for v in 1:2, k in 1:3, c in 1:C_p, b in 1:3, τ in 1:5],
            "noise.band_hz" => Float32[100, 1000, 8000],
            "noise.release_keys" => UInt8[36, 60, 96],
            "noise.release_power_db" => Float32[-50 - k - c - b - 2τ for k in 1:3, c in 1:C_p, b in 1:3, τ in 1:4],
            "noise.pedal_down_power_db" => Float32[-55 - c - b - 2τ for c in 1:C_p, b in 1:3, τ in 1:5],
            "noise.pedal_up_power_db" => Float32[-58 - c - b - 2τ for c in 1:C_p, b in 1:3, τ in 1:4],
            "noise.pedal_breath_excite_db" => Float32[p <= np[k, s] ? -200.0f0 : 0.0f0
                                                      for k in 1:K_, s in 1:S_p, _ in 1:Q_p, p in 1:P_p],
        )
        mp = Dict{String,Any}(
            "format" => "piano-modal", "format_version" => 8, "model" => "physical",
            "name" => "small-phys", "model_version" => "2026-12-09", "units" => "SI",
            "reference_rate_hz" => 48000,
            "keys" => Dict("first_midi" => 21, "count" => 88),
            "max_strings" => S_p, "polarisations" => Q_p, "max_partials" => P_p,
            "channels" => C_p, "channel_names" => ["l", "r"],
            "soundboard_modes" => M_p, "coupled_soundboard_modes" => Mc_p,
            "velocity" => Dict("v_min" => 0.08, "v_max" => 19.0, "gamma" => 0.26),
            "bridge" => Dict("y0" => 0.002, "direct_gain" => [0.001, 0.002]),
            "damper" => Dict("placeholder" => false),
            "license" => "CC-BY-4.0",
            "sources" => [Dict("name" => "test", "license" => "CC0-1.0")],
            "fit" => Dict("commit" => "abc", "julia_manifest_sha256" => "def", "tasks" => ["T-058", "T-067"]),
            "golden" => Dict("rate_hz" => 48000, "seconds" => 0.01, "max_abs_error_rel_peak" => 1e-4,
                             "block_sizes" => [1, 64, 513]),
            "attack" => Dict("kind" => "noise_bands", "step_s" => 0.01, "below_first_db_per_velocity" => 0.36),
            "noises" => Dict("kind" => "noise_bands", "step_s" => 0.01, "release_vel_track" => 0.82,
                             "release_hold_decay_db_per_s" => 2.0, "release_max_hold_decay_db" => 12.0,
                             "pedal_breath_rise_s" => 0.03),
        )
        gp = Dict{String,Array}(
            "events.sample" => UInt32[0, 10, 50, 100, 150, 200],
            "events.kind" => UInt8[6, 1, 5, 7, 2, 5],
            "events.key" => UInt8[0, 60, 0, 0, 60, 0],
            "events.velocity" => Float32[1.0, 80.0, 0.5, 1.0, 0.0, 0.0],
            "output" => zeros(Float32, 480, 2),
        )
        mktempdir() do dir
            write_piano_model(dir; tensors = tp, manifest = mp, golden = gp)
            r = validate_piano_model(dir)
            @test r.manifest["model"] == "physical"
            @test r.manifest["soundboard_modes"] == M_p
        end
        phys_broken = [
            ("measured field on physical", "unknown field `manifest.excitation`", (t, m, g) -> m["excitation"] = Dict()),
            ("bad polarisations", "polarisations for physical model must be 2", (t, m, g) -> m["polarisations"] = 1),
            ("coupled > total", "coupled_soundboard_modes", (t, m, g) -> m["coupled_soundboard_modes"] = M_p + 1),
            ("v_max <= v_min", "velocity.v_max", (t, m, g) -> m["velocity"]["v_max"] = 0.05),
            ("negative y0", "bridge.y0", (t, m, g) -> m["bridge"]["y0"] = -0.1),
            ("n_strings 0", "key.n_strings", (t, m, g) -> t["key.n_strings"][1] = 0),
            ("felt_p <= 1", "key.felt_p", (t, m, g) -> t["key.felt_p"][1] = 1.0),
            ("strike_pos >= 0.5", "key.strike_pos", (t, m, g) -> t["key.strike_pos"][1] = 0.5),
            ("uc_felt_scale > 1", "key.uc_felt_scale", (t, m, g) -> t["key.uc_felt_scale"][1] = 1.1),
            ("unused string nonzero n_partials", "unused string 2 must be 0", (t, m, g) -> t["string.n_partials"][1, 2] = 1),
            ("unused string nonzero freq", "invalid partial at key 21, string 2, partial 1", (t, m, g) -> t["partial.freq_hz"][1, 2, 1, 1] = 100),
            ("damped < int", "partial.sigma_damped", (t, m, g) -> t["partial.sigma_damped"][1, 1, 1, 1] = 0.05),
            ("bridge_mu beyond coupled", "soundboard.bridge_mu beyond", (t, m, g) -> t["soundboard.bridge_mu"][Mc_p + 1] = 0.1),
            ("missing attack.velocities", "missing tensor `attack.velocities`", (t, m, g) -> delete!(t, "attack.velocities")),
            ("attack.velocities unsorted", "attack.velocities must increase", (t, m, g) -> t["attack.velocities"] .= Float32[100, 40]),
            ("golden travel > 1", "must be in [0, 1]", (t, m, g) -> g["events.velocity"][3] = 1.5),
            ("golden soft < 0", "must be in [0, 1]", (t, m, g) -> g["events.velocity"][1] = -0.1),
        ]
        for (what, why, mutate!) in phys_broken
            t2, m2, g2 = dcopy(tp), dcopy(mp), dcopy(gp)
            mutate!(t2, m2, g2)
            mktempdir() do dir
                err = try
                    write_piano_model(dir; tensors = t2, manifest = m2, golden = g2); nothing
                catch e
                    e
                end
                @test err isa ArgumentError
                err isa ArgumentError && (occursin(why, err.msg) || @warn "physical $what refused for another reason" err.msg)
                @test err isa ArgumentError && occursin(why, err.msg)
                @test isempty(readdir(dir))
            end
        end
    end
end

@testset "PianoModelFile v8 and v9 board and phantom metadata" begin

# (not `const`: a testset body is a local scope, where `const` is invalid Julia)
K8, S8, Q8, P8, M8, MC8, C8, R8 = 88, 3, 2, 4, 8, 2, 2, 8

pcopy(x::AbstractDict) = Dict{String,Any}(k => pcopy(v) for (k, v) in x)
pcopy(x::AbstractVector) = map(pcopy, x)
pcopy(x::AbstractArray) = copy(x)
pcopy(x) = x

# A small physical model at format_version 8, optionally with a [phantom] table and its tensors.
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

@testset "Piano model format: versions 1–7 and 12 refused naming 8 through 11" begin
    for v in (1:7..., 12)
        t, m, g = v8_physical()
        m2 = pcopy(m); m2["format_version"] = v
        mktempdir() do dir
            err = try
                write_piano_model(dir; tensors = t, manifest = m2, golden = g); nothing
            catch e
                e
            end
            @test err isa ArgumentError
            @test err isa ArgumentError && err.msg == "piano model v11: format_version must be 8, 9, 10 or 11, got $v"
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

@testset "format v9: convolution attack requires a board response" begin
    t, m, g = v8_physical()
    m["format_version"] = 9
    m["attack"]["fitted_for_board"] = "convolution"
    err = ArgumentError("piano model v11: attack.fitted_for_board = \"convolution\" requires [board_response]")
    mktempdir() do dir
        @test_throws err write_piano_model(dir; tensors = t, manifest = m, golden = g)
        write_model(dir; tensors = t, manifest = m, golden = g)
        @test_throws err validate_piano_model(dir)
    end
end

@testset "format v9: board response shape diagnostic uses integer dimensions" begin
    t, m, g = v8_physical()
    m["format_version"] = 9
    m["board_response"] = Dict("rate_hz" => 48000, "seconds" => 3 / 48000)
    t["board_response.ir"] = zeros(Float32, 2, 2)
    mktempdir() do dir
        err = ArgumentError("piano model v11: board_response.ir must have dtype F32 and shape [3, 2]")
        @test_throws err write_piano_model(dir; tensors = t, manifest = m, golden = g)
        m["board_response"]["seconds"] = 1e20
        @test_throws ArgumentError write_piano_model(dir; tensors = t, manifest = m, golden = g)
    end
end

@testset "v9 board response round trip and validation" begin
    t, m, g = v8_physical(; with_phantom = true)
    m["format_version"] = 9
    mktempdir() do dir
        write_piano_model(dir; tensors = t, manifest = m, golden = g)
        @test !haskey(validate_piano_model(dir).manifest, "board_response")
        m["attack"]["fitted_for_board"] = "modal"
        write_piano_model(dir; tensors = t, manifest = m, golden = g)
        @test validate_piano_model(dir).manifest["attack"]["fitted_for_board"] == "modal"
        delete!(m["attack"], "fitted_for_board")
        m["board_response"] = Dict("rate_hz" => 48000, "seconds" => 2 / 48000)
        ir = Float32[1 2; 3 4]
        t["board_response.ir"] = ir
        for board in (nothing, "modal", "convolution")
            if board !== nothing
                m["attack"]["fitted_for_board"] = board
            end
            write_piano_model(dir; tensors = t, manifest = m, golden = g)
            @test validate_piano_model(dir).tensors["board_response.ir"] == ir
        end
        for tap in (zeros(Float32, 0, 2), zeros(Float32, 2, 1),
                    zeros(Float32, 3, 2), zeros(Float64, 2, 2), Float32[NaN 0; 0 0])
            t["board_response.ir"] = tap
            @test_throws ArgumentError write_piano_model(dir; tensors = t, manifest = m, golden = g)
        end
        t["board_response.ir"] = ir
        for rate in (0, -48000, 48000.5)
            bad = copy(m)
            bad["board_response"] = Dict("rate_hz" => rate, "seconds" => 2 / 48000)
            @test_throws ArgumentError write_piano_model(dir; tensors = t, manifest = bad, golden = g)
        end
        m["attack"]["fitted_for_board"] = "feed-forward"
        @test_throws ArgumentError write_piano_model(dir; tensors = t, manifest = m, golden = g)
        t, measured, g = v8_measured()
        measured["format_version"] = 9
        measured["board_response"] = m["board_response"]
        @test_throws ArgumentError write_piano_model(dir; tensors = t, manifest = measured, golden = g)
    end
end

end
