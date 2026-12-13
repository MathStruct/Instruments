# T-022 objective evaluation and listening packs. See docs/backlog/piano/t-022-evaluation-protocol.md.
include("t066_context.jl") # shared resample_fft, energies, lag constants and pedal sampling

using InstrumentsTraining.EvalProtocol
using InstrumentsTraining.NoteAnalysis: find_onset
using Random: MersenneTwister, shuffle!
using SHA: sha256
using TOML: TOML

const FS22 = 48000
const DATA22 = joinpath(ROOT66, "data", "t022")
const SOURCE22 = get(ENV, "INSTRUMENTS_EVAL_DATA", joinpath(ROOT66, "data"))
const SALAMANDER22 = joinpath(SOURCE22, "salamander", "samples", "SalamanderGrandPianoV3_48khz24bit")
const SOURCES22 = joinpath(ROOT66, "training", "data-sources.toml")
const LAYERS22 = [13.5, 30.5, 35.5, 40.0, 45.0, 48.5, 53.5, 60.5,
                  68.5, 76.5, 84.5, 92.5, 100.5, 108.5, 116.5, 124.0]
const SALAMANDER_LICENSE = "CC BY 4.0"
const MAESTRO_LICENSE = "CC BY-NC-SA 4.0"
const CONTEXT22 = (:onset, :after_release, :pedal_down, :half_pedal, :soft_pedal,
                   :restrike, :notes_2to3, :notes_4to7, :notes_8plus, :silent)

function arguments(args; options = (), flags = (), positional = false)
    values = Dict{String,String}()
    rest = String[]
    i = 1
    while i <= length(args)
        a = args[i]
        if a in flags
            haskey(values, a) && error("duplicate option $a")
            values[a] = "true"
        elseif a in options
            haskey(values, a) && error("duplicate option $a")
            i += 1
            i <= length(args) && !startswith(args[i], "--") || error("$a requires a value")
            values[a] = args[i]
        elseif startswith(a, "--") || !positional
            error("unexpected argument $a")
        else
            push!(rest, a)
        end
        i += 1
    end
    return values, rest
end

function required(opts, key)
    haskey(opts, key) || error("missing required option $key")
    return opts[key]
end

safe_label(name) = occursin(r"\A[A-Za-z0-9][A-Za-z0-9_.-]*\z", name) && !occursin("..", name) ?
    name : error("invalid model label: $name")

finite_avg(v) = EvalProtocol.avg(filter(isfinite, v))
mono(x) = vec(sum(x; dims = 2))
file_hash(path) = open(bytes2hex ∘ sha256, path)

function model_stamp(model, bin, variant)
    files = [bin; [joinpath(model, f) for f in ("manifest.toml", "model.safetensors")]]
    return join(file_hash.(files), "\n") * "\nvariant=$variant\n"
end

function write_toml(path, content)
    mkpath(dirname(path))
    open(io -> TOML.print(io, content; sorted = true), path, "w")
    println(path)
end

function write_csv(path, rows)
    isempty(rows) && return
    mkpath(dirname(path))
    open(path, "w") do io
        println(io, join(keys(first(rows)), ','))
        for row in rows
            println(io, join(values(row), ','))
        end
    end
end

function layer_velocities()
    sfz = joinpath(SALAMANDER22, "SalamanderGrandPianoV3Retuned.sfz")
    isfile(sfz) || return LAYERS22
    # The T-050 parser checks the ranges across all keys.
    velocities = [Set{Float64}() for _ in 1:16]
    for m in eachmatch(r"v(\d+)\.wav[^\n]*?lovel=(\d+)(?:\s+hivel=(\d+))?", read(sfz, String))
        layer, lo = parse.(Int, (m[1], m[2]))
        hi = m[3] === nothing ? 127 : parse(Int, m[3])
        push!(velocities[layer], (lo + hi) / 2)
    end
    found = only.(velocities)
    found[end] = 124.0
    found == LAYERS22 || error("SFZ velocity ranges differ from the frozen T-022 protocol")
    return found
end

note_id(key, layer) = "k$(key)_v$layer"

function note_path(key, layer)
    names = ("C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B")
    name = names[mod(key, 12) + 1] * string(key ÷ 12 - 1)
    return joinpath(SALAMANDER22, "48khz24bit", "$(name)v$layer.wav")
end

