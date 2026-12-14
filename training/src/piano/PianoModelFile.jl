"""
    PianoModelFile

The piano model file, `format = "piano-modal"`, `format_version = 8, 9, 10 or 11` (v11, T-091: v8 plus the required `hammer.pulse`), supporting both
`model = "measured-modal"` (T-015, v2: T-042, v3: T-050, v4: T-035, v5: T-063, v6: T-057)
and `model = "physical"` (T-058 / T-067: coupled physical strings, nonlinear hammer, passive
modal soundboard, optional refitted parametric knock and mechanical noises; v8 / T-060: the
optional `[phantom]` longitudinal modes of the bass; spec on
docs/architecture/piano-model-file.md). v9 adds the physical board response and attack-board metadata; v10 adds the physical model's optional `strings = "uncoupled"` (T-092). [`write_piano_model`](@ref)
validates and writes a directory through `write_model`; [`validate_piano_model`](@ref) checks
one on disk. The Rust reader (`crates/model-format`) applies the same rules; keep the two
lists equal.
"""
module PianoModelFile

using ...InstrumentsTraining: write_model, read_model, tensor_list, DTYPE_NAMES

export write_piano_model, validate_piano_model, validate_piano, PIANO_FORMAT_VERSION,
    PHANTOM_KIND, MAX_PHANTOM_MODES, MAX_PHANTOM_DC_BLOCK_HZ

const PIANO_FORMAT = "piano-modal"
const PIANO_FORMAT_VERSION = 11
const ACCEPTED_FORMAT_VERSIONS = (8, 9, 10, 11)
# T-091: v11 physical models carry `hammer.pulse` [88, 17, 480] F32 (disk shape = Julia shape): the
# coupled hammer's force (N) on the first PULSE_SAMPLES samples at 48 kHz from rest, per key and
# velocity of PULSE_VELOCITIES.
const HAMMER_PULSE = "hammer.pulse"
const PULSE_VELOCITIES = Float32[1; 8:8:120; 127]
const PULSE_SAMPLES = 480
const BOARD_RESPONSE_IR = "board_response.ir"
const MAX_CONTACT_S = 0.010
# Sanity bounds on the excitation / attack extrapolation slopes (dB per velocity step).
const MAX_BELOW_FIRST_DB_PER_VELOCITY = 10.0
const MAX_TILT_DB_PER_OCTAVE_PER_VELOCITY = 10.0
# The attack (T-063 / T-058 D5) and mechanical noises (T-057)
const MAX_ATTACK_STEP_S = 0.1
const MAX_ATTACK_DB = 60.0
const ATTACK_TENSORS_MEASURED = ("attack.keys", "attack.band_hz", "attack.power_db")
const ATTACK_TENSORS_PHYSICAL = ("attack.velocities", "attack.keys", "attack.band_hz", "attack.power_db")
const MAX_NOISE_STEP_S = 0.1
const MAX_NOISE_DB = 60.0
const MAX_RELEASE_HOLD_DECAY = 20.0
const MAX_RELEASE_MAX_HOLD_DECAY = 60.0
const MAX_PEDAL_BREATH_RISE_S = 0.2
const NOISE_TENSORS = (
    "noise.band_hz",
    "noise.release_keys",
    "noise.release_power_db",
    "noise.pedal_down_power_db",
    "noise.pedal_up_power_db",
    "noise.pedal_breath_excite_db",
)
const MODEL_MEASURED = "measured-modal"
const MODEL_PHYSICAL = "physical"
const FIRST_MIDI = 21
const NKEYS = 88
const MAX_PHYSICAL_STRINGS = 3
const MAX_POL_ANGLE_F32 = Float32(pi / 2)
# T-060: the physical model's optional [phantom] longitudinal modes
const PHANTOM_KIND = "longitudinal_modes"
const MAX_PHANTOM_MODES = 8
const MAX_PHANTOM_DC_BLOCK_HZ = 100.0
const PHANTOM_TENSORS = ("phantom.n_modes", "phantom.freq_hz", "phantom.sigma", "phantom.gain",
                         "phantom.parity")

# Manifest fields: name => required. Unknown fields are refused (as Rust's deny_unknown_fields).
const COMMON_TOP_FIELDS = Dict(
    "format" => true, "format_version" => true, "model" => true, "name" => true,
    "model_version" => true, "units" => true, "reference_rate_hz" => true, "keys" => true,
    "max_strings" => true, "polarisations" => true, "max_partials" => true,
    "channels" => true, "channel_names" => true, "damper" => true,
    "license" => true, "sources" => true, "fit" => true,
    "golden" => false, "attack" => false, "noises" => false, "tensors" => true,
)
const TOP_FIELDS_MEASURED = merge(COMMON_TOP_FIELDS, Dict(
    "velocity_layers" => true, "components" => true, "excitation" => true, "output" => true,
))
const TOP_FIELDS_PHYSICAL = merge(COMMON_TOP_FIELDS, Dict(
    "soundboard_modes" => true, "coupled_soundboard_modes" => true,
    "velocity" => true, "bridge" => true,
    "phantom" => false, "board_response" => false, "strings" => false,
))

