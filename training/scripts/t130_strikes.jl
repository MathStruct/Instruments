# T-130: how much repeated strikes of one key differ on real pianos
# (docs/backlog/piano/t-130-strike-to-strike-variation.md).
#
#   julia --project=training -t 4 training/scripts/t130_strikes.jl measure  # MAESTRO onsets, per partial → data/t130/strikes.csv
#   julia --project=training -t 4 training/scripts/t130_strikes.jl render NAME [AMOUNT]  # the same MIDI through the engine → data/t130/NAME/ (audio is removed again), NAME.csv
#   julia --project=training -t 4 training/scripts/t130_strikes.jl compare NAME…  # the strikes that recordings and all renders share → training/results/maestro/t130_spread.csv
#   julia --project=training training/scripts/t130_strikes.jl effect CONTROL VARIED  # what the variation itself did to the same strikes
#
#   julia --project=training training/scripts/t130_strikes.jl check CONTROL VARIED  # target and engine by one estimator on the same pairs, four ways
#
#   julia --project=training training/scripts/t130_strikes.jl listen DIR  # blinded pack: trills and repeated notes without and with variation (scripts/listening-test.py DIR)
#
# A render without variation is the control: the spread it shows comes from the measurement (notes
# still ringing, the attack's noise, curvature of the velocity law), not from the strikes. Only what
# the recordings show beyond it is variation. `T130_BIN` selects another renderer,
# `T130_MODEL` another model directory.
#
# Needs `download.jl maestro` and t048's midi/ and partials.csv. The outputs are derived from
# MAESTRO: CC BY-NC-SA 4.0 (ADR-0007), never compiled into the plugin.

include(joinpath(@__DIR__, "t048_velocity.jl"))
using InstrumentsTraining.Piano.StrikeVariation
using InstrumentsTraining: EvalProtocol
using Random: Xoshiro
using TOML: TOML

const OUT130 = joinpath(ROOT, "data", "t130")
const NH130 = 16
const FMAX130 = 9000.0

function strikes130(wav, mid, F, partials)
    notes, pedal = read_smf(mid)
    x, fs = read_wav(wav)
    ends = sounding_until(notes, pedal)
    rows = Tuple{Int,Int,Int,Float64,Float64,Float64,Float64}[]    # key, u, n, f, post, pre, onset
    for i in isolated(notes; before = BEFORE, after = AFTER)
        n = notes[i]
        n.key in KEYS48 || continue
        t = n.on
        (t + PRE48[1] < 0 || (t + POST48[2]) * fs > size(x, 1)) && continue
        others = [j for j in eachindex(notes) if j != i && notes[j].on < t && ends[j] > t + PRE48[1]]
        any(j -> notes[j].key == n.key, others) && continue
        c = partials[n.key]
        hw = hw48(c[1])
        recent = [j for j in others if t - notes[j].on < RECENT]
        free = [all(j -> all(f -> abs(f - cb) > hw + GUARD, partials[notes[j].key]), recent) for cb in c]
        any(free) || continue
        P(win) = sum(band_power(view(x, :, ch), fs, (t .+ win)..., c, hw) for ch in axes(x, 2)) ./ size(x, 2)
        post, pre = P(POST48), P(PRE48)
        for h in eachindex(c)
            free[h] && post[h] > 10pre[h] && push!(rows, (n.key, n.vel, h, c[h], post[h], pre[h], t))
        end
    end
    return rows
end

"Partials per key: t048's, continued as a stiff-string series f_n = n f0 √(1 + B n²)."
function partials130()
    F = read_partials48()
    return Dict(k => begin
        f = F[k]
        m = min(length(f), 6)
        q = m > 1 ? ((f[m] / (m * f[1]))^2) : 1.0
        B = max((q - 1) / (m^2 - q), 0.0)
        f0 = f[1] / sqrt(1 + B)
        g = [n <= length(f) ? f[n] : n * f0 * sqrt(1 + B * n^2) for n in 1:NH130]
        filter(<(FMAX130), g)
    end for k in keys(F)), F