function render_notes(rows, dir, model, bin, variant, stamp; reuse = false)
    mkpath(dir)
    spec = joinpath(dir, "spec.csv")
    cache = joinpath(dir, "render.stamp")
    content = "id,key,velocity,duration_s\n" *
        join((join((r.id, r.key, r.velocity, r.duration_s), ',') * "\n" for r in rows))
    if reuse && isfile(cache) && read(cache, String) == stamp && isfile(spec) &&
        read(spec, String) == content && isfile(joinpath(dir, "manifest.csv")) &&
        all(r -> isfile(joinpath(dir, r.id * ".wav")), rows)
        return
    end
    isfile(cache) && rm(cache)
    write(spec, content)
    run(`$bin eval-notes $spec $dir --model $model --variant $variant --rate $FS22`)
    write(cache, stamp)
end

function clip22(x, first, n)
    last = first + n - 1
    1 <= first <= last <= size(x, 1) && return copy(view(x, first:last, :))
    out = zeros(n, size(x, 2))
    lo, hi = max(first, 1), min(last, size(x, 1))
    if lo <= hi
        out[lo-first+1:hi-first+1, :] .= view(x, lo:hi, :)
    end
    return out
end

function onset_clip(path, seconds)
    x, fs = read_wav(path)
    fs == FS22 || error("expected $FS22 Hz audio at $path")
    size(x, 2) == 2 || error("expected stereo audio at $path")
    # Reference notes can be much longer than the analysis window. The onset search
    # uses the initial second so it is identical for short sweep and long note renders.
    start = find_onset(mono(view(x, 1:min(size(x, 1), FS22), :)), fs)
    return clip22(x, start, round(Int, seconds * fs))
end

function averages(rows, metrics)
    return Dict(string(k) => finite_avg([getproperty(r, k) for r in rows]) for k in metrics)
end

function evaluate_salamander(name, model, bin, variant, stamp, dir, out; reuse)
    velocities = layer_velocities()
    rows = [(; id = note_id(key, layer), key, layer, velocity = velocities[layer],
             duration_s = layer in SALAMANDER_HELD_OUT_LAYERS ? 2.5 : 0.65)
            for key in SALAMANDER_VALID_KEYS for layer in 1:16]
    all(r -> isfile(note_path(r.key, r.layer)), rows) ||
        error("Salamander samples are missing under $SALAMANDER22")
    render_notes(rows, dir, model, bin, variant, stamp; reuse)
    notes, centroids, curves = NamedTuple[], NamedTuple[], NamedTuple[]
    for key in SALAMANDER_VALID_KEYS
        reference, estimate = Float64[], Float64[]
        reg = register_of(key)
        for row in filter(r -> r.key == key, rows)
            held = row.layer in SALAMANDER_HELD_OUT_LAYERS
            seconds = held ? 2.0 : 0.5
            ref = onset_clip(note_path(key, row.layer), seconds)
            est = onset_clip(joinpath(dir, row.id * ".wav"), seconds)
            a, b = spectral_centroid.((ref, est), FS22)
            push!(reference, a)
            push!(estimate, b)
            push!(centroids, (; row.id, key, register = reg, row.layer, row.velocity,
                               ref_hz = a, est_hz = b, error_cents = 1200log2(b/a)))
            held || continue
            stft = mrstft_distance(ref, est, FS22)
            partial = partial_metrics(ref, est, FS22, key)
            push!(notes, (; row.id, key, register = reg, row.layer, row.velocity,
                          stft.raw_db, stft.aligned_db, stft.gain_db,
                          partial.freq_mae_cents, partial.freq_median_cents, partial.n_freq,
                          partial.early_decay_rel_err, partial.early_decay_mae_inv_s, partial.n_early,
                          partial.mid_decay_rel_err, partial.mid_decay_mae_inv_s, partial.n_mid,
                          partial.env_0_03_db, partial.env_03_2_db))
        end
        push!(curves, (; key, register = reg, centroid_velocity_metrics(velocities, reference, estimate)...))
    end
    metric_keys = keys(first(notes))[6:end]
    curve_keys = keys(first(curves))[3:end]
    function summary(in_slice)
        a = filter(r -> in_slice(r.key), notes)
        b = filter(r -> in_slice(r.key), curves)
        return merge(Dict("notes" => length(a), "keys" => length(b)),
                     averages(a, metric_keys), averages(b, curve_keys))
    end
    prefix = joinpath(out, "salamander_$name")
    write_csv(prefix * "_notes.csv", notes)
    write_csv(prefix * "_centroid.csv", centroids)
    return write_toml(prefix * ".toml", Dict("name" => name, "dataset" => "Salamander",
        "model_sha256" => split(stamp)[3], "license" => SALAMANDER_LICENSE, "attribution" => "Salamander Grand Piano V3 by Alexander Holm (CC BY 3.0)",
        "overall" => summary(_ -> true),
        "held_out_keys" => summary(in(SALAMANDER_HELD_OUT_KEYS)),
        "registers" => Dict(reg => summary(k -> lo <= k <= hi) for (reg, lo, hi) in REGISTERS)))