const COMMON_SUB_FIELDS = Dict(
    "keys" => Dict("first_midi" => true, "count" => true),
    "damper" => Dict("placeholder" => true, "damped_t60_s" => false),
    "fit" => Dict("commit" => true, "julia_manifest_sha256" => true, "tasks" => true, "loss" => false),
    "golden" => Dict("rate_hz" => true, "seconds" => true, "max_abs_error_rel_peak" => true,
                     "block_sizes" => true),
    "noises" => Dict("kind" => true, "step_s" => true, "release_vel_track" => true,
                     "release_hold_decay_db_per_s" => true, "release_max_hold_decay_db" => true,
                     "pedal_breath_rise_s" => true),
)
const SUB_FIELDS_MEASURED = merge(COMMON_SUB_FIELDS, Dict(
    "excitation" => Dict("kind" => true, "below_first_layer_db_per_velocity" => true,
                         "below_first_layer_tilt_knots" => true,
                         "below_first_layer_tilt_db_per_octave_per_velocity" => true,
                         "below_first_layer_tilt_pivot_octaves" => true),
    "output" => Dict("kind" => true),
    "attack" => Dict("kind" => true, "step_s" => true),
))
const SUB_FIELDS_PHYSICAL = merge(COMMON_SUB_FIELDS, Dict(
    "velocity" => Dict("v_min" => true, "v_max" => true, "gamma" => true),
    "bridge" => Dict("y0" => true, "direct_gain" => true),
    "attack" => Dict("kind" => true, "step_s" => true, "below_first_db_per_velocity" => true, "fitted_for_board" => false),
    "board_response" => Dict("rate_hz" => true, "seconds" => true),
    "phantom" => Dict("kind" => true, "max_modes" => true, "max_partial_hz" => true,
                      "dc_block_hz" => true),
))
const SOURCE_FIELDS = Dict("name" => true, "license" => true, "author" => false, "url" => false,
                           "sha256" => false, "attribution" => false)

const ON, OFF, PEDAL_DOWN, PEDAL_UP, SUSTAIN_TRAVEL, SOFT_TRAVEL, SOSTENUTO = 1, 2, 3, 4, 5, 6, 7

invalid(msg) = throw(ArgumentError("piano model v$PIANO_FORMAT_VERSION: " * msg))

function check_fields(d, spec, where)
    d isa AbstractDict || invalid("`$where` must be a table")
    for k in keys(d)
        haskey(spec, k) || invalid("unknown field `$where.$k`")
    end
    for (k, req) in spec
        req && !haskey(d, k) && invalid("missing field `$where.$k`")
    end
end

num(x) = x isa Real && !(x isa Bool)
posint(x) = x isa Integer && num(x) && x > 0
nonnegint(x) = x isa Integer && num(x) && x >= 0
posreal(x) = num(x) && isfinite(x) && x > 0
nonnegreal(x) = num(x) && isfinite(x) && x >= 0
str(x) = x isa AbstractString && !isempty(strip(x))
strings(x, n) = x isa AbstractVector && length(x) == n && all(str, x)
is_physical(m) = m["model"] == MODEL_PHYSICAL