end

function write130(name, res)
    mkpath(OUT130)
    open(joinpath(OUT130, "$name.csv"), "w") do io
        println(io, "piece,key,u,n,f_hz,post,pre,on")
        for (j, r) in enumerate(res), row in r
            println(io, join((j, row...), ","))
        end
    end
    println("$name: $(sum(length, res)) partial levels from $(length(res)) pieces")
end

function measure130()
    partials, F = partials130()
    ps = pieces48()
    res = Vector{Any}(undef, length(ps))
    @threads :dynamic for j in eachindex(ps)
        res[j] = strikes130(ps[j][2], ps[j][3], F, partials)
    end
    write130("strikes", res)
end

"Every piece through the engine with the MAESTRO velocity preset, measured like the recordings."
function render130(name, amount = nothing)
    partials, F = partials130()
    p = TOML.parsefile(joinpath(PRESET48, "maestro-velocity.inpiano"))["params"]
    bin = get(ENV, "T130_BIN", joinpath(ROOT, "target", "release", "instruments-demos"))
    ps = pieces48()
    res = Vector{Any}(undef, length(ps))
    @threads :dynamic for j in eachindex(ps)
        dir = joinpath(OUT130, name, string(j))
        mkpath(dir)
        extra = amount === nothing ? `` : `--strike-variation $amount`
        haskey(ENV, "T130_MODEL") && (extra = `$extra --model $(ENV["T130_MODEL"])`)
        run(pipeline(`$bin measure $(ps[j][3]) $dir --curve $(p["4"]) --hardest $(p["9"]) $extra`; stdout = devnull))
        res[j] = strikes130(joinpath(dir, "render.wav"), ps[j][3], F, partials)
        rm(joinpath(dir, "render.wav"))
    end
    write130(name, res)
end

"The rows of one measurement by (piece, key, partial, onset)."
rows130(name) = Dict((r.piece, r.key, r.n, r.on) => r for r in csv48(joinpath(OUT130, "$name.csv")))

"Soft pedal travel over time per piece, from a render's events; its strikes are left out."
function soft130(name, pieces)
    return Dict(p => begin
        v = [(0.0, 0.0)]
        for l in Iterators.drop(eachline(joinpath(OUT130, name, String(p), "events.csv")), 1)
            s, kind, _, x = split(l, ",")
            kind == "soft" && push!(v, (parse(Int, s) / 48000, parse(Float64, x)))
        end
        v
    end for p in pieces)
end

"Spread with 16 and 84 % bootstrap bounds over keys of a piece."
function boot130(xs; max_du, runs = 200)
    a = strike_spread(strike_pairs(xs; max_du))
    by = Dict{Int,Vector{StrikeLevel}}()
    foreach(x -> push!(get!(by, x.group, StrikeLevel[]), x), xs)
    gs = sort!(collect(keys(by)))
    rng = Xoshiro(130)
    draws = map(1:runs) do _
        ys = StrikeLevel[]
        for (g, s) in enumerate(rand(rng, gs, length(gs))), x in by[s]
            push!(ys, StrikeLevel(g, x.strike + 100_000g, x.partial, x.u, x.level, x.r))
        end
        r = strike_spread(strike_pairs(ys; max_du))
        (r.common_db, r.own_db)
    end
    q(v, p) = (w = sort(filter(isfinite, v)); isempty(w) ? NaN : w[clamp(ceil(Int, p * length(w)), 1, length(w))])
    c, o = first.(draws), last.(draws)
    return a, (q(c, 0.16), q(c, 0.84)), (q(o, 0.16), q(o, 0.84))
end

const BANDS130 = [(60, 9000), (60, 1000), (1000, 2000), (2000, 4000), (4000, 9000)]
const MAX_DU130 = 4