end

function maestro_pieces(count)
    entries = TOML.parsefile(SOURCES22)["maestro"]["members"]
    length(entries) >= count || error("MAESTRO source manifest has fewer than $count pieces")
    return map(entries[1:count]) do entry
        path = entry["path"]
        recording = joinpath(SOURCE22, "maestro", path)
        stem = splitext(path)[1]
        midi = joinpath(SOURCE22, "t048", "midi", stem * ".midi")
        isfile(midi) || (midi = joinpath(SOURCE22, "maestro", stem * ".midi"))
        isfile(recording) || error("missing MAESTRO recording $recording (see training/scripts/download.jl)")
        isfile(midi) || error("missing MAESTRO MIDI $midi (see training/scripts/t048_velocity.jl)")
        return (; id = replace(stem, '/' => '-'), recording, midi)
    end
end

function render_maestro(piece, dir, model, bin, variant, stamp)
    files = joinpath(dir, piece.id)
    cache = joinpath(files, "render.stamp")
    signature = stamp * file_hash(piece.midi) * "\n-45.4,84.1\n"
    if !(isfile(cache) && read(cache, String) == signature &&
            all(f -> isfile(joinpath(files, f)), ("render.wav", "events.csv")))
        isfile(cache) && rm(cache)
        run(`$bin measure $(piece.midi) $files --model $model --variant $variant --curve -45.4 --hardest 84.1`)
        write(cache, signature)
    end
    return files
end

function read_48k(path)
    data, rate = read_wav(path)
    return rate == FS22 ? data : resample_fft(data, rate, FS22)
end

function lag_frames22(x, n)
    return vec(sum(energies(x, FS22, n; hop_s = LAG_HOP_S, win_s = 2LAG_HOP_S,
                            centres = LAG_BANDS); dims = 1))
end

function performance_lag(ref, est)
    n = floor(Int, min(size(ref, 1), size(est, 1)) / FS22 / LAG_HOP_S) - 1
    n > 1 || error("performance is too short to align")
    lag = best_lag(lag_frames22(ref, n), lag_frames22(est, n);
                   maxlag = round(Int, MAXLAG_S / LAG_HOP_S))
    return lag * LAG_HOP_S
end

function performance_stft(ref, est, lag)
    offset = round(Int, lag * FS22)
    first_est = max(1, 1 - offset)
    last_est = min(size(est, 1), size(ref, 1) - offset)
    count_samples = 4FS22
    peak = maximum(abs, ref)
    rows = NamedTuple[]
    for a in first_est:count_samples:last_est
        b = min(a + count_samples - 1, last_est)
        b - a + 1 >= 8192 || continue
        r = view(ref, a+offset:b+offset, :)
        e = view(est, a:b, :)
        threshold = peak * 10^(-50 / 20)
        sum(abs2, r) / length(r) > threshold^2 || continue
        push!(rows, mrstft_distance(r, e, FS22))
    end
    return (; windows = length(rows), raw_db = finite_avg([r.raw_db for r in rows]),
             aligned_db = finite_avg([r.aligned_db for r in rows]),
             gain_db = finite_avg([r.gain_db for r in rows]))
end

function measure_maestro(piece, files)
    ref = read_48k(piece.recording)
    est = read_48k(joinpath(files, "render.wav"))
    events = read_events(joinpath(files, "events.csv"); fs = FS22)
    lag = performance_lag(ref, est)
    stft = performance_stft(ref, est, lag)
    nf = floor(Int, (min(size(ref, 1) / FS22 - max(lag, 0), size(est, 1) / FS22) - WIN_S) / HOP_S)
    bands = band_error(energies(ref, FS22, nf; shift = lag), energies(est, FS22, nf))
    times = (0:nf-1) .* HOP_S
    ctx = contexts(note_spans(events), events, times; win = WIN_S)
    cols = (ctx.onset, ctx.after_release, ctx.pedal_down, ctx.half_pedal,
            BitVector(pedal_at66(events, times, :soft) .>= 0.5), ctx.restrike,
            BitVector(2 .<= ctx.sounding .<= 3), BitVector(4 .<= ctx.sounding .<= 7),
            BitVector(ctx.sounding .>= 8), ctx.silent)
    return (; row = (; piece = piece.id, lag_ms = 1000lag, stft..., band_mae_db = finite_avg(bands.err),
                       band_bias_db = finite_avg(bands.signed)),
             frame_error = bands.err, frame_signed = bands.signed, contexts = NamedTuple{CONTEXT22}(cols))
