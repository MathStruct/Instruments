"""
    EPianoModelFile

E-008: the model files of the electric pianos (docs/architecture/electric-piano-model-file.md).

- `format = "electric-piano"`, `model = "bar-pickup"`: struck bars, each with a pickup.
- `format = "electric-clavichord"`, `model = "string-tangent"`: a string per key, struck and held by
  the key's tip.

Both hold physical values per key. What depends on the host's rate is computed when a model is loaded.
[`validate_epiano`](@ref) applies the same rules as the Rust readers (`crates/electric-piano`);
keep the two equal.
"""
module EPianoModelFile

using ...InstrumentsTraining: write_model, read_model, tensor_list, MANIFEST_FILE, MODEL_FILE, GOLDEN_FILE
using ..BarPiano: BarKey
using ..PublishedPianos: BarModel, Value, PlayedNote, render_notes
using ..ClavinetString: StiffString, Tip

export validate_epiano, write_epiano, read_epiano, bar_manifest, bar_tensors, bar_model, golden_vectors,
    ClavichordKey, clavichord_manifest, clavichord_tensors, clavichord_keys

const BARS = "electric-piano"
const STRINGS = "electric-clavichord"
const VERSION = 1
const MAX_MODES = 8
const MAX_STAGES = 16
const STATUS = ("sourced", "derived", "estimate", "fitted")
const STAGES = ("one-pole-lowpass", "one-pole-highpass")

invalid(msg) = throw(ArgumentError("electric piano model: " * msg))

number(x) = x isa Real && !(x isa Bool) && isfinite(x)
whole(x) = x isa Integer && !(x isa Bool)
text(x) = x isa AbstractString && !isempty(strip(x))

# Field => (required, test). Unknown fields are refused, so that a typo cannot pass.
const KEYS = Dict("first_midi" => (true, x -> whole(x) && 0 <= x <= 127), "count" => (true, x -> whole(x) && 1 <= x <= 128))
const VALUE = Dict("name" => (true, text), "value" => (true, text), "source" => (true, text),
    "status" => (true, x -> x in STATUS))
const STAGE = Dict("kind" => (true, x -> x in STAGES), "corner_hz" => (true, x -> number(x) && 1 <= x <= 1e5))
const SOURCE = Dict("name" => (true, text), "license" => (true, text), "author" => (false, text),
    "url" => (false, text), "sha256" => (false, text), "attribution" => (false, text))
const FIT = Dict("commit" => (true, text), "julia_manifest_sha256" => (true, text),
    "tasks" => (true, x -> x isa AbstractVector && all(text, x)), "loss" => (false, number))
const RATE = 48_000
const GOLDEN = Dict("rate_hz" => (true, x -> whole(x) && x == RATE), "seconds" => (true, x -> number(x) && x > 0),
    "max_abs_error_rel_peak" => (true, x -> number(x) && x > 0),
    "block_sizes" => (true, x -> x isa AbstractVector && !isempty(x) && all(b -> whole(b) && b > 0, x)))
const PICKUP = Dict("name" => (true, text))

table(spec) = x -> (check_table(x, spec); true)
list(spec; empty = false) = x -> x isa AbstractVector && (empty || !isempty(x)) && (foreach(e -> check_table(e, spec), x); true)

const COMMON = Dict(
    "format" => (true, text), "format_version" => (true, whole), "model" => (true, text), "name" => (true, text),
    "model_version" => (true, text), "units" => (true, x -> x == "SI"), "keys" => (true, table(KEYS)),
    "stages" => (true, x -> list(STAGE; empty = true)(x) && length(x) <= MAX_STAGES), "license" => (true, text), "sources" => (true, list(SOURCE)),
    "values" => (true, list(VALUE)), "fit" => (true, table(FIT)), "golden" => (false, table(GOLDEN)),
    "tensors" => (true, x -> x isa AbstractDict))
const MANIFEST = Dict(
    BARS => merge(COMMON, Dict(
        "max_modes" => (true, x -> whole(x) && 1 <= x <= MAX_MODES),
        "velocity" => (true, table(Dict("exponent" => (true, x -> number(x) && 0 < x <= 5),
            "contact_exponent" => (true, x -> number(x) && 0 <= x <= 1)))),
        "hammer" => (true, x -> x == "half-sine"), "pickup" => (true, x -> x == "bell-3/2"))),
    STRINGS => merge(COMMON, Dict(
        "yarn_points" => (true, x -> whole(x) && 0 <= x <= 64), "pickups" => (true, list(PICKUP)),
        "velocity" => (true, table(Dict("exponent" => (true, x -> number(x) && 0 < x <= 5),
            "min_m_s" => (true, x -> number(x) && x > 0), "max_m_s" => (true, x -> number(x) && x > 0),
            "lift_m_s" => (true, x -> number(x) && x > 0)))))))
