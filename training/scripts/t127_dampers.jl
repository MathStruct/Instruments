# T-127: which of a damper's properties can be seen in recordings
# (docs/backlog/piano/t-127-damper-motion-and-release-velocity.md)?
#
#   julia --project=training training/scripts/t127_dampers.jl nodes   # partials with a node at the damper (seconds)
#
#   julia --project=training -t 4 training/scripts/t127_dampers.jl releases [STEP]  # MAESTRO: levels around lone note-offs, recording and render → data/t127/
#   julia --project=training training/scripts/t127_dampers.jl landing   # when and how fast the damper bites
#   julia --project=training training/scripts/t127_dampers.jl listen    # today's dampers, 2 and 3 times as fast → data/t127/listening/
#
# `nodes` reads T-039's table of damped rates (Salamander, CC BY 4.0) and prints; no audio needed.
# `releases` takes every STEP-th piece and needs what t130_strikes.jl needs. Its output is derived
# from MAESTRO (CC BY-NC-SA 4.0, ADR-0007) and stays in data/. MAESTRO's files have no release
# velocity: every note-off is a note-on with velocity 0.

include(joinpath(@__DIR__, "t130_strikes.jl"))
using InstrumentsTraining.Piano.Dampers
using Printf, Statistics
using Random: shuffle

const TABLE = joinpath(@__DIR__, "..", "results", "salamander", "t039_damper.csv")
const CONTROLS = 100
midi(note) = 12 * (parse(Int, note[end]) + 1) + Dict("C" => 0, "D#" => 3, "F#" => 6, "A" => 9)[note[1:end-1]]

"""
Per key its releases (the layers L, S, V3) as partial => rate, the mean of `log σ` over the two
microphones. Partials within 40 dB of the release's strongest whose decay was followed over at
least `drop` dB (T-039 used 20, which leaves out the partials that hardly decay).
"""
function releases(drop)
    rows = [split(l, ',') for l in readlines(TABLE)[2:end]]
    num(r, i) = parse(Float64, r[i])
    top = Dict{Any,Float64}()
    for r in rows
        l = num(r, 8)
        isfinite(l) && (top[r[1:3]] = max(get(top, r[1:3], -Inf), l))
    end
    out = Dict{Int,Dict{String,Dict{Int,Vector{Float64}}}}()
    for r in rows
        σ = num(r, 6)
        (isfinite(σ) && σ > 0 && num(r, 9) >= drop && num(r, 8) > top[r[1:3]] - 40) || continue
        layer = get!(get!(out, midi(r[1]), Dict()), r[2], Dict())
        push!(get!(layer, parse(Int, r[4]), Float64[]), log(σ))
    end
    return Dict(k => [Dict(n => exp(mean(v)) for (n, v) in l) for l in values(ls)] for (k, ls) in out)
end

"The same new labels in every release of a key: what repeats still repeats, a node pattern is gone."
function relabelled(rng, set)
    from = sort!(collect(union(keys.(set)...)))
    to = Dict(zip(from, shuffle(rng, from)))
    return [Dict(to[n] => v for (n, v) in r) for r in set]
end

shuffled(rng, r) = Dict(zip(keys(r), shuffle(rng, collect(values(r)))))