end

function evaluate_maestro(pieces, name, model, bin, variant, stamp, dir, out)
    rows, results = NamedTuple[], NamedTuple[]
    for piece in pieces
        files = render_maestro(piece, dir, model, bin, variant, stamp)
        result = measure_maestro(piece, files)
        push!(rows, result.row)
        push!(results, result)
        @printf("%s: aligned STFT %.2f dB, bands %.2f dB\n", piece.id, result.row.aligned_db, result.row.band_mae_db)
    end
    col(k) = reduce(vcat, [r.contexts[k] for r in results])
    cols = NamedTuple{CONTEXT22}(map(col, CONTEXT22))
    group = reduce(vcat, [fill(i, length(r.frame_error)) for (i, r) in enumerate(results)])
    abs_costs = context_costs(reduce(vcat, [r.frame_error for r in results]), cols, group)
    signed_costs = context_costs(reduce(vcat, [r.frame_signed for r in results]), cols, group)
    costs = Dict(string(a.context) => Dict("frames" => a.frames, "cost_db" => a.cost,
                 "signed_cost_db" => b.cost) for (a, b) in zip(abs_costs, signed_costs))
    prefix = joinpath(out, "maestro_$name")
    write_csv(prefix * "_pieces.csv", rows)
    overall = averages(rows, (:raw_db, :aligned_db, :gain_db, :band_mae_db, :band_bias_db))
    write_toml(prefix * ".toml", Dict("name" => name, "dataset" => "MAESTRO",
        "model_sha256" => split(stamp)[3], "license" => MAESTRO_LICENSE, "attribution" => "MAESTRO v3.0.0, Hawthorne et al.",
        "pieces" => length(rows), "overall" => overall, "contexts" => costs))
end

function objective22(args)
    opts, _ = arguments(args; options = ("--name", "--model", "--maestro", "--out", "--renders-dir", "--bin", "--variant"),
                        flags = ("--reuse-renders",))
    name, model = safe_label(required(opts, "--name")), abspath(required(opts, "--model"))
    count = parse(Int, get(opts, "--maestro", "10"))
    count in (0, 10, 50) || error("--maestro must be 0, 10, or 50")
    bin = abspath(get(opts, "--bin", BIN66))
    variant = get(opts, "--variant", "fitted")
    stamp = model_stamp(model, bin, variant)
    renders = get(opts, "--renders-dir", joinpath(DATA22, "renders", name))
    results = joinpath(ROOT66, "training", "results")
    pieces = count == 0 ? [] : maestro_pieces(count)
    evaluate_salamander(name, model, bin, variant, stamp, joinpath(renders, "salamander"),
                        get(opts, "--out", joinpath(results, "salamander")); reuse = haskey(opts, "--reuse-renders"))
    count == 0 || evaluate_maestro(pieces, name, model, bin, variant, stamp, joinpath(renders, "maestro"),
                                   get(opts, "--out", joinpath(results, "maestro")))
end

function flat_metrics(tbl, prefix = "")
    out = Dict{String,Real}()
    for (k,v) in tbl
        name = isempty(prefix) ? k : "$prefix / $k"
        v isa Real && (out[name] = v)
        v isa AbstractDict && merge!(out, flat_metrics(v, name))
    end
    return out
end

function compare22(paths)
    length(paths) >= 2 || error("compare needs at least two run TOMLs")
    runs = TOML.parsefile.(paths)
    for dataset in unique([r["dataset"] for r in runs])
        group = filter(r -> r["dataset"] == dataset, runs)
        println("## $dataset ($(first(group)["license"]))\n")
        println("| Metric | ", join((EvalProtocol.md_cell(r["name"]) for r in group), " | "), " |")
        println("| --- |", repeat(" ---: |", length(group)))
        cols = flat_metrics.(group)
        for k in sort!(collect(union(keys.(cols)...)))
            vals = [get(c, k, NaN) for c in cols]
            println("| ", k, " | ", join([isfinite(x) ? @sprintf("%.3f", x) : "—" for x in vals], " | "), " |")
        end
        println()
    end