const MODEL = Dict(BARS => "bar-pickup", STRINGS => "string-tangent")

function check_table(t, spec)
    t isa AbstractDict || invalid("expected a table, got $t")
    for k in keys(t)
        haskey(spec, k) || invalid("unknown field `$k`")
    end
    for (k, (required, test)) in spec
        haskey(t, k) ? (test(t[k]) || invalid("field `$k` is not allowed to be $(t[k])")) :
        required && invalid("missing field `$k`")
    end
end

# Tensor => (axes, test of every value): K keys, M modes, P pickups.
between(lo, hi) = x -> lo <= x <= hi
const TENSORS = Dict(
    BARS => Dict(
        "bar.n_modes" => ("K", between(1, MAX_MODES)), "bar.freq_hz" => ("KM", between(0, 20_000)),
        "bar.t60_s" => ("KM", between(0, 1000)), "bar.amp" => ("KM", between(-1e6, 1e6)),
        "hammer.contact_s" => ("K", between(1e-5, 0.05)), "hammer.impulse" => ("K", between(1e-9, 1e9)),
        "damper.rate" => ("K", between(0, 1e4)), "pickup.rest" => ("K", between(-1e3, 1e3)),
        "pickup.width" => ("K", between(1e-6, 1e3)), "pickup.width_far" => ("K", between(1e-6, 1e3)),
        "pickup.gain" => ("K", between(0, 1e3))),
    STRINGS => Dict(
        "string.length_m" => ("K", between(0.02, 5)), "string.anvil_m" => ("K", between(1e-3, 5)),
        "string.tension_n" => ("K", between(0.1, 5000)), "string.mass_kg_m" => ("K", between(1e-5, 0.5)),
        "string.bending_n_m2" => ("K", between(0, 1)), "string.loss" => ("K", between(0, 1000)),
        "string.loss2" => ("K", between(0, 1)), "yarn.rate" => ("K", between(0, 1e4)),
        "yarn.from_m" => ("K", between(0, 5)), "yarn.to_m" => ("K", between(0, 5)),
        "tip.depth_m" => ("K", between(1e-6, 0.05)), "tip.press_m" => ("K", between(0, 0.05)),
        "tip.tip_n_m" => ("K", between(1, 1e8)), "tip.anvil_n_m" => ("K", between(1, 1e8)),
        "tip.rest_m" => ("K", between(0, 0.05)), "pickup.distance_m" => ("KP", between(0, 5)),
        "pickup.gain" => ("KP", between(-1e3, 1e3))))

function check_bars(m, t)
    n = t["bar.n_modes"]
    for k in eachindex(n)
        where_ = "key $(m["keys"]["first_midi"] + k - 1)"
        used, spare = 1:n[k], n[k]+1:size(t["bar.freq_hz"], 2)
        n[k] <= size(t["bar.freq_hz"], 2) || invalid("$where_ has more modes than `max_modes`")
        f, t60 = t["bar.freq_hz"][k, used], t["bar.t60_s"][k, used]
        f[1] >= 10 && issorted(f; lt = <=) || invalid("$where_: frequencies must rise from at least 10 Hz")
        all(>=(1e-3), t60) || invalid("$where_: a decay is shorter than 1 ms")
        t["bar.amp"][k, 1] > 0 || invalid("$where_: the first mode is not struck")
        all(iszero, t[name][k, i] for name in ("bar.freq_hz", "bar.t60_s", "bar.amp"), i in spare) ||
            invalid("$where_: values beyond its modes must be 0")
        t["hammer.contact_s"][k] * 127.0^(m["velocity"]["exponent"] * m["velocity"]["contact_exponent"]) <= 1 ||
            invalid("$where_: at velocity 1 the hammer touches for over a second")
        σ = 3log(10) ./ t60
        all((2π .* f) .^ 2 .+ σ .^ 2 .> (σ .+ t["damper.rate"][k]) .^ 2) ||
            invalid("$where_: the damper stops a mode without a swing")
    end
end

