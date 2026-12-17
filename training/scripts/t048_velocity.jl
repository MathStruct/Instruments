# T-048: the Velocity curve calibrated on MAESTRO (decisions D1–D3 on
# docs/backlog/piano/t-048-maestro-velocity-calibration.md).
#
#   julia --project=training -t 4 training/scripts/t048_velocity.jl model    # reference model levels → data/t048/model.csv
#   julia --project=training -t 4 training/scripts/t048_velocity.jl measure  # MAESTRO onsets → data/t048/onsets.csv
#   julia --project=training -t 4 training/scripts/t048_velocity.jl fit      # γ, c, report → training/results/maestro/
#
# T-050: `fit` also fits γ with the Hardest touch H (the preset holds both); `measure 6 onsets_rise6.csv`
# measures with another onset-rise threshold, `fit onsets_rise6.csv model.csv` reports on other inputs
# without writing results or the preset.
#
# `model` needs only the committed T-007 inputs; `measure` the MAESTRO subset
# (download.jl maestro) and model.csv (for the partial frequencies); `fit` both CSVs.
# Everything under training/results/maestro/ and presets/maestro/ is derived from MAESTRO:
# CC BY-NC-SA 4.0 (ADR-0007), never compiled into the plugin.

include(joinpath(@__DIR__, "t007_reference_piano.jl"))

using InstrumentsTraining.Piano.VelocityFit
using InstrumentsTraining.Datasets: Datasets
using InstrumentsTraining.Wav: read_wav
using InstrumentsTraining.Piano.ReferencePiano: Event, render_events, ON
using Base.Threads: @threads, nthreads

const MAESTRO = joinpath(ROOT, "data", "maestro")
const OUT48 = joinpath(ROOT, "data", "t048")
const RES48 = joinpath(ROOT, "training", "results", "maestro")
const PRESET48 = joinpath(ROOT, "presets", "maestro")
const KEYS48 = 36:96                  # C2–C7: harmonic bands resolvable in a 100 ms window
const NH = 6                          # harmonics 1…6, those below FMAX
const FMAX = 5000.0
const PRE48 = (-0.11, -0.01)            # windows (s) relative to the onset
const POST48 = (0.01, 0.11)
const BEFORE, AFTER = 0.15, 0.12      # isolation: no other onset this close
const GUARD = 10.0                    # Hz added to a band when testing overlap with recent notes
const RECENT = 1.0                    # s: notes struck this recently are not subtracted but avoided
const MIN_RISE_DB = 10.0              # per band: the onset must rise this far above the pre-onset level
const VGRID = 1:127

hw48(f0) = min(0.35 * f0, 80.0)
octave48(key) = (key - first(KEYS48)) ÷ 12

"Partial frequencies (prompt component) of every key of the reference: key → [f_1, …] up to FMAX + 500 Hz."
function partials48(T)
    Dict(k => [f for f in T.freq[k-FIRST_KEY+1, 1, 1:T.npart[k-FIRST_KEY+1]] if 0 < f < FMAX + 500]
         for k in FIRST_KEY:FIRST_KEY+87)
end

bands48(F, key) = [f for f in F[key][1:min(NH, end)] if f < FMAX]

# ------------------------------------------------------------------------------ model

function model48()
    T, _ = build_tables6()   # T-064: six layers, without T-109's low bass (`tables109_6` is the shipped model)
    F = partials48(T)
    fs = T.fs_ref
    nsamp = round(Int, (POST48[2] + 0.01) * fs)
    rows = Vector{Vector{String}}(undef, length(KEYS48))
    @threads for j in eachindex(collect(KEYS48))
        key = KEYS48[j]
        c = bands48(F, key)
        hw = hw48(c[1])
        out = String[]
        for v in VGRID
            y = render_events(T, [Event(0, ON, key, Float64(v))], nsamp)
            P = sum(band_power(y[:, ch], fs, POST48..., c, hw) for ch in axes(y, 2)) ./ size(y, 2)
            for (n, p) in enumerate(P)
                push!(out, join((key, v, n, repr(c[n]), repr(p)), ","))
            end
        end
        rows[j] = out
    end
    mkpath(OUT48)
    open(joinpath(OUT48, "model.csv"), "w") do io
        println(io, "key,vel,n,f_hz,power")
        foreach(r -> foreach(l -> println(io, l), r), rows)
    end
    open(joinpath(OUT48, "partials.csv"), "w") do io
        println(io, "key,n,f_hz")
        for k in sort(collect(keys(F))), (n, f) in enumerate(F[k])
            println(io, "$k,$n,$(repr(f))")
        end
    end
    println("wrote model.csv ($(length(KEYS48)) keys × $(length(VGRID)) velocities) and partials.csv")