end

function fades!(x)
    for (samples, backward) in ((round(Int, 0.005FS22), false), (round(Int, 0.05FS22), true))
        n = min(samples, size(x, 1))
        for i in 1:n
            gain = 0.5 - 0.5cospi((i-1) / max(1, n-1))
            x[backward ? size(x, 1)-i+1 : i, :] .*= gain
        end
    end
    return x
end

function matched_audio(audio)
    names = sort!(collect(keys(audio)))
    # Use the largest PCM24 magnitude at or below -1 dBFS.
    ceiling = floor(2^23 * 10^(-1 / 20)) / 2^23
    matched = match_loudness([fades!(copy(audio[s])) for s in names], FS22;
                             peak_ceiling_dbfs = 20log10(ceiling))
    return Dict(zip(names, matched.clips))
end

function listening22(args)
    # Model arguments are consecutive NAME=DIR entries following --models.
    at = findfirst(==("--models"), args)
    at === nothing && error("listening needs --models NAME=DIR ...")
    stop = findnext(a -> startswith(a, "--"), args, at + 1)
    stop = stop === nothing ? length(args) + 1 : stop
    model_args = args[at+1:stop-1]
    opts, _ = arguments([args[1:at-1]; args[stop:end]];
                         options = ("--out", "--seed", "--bin", "--abx-model", "--variant"))
    isempty(model_args) && error("provide one or more NAME=DIR models")
    # NAME=DIR[@VARIANT]: a variant after the directory overrides --variant for that model.
    variant = get(opts, "--variant", "fitted")
    variants = Dict{String,String}()
    models = map(model_args) do arg
        entry = split(arg, '='; limit = 2)
        length(entry) == 2 || error("model must be NAME=DIR[@VARIANT]")
        name = safe_label(entry[1])
        dir, at_variant = occursin('@', entry[2]) ? split(entry[2], '@'; limit = 2) : (entry[2], variant)
        isempty(at_variant) && error("empty variant in $arg")
        variants[name] = String(at_variant)
        return name => abspath(dir)
    end
    names = first.(models)
    all(n -> n ∉ ("reference", "anchor", "all"), names) && length(unique(names)) == length(names) ||
        error("models need distinct names other than reference, anchor, and all")
    out = abspath(required(opts, "--out"))
    if isdir(out) && !isempty(readdir(out))
        error("listening output must be empty to keep previous results associated with their original answer key")
    end
    bin = abspath(get(opts, "--bin", BIN66))
    seed = parse(Int, get(opts, "--seed", "20261210"))
    choice = get(opts, "--abx-model", last(names))
    abx_models = choice == "all" ? names : [choice]
    all(in(names), abx_models) || error("unknown ABX model $choice")
    pieces = maestro_pieces(6)
    stamps = Dict(name => model_stamp(model, bin, variants[name]) for (name, model) in models)
    keys = [30, 45, 69, 90] # one sampled key per frozen register
    vels = layer_velocities()
    rows = [(; id = note_id(key, layer), key, layer, velocity = vels[layer], duration_s = 3.2)
            for key in keys for layer in SALAMANDER_HELD_OUT_LAYERS]
    dry_items = [(30, 3), (30, 14), (45, 6), (69, 10), (90, 3), (90, 14)]
    dirs = Dict(name => joinpath(DATA22, "renders", name, "listening-notes") for name in names)
    for (name, model) in models
        render_notes(rows, dirs[name], model, bin, variants[name], stamps[name]; reuse = true)
    end
    abx, mushra = NamedTuple[], NamedTuple[]
    for row in rows
        ref = onset_clip(note_path(row.key, row.layer), 3.0)
        estimates = Dict(name => onset_clip(joinpath(dirs[name], row.id * ".wav"), 3.0) for name in names)
        for model in abx_models
            audio = matched_audio(Dict("reference" => ref, model => estimates[model]))
            push!(abx, (; register = register_of(row.key), model, audio))
        end
        if (row.key, row.layer) in dry_items
            anchor = harmonic_anchor_note(row.key, row.velocity, 3.0, FS22)
            audio = matched_audio(merge(estimates, Dict("reference" => ref, "anchor" => anchor)))
            push!(mushra, (; dataset = "salamander", audio))
        end
    end
    for piece in pieces
        ref = read_48k(piece.recording)
        files = Dict(name => render_maestro(piece, joinpath(DATA22, "renders", name, "maestro"),
                                           model, bin, variants[name], stamps[name]) for (name, model) in models)
        # Use the same recording excerpt for every candidate. Choose the most
        # active 7-second chunk within the first 35 seconds by reference RMS.
        n = 7FS22
        starts = 1:n:min(28FS22 + 1, size(ref, 1) - n - round(Int, MAXLAG_S * FS22))
        isempty(starts) && error("performance is too short for an excerpt: $(piece.id)")
        first_ref = argmax(start -> sum(abs2, view(ref, start:start+n-1, :)), starts)
        audio = Dict("reference" => clip22(ref, first_ref, n))
        anchor_start = 0.0
        for name in names
            est = read_48k(joinpath(files[name], "render.wav"))
            lag = performance_lag(ref, est)
            first_est = first_ref - round(Int, lag * FS22)
            audio[name] = clip22(est, first_est, n)
            name == first(names) && (anchor_start = (first_est - 1) / FS22)
        end
        events = read_events(joinpath(files[first(names)], "events.csv"); fs = FS22)
        audio["anchor"] = harmonic_anchor_midi(events, 7.0, FS22; start_s = anchor_start)
        push!(mushra, (; dataset = "maestro", audio = matched_audio(audio)))
    end
    shuffle!(MersenneTwister(seed), abx)
    signature = json_encode((; seed, abx_models, names, stamps))
    run_id = "t022-" * first(bytes2hex(sha256(signature)), 16)
    build_blind_pack(out, [names; "reference"; "anchor"]; run_id,
                     abx_trials = abx, mushra_trials = mushra, seed, fs = FS22)
    write(joinpath(out, "ATTRIBUTION.txt"),
          "Salamander Grand Piano V3 by Alexander Holm (CC BY 3.0). T-022 adaptations: $SALAMANDER_LICENSE.\n" *
          "MAESTRO v3.0.0 by Hawthorne et al. ($MAESTRO_LICENSE). For research use.\n")
    println("Wrote $(length(abx)) ABX trials and $(length(mushra)) MUSHRA items to $out")
