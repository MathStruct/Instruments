"""
    ModalTeacher

T-094: teach the first `measured-modal` student (Piano M4) from the Salamander recordings plus
offline `Reference`-tier renders of the `salamander-c5-physical` teacher. This module holds the
frozen split and its leakage guard, the deterministic teacher render grid, the ADR-0007 /
ADR-0010 manifest provenance with the inherited licence, the per-partial excitation extraction
from a rendered (or recorded) note, the recording + teacher combination
([`combine_excitations`](@ref)) and the validation-only candidate selection
([`select_best_candidate`](@ref)). The CLI driver is `training/scripts/t094_teach_modal.jl`.

**Split (frozen).** Recordings exist at the 24 Salamander keys (`T094_RECORDING_KEYS`) ×
6 recording layers (`T094_RECORDING_LAYERS`); the teacher renders cover the 83 training keys
(`T094_TRAIN_KEYS`) × 12 training layers (`T094_TRAIN_LAYERS`). The 5 held-out keys
(`T094_HELD_OUT_KEYS`, the frozen T-022 keys) and 4 held-out layers (`T094_HELD_OUT_LAYERS`)
are never rendered by the teacher, never fitted and never read: they are the validation set.
"""
module ModalTeacher

using ...EvalProtocol: SALAMANDER_VALID_KEYS, SALAMANDER_HELD_OUT_KEYS, SALAMANDER_HELD_OUT_LAYERS
using ..ReferencePiano
using ..ReferencePiano: PianoTables, Event, ON, DB_FLOOR, FIRST_KEY, NKEYS, ncomp, nchannels,
    npart_of, render_events
using FFTW: plan_rfft
using SHA: sha256
using TOML: parsefile

export T094_ALL_KEYS, T094_HELD_OUT_KEYS, T094_HELD_OUT_LAYERS, T094_RECORDING_LAYERS,
    T094_TEACHER_EXTRA_LAYERS, T094_TRAIN_LAYERS, T094_LAYER_VELOCITIES, T094_RECORDING_KEYS,
    T094_TEACHER_ONLY_KEYS, T094_TRAIN_KEYS,
    assert_t094_no_leakage, partition_fitting_cells, build_teacher_grid, format_grid_csv,
    write_grid_csv, inherited_license, teacher_source_entry, student_manifest,
    extract_partial_excitation_db, combine_excitations, select_best_candidate

# ---------------------------------------------------------------------------------------
# The frozen split

const T094_ALL_KEYS = collect(FIRST_KEY:FIRST_KEY + NKEYS - 1)
const T094_HELD_OUT_KEYS = copy(SALAMANDER_HELD_OUT_KEYS)
const T094_HELD_OUT_LAYERS = copy(SALAMANDER_HELD_OUT_LAYERS)
const T094_RECORDING_LAYERS = [1, 2, 4, 8, 12, 16]
const T094_TEACHER_EXTRA_LAYERS = [5, 7, 9, 11, 13, 15]
const T094_TRAIN_LAYERS = [1, 2, 4, 5, 7, 8, 9, 11, 12, 13, 15, 16]
const T094_LAYER_VELOCITIES = [13.5, 30.5, 35.5, 40.0, 45.0, 48.5, 53.5, 60.5, 68.5, 76.5,
    84.5, 92.5, 100.5, 108.5, 116.5, 124.0]
const T094_RECORDING_KEYS = setdiff(SALAMANDER_VALID_KEYS, T094_HELD_OUT_KEYS)
const T094_TEACHER_ONLY_KEYS = setdiff(T094_ALL_KEYS, SALAMANDER_VALID_KEYS)
const T094_TRAIN_KEYS = sort(vcat(T094_RECORDING_KEYS, T094_TEACHER_ONLY_KEYS))

# ---------------------------------------------------------------------------------------
# Split isolation

"Validate and deduplicate a key list: MIDI 21–108, none held out; returns it sorted and unique."
function t094_key_set(keys, held_out_keys, what)
    out = Int[]
    for k in keys
        k isa Integer || throw(ArgumentError("$what must be integer MIDI keys, got $(repr(k))"))
        k = Int(k)
        21 <= k <= 108 || throw(ArgumentError("$what key $k is outside 21:108"))
        k in held_out_keys && throw(ArgumentError("$what key $k is held out (the frozen T-094 split)"))
        push!(out, k)
    end
    return sort(unique(out))
end

"Validate and deduplicate a layer list: 1–16, none held out; returns it sorted and unique."
function t094_layer_set(layers, held_out_layers, what)
    out = Int[]
    for l in layers
        l isa Integer || throw(ArgumentError("$what must be integer layers, got $(repr(l))"))
        l = Int(l)
        1 <= l <= 16 || throw(ArgumentError("$what layer $l is outside 1:16"))
        l in held_out_layers && throw(ArgumentError("$what layer $l is held out (the frozen T-094 split)"))
        push!(out, l)
    end
    return sort(unique(out))
