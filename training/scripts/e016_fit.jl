# E-016: fit bars and pickups to jRhodes3d, and test the fit on strokes and keys it has not seen.
#
#   julia -t auto --project=training training/scripts/e016_fit.jl
#
# Needs data/jrhodes3d (training/scripts/download.jl) and ffmpeg to read FLAC. Samples by J. Learman,
# CC BY 4.0. Writes to training/results/epiano/:
#   e016_keys.csv       rest position and decay of each recorded key, upper modes, how sure they are
#   e016_strokes.csv    swing and volume of each stroke
#   e016_equaliser.csv  the recordings' equaliser under three assumptions
#   e016_held_out.csv   errors on unseen strokes and keys, beside those of the published-values model

using InstrumentsTraining.BarAnalysis, InstrumentsTraining.BarFit, InstrumentsTraining.NoteAnalysis
using InstrumentsTraining.FittedPianos, InstrumentsTraining.PublishedPianos, Printf
using Statistics: quantile, mean

const DIR = joinpath(@__DIR__, "..", "..", "data", "jrhodes3d", "jRhodes3d-mono")
const OUT = joinpath(@__DIR__, "..", "results", "epiano")
const FS = 44_100.0
const GAINS = (6, 3, 12)                                      # dB, the first one is the model's
readflac(path) = Float64.(reinterpret(Float32, read(`ffmpeg -v error -i $path -ac 1 -ar 44100 -f f32le -`)))
mid(v) = quantile(v, 0.5)

function note(path)
    m = match(r"_([A-G][#b]?-?\d)_(\d)\.flac$", basename(path))
    key, layer = note_midi(m[1]), parse(Int, m[2])
    x = readflac(path)
    lines = harmonic_lines(x, FS, et_frequency(key); harmonics = 10)
    (; key, layer, x, lines, s = stroke(key, layer, lines))
end
notes = fetch.([Threads.@spawn(note(f)) for f in readdir(DIR; join = true) if endswith(f, ".flac")])
sort!(notes; by = n -> (n.key, n.layer))
strokes = [n.s for n in notes]
tones = sort!(unique(s.key for s in strokes))
layers(key) = [s.layer for s in strokes if s.key == key]

published = let model = tine_piano()
    Dict(k => (b = model.keys[k-model.first+1]; (b.rest, 3log(10) / b.t60[1])) for k in tones)
end

# 1. The fit, and what the assumption about the equaliser does to it.
fits = [polish(strokes, fit_keyboard(strokes; gain_db); gain_db) for gain_db in GAINS]
fit = fits[1]
present(e) = filter(!isnan, vec(e))
all_errors = reduce(vcat, [present(s.level .- model_levels(fit, s)) for s in strokes])
@printf("%d strokes, %d levels; median |error| %.2f dB, nine tenths within %.1f dB\n", length(strokes), length(all_errors),
    mid(abs.(all_errors)), quantile(abs.(all_errors), 0.9))
open(joinpath(OUT, "e016_equaliser.csv"), "w") do io
    println(io, "f_hz,", join(["gain_db_assuming_$(g)_db" for g in GAINS], ","))
    for k in fit.knots
        println(io, @sprintf("%.0f,", 2^k), join([@sprintf("%.1f", equaliser(f, 2^k)) for f in fits], ","))
    end
end

# 2. How sharply the recordings tell each value: the cost with it held a quarter off (swing) or 0.1
#    widths off (rest), everything else refitted, over the best cost.
function sure(key)
    l = minimum(layers(key))
    rise(hold) = held_cost(strokes, fit, hold; gain_db = GAINS[1]) - fit.cost
    s, r = fit.swing[(key, l)], fit.rest[key]
    (; swing = min(rise((key, l, 1.25s)), rise((key, l, s / 1.25))), rest = min(rise((key, r + 0.1)), rise((key, abs(r - 0.1)))))
end
certainty = Dict(k => sure(k) for k in tones)