function check_manifest(m)
    m isa AbstractDict || invalid("the manifest must be a table")
    # the version first, so a manifest of another version is refused for that, not for its fields
    v = get(m, "format_version", nothing)
    v isa Integer && !(v isa Bool) && v in ACCEPTED_FORMAT_VERSIONS ||
        invalid("format_version must be 8, 9, 10 or $PIANO_FORMAT_VERSION, got $(repr(v))")
    fmt = get(m, "format", nothing)
    fmt == PIANO_FORMAT || invalid("format must be \"$PIANO_FORMAT\", got $(repr(fmt))")
    kind = get(m, "model", nothing)
    kind in (MODEL_MEASURED, MODEL_PHYSICAL) ||
        invalid("model must be \"$MODEL_MEASURED\" or \"$MODEL_PHYSICAL\", got $(repr(kind))")

    v >= 11 && kind != MODEL_PHYSICAL && invalid("format_version 11 requires a physical model")
    top_spec = kind == MODEL_PHYSICAL ? TOP_FIELDS_PHYSICAL : TOP_FIELDS_MEASURED
    sub_spec = kind == MODEL_PHYSICAL ? SUB_FIELDS_PHYSICAL : SUB_FIELDS_MEASURED
    check_fields(m, top_spec, "manifest")
    for (k, spec) in sub_spec
        haskey(m, k) && check_fields(m[k], spec, k)
    end

    str(m["name"]) && str(m["model_version"]) || invalid("name and model_version must be non-empty strings")
    m["units"] == "SI" || invalid("units must be \"SI\"")
    posint(m["reference_rate_hz"]) || invalid("reference_rate_hz must be a positive integer")
    m["keys"]["first_midi"] == FIRST_MIDI && m["keys"]["count"] == NKEYS ||
        invalid("keys must be first_midi = $FIRST_MIDI, count = $NKEYS")
    for k in ("max_strings", "polarisations", "max_partials", "channels")
        posint(m[k]) || invalid("$k must be a positive integer")
    end
    strings(m["channel_names"], m["channels"]) || invalid("channel_names must name each of the `channels`")

    if kind == MODEL_MEASURED
        posint(m["velocity_layers"]) || invalid("velocity_layers must be a positive integer")
        strings(m["components"], m["max_strings"]) || invalid("components must name each of the `max_strings`")
        m["excitation"]["kind"] == "hann_contact" || invalid("excitation.kind must be \"hann_contact\"")
        x = m["excitation"]["below_first_layer_db_per_velocity"]
        num(x) && isfinite(x) && 0 <= x <= MAX_BELOW_FIRST_DB_PER_VELOCITY ||
            invalid("excitation.below_first_layer_db_per_velocity must be finite and in [0, $MAX_BELOW_FIRST_DB_PER_VELOCITY]")
        e = m["excitation"]
        kn = e["below_first_layer_tilt_knots"]
        kn isa AbstractVector && !isempty(kn) && all(x -> num(x) && isfinite(x) && FIRST_MIDI <= x <= FIRST_MIDI + NKEYS - 1, kn) &&
            all(diff(collect(kn)) .> 0) ||
            invalid("excitation.below_first_layer_tilt_knots must be a non-empty, strictly increasing list of MIDI keys $(FIRST_MIDI)–$(FIRST_MIDI + NKEYS - 1)")
        tv = e["below_first_layer_tilt_db_per_octave_per_velocity"]
        tv isa AbstractVector && length(tv) == length(kn) &&
            all(x -> num(x) && isfinite(x) && 0 <= x <= MAX_TILT_DB_PER_OCTAVE_PER_VELOCITY, tv) ||
            invalid("excitation.below_first_layer_tilt_db_per_octave_per_velocity must be one finite value in [0, $MAX_TILT_DB_PER_OCTAVE_PER_VELOCITY] per knot")
        x = e["below_first_layer_tilt_pivot_octaves"]
        num(x) && isfinite(x) && 0 <= x <= log2(m["max_partials"]) ||
            invalid("excitation.below_first_layer_tilt_pivot_octaves must be finite and in [0, log2(max_partials)]")
        m["output"]["kind"] == "re_complex_gain" || invalid("output.kind must be \"re_complex_gain\"")
    else
        1 <= m["max_strings"] <= MAX_PHYSICAL_STRINGS ||
            invalid("max_strings for physical model must be in 1…$MAX_PHYSICAL_STRINGS")
        m["polarisations"] == 2 || invalid("polarisations for physical model must be 2")
        m["channels"] == 2 || invalid("channels for physical model must be 2")
        posint(m["soundboard_modes"]) || invalid("soundboard_modes must be a positive integer")
        nonnegint(m["coupled_soundboard_modes"]) && m["coupled_soundboard_modes"] <= m["soundboard_modes"] ||
            invalid("coupled_soundboard_modes must be an integer in 0…soundboard_modes")
        if v >= 11
            m["reference_rate_hz"] == 48000 || invalid("hammer.pulse requires 48000 Hz")
            for f in ("strings", "board_response")
                haskey(m, f) && invalid("$f is not allowed in format_version 11")
            end
            haskey(get(m, "attack", Dict()), "fitted_for_board") &&
                invalid("attack.fitted_for_board is not allowed in format_version 11")
        end
        if haskey(m, "strings")
            v >= 10 || invalid("strings requires format_version 10, got $v")
            m["strings"] in ("coupled", "uncoupled") ||
                invalid("strings must be \"coupled\" or \"uncoupled\", got $(repr(m["strings"]))")
            m["strings"] == "uncoupled" && m["coupled_soundboard_modes"] != 0 &&
                invalid("strings = \"uncoupled\" requires coupled_soundboard_modes = 0")
        end
        vel = m["velocity"]
        posreal(vel["v_min"]) || invalid("velocity.v_min must be positive")
        posreal(vel["v_max"]) && vel["v_max"] > vel["v_min"] ||
            invalid("velocity.v_max must be finite and > velocity.v_min")
        posreal(vel["gamma"]) || invalid("velocity.gamma must be positive")
        br = m["bridge"]
        nonnegreal(br["y0"]) || invalid("bridge.y0 must be finite and >= 0")
        dg = br["direct_gain"]
        dg isa AbstractVector && length(dg) == m["channels"] && all(x -> num(x) && isfinite(x), dg) ||
            invalid("bridge.direct_gain must have one finite value per channel")
        if haskey(m, "phantom")
            ph = m["phantom"]
            ph["kind"] == PHANTOM_KIND ||
                invalid("phantom.kind must be \"$PHANTOM_KIND\", got $(repr(ph["kind"]))")
            mm = ph["max_modes"]
            (mm isa Integer && !(mm isa Bool) && 1 <= mm <= MAX_PHANTOM_MODES) ||
                invalid("phantom.max_modes must be an integer in 1..$MAX_PHANTOM_MODES, got $(repr(mm))")
            mph = ph["max_partial_hz"]
            (posreal(mph) && mph < m["reference_rate_hz"] / 2) ||
                invalid("phantom.max_partial_hz must be finite and in (0, reference_rate_hz / 2)")
            dcb = ph["dc_block_hz"]
            (num(dcb) && isfinite(dcb) && 0 < dcb <= MAX_PHANTOM_DC_BLOCK_HZ) ||
                invalid("phantom.dc_block_hz must be finite and in (0, $MAX_PHANTOM_DC_BLOCK_HZ]")
        end
    end

    m["damper"]["placeholder"] isa Bool || invalid("damper.placeholder must be a boolean")
    haskey(m["damper"], "damped_t60_s") && !posreal(m["damper"]["damped_t60_s"]) &&
        invalid("damper.damped_t60_s must be positive")
    str(m["license"]) || invalid("license must be a non-empty string")
    (m["sources"] isa AbstractVector && !isempty(m["sources"])) || invalid("sources must be a non-empty list")
    for s in m["sources"]
        check_fields(s, SOURCE_FIELDS, "sources[]")
        str(s["name"]) && str(s["license"]) || invalid("every source needs a name and a licence")
    end
    f = m["fit"]
    str(f["commit"]) && str(f["julia_manifest_sha256"]) || invalid("fit.commit and fit.julia_manifest_sha256 must be strings")
    f["tasks"] isa AbstractVector && all(str, f["tasks"]) || invalid("fit.tasks must be a list of strings")
    if haskey(m, "board_response")
        v >= 9 || invalid("board_response requires format_version 9 or later")
        b = m["board_response"]
        fs, secs = b["rate_hz"], b["seconds"]
        fs isa Integer && !(fs isa Bool) && 0 < fs <= typemax(UInt32) &&
            posreal(secs) && 1 <= round(Float64(fs) * Float64(secs), RoundNearestTiesAway) <= typemax(Int) ||
            invalid("board_response rate_hz and seconds must describe a nonempty IR")
    end
    if haskey(m, "attack")
        a = m["attack"]
        if haskey(a, "fitted_for_board")
            v >= 9 || invalid("attack.fitted_for_board requires format_version 9 or later")
            a["fitted_for_board"] in ("modal", "convolution") ||
                invalid("attack.fitted_for_board must be modal or convolution")
            if a["fitted_for_board"] == "convolution" && !haskey(m, "board_response")
                invalid("attack.fitted_for_board = \"convolution\" requires [board_response]")
            end
        end
        a["kind"] == "noise_bands" || invalid("attack.kind must be \"noise_bands\"")
        posreal(a["step_s"]) && a["step_s"] <= MAX_ATTACK_STEP_S || invalid("attack.step_s must be in (0, $MAX_ATTACK_STEP_S]")
        if kind == MODEL_PHYSICAL
            s = a["below_first_db_per_velocity"]
            num(s) && isfinite(s) && 0 <= s <= MAX_BELOW_FIRST_DB_PER_VELOCITY ||
                invalid("attack.below_first_db_per_velocity must be finite and in [0, $MAX_BELOW_FIRST_DB_PER_VELOCITY]")
        end
    end
    if haskey(m, "noises")
        ns = m["noises"]
        ns["kind"] == "noise_bands" || invalid("noises.kind must be \"noise_bands\"")
        posreal(ns["step_s"]) && ns["step_s"] <= MAX_NOISE_STEP_S || invalid("noises.step_s must be in (0, $MAX_NOISE_STEP_S]")
        vt = ns["release_vel_track"]
        num(vt) && isfinite(vt) && 0 <= vt <= 1 || invalid("noises.release_vel_track must be finite and in [0, 1]")
        hd = ns["release_hold_decay_db_per_s"]
        num(hd) && isfinite(hd) && 0 <= hd <= MAX_RELEASE_HOLD_DECAY ||
            invalid("noises.release_hold_decay_db_per_s must be finite and in [0, $MAX_RELEASE_HOLD_DECAY]")
        mhd = ns["release_max_hold_decay_db"]
        num(mhd) && isfinite(mhd) && 0 <= mhd <= MAX_RELEASE_MAX_HOLD_DECAY ||
            invalid("noises.release_max_hold_decay_db must be finite and in [0, $MAX_RELEASE_MAX_HOLD_DECAY]")
        br = ns["pedal_breath_rise_s"]
        num(br) && isfinite(br) && 0 <= br <= MAX_PEDAL_BREATH_RISE_S ||
            invalid("noises.pedal_breath_rise_s must be finite and in [0, $MAX_PEDAL_BREATH_RISE_S]")
    end
    if haskey(m, "golden")
        g = m["golden"]
        posint(g["rate_hz"]) || invalid("golden.rate_hz must be a positive integer")
        posreal(g["seconds"]) || invalid("golden.seconds must be positive")
        posreal(g["max_abs_error_rel_peak"]) || invalid("golden.max_abs_error_rel_peak must be positive")
        g["block_sizes"] isa AbstractVector && !isempty(g["block_sizes"]) && all(posint, g["block_sizes"]) ||
            invalid("golden.block_sizes must be a non-empty list of positive integers")
    end