function check_strings(m, t)
    m["velocity"]["min_m_s"] <= m["velocity"]["max_m_s"] || invalid("velocity.min_m_s is above max_m_s")
    names = [p["name"] for p in m["pickups"]]
    allunique(names) || invalid("two pickups have one name")
    for k in 1:m["keys"]["count"]
        where_ = "key $(m["keys"]["first_midi"] + k - 1)"
        L, a = t["string.length_m"][k], t["string.anvil_m"][k]
        a < L || invalid("$where_: the anvil lies beyond the string")
        t["yarn.from_m"][k] <= t["yarn.to_m"][k] <= a || invalid("$where_: the yarn must lie between pin and anvil")
        all(<=(L - a), t["pickup.distance_m"][k, :]) || invalid("$where_: a pickup lies outside the speaking length")
        # The speaking length's pitch, without stiffness.
        f = sqrt(t["string.tension_n"][k] / t["string.mass_kg_m"][k]) / 2(L - a)
        10 <= f <= 20_000 || invalid("$where_: the string would sound at $f Hz")
    end
end

"""
    validate_epiano(manifest, tensors, golden = nothing)

Throw an `ArgumentError` for whatever violates the format named in the manifest.
"""
function validate_epiano(m, t, golden = nothing)
    m isa AbstractDict || invalid("the manifest must be a table")
    format, version = get(m, "format", nothing), get(m, "format_version", nothing)
    haskey(MANIFEST, format) && version === Int64(VERSION) || invalid("unknown format $format, version $version")
    check_table(m, MANIFEST[format])
    m["model"] == MODEL[format] || invalid("unknown model `$(m["model"])`")
    K = m["keys"]["count"]
    m["keys"]["first_midi"] + K <= 128 || invalid("the keys end above MIDI 127")
    spec = TENSORS[format]
    # 3.0 == 3, but the Rust reader takes whole numbers only.
    all(e -> e isa AbstractDict && all(whole, get(e, "shape", [])), values(m["tensors"])) &&
        tensor_list(t) == m["tensors"] || invalid("the [tensors] table does not match the tensors")
    keys(t) == keys(spec) || invalid("the tensors must be $(sort!(collect(keys(spec))))")
    for (name, (axes_, test)) in spec
        size(t[name]) == Tuple(a == 'K' ? K : a == 'M' ? m["max_modes"] : length(m["pickups"]) for a in axes_) ||
            invalid("tensor `$name` has shape $(size(t[name]))")
        eltype(t[name]) == (name == "bar.n_modes" ? UInt8 : Float64) || invalid("tensor `$name` holds $(eltype(t[name]))")
        all(test, t[name]) || invalid("tensor `$name` holds a value out of range")
    end
    format == BARS ? check_bars(m, t) : check_strings(m, t)
    haskey(m, "golden") == (golden !== nothing) || invalid("golden vectors and the [golden] table go together")
    golden === nothing || check_golden(m, golden)
    return nothing
end

"As Rust rounds."
samples(rate_hz, seconds) = round(Int, rate_hz * seconds, RoundNearestTiesAway)

function check_golden(m, g)
    n = samples(m["golden"]["rate_hz"], m["golden"]["seconds"])
    types = Dict("events.sample" => UInt32, "events.kind" => UInt8, "events.key" => UInt8,
        "events.velocity" => Float32, "output" => Float32)
    keys(g) == keys(types) && all(eltype(g[k]) == T for (k, T) in types) || invalid("golden: wrong tensors")
    size(g["output"]) == (n, 1) && all(isfinite, g["output"]) || invalid("golden: wrong output")
    s, kind, key, v = (g["events.$k"] for k in ("sample", "kind", "key", "velocity"))
    all(x -> ndims(x) == 1, (s, kind, key, v)) && length(s) == length(kind) == length(key) == length(v) || invalid("golden: event lists differ in length")
    issorted(s) && all(<(n), s) || invalid("golden: events out of order or beyond the end")
    first_ = m["keys"]["first_midi"]
    for i in eachindex(s)
        kind[i] in 1:4 || invalid("golden: event kind $(kind[i])")
        kind[i] > 2 || first_ <= key[i] < first_ + m["keys"]["count"] || invalid("golden: key $(key[i])")
        kind[i] < 3 || key[i] == 0 || invalid("golden: a pedal event names key $(key[i])")
        (kind[i] == 1 ? 0 < v[i] <= 127 : v[i] == 0) || invalid("golden: velocity $(v[i])")
        i == 1 || s[i-1] < s[i] || kind[i-1] != 1 || kind[i] == 1 ||
            invalid("golden: at one sample, strikes come last")
    end
end