end

"""
    assert_t094_no_leakage(rec_cells, teacher_cells; held_out_keys, held_out_layers) -> nothing

Throw `ArgumentError` unless the cells are leak-free: every cell is a `(key, layer)` pair with
key in 21:108 and layer in 1:16, no cell touches a held-out key or layer, no cell appears
twice (across both lists), and every *recording* cell is at a Salamander-recorded key
(21:3:105). Teacher cells may sit anywhere else, including the recording keys' extra layers.
"""
function assert_t094_no_leakage(rec_cells, teacher_cells;
        held_out_keys = T094_HELD_OUT_KEYS, held_out_layers = T094_HELD_OUT_LAYERS)
    seen = Set{Tuple{Int,Int}}()
    function check(cell, recording)
        (cell isa Tuple && length(cell) == 2 && cell[1] isa Integer && cell[2] isa Integer) ||
            throw(ArgumentError("cells are (key, layer) pairs, got $(repr(cell))"))
        k, l = Int(cell[1]), Int(cell[2])
        what = recording ? "recording" : "teacher"
        21 <= k <= 108 || throw(ArgumentError("$what cell key $k is outside 21:108"))
        1 <= l <= 16 || throw(ArgumentError("$what cell layer $l is outside 1:16"))
        k in held_out_keys && throw(ArgumentError("$what cell at held-out key $k would leak"))
        l in held_out_layers && throw(ArgumentError("$what cell at held-out layer $l would leak"))
        if recording && !(k in SALAMANDER_VALID_KEYS)
            throw(ArgumentError("recording cell at key $k: the Salamander set was recorded at 21:3:105"))
        end
        (k, l) in seen && throw(ArgumentError("duplicate cell (key $k, layer $l)"))
        push!(seen, (k, l))
        return nothing
    end
    for cell in rec_cells
        check(cell, true)
    end
    for cell in teacher_cells
        check(cell, false)
    end
    return nothing
end

"""
    partition_fitting_cells(recording_cells; train_keys, train_layers, held_out_keys, held_out_layers)

Split the training grid into `(; recording_cells, teacher_fill_cells, anchor_cells)`, each a
sorted `Vector{Tuple{Int,Int}}`: the recording cells (sorted input), the cells of the
`train_keys × train_layers` grid no recording covers, and the anchor cells (the recordings:
what a fitted cell is measured against). The recording cells must pass
[`assert_t094_no_leakage`](@ref) and lie on the training grid.
"""
function partition_fitting_cells(recording_cells;
        train_keys = T094_TRAIN_KEYS, train_layers = T094_TRAIN_LAYERS,
        held_out_keys = T094_HELD_OUT_KEYS, held_out_layers = T094_HELD_OUT_LAYERS)
    assert_t094_no_leakage(recording_cells, (); held_out_keys, held_out_layers)
    ks = t094_key_set(train_keys, held_out_keys, "train_keys")
    ls = t094_layer_set(train_layers, held_out_layers, "train_layers")
    rec = Tuple{Int,Int}[(Int(c[1]), Int(c[2])) for c in recording_cells]
    sort!(rec)
    kset, lset = Set(ks), Set(ls)
    for (k, l) in rec
        (k in kset && l in lset) ||
            throw(ArgumentError("recording cell (key $k, layer $l) is outside the training grid"))
    end
    recset = Set(rec)
    fill = Tuple{Int,Int}[(k, l) for k in ks for l in ls if (k, l) ∉ recset]
    return (; recording_cells = rec, teacher_fill_cells = fill, anchor_cells = copy(rec))
end

"""
    build_teacher_grid(; keys = T094_TRAIN_KEYS, layers = T094_TRAIN_LAYERS, duration_s = 2.5,
                       held_out_keys = T094_HELD_OUT_KEYS, held_out_layers = T094_HELD_OUT_LAYERS)

The deterministic teacher render grid, one row per cell:
`(; id = "k\$(key)_v\$(layer)", key, layer, velocity = T094_LAYER_VELOCITIES[layer], duration_s)`,
sorted by `(key, layer)` whatever the input order of `keys` and `layers`. Keys and layers are
validated (MIDI 21–108, layers 1–16, nothing held out, `duration_s` finite and positive).
"""
function build_teacher_grid(; keys = T094_TRAIN_KEYS, layers = T094_TRAIN_LAYERS,
        duration_s = 2.5, held_out_keys = T094_HELD_OUT_KEYS, held_out_layers = T094_HELD_OUT_LAYERS)
    ks = t094_key_set(keys, held_out_keys, "keys")
    ls = t094_layer_set(layers, held_out_layers, "layers")
    isempty(ks) && throw(ArgumentError("the teacher grid needs at least one key"))
    isempty(ls) && throw(ArgumentError("the teacher grid needs at least one layer"))
    d = Float64(duration_s)
    (isfinite(d) && d > 0) ||
        throw(ArgumentError("duration_s must be finite and positive, got $(repr(duration_s))"))
    return [(; id = "k$(k)_v$(l)", key = k, layer = l,
             velocity = T094_LAYER_VELOCITIES[l], duration_s = d) for k in ks for l in ls]