function compare130(names)
    isempty(names) && error("compare needs the name of at least one render")
    tables = Dict(n => rows130(n) for n in ["strikes"; names])
    ks = sort!([k for k in keys(tables["strikes"]) if all(haskey(tables[n], k) for n in names)])
    soft = soft130(first(names), unique(first.(ks)))
    softat(p, t) = (v = soft[p]; v[findlast(x -> x[1] <= t + 1e-3, v)][2])
    filter!(k -> softat(k[1], parse(Float64, k[4])) <= 0.02, ks)
    f = [parse(Float64, tables["strikes"][k].f_hz) for k in ks]
    group, strike = Dict{Any,Int}(), Dict{Any,Int}()
    ids = [(get!(group, k[1:2], length(group) + 1), get!(strike, (k[1], k[2], k[4]), length(strike) + 1)) for k in ks]
    println("$(length(ks)) partial levels of $(length(strike)) strikes, velocities within $MAX_DU130\n")
    println("| band Hz | source | pairs | slope dB/step | common dB | own dB |\n|---|---|---|---|---|---|")
    rows = String[]
    jobs = [(b, n) for b in BANDS130 for n in ["strikes"; names]]
    out = Vector{Any}(undef, length(jobs))
    @threads :dynamic for j in eachindex(jobs)
        ((lo, hi), name) = jobs[j]
        xs = map(findall(x -> lo <= x < hi, f)) do i
            r = tables[name][ks[i]]
            post, pre = parse(Float64, r.post), parse(Float64, r.pre)
            StrikeLevel(ids[i]..., parse(Int, r.n), parse(Int, r.u), 10log10(post - pre), pre / post)
        end
        out[j] = boot130(xs; max_du = MAX_DU130)
    end
    for (((lo, hi), name), (a, c, o)) in zip(jobs, out)
        println("| $(lo)–$(hi) | $name | $(a.n) | $(fmt48(a.slope)) | $(fmt48(a.common_db)) ($(fmt48(c[1]))–$(fmt48(c[2]))) | ",
            "$(fmt48(a.own_db)) ($(fmt48(o[1]))–$(fmt48(o[2]))) |")
        push!(rows, join((name, lo, hi, a.n, fmt48(a.slope; d = 4), fmt48(a.common_db; d = 3), fmt48.(c; d = 3)...,
            fmt48(a.own_db; d = 3), fmt48.(o; d = 3)..., fmt48(a.interference; d = 1)), ","))
    end
    open(joinpath(RES48, "t130_spread.csv"), "w") do io
        println(io, "source,f_lo_hz,f_hi_hz,pairs,slope_db_per_step,common_db,common_p16,common_p84,own_db,own_p16,own_p84,interference_db2")
        foreach(l -> println(io, l), rows)
    end
end

"""
What the variation alone changed: the same partial of the same strike in two renders, so that nothing
but the draws differs. Both renders are peak-normalised; each piece's constant gain (its median
difference) is taken out first, or it would count as strike variation. Only strikes the recordings
have too: the set matters (all strikes of the renders, with more treble, give 1.5 times the common part).
"""
function effect130(control, varied)
    A, B, C = rows130("strikes"), rows130(control), rows130(varied)
    db(r) = 10log10(parse(Float64, r.post) - parse(Float64, r.pre))
    ks = filter(k -> haskey(A, k) && haskey(C, k) && parse(Float64, B[k].pre) < 0.02parse(Float64, B[k].post), collect(keys(B)))
    soft = soft130(control, unique(first.(ks)))
    softat(p, t) = (v = soft[p]; v[findlast(x -> x[1] <= t + 1e-3, v)][2])
    filter!(k -> softat(k[1], parse(Float64, k[4])) <= 0.02, ks)
    pieces, strikes = Dict{Any,Vector{Float64}}(), Dict{Any,Vector{Tuple{Float64,Float64}}}()
    foreach(k -> push!(get!(pieces, k[1], Float64[]), db(C[k]) - db(B[k])), ks)
    gain = Dict(p => sort(v)[(end + 1) ÷ 2] for (p, v) in pieces)
    foreach(k -> push!(get!(strikes, (k[1], k[2], k[4]), Tuple{Float64,Float64}[]),
        (parse(Float64, B[k].f_hz), db(C[k]) - db(B[k]) - gain[k[1]])), ks)
    println("| band Hz | strikes | common dB | own dB |\n|---|---|---|---|")
    for (lo, hi) in BANDS130
        ds = [[d for (f, d) in v if lo <= f < hi] for v in values(strikes)]
        filter!(d -> length(d) > 1, ds)
        pairs = sum(d -> length(d) * (length(d) - 1), ds)
        common2 = sum(d -> sum(d)^2 - sum(abs2, d), ds) / pairs
        total2 = sum(d -> sum(abs2, d), ds) / sum(length, ds)
        println("| $(lo)–$(hi) | $(length(ds)) | $(fmt48(sqrt(max(common2, 0)))) | $(fmt48(sqrt(max(total2 - common2, 0)))) |")
    end