end

function report22(args)
    opts, paths = arguments(args; options = ("--out",), positional = true)
    length(paths) >= 2 || error("report needs PACK_DIR and one or more RESULTS_JSON files")
    dir = first(paths)
    key = EvalProtocol.read_key(dir)
    abx, mushra = Dict[], Dict[]
    for path in paths[2:end]
        result = json_parse(read(path, String))
        get(result, "run_id", key["run_id"]) == key["run_id"] || error("pack ID mismatch in $path")
        for (kind, out) in (("abx", abx), ("mushra", mushra))
            seen = Set{String}()
            for row in result[kind]
                id = row[kind == "abx" ? "trial" : "block"]
                id in seen && error("duplicate trial $id in $path")
                push!(seen, id)
                push!(out, merge(row, Dict("listener" => result["listener"])))
            end
        end
    end
    report = render_report_markdown(dir, score_abx(dir, abx), score_mushra(dir, mushra))
    print(report)
    if haskey(opts, "--out")
        mkpath(dirname(opts["--out"]))
        write(opts["--out"], report)
    end
end

function main22(args)
    cmd = get(args, 1, "")
    cmd == "objective" && return objective22(args[2:end])
    cmd == "compare" && return compare22(args[2:end])
    cmd == "listening" && return listening22(args[2:end])
    cmd == "report" && return report22(args[2:end])
    message = """
    usage: t022_eval.jl objective --model DIR --name LABEL [--maestro 10|50|0]
                 [--out DIR] [--renders-dir DIR] [--reuse-renders] [--bin PATH] [--variant TEXT]
           t022_eval.jl compare RUN_TOML RUN_TOML [...]
           t022_eval.jl listening --models NAME=DIR[@VARIANT] [NAME=DIR[@VARIANT] ...] --out DIR
                 [--seed 20261210] [--abx-model NAME|all] [--bin PATH] [--variant TEXT]
           t022_eval.jl report PACK_DIR RESULTS_JSON [...] [--out PATH]
    """
    cmd in ("--help", "-h") && return print(message)
    error(message)
end

(isinteractive() || abspath(PROGRAM_FILE) != @__FILE__) || main22(ARGS)