# 3. The bar's other modes. The first is not one of a clamped bar; both ratios are read off the
#    spectra (e015_jrhodes3d.csv, with windows of 42 periods) and refined.
const LOW = Dict(35 => 1.70, 40 => 1.67, 45 => 1.64, 50 => 1.606, 55 => 1.51, 59 => 1.505, 62 => 1.512, 65 => 1.49, 71 => 1.42)
const HIGH = Dict(35 => 7.30, 40 => 7.30, 45 => 7.293, 50 => 7.30, 55 => 7.266, 59 => 7.375, 62 => 7.347, 65 => 7.411, 71 => 7.157, 76 => 7.376)
function modes(key)
    tables = [t for t in (LOW, HIGH) if haskey(t, key)]
    # `nothing` for a recording shorter than a window; the places stay those of the strokes.
    each = [other_modes(n.x, FS, n.lines, fit, key, n.layer, [t[key] for t in tables]) for n in notes if n.key == key]
    out = Dict{Any,Any}()
    for (i, table) in enumerate(tables)
        # Level at the strike and decay from a straight line over the first four windows that tell it.
        lines = map(each) do q
            q === nothing && return nothing
            j = [j for j in 1:min(4, length(q.t)) if q.lines[i, j] > 0]
            length(j) < 2 ? nothing : [ones(length(j)) q.t[j]] \ q.level[i, j]
        end
        good = filter(!isnothing, lines)
        isempty(good) && continue
        t60 = -60 / mid([x[2] for x in good])
        out[table] = (; ratio = mid([q.ratios[i] for q in each if q !== nothing]), level = lines[1] === nothing ? NaN : lines[1][1],
            softest = lines[end] === nothing ? NaN : lines[end][1], t60 = 0 < t60 < 5 ? t60 : NaN, told = length(good),
            spread = (v = filter(!isnan, [q.spread[i, 1] for q in each if q !== nothing]); isempty(v) ? NaN : mid(v)))
    end
    return out
end
others = Dict(k => modes(k) for k in tones if haskey(LOW, k) || haskey(HIGH, k))
cell(x, digits) = isnan(x) ? "" : string(round(x; digits))

open(joinpath(OUT, "e016_keys.csv"), "w") do io
    println(io, "key,f0_hz,rest,rest_if_3_db,rest_if_12_db,rest_cost_rise,t60_s,top_swing,top_swing_if_3_db,top_swing_if_12_db,swing_cost_rise,",
        "low_ratio,low_level_db,low_t60_s,low_softest_db,low_spread_db,low_told_by_strokes,high_ratio,high_level_db,high_t60_s,high_softest_db,high_spread_db,high_told_by_strokes,strokes")
    for k in tones
        l = minimum(layers(k))
        f0 = mid([n.lines.f0 for n in notes if n.key == k])
        @printf(io, "%d,%.3f,%.3f,%.3f,%.3f,%.0f,%.2f,%.3f,%.3f,%.3f,%.0f", k, f0, (f.rest[k] for f in fits)..., certainty[k].rest,
            3log(10) / fit.σ[k], (f.swing[(k, l)] for f in fits)..., certainty[k].swing)
        mine = get(others, k, Dict())
        for table in (LOW, HIGH)
            haskey(mine, table) || (print(io, ",,,,,,"); continue)
            q = mine[table]
            print(io, ",", join([cell(q.ratio, 3), cell(q.level, 1), cell(q.t60, 2), cell(q.softest, 1), cell(q.spread, 1), q.told], ","))
        end
        print(io, ",", length(layers(k)))
        println(io)
    end
end
open(joinpath(OUT, "e016_strokes.csv"), "w") do io
    println(io, "key,layer,swing,swing_if_3_db,swing_if_12_db,volume_db,median_error_db")
    for s in strokes
        id = (s.key, s.layer)
        @printf(io, "%d,%d,%.4f,%.4f,%.4f,%.1f,%.2f\n", id..., (f.swing[id] for f in fits)..., fit.volume[id],
            mid(abs.(present(s.level .- model_levels(fit, s)))))
    end
end