end

"The tensors v8 always expects for the model kind (besides `curve.*`, `[attack]`, `[noises]` and the `[phantom]` tensors of a physical model): name => (eltype, Julia shape)."
function expected_tensors(m)
    K, S, Q, P = NKEYS, m["max_strings"], m["polarisations"], m["max_partials"]
    C = m["channels"]
    if is_physical(m)
        M = m["soundboard_modes"]
        d = Dict(
            "key.n_strings" => (UInt8, (K,)),
            "key.has_damper" => (UInt8, (K,)),
            "key.modal_mass_kg" => (Float32, (K,)),
            "key.hammer_mass_kg" => (Float32, (K,)),
            "key.felt_k" => (Float32, (K,)),
            "key.felt_p" => (Float32, (K,)),
            "key.felt_alpha" => (Float32, (K,)),
            "key.strike_pos" => (Float32, (K,)),
            "key.width_ratio" => (Float32, (K,)),
            "key.pol_angle" => (Float32, (K,)),
            "key.uc_felt_scale" => (Float32, (K,)),
            "string.n_partials" => (UInt16, (K, S)),
            "partial.freq_hz" => (Float32, (K, S, Q, P)),
            "partial.sigma_int" => (Float32, (K, S, Q, P)),
            "partial.sigma_damped" => (Float32, (K, S, Q, P)),
            "partial.bridge_gamma" => (Float32, (K, S, Q, P)),
            "soundboard.freq_hz" => (Float32, (M,)),
            "soundboard.sigma" => (Float32, (M,)),
            "soundboard.bridge_mu" => (Float32, (M,)),
            "soundboard.out_gain" => (Float32, (C, M, 2)),
        )
        if haskey(m, "phantom")
            R = m["phantom"]["max_modes"]
            d["phantom.n_modes"] = (UInt8, (K,))
            d["phantom.freq_hz"] = (Float32, (K, R))
            d["phantom.sigma"] = (Float32, (K, R))
            d["phantom.gain"] = (Float32, (K, R))
            d["phantom.parity"] = (UInt8, (K, R))
        end
        return d
    else
        V = m["velocity_layers"]
        return Dict(
            "key.has_damper" => (UInt8, (K,)),
            "string.n_partials" => (UInt16, (K, S)),
            "partial.freq_hz" => (Float32, (K, S, Q, P)),
            "partial.decay" => (Float32, (K, S, Q, P)),
            "partial.damped_decay" => (Float32, (K, S, P)),
            "partial.excite_db" => (Float32, (V, K, S, Q, P)),
            "partial.out_gain" => (Float32, (C, K, S, Q, P, 2)),
            "velocity.layers" => (Float32, (V,)),
            "key.contact_s" => (Float32, (V, K)),
        )
    end
end

curve_part(name) = (m = match(r"^curve\.([A-Za-z0-9_]+)\.(knots|values)$", name); m === nothing ? nothing : (m[1], m[2]))