end

"""
Target and engine by one estimator on one set of pairs: the recordings' spread beyond the control's,
and the spread of what the variation itself changed (the same strike in two renders, so that the
measurement's own error cancels). With pairs of equal velocity only (no slope to take out), with the
slope of each partial taken out on its own, and with partials that nothing else rings under.
"""
function check130(control, varied)
    A, B, C = rows130("strikes"), rows130(control), rows130(varied)
    ks = sort!([k for k in keys(A) if haskey(B, k) && haskey(C, k)])
    soft = soft130(control, unique(first.(ks)))
    softat(p, t) = (v = soft[p]; v[findlast(x -> x[1] <= t + 1e-3, v)][2])
    filter!(k -> softat(k[1], parse(Float64, k[4])) <= 0.02, ks)
    group, strike = Dict{Any,Int}(), Dict{Any,Int}()
    ids = [(get!(group, k[1:2], length(group) + 1), get!(strike, (k[1], k[2], k[4]), length(strike) + 1)) for k in ks]
    lev(r) = 10log10(parse(Float64, r.post) - parse(Float64, r.pre))
    ratio(r) = parse(Float64, r.pre) / parse(Float64, r.post)
    part, u = [parse(Int, A[k].n) for k in ks], [parse(Float64, A[k].u) for k in ks]
    a, b, c = [lev.(getindex.(Ref(T), ks)) for T in (A, B, C)]
    ra, rb = ratio.(getindex.(Ref(A), ks)), ratio.(getindex.(Ref(B), ks))
    "Each partial's own slope over velocity within its keys, taken out of `y`."
    function flat(y)
        out = copy(y)
        for h in unique(part)
            i = findall(==(h), part)
            num = den = 0.0
            for g in unique(first.(ids[i]))
                j = filter(q -> ids[q][1] == g, i)
                du, dy = u[j] .- sum(u[j]) / length(j), y[j] .- sum(y[j]) / length(j)
                near = abs.(du) .<= 8
                num += sum(du[near] .* dy[near]); den += sum(du[near] .^ 2)
            end
            den > 0 && (out[i] .-= num / den .* u[i])
        end
        return out
    end
    println("| pairs | n | target common | target own | engine common | engine own |\n|---|---|---|---|---|---|")
    for (name, du, keep, f) in (("as fitted: within $MAX_DU130 steps", MAX_DU130, trues(length(ks)), identity),
                                ("each partial's own slope", MAX_DU130, trues(length(ks)), flat),
                                ("equal velocity", 0, trues(length(ks)), identity),
                                ("nothing ringing under it (below -17 dB)", MAX_DU130, max.(ra, rb) .< 0.02, identity),
                                ("the same, equal velocity", 0, max.(ra, rb) .< 0.02, identity))
        i = findall(keep)
        made(y, r) = [StrikeLevel(ids[q]..., part[q], u[q], y[q], r[q]) for q in i]
        rng = Xoshiro(130)
        spread(y, r, pick) = begin
            xs = made(y, r)
            pick === nothing || (xs = [StrikeLevel(m, x.strike + 100_000m, x.partial, x.u, x.level, x.r)
                                       for (m, g) in enumerate(pick) for x in xs if x.group == g])
            s = strike_spread(strike_pairs(xs; max_du = du))
            (s.common_db^2, s.own_db^2, s.n)
        end
        function both(pick)
            x, y, z = spread(f(a), ra, pick), spread(f(b), rb, pick), spread(f(c .- b), zero(rb), pick)
            s(v) = sign(v) * sqrt(abs(v))
            return (s(x[1] - y[1]), s(x[2] - y[2]), s(z[1]), s(z[2])), x[3]
        end
        (v, n) = both(nothing)
        gs = unique(first.(ids[i]))
        draws = [first(both(rand(rng, gs, length(gs)))) for _ in 1:60]
        q(j, p) = (w = sort(getindex.(draws, j)); w[clamp(ceil(Int, p * length(w)), 1, length(w))])
        println("| $name | $n | ", join(["$(fmt48(v[j])) ($(fmt48(q(j, 0.16)))–$(fmt48(q(j, 0.84))))" for j in 1:4], " | "), " |")
    end
