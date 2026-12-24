# T-131: pitch glide and duplex lengths in the Salamander recordings
# (docs/backlog/piano/t-131-duplex-scale-and-pitch-glide.md).
#
#   julia --project=training -t 4 training/scripts/t131_glide_duplex.jl glide    # does a loud note start sharp? layers v16 to v1
#   julia --project=training -t 4 training/scripts/t131_glide_duplex.jl duplex   # what rings on undamped after a release
#
# Needs the Salamander samples (CC BY 4.0). Writes t131_glide.csv and t131_lines.csv to
# training/results/salamander/.

include(joinpath(@__DIR__, "t039_release_fit.jl"))
using InstrumentsTraining.Piano.PitchGlide
using FFTW: rfft
using Statistics: mean

const GLIDE_KEYS = [(n * string(o)) for o in 0:4 for n in ("C", "D#", "F#", "A") if 21 <= note_midi(n * string(o)) <= 69]
const GLIDE_LAYERS = (16, 12, 8, 4, 1)

function glides()
    rows = Dict(r["note"] => r for r in read_csv(joinpath(T006, "keys.csv")))
    jobs = [(k, v) for k in GLIDE_KEYS for v in GLIDE_LAYERS]
    out = Vector{Any}(undef, length(jobs))
    Threads.@threads :greedy for j in eachindex(jobs)
        note, v = jobs[j]
        x, fs = read_wav(joinpath(SAMPLES, "$(note)v$(v).wav"))
        f0, B = parse(Float64, rows[note]["f0_hz"]), parse(Float64, rows[note]["B"])
        freqs = filter(<(1500.0), [n * f0 * sqrt(1 + B * n^2) for n in 2:16])
        out[j] = map(1:size(x, 2)) do c
            y = Float64.(x[:, c])
            glide(y, fs, find_onset(y, fs) + round(Int, 0.01fs), freqs)
        end
    end
    println("key  | ", join(["v$v" for v in GLIDE_LAYERS], " | "), "   (cents, mean of two microphones; ± half their difference)")
    table = Dict(jobs[j] => out[j] for j in eachindex(jobs))
    open(joinpath(T006, "t131_glide.csv"), "w") do io
        println(io, "note,layer,channel,glide_cents,spread_cents,partials")
        for (note, v) in jobs, (c, g) in enumerate(table[(note, v)])
            @printf(io, "%s,%d,%d,%.3f,%.3f,%d\n", note, v, c, g.cents, g.spread, g.partials)
        end
    end
    m(g) = (g[1].cents + g[2].cents) / 2
    for k in GLIDE_KEYS
        println(rpad(k, 4), " | ", join([@sprintf("%6.2f ± %.2f", m(table[(k, v)]), abs(table[(k, v)][1].cents - table[(k, v)][2].cents) / 2) for v in GLIDE_LAYERS], " | "))
    end
    for (name, lo, hi) in (("A0-G#2", 21, 44), ("A2-B3", 45, 59), ("C4-A4", 60, 69))
        ks = [k for k in GLIDE_KEYS if lo <= note_midi(k) <= hi]
        d = filter(isfinite, [m(table[(k, 16)]) - (m(table[(k, 4)]) + m(table[(k, 1)])) / 2 for k in ks])
        @printf("%s: loud minus soft, median %.2f cents, range %.2f to %.2f (%d keys)\n", name, median(d), extrema(d)..., length(d))
    end
end

"""
Lines of a spectrum: local maxima more than `above` dB over the median level around them, as
`(Hz, dB)`. Window: Blackman–Harris over the whole of `y`.
"""
function lines(y, fs; above = 20.0, lo = 700.0, hi = 12000.0)
    n = length(y)
    a = (0.35875, 0.48829, 0.14128, 0.01168)
    w = [a[1] - a[2] * cospi(2j / n) + a[3] * cospi(4j / n) - a[4] * cospi(6j / n) for j in 0:n-1]
    N = nextpow(2, 4n)
    X = 20 .* log10.(abs.(rfft([y .* w; zeros(N - n)])) ./ (sum(w) / 2) .+ 1e-12)
    hz = fs / N
    side = round(Int, 60 / hz)
    guard = round(Int, 4 * fs / n / hz)
    out = Tuple{Float64,Float64}[]
    for i in round(Int, lo / hz):round(Int, hi / hz)
        X[i] == maximum(view(X, i-guard:i+guard)) || continue
        X[i] - median(view(X, i-side:i+side)) > above && push!(out, ((i - 1) * hz, X[i]))
    end
    return out