function check_structure(m, tensors)
    # The [phantom] tensors come as one group, in a fixed order (T-060).
    if is_physical(m) && haskey(m, "phantom")
        for name in PHANTOM_TENSORS
            haskey(tensors, name) || invalid("missing tensor `$name`")
        end
    else
        for name in PHANTOM_TENSORS
            haskey(tensors, name) && invalid("unexpected tensor `$name`")
        end
    end
    exp = expected_tensors(m)
    phys = is_physical(m)
    if phys && m["format_version"] >= 11
        exp[HAMMER_PULSE] = (Float32, (NKEYS, length(PULSE_VELOCITIES), PULSE_SAMPLES))
    elseif haskey(tensors, HAMMER_PULSE)
        invalid("tensor `$HAMMER_PULSE` requires a physical model of format_version 11")
    end
    attack_tensors = phys ? ATTACK_TENSORS_PHYSICAL : ATTACK_TENSORS_MEASURED
    for (name, (T, shape)) in exp
        haskey(tensors, name) || invalid("missing tensor `$name`")
        A = tensors[name]
        eltype(A) == T || invalid("tensor `$name` has dtype $(DTYPE_NAMES[eltype(A)]), expected $(DTYPE_NAMES[T])")
        size(A) == shape || invalid("tensor `$name` has shape $(collect(size(A))), expected $(collect(shape))")
    end
    if haskey(m, "board_response")
        haskey(tensors, BOARD_RESPONSE_IR) || invalid("missing tensor `$BOARD_RESPONSE_IR`")
        b = m["board_response"]
        n = round(Int, Float64(b["rate_hz"]) * Float64(b["seconds"]), RoundNearestTiesAway)
        ir = tensors[BOARD_RESPONSE_IR]
        eltype(ir) == Float32 && size(ir) == (n, 2) ||
            invalid("board_response.ir must have dtype F32 and shape [$n, 2]")
        all(isfinite, ir) || invalid("board_response.ir must contain finite values")
    elseif haskey(tensors, BOARD_RESPONSE_IR)
        invalid("tensor `$BOARD_RESPONSE_IR` without [board_response]")
    end
    if haskey(m, "attack")
        for name in attack_tensors
            haskey(tensors, name) || invalid("missing tensor `$name` (the manifest has [attack])")
        end
        kn, bh, pw = tensors["attack.keys"], tensors["attack.band_hz"], tensors["attack.power_db"]
        eltype(kn) == UInt8 && ndims(kn) == 1 && !isempty(kn) || invalid("attack.keys must be a non-empty U8 vector")
        eltype(bh) == Float32 && ndims(bh) == 1 && !isempty(bh) || invalid("attack.band_hz must be a non-empty F32 vector")
        eltype(pw) == Float32 && ndims(pw) == 5 || invalid("attack.power_db must be a 5-dimensional F32 tensor")
        C = m["channels"]
        if phys
            av = tensors["attack.velocities"]
            eltype(av) == Float32 && ndims(av) == 1 && !isempty(av) ||
                invalid("attack.velocities must be a non-empty F32 vector")
            V = length(av)
        else
            V = m["velocity_layers"]
        end
        size(pw)[1:4] == (V, length(kn), C, length(bh)) && size(pw, 5) >= 2 ||
            invalid("attack.power_db has shape $(collect(size(pw))), expected [$V, $(length(kn)), $C, $(length(bh)), T ≥ 2]")
    else
        for name in ATTACK_TENSORS_PHYSICAL
            haskey(tensors, name) && invalid("tensor `$name` without [attack] in the manifest")
        end
    end
    if haskey(m, "noises")
        for name in NOISE_TENSORS
            haskey(tensors, name) || invalid("missing tensor `$name` (the manifest has [noises])")
        end
        bh, rk, rp, pd, pu, pb = (tensors[n] for n in NOISE_TENSORS)
        eltype(bh) == Float32 && ndims(bh) == 1 && !isempty(bh) || invalid("noise.band_hz must be a non-empty F32 vector")
        eltype(rk) == UInt8 && ndims(rk) == 1 && !isempty(rk) || invalid("noise.release_keys must be a non-empty U8 vector")
        eltype(rp) == Float32 && ndims(rp) == 4 || invalid("noise.release_power_db must be a 4-dimensional F32 tensor")
        eltype(pd) == Float32 && ndims(pd) == 3 || invalid("noise.pedal_down_power_db must be a 3-dimensional F32 tensor")
        eltype(pu) == Float32 && ndims(pu) == 3 || invalid("noise.pedal_up_power_db must be a 3-dimensional F32 tensor")
        eltype(pb) == Float32 && ndims(pb) == 4 || invalid("noise.pedal_breath_excite_db must be a 4-dimensional F32 tensor")
        C, S, Q, P = m["channels"], m["max_strings"], m["polarisations"], m["max_partials"]
        size(rp)[1:3] == (length(rk), C, length(bh)) && size(rp, 4) >= 2 ||
            invalid("noise.release_power_db has shape $(collect(size(rp))), expected [$(length(rk)), $C, $(length(bh)), T ≥ 2]")
        size(pd)[1:2] == (C, length(bh)) && size(pd, 3) >= 2 ||
            invalid("noise.pedal_down_power_db has shape $(collect(size(pd))), expected [$C, $(length(bh)), T ≥ 2]")
        size(pu)[1:2] == (C, length(bh)) && size(pu, 3) >= 2 ||
            invalid("noise.pedal_up_power_db has shape $(collect(size(pu))), expected [$C, $(length(bh)), T ≥ 2]")
        size(pb) == (NKEYS, S, Q, P) ||
            invalid("noise.pedal_breath_excite_db has shape $(collect(size(pb))), expected [$NKEYS, $S, $Q, $P]")
    else
        for name in NOISE_TENSORS
            haskey(tensors, name) && invalid("tensor `$name` without [noises] in the manifest")
        end
    end
    curves = Dict{String,Dict{String,Any}}()
    for (name, A) in tensors
        (haskey(exp, name) || name in attack_tensors || name in NOISE_TENSORS || name == BOARD_RESPONSE_IR) && continue
        c = curve_part(name)
        c === nothing && invalid("unexpected tensor `$name`")
        get!(curves, c[1], Dict{String,Any}())[c[2]] = A
    end
    for (c, d) in curves
        haskey(d, "knots") && haskey(d, "values") || invalid("curve `$c` needs both knots and values")
        kn, va = d["knots"], d["values"]
        eltype(kn) == Float32 && eltype(va) == Float32 || invalid("curve `$c` must be F32")
        ndims(kn) == 1 && size(kn) == size(va) && length(kn) >= 2 || invalid("curve `$c`: knots and values must be equal-length vectors (≥ 2)")
        all(isfinite, kn) && all(isfinite, va) && issorted(kn; lt = <=) || invalid("curve `$c`: knots strictly increasing, all finite")
    end
    tensor_list(tensors) == m["tensors"] || invalid("the manifest's [tensors] table does not match model.safetensors")