end

"Even trills and repeated notes in four registers at one velocity: what a sequencer plays."
function phrases130()
    out = Tuple{String,Vector{Note}}[]
    for (register, key) in (("bass", 40), ("tenor", 55), ("middle", 67), ("treble", 84))
        step = 0.11
        push!(out, ("$register trill", [Note(0.2 + i * step, 0.2 + (i + 0.9) * step, key + 2 * (i % 2), 70) for i in 0:31]))
        push!(out, ("$register repeated", [Note(0.2 + 0.25i, 0.2 + 0.25i + 0.2, key, 60) for i in 0:13]))
    end
    return out
end

function listen130(dir)
    p = TOML.parsefile(joinpath(PRESET48, "maestro-velocity.inpiano"))["params"]
    bin = get(ENV, "T130_BIN", joinpath(ROOT, "target", "release", "instruments-demos"))
    systems = ["reference" => 0, "variation-100" => 1, "variation-200" => 2]
    clips = map(phrases130()) do (name, notes)
        mktempdir() do tmp
            mid = joinpath(tmp, "phrase.mid")
            write_smf(mid, notes, Tuple{Float64,Bool}[])
            audio = Dict(system => begin
                run(pipeline(`$bin measure $mid $(joinpath(tmp, system)) --strike-variation $amount`; stdout = devnull))
                first(read_wav(joinpath(tmp, system, "render.wav")))
            end for (system, amount) in systems)
            # equal energy, then one common gain, so that neither loudness nor clipping gives it away
            for x in values(audio)
                x ./= sqrt(sum(abs2, x) / length(x))
            end
            top = maximum(maximum(abs, x) for x in values(audio))
            foreach(x -> x .*= 0.8 / top, values(audio))
            (name, audio)
        end
    end
    abx = [(; register = n, model = "variation-100", audio = a) for (n, a) in clips]
    mushra = [(; dataset = n, audio = a) for (n, a) in clips]
    EvalProtocol.build_blind_pack(dir, first.(systems); run_id = "t130", abx_trials = abx, mushra_trials = mushra, seed = 130)
    println("$(length(abx)) ABX and $(length(mushra)) rating items in $dir")
end

if abspath(PROGRAM_FILE) == @__FILE__
    cmd = get(ARGS, 1, "")
    cmd == "measure" ? measure130() :
    cmd == "render" ? render130(ARGS[2:end]...) :
    cmd == "effect" ? effect130(ARGS[2:3]...) :
    cmd == "check" ? check130(ARGS[2:3]...) :
    cmd == "listen" ? listen130(ARGS[2]) :
    cmd == "compare" ? compare130(ARGS[2:end]) : error("use: measure | render NAME [AMOUNT] | compare NAME… | effect CONTROL VARIED | check CONTROL VARIED | listen DIR")
end