end

"""
    format_grid_csv(rows) -> String

The render grid as a `spec.csv`: header `id,key,velocity,duration_s`, one line per row,
deterministic (the grid's order). `write_grid_csv(path, rows)` writes it (creating the
directory) and returns `path`.
"""
format_grid_csv(rows) =
    "id,key,velocity,duration_s\n" * join([join((r.id, r.key, r.velocity, r.duration_s), ',') * "\n" for r in rows])

function write_grid_csv(path::AbstractString, rows)
    d = dirname(path)
    isempty(d) || mkpath(d)
    write(path, format_grid_csv(rows))
    return path
end

# ---------------------------------------------------------------------------------------
# ADR-0007 / ADR-0010: the inherited licence and the manifest provenance

const T094_PERMISSIVE = ("MIT", "CC0-1.0")
const T094_ATTRIBUTION = ("CC-BY-3.0", "CC-BY-4.0")
const T094_NONCOMMERCIAL = ("CC-BY-NC-SA-2.0", "CC-BY-NC-SA-2.0-FR", "CC-BY-NC-SA-3.0", "CC-BY-NC-SA-4.0")

"""
    inherited_license(licenses) -> String

The licence a model fitted from `licenses` must carry (ADR-0007): the most restrictive of the
shippable ones — any non-commercial share-alike (`CC-BY-NC-SA-*`) forces
`"CC-BY-NC-SA-4.0"`, else any attribution licence (`CC-BY-*`) forces `"CC-BY-4.0"`, else
`"MIT"` (permissive). An unknown or unshippable licence is refused, whatever it is mixed with.
"""
function inherited_license(licenses)
    out = "MIT"
    first = true
    for l in licenses
        l isa AbstractString || throw(ArgumentError("licences must be strings, got $(repr(l))"))
        if l in T094_NONCOMMERCIAL
            out = "CC-BY-NC-SA-4.0"
        elseif l in T094_ATTRIBUTION
            out == "CC-BY-NC-SA-4.0" || (out = "CC-BY-4.0")
        elseif l in T094_PERMISSIVE
            # permissive: nothing stricter needed
        else
            throw(ArgumentError("unknown or unshippable licence $(repr(l)); the inherited licence cannot be determined"))
        end
        first = false
    end
    first && throw(ArgumentError("the licence pool is empty"))
    return out
end

t094_manifest_str(d, what, field) = begin
    d isa AbstractDict || throw(ArgumentError("the teacher manifest needs a `$what` table"))
    v = get(d, field, nothing)
    v isa AbstractString && !isempty(strip(v)) ||
        throw(ArgumentError("the teacher manifest's `$what.$field` must be a non-empty string"))
    return String(v)
end

"""
    teacher_source_entry(teacher_dir; quality = "reference", variant = "fitted") -> Dict

The teacher's provenance source entry (ADR-0010): `name` = `"<manifest name>/<model version>"`,
`license` = the inherited licence of the teacher's manifest licence and all of its sources'
licences (the most restrictive wins, unknown ones are refused), `sha256` of
`model.safetensors`, and `author` / `attribution` naming the teacher (`measured-modal`, the
`quality` and `variant`, the fit commit) and carrying the sources' attribution lines. The
teacher directory must exist with `manifest.toml` and `model.safetensors`, and its manifest
must state `name`, `model_version`, `license`, `sources`, `fit.commit` and
`fit.julia_manifest_sha256`. The teacher model itself is not validated (only its manifest).
"""
function teacher_source_entry(teacher_dir; quality = "reference", variant = "fitted")
    (quality isa AbstractString && !isempty(strip(quality))) ||
        throw(ArgumentError("quality must be a non-empty string"))
    (variant isa AbstractString && !isempty(strip(variant))) ||
        throw(ArgumentError("variant must be a non-empty string"))
    isdir(teacher_dir) ||
        throw(ArgumentError("teacher model directory not found: $teacher_dir"))
    model_path = joinpath(teacher_dir, "model.safetensors")
    manifest_path = joinpath(teacher_dir, "manifest.toml")
    isfile(model_path) || throw(ArgumentError("teacher model directory has no model.safetensors: $teacher_dir"))
    isfile(manifest_path) || throw(ArgumentError("teacher model directory has no manifest.toml: $teacher_dir"))
    man = parsefile(manifest_path)
    name = t094_manifest_str(man, "manifest", "name")
    version = t094_manifest_str(man, "manifest", "model_version")
    model_kind = t094_manifest_str(man, "manifest", "model")
    t094_manifest_str(man, "manifest", "license")
    fit = get(man, "fit", nothing)
    commit = t094_manifest_str(fit, "fit", "commit")
    t094_manifest_str(fit, "fit", "julia_manifest_sha256")
    sources = get(man, "sources", nothing)
    sources isa AbstractVector || throw(ArgumentError("the teacher manifest's `sources` must be a list"))
    source_licenses = String[]
    inherited = String[]
    for s in sources
        s isa AbstractDict || throw(ArgumentError("every teacher source must be a table"))
        sl = get(s, "license", nothing)
        sl isa AbstractString && !isempty(strip(sl)) ||
            throw(ArgumentError("every teacher source needs a `license`"))
        push!(source_licenses, String(sl))
        a = get(s, "attribution", "")
        a isa AbstractString && !isempty(strip(a)) && push!(inherited, String(a))
    end
    license = inherited_license(vcat([man["license"]], source_licenses))
    sha = bytes2hex(open(sha256, model_path))
    author = "Instruments (teacher model=$model_kind, quality=$quality, variant=$variant, commit=$commit)"
    attribution = "Offline $quality-tier renders of $name/$version (model=$model_kind, variant=$variant, commit=$commit)" *
        (isempty(inherited) ? "" : "; derived from: " * join(inherited, "; "))
    return Dict{String,Any}("name" => "$name/$version", "author" => author, "license" => license,
        "sha256" => sha, "attribution" => attribution)