end

function read_partials48()
    F = Dict{Int,Vector{Float64}}()
    for l in Iterators.drop(eachline(joinpath(OUT48, "partials.csv")), 1)
        k, n, f = split(l, ",")
        push!(get!(F, parse(Int, k), Float64[]), parse(Float64, f))
    end
    return F
end

# ---------------------------------------------------------------------------- measure

"The MAESTRO pieces of the subset that are present: (year, wav, midi); MIDI files are taken from the MIDI package once."
function pieces48()
    zipf = joinpath(MAESTRO, "maestro-v3.0.0-midi.zip")
    rr = Datasets.file_range_reader(zipf)
    index = Dict(e.name => e for e in Datasets.zip_entries(rr, filesize(zipf)))
    out = Tuple{Int,String,String}[]
    for y in sort(filter(d -> isdir(joinpath(MAESTRO, d)), readdir(MAESTRO))), f in sort(readdir(joinpath(MAESTRO, y)))
        endswith(f, ".wav") || continue
        name = "maestro-v3.0.0/$y/$(f[1:end-4]).midi"
        mid = joinpath(OUT48, "midi", y, basename(name))
        if !isfile(mid)
            haskey(index, name) || (@warn "no MIDI for $f"; continue)
            mkpath(dirname(mid))
            Datasets.extract_zip_entry(rr, index[name], mid)
        end
        push!(out, (parse(Int, y), joinpath(MAESTRO, y, f), mid))
    end
    return out
end

"One piece's onsets: rows (key, u, kept-band mask, post, pre) for the isolated onsets that pass."
function measure_piece48(wav, mid, F; rise_db = MIN_RISE_DB)
    notes, pedal = read_smf(mid)
    x, fs = read_wav(wav)
    ends = sounding_until(notes, pedal)
    rows = Tuple{Int,Int,String,Float64,Float64}[]
    stats = Dict(:isolated => 0, :range => 0, :same_key => 0, :no_band => 0, :rise => 0)
    for i in isolated(notes; before = BEFORE, after = AFTER)
        n = notes[i]
        stats[:isolated] += 1
        n.key in KEYS48 || (stats[:range] += 1; continue)
        t = n.on
        (t + PRE48[1] < 0 || (t + POST48[2]) * fs > size(x, 1)) && continue
        others = [j for j in eachindex(notes) if j != i && notes[j].on < t && ends[j] > t + PRE48[1]]
        any(j -> notes[j].key == n.key, others) && (stats[:same_key] += 1; continue)
        c = bands48(F, n.key)
        hw = hw48(c[1])
        recent = [j for j in others if t - notes[j].on < RECENT]
        free = [all(j -> all(f -> abs(f - cb) > hw + GUARD, F[notes[j].key]), recent) for cb in c]
        any(free) || (stats[:no_band] += 1; continue)
        P(win) = sum(band_power(view(x, :, ch), fs, (t .+ win)..., c, hw) for ch in axes(x, 2)) ./ size(x, 2)
        Ppost, Ppre = P(POST48), P(PRE48)
        kept = free .& (Ppost .>= exp10(rise_db / 10) .* Ppre)
        any(kept) || (stats[:rise] += 1; continue)
        post, pre = sum(Ppost[kept]), sum(Ppre[kept])
        push!(rows, (n.key, n.vel, join(Int.(kept)), post, pre))
    end
    return rows, stats, length(notes)
end