function nodes()
    for drop in (20.0, 10.0)
        all = releases(drop)
        println("\nFollowed over at least $drop dB. RMS error of a held-out release, dB of the rate")
        println("keys       | n  | one rate | nodes | same partial in the other releases | repeating share (shuffled)")
        for (name, lo, hi) in (("A0-G#2", 21, 44), ("A2-B3", 45, 59), ("C4-F#5", 60, 78), ("G5-D#6", 79, 87), ("all", 21, 87))
            ks = sort!([k for k in keys(all) if lo <= k <= hi])
            sets = [all[k] for k in ks]
            h = filter(!isnothing, held_out.(sets))
            isempty(h) && continue
            rng = Xoshiro(127)
            chance = [repeating_share([[shuffled(rng, r) for r in s] for s in sets]) for _ in 1:200]
            pool(f) = sqrt(mean(abs2, getproperty.(h, f)))
            @printf("%-10s | %2d | %5.2f | %5.2f | %5.2f | %.2f (%.2f to %.2f)\n", name, length(h), pool(:flat), pool(:nodes),
                    pool(:own), repeating_share(sets), quantile(chance, 0.16), quantile(chance, 0.84))
        end
        full = sort!([(k, s) for (k, s) in all if held_out(s) !== nothing]; by = first)
        gain(sets) = (h = held_out.(sets); 1 - sqrt(mean(abs2, getproperty.(h, :nodes)) / mean(abs2, getproperty.(h, :flat))))
        rng = Xoshiro(1270)
        control = sort!([gain([relabelled(rng, s) for (_, s) in full]) for _ in 1:CONTROLS])
        real = gain(last.(full))
        @printf("Error removed by the nodes: %.1f %%; with relabelled partials %.1f %% (%.1f to %.1f), as good or better in %d of %d\n",
                100real, 100mean(control), 100quantile(control, 0.16), 100quantile(control, 0.84), count(>=(real), control), CONTROLS)
        print("Fitted position of the damper, share of the string (a/c): ")
        for (k, s) in full
            n = sort!(collect(union(keys.(s)...)))
            p = fit_nodes(n, [exp(mean(log(r[i]) for r in s if haskey(r, i))) for i in n])
            @printf("%d: %.3f (%.1f)  ", k, p.x, p.a / p.c)
        end
        println()
    end
end

const OUT127 = joinpath(ROOT, "data", "t127")
const WIN127 = 0.06                          # Hann window (s)
const AT127 = collect(-0.06:0.02:0.24)       # its centre after the note-off (s)
const LAST_DAMPER = 89
const CLEAR_DB = 15.0                        # a partial counts if it stands this far above the gap beside it before the release

"The sustain pedal's travel over time, from a render's events."
function sustain127(path)
    v = [(0.0, 0.0)]
    for l in Iterators.drop(eachline(path), 1)
        s, kind, _, x = split(l, ",")
        kind == "sustain" && push!(v, (parse(Int, s) / 48000, parse(Float64, x)))
    end
    return v
end

"The largest travel in `[a, b]`."
function travel127(v, a, b)
    i = searchsortedlast(first.(v), a)
    return maximum(x -> x[2], view(v, max(i, 1):max(i, searchsortedlast(first.(v), b))))
end

"Note-offs with nothing struck around them and the pedal up, and the partials no other note touches."
function lone127(notes, pedal, travel, partials)
    ends = sounding_until(notes, pedal)
    a, b = AT127[1] - WIN127 / 2, AT127[end] + WIN127 / 2
    out = Tuple{Int,Vector{Int}}[]
    for (i, n) in pairs(notes)
        haskey(partials, n.key) && 45 <= n.key <= LAST_DAMPER && n.off - n.on > 0.15 || continue
        any(m -> n.off + a < m.on < n.off + b, notes) && continue
        travel127(travel, n.off + a, n.off + b) < 0.25 || continue
        others = [partials[m.key] for (j, m) in pairs(notes) if j != i && m.on < n.off && ends[j] + 0.5 > n.off + a && haskey(partials, m.key)]
        unknown = any(j -> j != i && notes[j].on < n.off && ends[j] + 0.5 > n.off + a && !haskey(partials, notes[j].key), eachindex(notes))
        unknown && continue
        free = [h for (h, f) in pairs(partials[n.key]) if all(o -> all(g -> abs(f - g) > 60, o), others)]
        isempty(free) || push!(out, (i, free))
    end
    return out
end

function levels127(wav, notes, lone, partials)
    x, fs = read_wav(wav)
    rows = Dict{Tuple{Int,Int},Vector{Float64}}()
    for (i, free) in lone
        n = notes[i]
        (n.off + AT127[1] - WIN127) * fs > 1 && (n.off + AT127[end] + WIN127) * fs < size(x, 1) || continue
        c = partials[n.key]
        P = map(AT127) do t
            t0 = n.off + t - WIN127 / 2
            sum(band_power(view(x, :, ch), fs, t0, t0 + WIN127, c, min(35.0, 0.45c[1])) for ch in axes(x, 2))
        end
        # midway between the partials just before the release: what is there besides the note
        gap = c .+ (n.key < 60 ? 0.5 : 0.4) * c[1]
        t0 = n.off - WIN127
        between = sum(band_power(view(x, :, ch), fs, t0, t0 + WIN127, gap, min(35.0, 0.2c[1])) for ch in axes(x, 2))
        for h in free
            rows[(i, h)] = [[10log10(p[h] + 1e-30) for p in P]; 10log10(between[h] + 1e-30)]
        end
    end
    return rows