end

function duplex()
    T, _ = build_tables(load_samples38(), curves(); law = nothing)
    freq(k) = [f for f in T.freq[k-FIRST_KEY+1, 1, 1:T.npart[k-FIRST_KEY+1]] if 700 < f < 12000]
    near(f, set, cents) = any(g -> abs(1200log2(f / g)) < cents, set)
    free = reduce(vcat, [freq(k) for k in 90:108])           # F#6 and above have no damper
    notes = [n for n in HARM_NOTES if 72 <= note_midi(n) <= 87]
    found = Tuple{String,Int,Float64,Float64,Float64,String}[]
    println("note | lines | struck string | undamped top strings (by chance) | neither | power of the three after 0.6 s, dB below the note before the release")
    for note in notes, layer in ("L",)
        x, fs = read_wav(joinpath(SAMPLES, "harm$(layer)$(note).wav"))
        t, L = level_db(vec(sum(abs2.(Float64.(x)); dims = 2)) .|> sqrt, fs)
        t0 = damping_onset(t, L).t0
        own = freq(note_midi(note))
        for c in 1:size(x, 2)
            seg(a, b) = Float64.(x[max(1, round(Int, a * fs)):min(size(x, 1), round(Int, b * fs)), c])
            before = maximum(last, lines(seg(max(t0 - 0.1, 0.0), t0 + 0.1), fs); init = -200.0)
            ls = lines(seg(t0 + 0.6, t0 + 1.4), fs)
            kind(f) = near(f, own, 25) ? "struck" : near(f, free, 15) ? "undamped" : "neither"
            foreach(l -> push!(found, (note, c, l[1], l[2] - before, before, kind(l[1]))), ls)
            rest = [f for (f, _) in ls if kind(f) != "struck"]
            chance = mean([count(f -> near(f * 2^(s / 1200), free, 15), rest) for s in (-90:10:90) if abs(s) > 35])
            p(k) = 10log10(sum(l -> 10^((l[2] - before) / 10), filter(l -> kind(l[1]) == k, ls); init = 1e-12))
            n(k) = count(l -> kind(l[1]) == k, ls)
            @printf("%s mic %d | %d | %d | %d (%.1f) | %d | %.0f, %.0f, %.0f\n", note, c, length(ls), n("struck"), n("undamped"), chance,
                    n("neither"), p("struck"), p("undamped"), p("neither"))
        end
    end
    # a line of the instrument, not of the struck note, comes back at the same frequency in other files
    others = [r for r in found if r[6] == "neither"]
    seen = [(r, length(unique(q[1] for q in others if q[1] != r[1] && abs(1200log2(q[3] / r[3])) < 5))) for r in others]
    chance = mean(length(unique(q[1] for q in others if q[1] != r[1] && abs(1200log2(q[3] / r[3]) - s) < 5)) for r in others for s in (-60, -40, 40, 60))
    @printf("\nlines that are neither: %d; the same line within 5 cents in %.2f other notes on average (%.2f by chance)\n", length(others),
            mean(last.(seen)), chance)
    println("those in the most notes (Hz, notes, highest level dB): ", join(unique([@sprintf("%.0f (%d, %.0f)", r[3], n + 1, r[4]) for (r, n) in sort(seen; by = x -> -x[2])][1:min(end, 24)]), "; "))
    open(joinpath(T006, "t131_lines.csv"), "w") do io
        println(io, "note,channel,f_hz,level_db,kind")
        foreach(r -> @printf(io, "%s,%d,%.2f,%.1f,%s\n", r[1], r[2], r[3], r[4], r[6]), found)
    end
end

if abspath(PROGRAM_FILE) == @__FILE__
    cmd = get(ARGS, 1, "")
    cmd == "glide" ? glides() : cmd == "duplex" ? duplex() : error("use: glide | duplex")
end