end

"""
    student_manifest(T, recording_sources, teacher_dir; name, model_version, commit,
                     julia_manifest_sha256, tasks = ["T-094"], quality = "reference",
                     variant = "fitted", golden = nothing,
                     damper = Dict("placeholder" => false), loss = nothing)

The format-v8 `measured-modal` manifest of the student tables `T` (as
`ReferencePiano.piano_manifest`, without `[tensors]`): the licence is the inherited licence of
the teacher's provenance entry and every recording source's, the sources are the recording
sources verbatim plus the teacher's entry (ADR-0010), and `fit` carries the commit, the Julia
manifest's sha256 and `tasks` (plus `loss` when given). Throws on an unshippable recording
licence. Passes `PianoModelFile.check_manifest` once `[tensors]` is added.
"""
function student_manifest(T::PianoTables, recording_sources, teacher_dir;
        name, model_version, commit, julia_manifest_sha256, tasks = ["T-094"],
        quality = "reference", variant = "fitted", golden = nothing,
        damper = Dict{String,Any}("placeholder" => false), loss = nothing)
    entry = teacher_source_entry(teacher_dir; quality, variant)
    recs = Any[]
    for s in recording_sources
        s isa AbstractDict || throw(ArgumentError("every recording source must be a table"))
        haskey(s, "name") && haskey(s, "license") ||
            throw(ArgumentError("every recording source needs a name and a licence"))
        push!(recs, s)
    end
    license = inherited_license(vcat([entry["license"]], [s["license"] for s in recs]))
    task_list = String[String(t) for t in tasks]
    "T-094" in task_list || push!(task_list, "T-094")
    fit = Dict{String,Any}("commit" => commit, "julia_manifest_sha256" => julia_manifest_sha256,
        "tasks" => task_list)
    loss === nothing || (fit["loss"] = loss)
    return ReferencePiano.piano_manifest(T; name = name, model_version = model_version,
        channel_names = ["Salamander mic $c" for c in 1:nchannels(T)], license = license,
        sources = vcat(recs, Any[entry]), fit = fit, golden = golden, damper = damper)
end

# ---------------------------------------------------------------------------------------
# Per-partial excitation extraction

"The tables `T` as a clean unit-excitation reference: every valid partial of key `i` at 0 dB, the rest at the floor, no attack, no noises."
function t094_unit_tables(T::PianoTables, i, fs)
    V, K, S, P = size(T.excite_db)
    E = fill(DB_FLOOR, V, K, S, P)
    for s in 1:S, n in 1:npart_of(T, i, s)
        E[:, i, s, n] .= 0.0
    end
    return PianoTables(Float64(fs), T.layer_vel, T.layers, T.npart, T.has_damper, T.freq,
        T.decay, T.damped, E, T.out_gain, T.contact, nothing, nothing)
end