end

function releases127(step = "1")
    partials, _ = partials130()
    p = TOML.parsefile(joinpath(PRESET48, "maestro-velocity.inpiano"))["params"]
    bin = joinpath(ROOT, "target", "release", "instruments-demos")
    ps = pieces48()
    js = 1:parse(Int, step):length(ps)
    res = Vector{Any}(undef, length(js))
    @threads :dynamic for q in eachindex(js)
        year, wav, mid = ps[js[q]]
        dir = mkpath(joinpath(OUT127, string(js[q])))
        run(pipeline(`$bin measure $mid $dir --curve $(p["4"]) --hardest $(p["9"]) --strike-variation 0`; stdout = devnull))
        notes, pedal = read_smf(mid)
        lone = lone127(notes, pedal, sustain127(joinpath(dir, "events.csv")), partials)
        real = levels127(wav, notes, lone, partials)
        ours = levels127(joinpath(dir, "render.wav"), notes, lone, partials)
        rm(dir; recursive = true)
        res[q] = [(js[q], year, i, notes[i].key, notes[i].vel, notes[i].off - notes[i].on, h, partials[notes[i].key][h], real[(i, h)], ours[(i, h)])
                  for (i, h) in sort!(collect(intersect(keys(real), keys(ours))))]
    end
    open(joinpath(OUT127, "releases.csv"), "w") do io
        println(io, "piece,year,note,key,vel,held_s,n,f_hz,", join(["real_$(round(Int, 1000t))" for t in AT127], ","), ",real_between,",
            join(["render_$(round(Int, 1000t))" for t in AT127], ","), ",render_between")
        for r in res, x in r
            println(io, join((x[1:5]..., round(x[6]; digits = 3), x[7], round(x[8]; digits = 2), round.(x[9]; digits = 2)..., round.(x[10]; digits = 2)...), ","))
        end
    end
    println("$(length(unique([(x[1], x[3]) for r in res for x in r]))) releases, $(sum(length, res)) partials from $(length(js)) pieces")
end

"""
The median course of the partials around the note-off, recording and render, and the landing
fitted to it with 16 and 84 % bounds from drawing releases. The render's damper lands at the
note-off, so what it shows beside 0 ms is the method's error.
"""
function landing127()
    rows = csv48(joinpath(OUT127, "releases.csv"))
    names = [round(Int, 1000t) for t in AT127]
    course(r, which) = (v = [parse(Float64, r[Symbol(which, "_", n)]) for n in names]; v .- mean(v[1:2]))
    clear(r) = parse(Float64, r[Symbol("real_", names[2])]) - parse(Float64, r.real_between) > CLEAR_DB
    data = [(id = (r.piece, r.note), key = parse(Int, r.key), hz = parse(Float64, r.f_hz), year = parse(Int, r.year),
             real = course(r, "real"), render = course(r, "render")) for r in rows if clear(r)]
    points, curves = landing_curves(AT127, WIN127)
    q(v, p) = quantile(v, p)
    groups = [("all", d -> true), ("keys 45-59", d -> d.key < 60), ("keys 60-74", d -> 60 <= d.key < 75), ("keys 75-89", d -> d.key >= 75),
              ("below 1 kHz", d -> d.hz < 1000), ("1-3 kHz", d -> 1000 <= d.hz < 3000), ("above 3 kHz", d -> d.hz >= 3000),
              ("2004-2011", d -> d.year < 2012), ("2013-2018", d -> d.year > 2012)]
    println("group | source | releases | partials | delay ms | rate dB/s | stays dB | fit rms dB")
    for (name, keep) in groups, which in (:real, :render)
        by = Dict{Any,Vector{Vector{Float64}}}()
        foreach(d -> push!(get!(by, d.id, Vector{Float64}[]), getproperty(d, which)), filter(keep, data))
        ids = sort!(collect(keys(by)))
        length(ids) < 10 && continue
        med(sel) = (v = reduce(vcat, [by[i] for i in sel]); [median(x[k] for x in v) for k in eachindex(AT127)])
        f = fit_landing(med(ids), points, curves)
        rng = Xoshiro(127)
        draws = [fit_landing(med(rand(rng, ids, length(ids))), points, curves) for _ in 1:60]
        b(g) = (v = g.(draws); (q(v, 0.16), q(v, 0.84)))
        ms(x) = 1000x.delay
        @printf("%s | %s | %d | %d | %.0f (%.0f to %.0f) | %.0f (%.0f to %.0f) | %.0f | %.2f\n", name, which, length(ids),
                sum(length, values(by)), ms(f), b(ms)..., f.damped, b(x -> x.damped)..., 10log10(f.rest + 1e-9), f.rms_db)
        name == "all" && println("  course: ", join(["$(n):$(round(l; digits = 1))" for (n, l) in zip(names, med(ids))], " "))
    end