end

# Same interpolation as the Rust model-format reader.
function tilt_at(key, knots, values)
    upper = searchsortedlast(knots, key) + 1
    upper == 1 && return first(values)
    upper > length(knots) && return last(values)
    lower = upper - 1
    w = (key - knots[lower]) / (knots[upper] - knots[lower])
    return (1 - w) * values[lower] + w * values[upper]
end

function check_values_measured(m, t, nyq)
    S, Q, P = m["max_strings"], m["polarisations"], m["max_partials"]
    np = t["string.n_partials"]
    all(n -> 1 <= n <= P, np) || invalid("string.n_partials must be in 1…$P")
    f, d, dd = t["partial.freq_hz"], t["partial.decay"], t["partial.damped_decay"]
    E, G = t["partial.excite_db"], t["partial.out_gain"]
    L = t["velocity.layers"]
    all(v -> isfinite(v) && 0 < v <= 127, L) && all(diff(L) .> 0) ||
        invalid("velocity.layers must increase strictly within (0, 127]")
    excitation = m["excitation"]
    knots = excitation["below_first_layer_tilt_knots"]
    tilts = excitation["below_first_layer_tilt_db_per_octave_per_velocity"]
    level = excitation["below_first_layer_db_per_velocity"]
    pivot = excitation["below_first_layer_tilt_pivot_octaves"]
    limit_db = 20 * log10(Float64(floatmax(Float32)))
    slopes = [tilt_at(key, knots, tilts) for key in FIRST_MIDI:(FIRST_MIDI + NKEYS - 1)]
    for k in 1:NKEYS, s in 1:S
        n = np[k, s]
        for p in 1:P
            valid = p <= n
            where = "key $(FIRST_MIDI + k - 1), string $s, partial $p"
            if valid
                for q in 1:Q
                    0 < f[k, s, q, p] < nyq || invalid("partial.freq_hz at $where is $(f[k, s, q, p]); must be in (0, $nyq)")
                    d[k, s, q, p] > 0 && isfinite(d[k, s, q, p]) || invalid("partial.decay at $where must be positive")
                    dd[k, s, p] >= d[k, s, q, p] || invalid("partial.damped_decay at $where is below the free decay")
                end
                isfinite(dd[k, s, p]) || invalid("partial.damped_decay at $where must be finite")
                all(isfinite, view(E, :, k, s, :, p)) || invalid("partial.excite_db at $where must be finite")
                # Use the same slope rounding as the engine for the soft endpoint.
                tilt = Float32(slopes[k] * (log2(Float64(p)) - pivot))
                below = Float32(level + Float64(tilt))
                soft_gain_db = max(-Float64(L[1]) * Float64(below), 0.0)
                all(db -> db <= limit_db, view(E, :, k, s, :, p)) &&
                    all(db -> db + soft_gain_db <= limit_db, view(E, 1, k, s, :, p)) ||
                    invalid("partial.excite_db at $where: excitation exceeds the f32 amplitude limit")
                all(isfinite, view(G, :, k, s, :, p, :)) || invalid("partial.out_gain at $where must be finite")
            else
                (all(iszero, view(f, k, s, :, p)) && all(iszero, view(d, k, s, :, p)) && iszero(dd[k, s, p]) &&
                 all(iszero, view(E, :, k, s, :, p)) && all(iszero, view(G, :, k, s, :, p, :))) ||
                    invalid("invalid partial at $where (beyond n_partials) must be zero in every table")
            end
        end
    end
    all(x -> isfinite(x) && 0 < x <= MAX_CONTACT_S, t["key.contact_s"]) ||
        invalid("key.contact_s must be in (0, $MAX_CONTACT_S] s")
end