"""
    extract_partial_excitation_db(audio, fs, T, key, vel; window_s = 0.5) -> [m] dB

The excitation in dB of each of the key's `m = T.npart[key-20]` partials, measured from a
stereo note `audio` [samples, 2] whose onset is the first sample: the 4-term
Blackman–Harris window over the first `window_s` seconds, zero-padded, one `rfft` per
channel, and the narrowband power around each partial of `audio` divided by the same of a
clean unit-excitation render of `T` (same frequencies, decays, gains and contact, 0 dB on the
valid partials). The band around partial `n` at `f_n` is `±min(0.35 f0, max(12, 0.015 f_n))`
(at least ±3 FFT bins, clamped to the spectrum), widened to cover the beat partner
(`T.freq[i, 3, n]`) and clamped to the midpoints between the neighbouring partials. A partial
with no power on either side is `DB_FLOOR`. Because the reference render is the same note at
unit excitation, the ratio is the excitation whatever the decays, gains and contact are.
"""
function extract_partial_excitation_db(audio, fs, T::PianoTables, key, vel; window_s = 0.5)
    (audio isa AbstractMatrix && ndims(audio) == 2) ||
        throw(ArgumentError("audio must be an [samples, channels] matrix"))
    size(audio, 2) == 2 ||
        throw(ArgumentError("audio must have exactly 2 channels, got $(size(audio, 2))"))
    all(isfinite, audio) || throw(ArgumentError("audio samples must be finite"))
    fs = Float64(fs)
    (isfinite(fs) && fs > 0) || throw(ArgumentError("fs must be finite and positive"))
    key isa Integer || throw(ArgumentError("key must be an integer MIDI key, got $(repr(key))"))
    key = Int(key)
    21 <= key <= 108 || throw(ArgumentError("key must be in 21:108, got $key"))
    vel = Float64(vel)
    (isfinite(vel) && vel > 0) || throw(ArgumentError("velocity must be finite and positive"))
    window_s = Float64(window_s)
    (isfinite(window_s) && window_s > 0) ||
        throw(ArgumentError("window_s must be finite and positive, got $window_s"))
    i = key - FIRST_KEY + 1
    m = T.npart[i]
    y = Float64.(audio)
    N_win = min(size(y, 1), round(Int, window_s * fs))
    nfft = nextpow(2, max(2 * N_win, 4096))
    nbins = nfft ÷ 2 + 1
    w = [0.35875 - 0.48829cospi(2t / N_win) + 0.14128cospi(4t / N_win) - 0.01168cospi(6t / N_win)
         for t in 0:(N_win - 1)]
    buf = zeros(nfft)
    plan = plan_rfft(buf)
    P_audio = zeros(nbins)
    for c in 1:2
        buf[1:N_win] .= w .* view(y, 1:N_win, c)
        fill!(view(buf, N_win + 1:nfft), 0.0)
        P_audio .+= abs2.(plan * buf)
    end
    y_unit = render_events(t094_unit_tables(T, i, fs), [Event(0, ON, key, vel)], N_win; fs = fs)
    P_unit = zeros(nbins)
    for c in 1:2
        buf[1:N_win] .= w .* view(y_unit, 1:N_win, c)
        fill!(view(buf, N_win + 1:nfft), 0.0)
        P_unit .+= abs2.(plan * buf)
    end
    S = ncomp(T)
    out = Vector{Float64}(undef, m)
    for n in 1:m
        f_n = T.freq[i, 1, n]
        if !(0 < f_n < fs / 2)
            out[n] = DB_FLOOR
            continue
        end
        f0 = T.freq[i, 1, 1]
        f0 > 0 || (f0 = max(f_n / n, 20.0))
        bw = min(0.35 * f0, max(12.0, 0.015 * f_n))
        lo, hi = f_n - bw, f_n + bw
        if S >= 3                                 # cover the beat partner of the slow pair
            f_b = T.freq[i, 3, n]
            if 0 < f_b < fs / 2
                lo = min(lo, f_b - bw)
                hi = max(hi, f_b + bw)
            end
        end
        min_bin = 1
        max_bin = nbins
        if n > 1 && 0 < T.freq[i, 1, n - 1] < f_n # never overlap the neighbouring partials
            mid_lo = (T.freq[i, 1, n - 1] + f_n) / 2
            lo = max(lo, mid_lo)
            min_bin = clamp(ceil(Int, mid_lo * nfft / fs) + 1, 1, nbins)
        end
        if n < m && f_n < T.freq[i, 1, n + 1] < fs / 2
            mid_hi = (f_n + T.freq[i, 1, n + 1]) / 2
            hi = min(hi, mid_hi)
            max_bin = clamp(floor(Int, mid_hi * nfft / fs) + 1, 1, nbins)
        end
        b0 = clamp(round(Int, f_n * nfft / fs) + 1, 1, nbins)
        min_bin = min(min_bin, b0)
        max_bin = max(max_bin, b0)
        lo_bin = clamp(min(floor(Int, lo * nfft / fs) + 1, b0 - 3), min_bin, max_bin)
        hi_bin = clamp(max(ceil(Int, hi * nfft / fs) + 1, b0 + 3), min_bin, max_bin)
        hi_bin < lo_bin && (hi_bin = lo_bin)
        p_audio = sum(view(P_audio, lo_bin:hi_bin))
        p_unit = sum(view(P_unit, lo_bin:hi_bin))
        out[n] = p_unit > 0 && p_audio > 0 ? max(DB_FLOOR, 10 * log10(p_audio / p_unit)) : DB_FLOOR
    end
    return out