end

"""
Phrases with clear releases, each three times in one file with a second of silence between: the
default model, then copies of it with the damped rates of the keys that have a damper times 2 and
3 (`models`: data/t127/damper-x2 and -x3, made by hand from the default's tensors, not committed).
"""
function listen127()
    bin = joinpath(ROOT, "target", "release", "instruments-demos")
    line(keys, step, held; vel = 72, from = 0.2) = [Note(from + (i - 1) * step, from + (i - 1) * step + held, k, vel) for (i, k) in pairs(keys)]
    chords(cs, step, held; vel = 72) = [Note(0.2 + (i - 1) * step, 0.2 + (i - 1) * step + held, k, vel) for (i, c) in pairs(cs) for k in c]
    phrases = ["1-detached-chords" => chords([(48, 60, 64, 67), (53, 60, 65, 69), (43, 59, 62, 67), (48, 60, 64, 72)], 0.9, 0.3),
               "2-staccato-melody" => line([67, 69, 71, 72, 74, 72, 71, 69, 67, 64, 62, 60], 0.3, 0.1),
               "3-staccato-bass" => line([36, 43, 40, 43, 36, 43, 41, 43], 0.45, 0.15),
               "4-fast-scale" => line([60, 62, 64, 65, 67, 69, 71, 72, 74, 76, 77, 79, 81, 83, 84], 0.11, 0.1)]
    out = mkpath(joinpath(OUT127, "listening"))
    models = [nothing, joinpath(OUT127, "damper-x2"), joinpath(OUT127, "damper-x3")]
    for (name, notes) in phrases
        mktempdir() do tmp
            mid = joinpath(tmp, "phrase.mid")
            write_smf(mid, notes, Tuple{Float64,Bool}[])
            stop = maximum(n -> n.off, notes) + 1.5
            clips = map(enumerate(models)) do (i, model)
                option = model === nothing ? `` : `--model $model`
                run(pipeline(`$bin measure $mid $(joinpath(tmp, string(i))) --strike-variation 0 $option`; stdout = devnull))
                x, fs = read_wav(joinpath(tmp, string(i), "render.wav"))
                (x[1:min(end, round(Int, stop * fs)), :], fs)
            end
            fs = clips[1][2]
            gap = zeros(eltype(clips[1][1]), round(Int, fs), 2)
            y = reduce(vcat, [[x; gap] for (x, _) in clips])
            write_wav(joinpath(out, "$name.wav"), 0.9 .* y ./ maximum(abs, y), fs)
        end
    end
    println(out)
end

if abspath(PROGRAM_FILE) == @__FILE__
    cmd = get(ARGS, 1, "")
    cmd == "nodes" ? nodes() : cmd == "releases" ? releases127(ARGS[2:end]...) :
    cmd == "landing" ? landing127() : cmd == "listen" ? listen127() : error("use: nodes | releases [STEP] | landing | listen")
end