"The limits of the Rust reader."
function check_sizes(dir)
    for (name, limit) in ((MANIFEST_FILE, 256 * 1024), (MODEL_FILE, 256 * 1024^2), (GOLDEN_FILE, 256 * 1024^2))
        filesize(joinpath(dir, name)) <= limit || invalid("$name is larger than $limit bytes")
    end
end

"Validate and write a model directory; returns `dir`."
function write_epiano(dir; manifest, tensors, golden = nothing)
    validate_epiano(merge(manifest, Dict("tensors" => tensor_list(tensors))), tensors, golden)
    write_model(dir; tensors, manifest, golden)
    check_sizes(dir)
    return dir
end

"Read and validate a model directory: `(; tensors, manifest, golden)`."
function read_epiano(dir)
    check_sizes(dir)
    m = read_model(dir)
    validate_epiano(m.manifest, m.tensors, m.golden)
    return m
end

common(format, name, first_midi, count; model_version, license, sources, values, fit, stages) =
    Dict{String,Any}("format" => format, "format_version" => VERSION, "model" => MODEL[format], "name" => name,
        "model_version" => model_version, "units" => "SI", "stages" => stages, "license" => license,
        "keys" => Dict{String,Any}("first_midi" => first_midi, "count" => count), "sources" => sources, "fit" => fit,
        "values" => [Dict{String,Any}("name" => v.name, "value" => v.value, "status" => String(v.status),
            "source" => v.source) for v in values])

"The manifest of a bar piano, without `[tensors]`."
function bar_manifest(model::BarModel; model_version, license, sources, fit, golden = nothing)
    m = common(BARS, model.name, model.first, length(model.keys); model_version, license, sources, fit, model.values,
        stages = [Dict{String,Any}("kind" => "one-pole-lowpass", "corner_hz" => model.corner)])
    m["max_modes"] = maximum(k -> length(k.freq), model.keys)
    m["hammer"], m["pickup"] = "half-sine", "bell-3/2"
    m["velocity"] = Dict{String,Any}("exponent" => model.velocity_exponent, "contact_exponent" => model.contact_exponent)
    golden === nothing || (m["golden"] = golden)
    return m
end

function bar_tensors(model::BarModel)
    K, M = length(model.keys), maximum(k -> length(k.freq), model.keys)
    modes(get) = [i <= length(k.freq) ? get(k)[i] : 0.0 for k in model.keys, i in 1:M]
    each(get) = Float64[get(k) for k in model.keys]
    return Dict{String,AbstractArray}(
        "bar.n_modes" => UInt8[length(k.freq) for k in model.keys], "bar.freq_hz" => modes(k -> k.freq),
        "bar.t60_s" => modes(k -> k.t60), "bar.amp" => modes(k -> k.amp), "hammer.contact_s" => each(k -> k.contact),
        "hammer.impulse" => model.impulse, "damper.rate" => model.damping, "pickup.rest" => each(k -> k.rest),
        "pickup.width" => each(k -> k.width), "pickup.width_far" => each(k -> k.width_far), "pickup.gain" => model.gain)
end

"The bar piano that a validated model describes."
function bar_model(m, t)
    keys_ = map(1:m["keys"]["count"]) do k
        i = 1:t["bar.n_modes"][k]
        BarKey(freq = t["bar.freq_hz"][k, i], t60 = t["bar.t60_s"][k, i], amp = t["bar.amp"][k, i],
            contact = t["hammer.contact_s"][k], rest = t["pickup.rest"][k], width = t["pickup.width"][k],
            width_far = t["pickup.width_far"][k])
    end
    stage = only(m["stages"])
    stage["kind"] == "one-pole-lowpass" || invalid("this renderer knows one low-pass only")
    return BarModel(m["name"], m["keys"]["first_midi"], keys_, t["hammer.impulse"], t["damper.rate"],
        m["velocity"]["exponent"], m["velocity"]["contact_exponent"], stage["corner_hz"], t["pickup.gain"],
        [Value(v["name"], v["value"], Symbol(v["status"]), v["source"]) for v in m["values"]])
end