end

# ---------------------------------------------------------------------------------------
# Recording + teacher combination

t094_lambda(x, what) = begin
    x isa Real && !(x isa Bool) || throw(ArgumentError("$what must be a number, got $(repr(x))"))
    v = Float64(x)
    (isfinite(v) && 0 <= v <= 1) || throw(ArgumentError("$what must be finite and in [0, 1], got $(repr(x))"))
    return v
end

"The per-(key, partial) bias of the teacher against the recordings at `recorded` layers (0 without recordings)."
t094_bias_vel(E_rec, E_teach, recorded, i, s, n) =
    isempty(recorded) ? 0.0 :
    sum(E_rec[vr, i, s, n] - E_teach[vr, i, n] for vr in recorded) / length(recorded)

"The per-(velocity, partial) bias of the teacher against the combined recordings at `keys` (0 without keys)."
t094_bias_key(E_out, E_teach, v, keys, s, n) =
    isempty(keys) ? 0.0 :
    sum(E_out[v, kr - 20, s, n] - E_teach[v, kr - 20, n] for kr in keys) / length(keys)

# one cell of a recording key at an unrecorded layer
function t094_fill_velocity_cell(E_rec, E_teach, recorded, lv, i, v, s, n, mode, lambda_vel, clamp_db)
    mode === :teacher_only && return E_teach[v, i, n]
    isempty(recorded) && return E_teach[v, i, n]   # nothing recorded at this key: the teacher's word
    below = [vr for vr in recorded if vr < v]
    above = [vr for vr in recorded if vr > v]
    if !isempty(below) && !isempty(above)
        v_lo, v_hi = maximum(below), minimum(above)
        w = (lv[v] - lv[v_lo]) / (lv[v_hi] - lv[v_lo])
        E_lin = (1 - w) * E_rec[v_lo, i, s, n] + w * E_rec[v_hi, i, s, n]
        lambda_vel == 0.0 && return E_lin
        if mode === :delta
            d = E_teach[v, i, n] - ((1 - w) * E_teach[v_lo, i, n] + w * E_teach[v_hi, i, n])
            return E_lin + lambda_vel * clamp(d, -clamp_db, clamp_db)
        end
        b = t094_bias_vel(E_rec, E_teach, recorded, i, s, n)
        E_dir = E_teach[v, i, n] + b
        return (1 - lambda_vel) * E_lin +
               lambda_vel * clamp(E_dir, E_lin - clamp_db, E_lin + clamp_db)
    end
    v_ref = v < minimum(recorded) ? minimum(recorded) : maximum(recorded)
    E_lin = E_rec[v_ref, i, s, n]
    lambda_vel == 0.0 && return E_lin
    if mode === :delta
        d = E_teach[v, i, n] - E_teach[v_ref, i, n]
        return E_lin + lambda_vel * clamp(d, -clamp_db, clamp_db)
    end
    b = t094_bias_vel(E_rec, E_teach, recorded, i, s, n)
    E_dir = E_teach[v, i, n] + b
    return (1 - lambda_vel) * E_lin + lambda_vel * clamp(E_dir, E_lin - clamp_db, E_lin + clamp_db)
end