function check_values_physical(m, t, nyq)
    S, Q, P = m["max_strings"], m["polarisations"], m["max_partials"]
    M, Mc = m["soundboard_modes"], m["coupled_soundboard_modes"]
    nstr = t["key.n_strings"]
    all(n -> 1 <= n <= S, nstr) || invalid("key.n_strings must be in 1…$S")
    all(x -> isfinite(x) && x > 0, t["key.modal_mass_kg"]) || invalid("key.modal_mass_kg must be finite and > 0")
    all(x -> isfinite(x) && x > 0, t["key.hammer_mass_kg"]) || invalid("key.hammer_mass_kg must be finite and > 0")
    all(x -> isfinite(x) && x > 0, t["key.felt_k"]) || invalid("key.felt_k must be finite and > 0")
    all(x -> isfinite(x) && x > 1, t["key.felt_p"]) || invalid("key.felt_p must be finite and > 1")
    all(x -> isfinite(x) && x >= 0, t["key.felt_alpha"]) || invalid("key.felt_alpha must be finite and >= 0")
    all(x -> isfinite(x) && 0 < x < 0.5f0, t["key.strike_pos"]) || invalid("key.strike_pos must be finite and in (0, 0.5)")
    all(x -> isfinite(x) && x >= 0, t["key.width_ratio"]) || invalid("key.width_ratio must be finite and >= 0")
    all(x -> isfinite(x) && 0 <= x <= MAX_POL_ANGLE_F32, t["key.pol_angle"]) ||
        invalid("key.pol_angle must be finite and in [0, pi/2]")
    all(x -> isfinite(x) && 0 < x <= 1, t["key.uc_felt_scale"]) ||
        invalid("key.uc_felt_scale must be finite and in (0, 1]")

    np = t["string.n_partials"]
    f = t["partial.freq_hz"]
    si = t["partial.sigma_int"]
    sd = t["partial.sigma_damped"]
    bg = t["partial.bridge_gamma"]
    for k in 1:NKEYS
        ns_k = Int(nstr[k])
        for s in 1:S
            n = Int(np[k, s])
            if s <= ns_k
                1 <= n <= P || invalid("string.n_partials at key $(FIRST_MIDI + k - 1), string $s must be in 1…$P")
            else
                n == 0 || invalid("string.n_partials at key $(FIRST_MIDI + k - 1), unused string $s must be 0")
            end
            for p in 1:P
                valid = s <= ns_k && p <= n
                where = "key $(FIRST_MIDI + k - 1), string $s, partial $p"
                if valid
                    for q in 1:Q
                        0 < f[k, s, q, p] < nyq ||
                            invalid("partial.freq_hz at $where is $(f[k, s, q, p]); must be in (0, $nyq)")
                        isfinite(si[k, s, q, p]) && si[k, s, q, p] >= 0 ||
                            invalid("partial.sigma_int at $where must be finite and >= 0")
                        isfinite(sd[k, s, q, p]) && sd[k, s, q, p] >= si[k, s, q, p] ||
                            invalid("partial.sigma_damped at $where must be finite and >= partial.sigma_int")
                        isfinite(bg[k, s, q, p]) && bg[k, s, q, p] >= 0 ||
                            invalid("partial.bridge_gamma at $where must be finite and >= 0")
                    end
                else
                    (all(iszero, view(f, k, s, :, p)) && all(iszero, view(si, k, s, :, p)) &&
                     all(iszero, view(sd, k, s, :, p)) && all(iszero, view(bg, k, s, :, p))) ||
                        invalid("invalid partial at $where (beyond n_strings/n_partials) must be zero in every table")
                end
            end
        end
    end

    sbf, sbs, sbm, sbg = t["soundboard.freq_hz"], t["soundboard.sigma"], t["soundboard.bridge_mu"], t["soundboard.out_gain"]
    all(x -> isfinite(x) && 0 < x < nyq, sbf) || invalid("soundboard.freq_hz must be in (0, $nyq)")
    all(x -> isfinite(x) && x >= 0, sbs) || invalid("soundboard.sigma must be finite and >= 0")
    all(x -> isfinite(x) && x >= 0, sbm) || invalid("soundboard.bridge_mu must be finite and >= 0")
    all(iszero, view(sbm, (Mc + 1):M)) ||
        invalid("soundboard.bridge_mu beyond coupled_soundboard_modes ($Mc) must be 0")
    all(isfinite, sbg) || invalid("soundboard.out_gain must be finite")

    if haskey(m, "phantom")
        R = m["phantom"]["max_modes"]
        nm, pf, ps, pg, pp = t["phantom.n_modes"], t["phantom.freq_hz"], t["phantom.sigma"],
            t["phantom.gain"], t["phantom.parity"]
        for k in 1:NKEYS
            n = Int(nm[k])
            0 <= n <= R || invalid("phantom.n_modes at key $(FIRST_MIDI + k - 1) must be in 0..$R, got $n")
            for r in 1:R
                where = "key $(FIRST_MIDI + k - 1), phantom mode $r"
                if r <= n
                    0 < pf[k, r] < nyq ||
                        invalid("phantom.freq_hz at $where is $(pf[k, r]); must be in (0, $nyq)")
                    isfinite(ps[k, r]) && ps[k, r] > 0 ||
                        invalid("phantom.sigma at $where must be finite and > 0")
                    isfinite(pg[k, r]) && pg[k, r] >= 0 ||
                        invalid("phantom.gain at $where must be finite and >= 0")
                    pp[k, r] in (0x00, 0x01) || invalid("phantom.parity at $where must be 0 or 1")
                else
                    iszero(pf[k, r]) || invalid("phantom.freq_hz at $where (beyond n_modes) must be zero")
                    iszero(ps[k, r]) || invalid("phantom.sigma at $where (beyond n_modes) must be zero")
                    iszero(pg[k, r]) || invalid("phantom.gain at $where (beyond n_modes) must be zero")
                    iszero(pp[k, r]) || invalid("phantom.parity at $where (beyond n_modes) must be zero")
                end
            end
        end
    end
end

function check_values(m, t)
    S, P = m["max_strings"], m["max_partials"]
    nyq = m["reference_rate_hz"] / 2
    all(x -> x in (0x00, 0x01), t["key.has_damper"]) || invalid("key.has_damper must be 0 or 1")
    if is_physical(m)
        check_values_physical(m, t, nyq)
        haskey(t, HAMMER_PULSE) && !all(x -> isfinite(x) && x >= 0, t[HAMMER_PULSE]) &&
            invalid("hammer.pulse must contain finite values >= 0")
    else
        check_values_measured(m, t, nyq)
    end
    np = t["string.n_partials"]
    if haskey(m, "attack")
        if is_physical(m)
            av = t["attack.velocities"]
            all(v -> isfinite(v) && 0 < v <= 127, av) && all(diff(av) .> 0) ||
                invalid("attack.velocities must increase strictly within (0, 127]")
        end
        kn, bh, pw = t["attack.keys"], t["attack.band_hz"], t["attack.power_db"]
        all(k -> FIRST_MIDI <= k <= FIRST_MIDI + NKEYS - 1, kn) && all(diff(Int.(kn)) .> 0) ||
            invalid("attack.keys must be strictly increasing MIDI keys $(FIRST_MIDI)–$(FIRST_MIDI + NKEYS - 1)")
        all(f -> isfinite(f) && 0 < f < nyq, bh) && all(diff(bh) .> 0) ||
            invalid("attack.band_hz must be strictly increasing within (0, $nyq) Hz")
        all(x -> isfinite(x) && x <= MAX_ATTACK_DB, pw) || invalid("attack.power_db must be finite and at most $MAX_ATTACK_DB dB")
    end
    if haskey(m, "noises")
        bh, rk, rp, pd, pu, pb = (t[n] for n in NOISE_TENSORS)
        all(f -> isfinite(f) && 0 < f < nyq, bh) && all(diff(bh) .> 0) ||
            invalid("noise.band_hz must be strictly increasing within (0, $nyq) Hz")
        if haskey(m, "attack")
            bh == t["attack.band_hz"] || invalid("noise.band_hz must equal attack.band_hz when both [attack] and [noises] are present")
        end
        all(k -> FIRST_MIDI <= k <= FIRST_MIDI + NKEYS - 1, rk) && all(diff(Int.(rk)) .> 0) ||
            invalid("noise.release_keys must be strictly increasing MIDI keys $(FIRST_MIDI)–$(FIRST_MIDI + NKEYS - 1)")
        all(x -> isfinite(x) && x <= MAX_NOISE_DB, rp) ||
            invalid("noise.release_power_db must be finite and at most $MAX_NOISE_DB dB")
        all(x -> isfinite(x) && x <= MAX_NOISE_DB, pd) ||
            invalid("noise.pedal_down_power_db must be finite and at most $MAX_NOISE_DB dB")
        all(x -> isfinite(x) && x <= MAX_NOISE_DB, pu) ||
            invalid("noise.pedal_up_power_db must be finite and at most $MAX_NOISE_DB dB")
        for k in 1:NKEYS, s in 1:S
            n = np[k, s]
            for p in 1:P
                if p <= n
                    all(x -> isfinite(x) && x <= MAX_NOISE_DB, view(pb, k, s, :, p)) ||
                        invalid("noise.pedal_breath_excite_db at key $(FIRST_MIDI + k - 1), string $s, partial $p must be finite and at most $MAX_NOISE_DB dB")
                else
                    all(iszero, view(pb, k, s, :, p)) ||
                        invalid("noise.pedal_breath_excite_db at key $(FIRST_MIDI + k - 1), string $s, partial $p (beyond n_partials) must be zero")
                end
            end
        end
    end