function measure48(; rise_db = MIN_RISE_DB, out = "onsets.csv")
    F = read_partials48()
    ps = pieces48()
    isempty(ps) && error("no MAESTRO audio under $MAESTRO: run download.jl maestro")
    res = Vector{Any}(undef, length(ps))
    @threads for j in eachindex(ps)
        y, wav, mid = ps[j]
        res[j] = measure_piece48(wav, mid, F; rise_db)
        r, s, nn = res[j]
        println("$y $(basename(wav)[1:min(end, 50)]): $nn notes, $(s[:isolated]) isolated, $(length(r)) kept")
    end
    mkpath(OUT48)
    open(joinpath(OUT48, out), "w") do io
        println(io, "piece,year,key,u,kept,post,pre,level_db")
        for (j, (y, wav, _)) in enumerate(ps), (k, u, kept, post, pre) in res[j][1]
            println(io, join((j, y, k, u, kept, repr(post), repr(pre), repr(10log10(post - pre))), ","))
        end
    end
    tot = Dict(k => sum(r[2][k] for r in res) for k in keys(res[1][2]))
    println("notes $(sum(r[3] for r in res)), isolated $(tot[:isolated]); dropped: outside $(KEYS48) ",
            "$(tot[:range]), same key ringing $(tot[:same_key]), all bands overlapped by recent notes $(tot[:no_band]), ",
            "no band rising $(rise_db) dB $(tot[:rise]); kept $(sum(length(r[1]) for r in res))")
end

# -------------------------------------------------------------------------------- fit

function csv48(path)
    ls = collect(eachline(path))
    h = Symbol.(split(ls[1], ","))
    return [NamedTuple{Tuple(h)}(Tuple(split(l, ","))) for l in ls[2:end]]
end

"Model band powers Pm[key][n, v]."
function read_model48(file = "model.csv")
    Pm = Dict{Int,Matrix{Float64}}()
    for r in csv48(joinpath(OUT48, file))
        k, v, n = parse(Int, r.key), parse(Int, r.vel), parse(Int, r.n)
        M = get!(Pm, k, zeros(NH, length(VGRID)))
        M[n, v] = parse(Float64, r.power)
    end
    return Pm
end

"""Model level (dB) of `key` over the bands `kept` at MIDI velocity `v` (linear in dB between grid
points). Below velocity 1 (a shaped curve reaches it, T-050) the line through 1 and 2 is extended:
below the first layer every mode's level, so the bands' sum in dB, is linear in velocity."""
function model_db48(Pm, key, kept::BitVector, v)
    v = clamp(v, 0, last(VGRID))
    j = clamp(floor(Int, v), first(VGRID), last(VGRID) - 1)
    w = v - j
    L(jj) = 10log10(sum(Pm[key][1:length(kept), jj][kept]))
    return (1 - w) * L(j) + w * L(j + 1)
end

fmt48(x; d = 2) = string(round(x; digits = d))