"""
    combine_excitations(E_rec, E_teach, rec_mask, layer_vel;
                        train_keys = T094_TRAIN_KEYS, held_out_keys = T094_HELD_OUT_KEYS,
                        rec_keys = T094_RECORDING_KEYS, npart,
                        mode = :delta, lambda_vel = 1.0, lambda_key = 1.0, delta_clamp_db = 24.0)
                        -> [V, 88, S, P] dB

Combine the recordings and the teacher into the student's excitation, cell by cell.

- `E_rec` `[V, 88, S, P]` (junk where `rec_mask` is false), `E_teach` `[V, 88, P]`,
  `rec_mask` `[V, 88]`, `layer_vel` strictly increasing `[V]`, `npart` `[88]`.
- **Recorded cells** (`rec_mask`, `mode ≠ :teacher_only`) are copied verbatim (T-087 D4).
- **Recording keys, unrecorded layers** interpolate the recordings linearly in velocity and
  add `lambda_vel` of the teacher's *difference* to its own interpolation there (`:delta`),
  or blend `lambda_vel` of the teacher plus its per-(key, partial) recording bias (`:direct`);
  every teacher correction is clamped to `±delta_clamp_db`.
- **Unrecorded training keys** do the same in the key direction (`lambda_key`), interpolating
  the already-filled recording keys and bracketing by neighbours that have the partial.
- **Held-out keys** are pure linear interpolation of the combined training keys — no
  recording, no teacher: mutating `E_teach` at a held-out key cannot change the output.
- **`:teacher_only`** ignores the recordings (the ablation); invalid partials
  (`> npart`) end at `DB_FLOOR`.
"""
function combine_excitations(E_rec::Array{Float64,4}, E_teach::Array{Float64,3},
        rec_mask::AbstractMatrix{Bool}, layer_vel::AbstractVector{<:Real};
        train_keys = T094_TRAIN_KEYS, held_out_keys = T094_HELD_OUT_KEYS,
        rec_keys = T094_RECORDING_KEYS, npart::AbstractVector{<:Integer} = fill(size(E_rec, 4), 88),
        mode = :delta, lambda_vel = 1.0, lambda_key = 1.0, delta_clamp_db = 12.0)
    mode in (:delta, :direct, :teacher_only) ||
        throw(ArgumentError("mode must be :delta, :direct or :teacher_only, got $(repr(mode))"))
    λ_vel = t094_lambda(lambda_vel, "lambda_vel")
    λ_key = t094_lambda(lambda_key, "lambda_key")
    delta_clamp_db isa Real && !(delta_clamp_db isa Bool) ||
        throw(ArgumentError("delta_clamp_db must be a number, got $(repr(delta_clamp_db))"))
    clamp_db = Float64(delta_clamp_db)
    (isfinite(clamp_db) && clamp_db >= 0) ||
        throw(ArgumentError("delta_clamp_db must be finite and >= 0, got $(repr(delta_clamp_db))"))
    lv = Float64.(collect(layer_vel))
    V = length(lv)
    V >= 1 || throw(ArgumentError("layer_vel must not be empty"))
    (V == size(E_rec, 1) == size(E_teach, 1) == size(rec_mask, 1)) ||
        throw(ArgumentError("E_rec, E_teach, rec_mask and layer_vel must share the layer dimension"))
    all(diff(lv) .> 0) || throw(ArgumentError("layer_vel must increase strictly"))
    (size(E_rec, 2) == size(E_teach, 2) == size(rec_mask, 2) == NKEYS == length(npart)) ||
        throw(ArgumentError("E_rec, E_teach, rec_mask and npart must have 88 keys"))
    P = size(E_rec, 4)
    size(E_teach, 3) == P ||
        throw(ArgumentError("E_rec and E_teach must share the partial dimension"))
    S = size(E_rec, 3)
    S >= 1 || throw(ArgumentError("E_rec must have at least one component"))
    np = Int.(collect(npart))
    all(n -> 1 <= n <= P, np) ||
        throw(ArgumentError("npart must be in 1…$P (the partials of the tables)"))
    held = t094_held_keys(held_out_keys)
    rk = t094_key_set(rec_keys, held, "rec_keys")
    tk = t094_key_set(train_keys, held, "train_keys")
    for k in held           # a recording at a held-out key would leak into the validation set
        any(view(rec_mask, :, k - 20)) &&
            throw(ArgumentError("a recording at held-out key $k would leak"))
    end
    mask = rec_mask
    E_out = fill(DB_FLOOR, V, NKEYS, S, P)

    # step 1: keys that actually have at least one recorded cell, all layers
    rec_ks = [k for k in sort(unique(vcat(rk, [k for k in T094_ALL_KEYS if any(view(mask, :, k - 20))])))
              if any(view(mask, :, k - 20))]
    rec_set = Set(rec_ks)
    for k in rec_ks
        i = k - 20
        recorded = findall(view(mask, :, i))
        for v in 1:V, s in 1:S, n in 1:P
            if mask[v, i]
                E_out[v, i, s, n] = mode === :teacher_only ? E_teach[v, i, n] : E_rec[v, i, s, n]
            else
                E_out[v, i, s, n] = t094_fill_velocity_cell(E_rec, E_teach, recorded, lv, i, v, s, n,
                    mode, λ_vel, clamp_db)
            end
        end
    end

    # step 2: the unrecorded training keys, all layers (bracketed by recording keys that
    # have the partial; anchored to the nearest one at the ends of the keyboard)
    held_set = Set(held)
    step2 = [k for k in tk if !(k in rec_set) && !(k in held_set)]
    for k in step2
        i = k - 20
        for v in 1:V, s in 1:S, n in 1:P
            mode === :teacher_only && (E_out[v, i, s, n] = E_teach[v, i, n]; continue)
            below = [kr for kr in rec_ks if kr < k && np[kr - 20] >= n]
            above = [kr for kr in rec_ks if kr > k && np[kr - 20] >= n]
            if !isempty(below) && !isempty(above)
                k_lo, k_hi = maximum(below), minimum(above)
                w = (k - k_lo) / (k_hi - k_lo)
                E_lin = (1 - w) * E_out[v, k_lo - 20, s, n] + w * E_out[v, k_hi - 20, s, n]
                λ_key == 0.0 && (E_out[v, i, s, n] = E_lin; continue)
                d = E_teach[v, i, n] - ((1 - w) * E_teach[v, k_lo - 20, n] + w * E_teach[v, k_hi - 20, n])
            else
                cands = vcat(below, above)
                k_ref = isempty(cands) ? (isempty(rec_ks) ? k : argmin(j -> (abs(j - k), j), rec_ks)) :
                         argmin(j -> (abs(j - k), j), cands)
                E_lin = isempty(rec_ks) ? E_teach[v, i, n] : E_out[v, k_ref - 20, s, n]
                λ_key == 0.0 && (E_out[v, i, s, n] = E_lin; continue)
                d = E_teach[v, i, n] - E_teach[v, k_ref - 20, n]
            end
            if mode === :delta
                E_out[v, i, s, n] = E_lin + λ_key * clamp(d, -clamp_db, clamp_db)
            else
                b = t094_bias_key(E_out, E_teach, v, [kr for kr in rec_ks if np[kr - 20] >= n], s, n)
                E_dir = E_teach[v, i, n] + b
                E_out[v, i, s, n] = (1 - λ_key) * E_lin +
                    λ_key * clamp(E_dir, E_lin - clamp_db, E_lin + clamp_db)
            end
        end
    end

    # step 3: the held-out keys — pure linear interpolation of the combined training keys
    train_sorted = tk
    for k in held
        i = k - 20
        for v in 1:V, s in 1:S, n in 1:P
            below = [kt for kt in train_sorted if kt < k && np[kt - 20] >= n]
            above = [kt for kt in train_sorted if kt > k && np[kt - 20] >= n]
            if !isempty(below) && !isempty(above)
                k_lo, k_hi = maximum(below), minimum(above)
                w = (k - k_lo) / (k_hi - k_lo)
                E_out[v, i, s, n] = (1 - w) * E_out[v, k_lo - 20, s, n] + w * E_out[v, k_hi - 20, s, n]
            else
                cands = vcat(below, above)
                if isempty(cands)
                    isempty(train_sorted) && continue
                    k_ref = argmin(j -> (abs(j - k), j), train_sorted)
                else
                    k_ref = argmin(j -> (abs(j - k), j), cands)
                end
                E_out[v, i, s, n] = E_out[v, k_ref - 20, s, n]
            end
        end
    end

    # step 4: invalid partials end at the floor
    for i in 1:NKEYS
        np[i] < P && (E_out[:, i, :, np[i] + 1:P] .= DB_FLOOR)
    end
    return E_out