end

function check_golden(m, g)
    haskey(m, "golden") || invalid("golden.safetensors without a [golden] table in the manifest")
    spec = Dict("events.sample" => UInt32, "events.kind" => UInt8, "events.key" => UInt8,
                "events.velocity" => Float32, "output" => Float32)
    for (name, T) in spec
        haskey(g, name) || invalid("golden: missing tensor `$name`")
        eltype(g[name]) == T || invalid("golden: `$name` must be $(DTYPE_NAMES[T])")
    end
    for name in keys(g)
        haskey(spec, name) || invalid("golden: unexpected tensor `$name`")
    end
    ns, kind, key, vel = g["events.sample"], g["events.kind"], g["events.key"], g["events.velocity"]
    E = length(ns)
    all(x -> ndims(x) == 1 && length(x) == E, (ns, kind, key, vel)) || invalid("golden: event columns must be vectors of one length")
    N = round(Int, m["golden"]["rate_hz"] * m["golden"]["seconds"], RoundNearestTiesAway)
    size(g["output"]) == (N, m["channels"]) || invalid("golden: output must be [$N, $(m["channels"])], got $(collect(size(g["output"])))")
    all(isfinite, g["output"]) || invalid("golden: output must be finite")
    issorted(ns) || invalid("golden: events must be in time order")
    all(<(N), ns) || invalid("golden: event beyond the output")
    for i in 1:E
        kind[i] in (ON, OFF, PEDAL_DOWN, PEDAL_UP, SUSTAIN_TRAVEL, SOFT_TRAVEL, SOSTENUTO) ||
            invalid("golden: event $i has kind $(kind[i])")
        if kind[i] in (ON, OFF)
            FIRST_MIDI <= key[i] < FIRST_MIDI + NKEYS || invalid("golden: event $i has key $(key[i])")
        end
        if kind[i] == ON
            isfinite(vel[i]) && 0 < vel[i] <= 127 || invalid("golden: note-on $i has velocity $(vel[i])")
        elseif kind[i] in (SUSTAIN_TRAVEL, SOFT_TRAVEL, SOSTENUTO)
            isfinite(vel[i]) && 0 <= vel[i] <= 1 || invalid("golden: pedal event $i has value $(vel[i]); must be in [0, 1]")
        end
    end
end

"""
    validate_piano(manifest, tensors, golden = nothing)

Check a v8–v11 piano model (manifest with its `[tensors]` table, model tensors, optional golden
tensors) against the format; throws `ArgumentError` on the first violation.
"""
function validate_piano(manifest, tensors, golden = nothing)
    check_manifest(manifest)
    check_structure(manifest, tensors)
    check_values(manifest, tensors)
    golden === nothing ? (haskey(manifest, "golden") && invalid("[golden] table without golden.safetensors")) :
        check_golden(manifest, golden)
    return nothing
end

"""
    write_piano_model(dir; tensors, manifest, golden = nothing)

Validate and write a v8–v11 piano model directory. `manifest` is without `[tensors]`
(generated); `golden` holds `events.sample` (U32, 0-based), `events.kind` (U8: 1 note-on,
2 note-off, 3 pedal down, 4 pedal up, 5 sustain travel, 6 soft travel, 7 sostenuto),
`events.key` (U8, MIDI; 0 for pedal events), `events.velocity` (F32) and `output` [N, C] (F32).
Nothing is written if a check fails.
"""
function write_piano_model(dir::AbstractString; tensors, manifest, golden = nothing)
    full = Dict{String,Any}(String(k) => v for (k, v) in manifest)
    haskey(full, "tensors") && invalid("`tensors` is generated; leave it out of the manifest")
    full["tensors"] = tensor_list(tensors)
    validate_piano(full, tensors, golden)
    return write_model(dir; tensors, manifest, golden)
end

"""
    validate_piano_model(dir) -> (; tensors, manifest, golden)

Read a model directory and validate it as a v8–v11 piano model (also that the manifest's
`[tensors]` table equals the file's header); throws `ArgumentError` if it fails.
"""
function validate_piano_model(dir::AbstractString)
    r = read_model(dir)
    validate_piano(r.manifest, r.tensors, r.golden)
    return r
end

end # module