"""
    golden_vectors(model, notes, pedal; rate_hz, seconds, max_abs_error_rel_peak, block_sizes)
        -> (spec, tensors)

Events and the reference's output. Times must fall on samples. The output is rendered from what the
events say: a note ends where its key is struck again, and what comes after the end is left out.
"""
function golden_vectors(model::BarModel, notes, pedal; rate_hz = 48_000, seconds, max_abs_error_rel_peak, block_sizes)
    n = samples(rate_hz, seconds)
    at(t) = (s = round(Int, t * rate_hz); abs(s - t * rate_hz) < 1e-6 || invalid("golden: $t s is between two samples"); s)
    never = 1e6                                               # s, for what ends after the last sample
    cut(t) = at(t) < n ? float(t) : never
    next(note) = minimum((o.on for o in notes if o.key == note.key && o.on > note.on); init = Inf)
    played = [PlayedNote(o.key, Float32(o.velocity), o.on, cut(min(o.off, next(o)))) for o in notes if at(o.on) < n]
    pedal = Tuple{Float64,Float64}[(down, cut(up)) for (down, up) in pedal if at(down) < n]
    events = Tuple{Int,Int,Int,Float64}[]
    for o in played
        push!(events, (at(o.on), 1, o.key, o.velocity))
        o.off == never || push!(events, (at(o.off), 2, o.key, 0.0))
    end
    for (down, up) in pedal
        push!(events, (at(down), 3, 0, 0.0))
        up == never || push!(events, (at(up), 4, 0, 0.0))
    end
    sort!(events; by = e -> (e[1], e[2] == 1))                # at one sample, strikes come last
    x = render_notes(model, played, rate_hz, seconds; pedal)
    spec = Dict{String,Any}("rate_hz" => rate_hz, "seconds" => seconds, "block_sizes" => block_sizes,
        "max_abs_error_rel_peak" => max_abs_error_rel_peak)
    return spec, Dict{String,AbstractArray}("events.sample" => UInt32[e[1] for e in events],
        "events.kind" => UInt8[e[2] for e in events], "events.key" => UInt8[e[3] for e in events],
        "events.velocity" => Float32[e[4] for e in events], "output" => reshape(Float32.(x), :, 1))
end

"One key of the electric clavichord; pickups by distance (m) from the tailpiece, with their gains."
struct ClavichordKey
    string::StiffString
    tip::Tip
    distance::Vector{Float64}
    gain::Vector{Float64}
end

"""
The manifest of an electric clavichord, without `[tensors]`. `velocity` maps MIDI to the key's speed:
`min + (max - min) (v/127)^exponent`; `lift` is the speed up. All in m/s.
"""
function clavichord_manifest(name, first_midi, keys::Vector{ClavichordKey}; pickups, velocity, model_version, license,
    sources, values, fit, stages = Dict{String,Any}[])
    m = common(STRINGS, name, first_midi, length(keys); model_version, license, sources, values, fit, stages)
    m["yarn_points"] = only(unique(k.string.yarn_points for k in keys))
    m["pickups"] = [Dict{String,Any}("name" => p) for p in pickups]
    m["velocity"] = Dict{String,Any}("exponent" => velocity.exponent, "min_m_s" => velocity.min,
        "max_m_s" => velocity.max, "lift_m_s" => velocity.lift)
    return m
end

# Tensor of one value per key => field of the string or of the tip.
const STRING_FIELDS = Dict("string.length_m" => :length, "string.anvil_m" => :anvil, "string.tension_n" => :tension,
    "string.mass_kg_m" => :mass, "string.bending_n_m2" => :bending, "string.loss" => :loss, "string.loss2" => :loss2,
    "yarn.rate" => :yarn, "yarn.from_m" => :yarn_from, "yarn.to_m" => :yarn_to)
const TIP_FIELDS = Dict("tip.depth_m" => :depth, "tip.press_m" => :press, "tip.tip_n_m" => :tip,
    "tip.anvil_n_m" => :anvil, "tip.rest_m" => :rest)

function clavichord_tensors(keys::Vector{ClavichordKey})
    t = Dict{String,AbstractArray}()
    foreach(((n, f),) -> t[n] = Float64[getfield(k.string, f) for k in keys], STRING_FIELDS)
    foreach(((n, f),) -> t[n] = Float64[getfield(k.tip, f) for k in keys], TIP_FIELDS)
    t["pickup.distance_m"] = permutedims(reduce(hcat, [k.distance for k in keys]))
    t["pickup.gain"] = permutedims(reduce(hcat, [k.gain for k in keys]))
    return t
end

"The keys that a validated model describes."
clavichord_keys(m, t) = map(1:m["keys"]["count"]) do k
    fields(names) = (; (f => t[n][k] for (n, f) in names)...)
    ClavichordKey(StiffString(; fields(STRING_FIELDS)..., yarn_points = m["yarn_points"]), Tip(; fields(TIP_FIELDS)...),
        t["pickup.distance_m"][k, :], t["pickup.gain"][k, :])
end

end