end

"Validate the held-out key list (MIDI 21–108, no duplicates) and return it sorted."
function t094_held_keys(held_out_keys)
    out = Int[]
    for k in held_out_keys
        k isa Integer || throw(ArgumentError("held-out keys must be integers, got $(repr(k))"))
        k = Int(k)
        21 <= k <= 108 || throw(ArgumentError("held-out key $k is outside 21:108"))
        k in out && throw(ArgumentError("duplicate held-out key $k"))
        push!(out, k)
    end
    return sort(out)
end

# ---------------------------------------------------------------------------------------
# Validation-only candidate selection

"""
    select_best_candidate(candidates; tie_tol = 0.02) -> candidate

The candidate with the smallest `val_score` (candidates without a finite `val_score` are
ignored; if none has one, `ArgumentError`), among those within `tie_tol` of the best the one
with the smallest `lambda_vel + lambda_key` (deterministic: the first of the tie). The
`teacher_score` is a diagnostic and never influences the choice.
"""
function select_best_candidate(candidates; tie_tol = 0.02)
    isempty(candidates) && throw(ArgumentError("select_best_candidate needs at least one candidate"))
    tol = Float64(tie_tol)
    (isfinite(tol) && tol >= 0) ||
        throw(ArgumentError("tie_tol must be finite and >= 0, got $(repr(tie_tol))"))
    cs = collect(candidates)
    score(c) = begin
        v = getproperty(c, :val_score)
        v isa Real || throw(ArgumentError("val_score must be a number, got $(repr(v))"))
        return Float64(v)
    end
    finite = [(j, c) for (j, c) in enumerate(cs) if isfinite(score(c))]
    isempty(finite) && throw(ArgumentError("no candidate has a finite val_score"))
    best = minimum(score(c) for (_, c) in finite)
    in_tol = [(j, c) for (j, c) in finite if score(c) <= best + tol]
    _, pick = minimum((Float64(getproperty(c, :lambda_vel)) + Float64(getproperty(c, :lambda_key)), j)
                     for (j, c) in in_tol)
    return cs[pick]
end

end # module