# 4. Unseen strokes and unseen keys. Everything about the model (rest, decay, swings, velocity law,
#    the smoothing over the keys) comes from the seen strokes, by the rules that make the model file.
#    Two questions: with swing and volume of the unseen stroke free, does the pickup's curve fit? And
#    with the swing from the velocity that the sampler gives the stroke, and only the volume free?
#    The first model is asked the same. Each has the equaliser that suits it best on the seen strokes.
const LAYER_VELOCITY = Dict(1 => 119.5, 2 => 103.5, 3 => 84.0, 4 => 60.0, 5 => 24.0)
const MODE_COLUMNS = [Dict("low_ratio" => 1.6, "low_level_db" => -30.0, "low_t60_s" => 1.0, "high_ratio" => 7.3, "high_level_db" => -60.0, "high_t60_s" => 1.0),
    Dict("low_ratio" => 1.4, "low_level_db" => -30.0, "low_t60_s" => 1.0, "high_ratio" => 7.3, "high_level_db" => -60.0, "high_t60_s" => 1.0)]
"The model file's rules on the strokes of `f`. The other modes do not enter these scores."
function smoothed(f)
    table = [Dict("key" => Float64(k), "layer" => Float64(l), "swing" => v) for ((k, l), v) in f.swing]
    p = velocity_law(table)
    seen = sort!(collect(keys(f.rest)))
    rows = map(enumerate(seen)) do (i, k)
        l = minimum(l for (q, l) in keys(f.swing) if q == k)
        merge(Dict("key" => Float64(k), "rest" => f.rest[k], "t60_s" => 3log(10) / f.σ[k],
            "top_swing" => f.swing[(k, l)] * (LAYER_VELOCITY[1] / LAYER_VELOCITY[l])^p), i <= 2 ? MODE_COLUMNS[i] : Dict{String,Float64}())
    end
    return fitted_tine_piano(rows, table)
end
function bar(model, key, layer)
    k = model.keys[key-model.first+1]
    impulse, contact = strike(model, key, LAYER_VELOCITY[layer])
    return k.rest, 3log(10) / k.t60[1], impulse * PublishedPianos.unit_swing(k.freq[1], contact)
end
rows = NamedTuple[]
function judge!(kind, unseen, seen)
    gain_db = GAINS[1]
    ours = polish(seen, fit_keyboard(seen; gain_db); gain_db, rounds = 1)
    theirs = polish(seen, fit_keyboard(seen; gain_db, bars = published); gain_db, bars = published, rounds = 1)
    model, old = smoothed(ours), tine_piano()
    for s in unseen
        a, b = bar(model, s.key, s.layer), bar(old, s.key, s.layer)
        score(e) = (e = abs.(present(e.error)); (mid(e), quantile(e, 0.9)))
        push!(rows, (; kind, s.key, s.layer, free = score(fit_stroke(s, a[1], a[2], ours)), free_old = score(fit_stroke(s, b[1], b[2], theirs)),
            played = score(fit_stroke(s, a..., ours)), played_old = score(fit_stroke(s, b..., theirs))))
    end
end
for layer in 1:5
    judge!("stroke", filter(s -> s.layer == layer, strokes), filter(s -> s.layer != layer, strokes))
end
for key in tones
    judge!("key", filter(s -> s.key == key, strokes), filter(s -> s.key != key, strokes))
end
const SCORES = (:free, :free_old, :played, :played_old)
open(joinpath(OUT, "e016_held_out.csv"), "w") do io
    println(io, "unseen,key,layer,", join(["$(n)_$(q)_db" for n in ("swing_free_fitted", "swing_free_published", "from_velocity_fitted", "from_velocity_published") for q in ("median", "9_tenths")], ","))
    foreach(r -> println(io, r.kind, ",", r.key, ",", r.layer, ",", join([@sprintf("%.2f", x) for n in SCORES for x in r[n]], ",")), rows)
end
println("\nmedian |error| of a stroke (nine tenths within), averaged over the strokes, dB")
println("unseen | register | strokes | swing free: fitted, published | swing from velocity: fitted, published")
for kind in ("stroke", "key"), (name, range) in (("F1-A2", 29:45), ("D3-F4", 50:65), ("B4-C7", 71:96), ("all", 29:96))
    q = filter(r -> r.kind == kind && r.key in range, rows)
    @printf("%-6s | %-5s | %2d |", kind, name, length(q))
    foreach(n -> @printf(" %5.2f (%4.1f)", mean(r[n][1] for r in q), mean(r[n][2] for r in q)), SCORES)
    println()
end
for file in ("e016_keys.csv", "e016_equaliser.csv")
    println("\n", file, "\n", read(joinpath(OUT, file), String))
end