function fit48(; onsets = "onsets.csv", model = "model.csv", write = true)
    Pm = read_model48(model)
    on = csv48(joinpath(OUT48, onsets))
    key = [parse(Int, r.key) for r in on]
    u = [parse(Int, r.u) for r in on]
    D = [parse(Float64, r.level_db) for r in on]
    kept = [BitVector(c == '1' for c in r.kept) for r in on]
    piece = [parse(Int, r.piece) for r in on]
    year = [parse(Int, r.year) for r in on]
    oct = key                      # offsets per key: the model's voicing against the Disklaviers'
    M(i, v) = model_db48(Pm, key[i], kept[i], v)
    all_ = fit_gamma(M, u, D, (piece, oct))
    γ, c = all_.γ, curve_c(all_.γ)
    # per year (offsets per piece and key within it), and the shape check: mean residual per velocity bin
    years = sort(unique(year))
    per_year = map(years) do y
        s = findall(==(y), year)
        f = fit_gamma((i, v) -> M(s[i], v), u[s], D[s], (piece[s], oct[s]))
        (y, length(s), f.γ, sqrt(sum(abs2, clamp.(f.resid, -6, 6)) / length(s)))
    end
    edges = [1, 30, 45, 55, 65, 75, 85, 95, 110, 128]
    bins = map(1:length(edges)-1) do b
        s = findall(x -> edges[b] <= x < edges[b+1], u)
        isempty(s) && return (edges[b], edges[b+1] - 1, 0, NaN, NaN)
        r = sort(all_.resid[s])
        (edges[b], edges[b+1] - 1, length(s), sum(r) / length(r), r[(length(r)+1)÷2])
    end
    rms = sqrt(sum(abs2, clamp.(all_.resid, -6, 6)) / length(D))
    # the measured curve: per bin the MIDI velocity v_b that zeroes the bin's median residual,
    # offsets held at the global fit (D2's shape check, and what a richer curve would hold)
    off(i) = get(all_.offsets, (1, piece[i]), 0.0) + get(all_.offsets, (2, oct[i]), 0.0)
    vbin = map(1:length(edges)-1) do b
        s = findall(x -> edges[b] <= x < edges[b+1], u)
        length(s) < 5 && return NaN
        med(v) = (r = sort([M(i, v) - D[i] - off(i) for i in s]); r[(length(r)+1)÷2])
        lo, hi = 0.5, 127.0
        for _ in 1:50
            mid = (lo + hi) / 2
            med(mid) < 0 ? (lo = mid) : (hi = mid)
        end
        (lo + hi) / 2
    end
    # also γ = 1 (the default curve) for comparison
    base = fit_gamma(M, u, D, (piece, oct); γs = [1.0, 1.0 + 1e-9])
    # T-050 D2: γ and the Hardest touch H together
    cur = fit_curve(M, u, D, (piece, oct))
    rms_cur = sqrt(sum(abs2, clamp.(cur.resid, -6, 6)) / length(D))
    c2 = curve_c(cur.γ)
    println("\n### T-050 (onsets $(onsets), model $(model))\n")
    println("γ and H: γ = $(fmt48(cur.γ; d = 3)) (Velocity curve $(fmt48(100c2; d = 1)) %), Hardest touch H = $(fmt48(cur.H; d = 1)); ",
            "RMS $(fmt48(rms_cur)) dB (γ alone $(fmt48(rms)) dB at γ = $(fmt48(γ; d = 3)); default curve ",
            "$(fmt48(sqrt(sum(abs2, clamp.(base.resid, -6, 6)) / length(D)))) dB)\n")
    println("| u | onsets | mean resid dB (γ, H) | v (γ, H) |\n| --- | --- | --- | --- |")
    for (b, (lo, hi, n)) in enumerate(bins)
        s = findall(x -> edges[b] <= x < edges[b+1], u)
        mc = isempty(s) ? NaN : sum(cur.resid[s]) / length(s)
        println("| $(lo)–$(hi) | $(n) | $(fmt48(mc)) | $(fmt48(shape_velocity((lo + hi) / 2, cur.γ, cur.H); d = 1)) |")
    end
    write || return (; γ, rms, cur, rms_cur)
    mkpath(RES48)
    open(joinpath(RES48, "t048_velocity.toml"), "w") do io
        println(io, "# T-048: the Velocity curve fitted on MAESTRO v3.0.0 (CC BY-NC-SA 4.0, ADR-0007)")
        println(io, "gamma = $(repr(γ))\nvelocity_curve = $(repr(c))\nonsets = $(length(D))\npieces = $(length(unique(piece)))")
        println(io, "rms_db = $(repr(rms))\nrms_db_default_curve = $(repr(sqrt(sum(abs2, clamp.(base.resid, -6, 6)) / length(D))))")
        println(io, "model = \"$(basename(dirname(MODEL_DIR)))/$(MODEL_VERSION)\"")
        println(io, "\n# T-050 D2: γ and the Hardest touch together")
        println(io, "curve_gamma = $(repr(cur.γ))\ncurve_velocity_curve = $(repr(c2))\nhardest_touch = $(repr(cur.H))\nrms_db_curve = $(repr(rms_cur))")
    end
    open(joinpath(RES48, "t048_bins.csv"), "w") do io
        println(io, "u_lo,u_hi,onsets,mean_resid_db,median_resid_db,mean_resid_db_default,v_fitted_curve,v_measured,mean_resid_db_hardest,v_fitted_hardest")
        for (b, (lo, hi, n, m, med)) in enumerate(bins)
            s = findall(x -> edges[b] <= x < edges[b+1], u)
            mb = isempty(s) ? NaN : sum(base.resid[s]) / length(s)
            mc = isempty(s) ? NaN : sum(cur.resid[s]) / length(s)
            um = (lo + hi) / 2
            println(io, join((lo, hi, n, fmt48(m), fmt48(med), fmt48(mb), fmt48(127 * (um / 127)^γ; d = 1), fmt48(vbin[b]; d = 1),
                              fmt48(mc), fmt48(shape_velocity(um, cur.γ, cur.H); d = 1)), ","))
        end
    end
    open(joinpath(RES48, "t048_points.csv"), "w") do io
        println(io, "piece,year,key,u,level_db_shifted,model_db,resid_db")
        for i in eachindex(D)
            o = get(all_.offsets, (1, piece[i]), 0.0) + get(all_.offsets, (2, oct[i]), 0.0)
            println(io, join((piece[i], year[i], key[i], u[i], fmt48(D[i] + o), fmt48(M(i, 127 * (u[i] / 127)^γ)), fmt48(all_.resid[i])), ","))
        end
    end
    println("\n### T-048 fit: $(length(D)) onsets from $(length(unique(piece))) pieces\n")
    println("γ = $(fmt48(γ; d = 3)), Velocity curve c = $(fmt48(100c; d = 1)) %; Huber-clamped RMS $(fmt48(rms)) dB ",
            "(default curve: $(fmt48(sqrt(sum(abs2, clamp.(base.resid, -6, 6)) / length(D)))) dB)\n")
    println("| year | onsets | γ | RMS dB |\n| --- | --- | --- | --- |")
    foreach(r -> println("| $(r[1]) | $(r[2]) | $(fmt48(r[3]; d = 3)) | $(fmt48(r[4])) |"), per_year)
    println("\n| u | onsets | mean resid dB | median resid dB | v (fitted γ) | v (measured) |\n| --- | --- | --- | --- | --- | --- |")
    for (j, b) in enumerate(bins)
        um = (b[1] + b[2]) / 2
        println("| $(b[1])–$(b[2]) | $(b[3]) | $(fmt48(b[4])) | $(fmt48(b[5])) | $(fmt48(127 * (um / 127)^γ; d = 1)) | $(fmt48(vbin[j]; d = 1)) |")
    end
    println("\n| octave from C2 | onsets | key offsets dB (min, mean, max) |\n| --- | --- | --- |")
    for o in sort(unique(octave48.(key)))
        ks = sort(unique(filter(k -> octave48(k) == o, key)))
        off = [get(all_.offsets, (2, k), 0.0) for k in ks]
        println("| $o | $(count(k -> octave48(k) == o, key)) | $(fmt48(minimum(off))), $(fmt48(sum(off) / length(off))), $(fmt48(maximum(off))) |")
    end
    write_preset48(c2, cur.H)
end

function write_preset48(c, H)
    cc = clamp(c, -1, 1)
    cc != c && @warn "fitted Velocity curve $(100c) % lies outside ±100 %; the preset holds $(100cc) %"
    Hc = clamp(H, 64, 127)
    mkpath(PRESET48)
    open(joinpath(PRESET48, "maestro-velocity.inpiano"), "w") do io
        print(io, """
        # Derived from MAESTRO v3.0.0 by Google Magenta (CC BY-NC-SA 4.0); Hawthorne et al., ICLR 2019.
        # This preset is licensed CC BY-NC-SA 4.0 (see LICENSE beside it; ADR-0007). T-048.
        format = "instruments-piano-preset"
        format_version = 1

        [preset]
        name = "MAESTRO velocity"
        creator = "Instruments"
        description = "Velocity curve and Hardest touch fitted so that Disklavier (MAESTRO) MIDI velocities give the recorded change of loudness. CC BY-NC-SA 4.0."

        [model]
        name = "salamander-c5"
        version = "$(MODEL_VERSION)"

        [params]
        "4" = $(round(100cc; digits = 1)) # Velocity curve
        "9" = $(round(Hc; digits = 1)) # Hardest touch (T-050)
        """)
    end
    println("\nwrote $(joinpath(PRESET48, "maestro-velocity.inpiano"))")
end

function main48(args)
    isempty(args) && (println(stderr, "usage: t048_velocity.jl model | measure [rise_db out.csv] | fit [onsets.csv model.csv]"); exit(2))
    # measure [rise_db out.csv]; fit [onsets.csv model.csv] (with arguments: report only, no preset)
    args[1] == "model" ? model48() :
    args[1] == "measure" ? (length(args) >= 3 ? measure48(; rise_db = parse(Float64, args[2]), out = args[3]) : measure48()) :
    args[1] == "fit" ? (length(args) >= 3 ? fit48(; onsets = args[2], model = args[3], write = false) : fit48()) :
        (println(stderr, "unknown mode $(args[1])"); exit(2))
end

if abspath(PROGRAM_FILE) == @__FILE__
    main48(ARGS)
end
