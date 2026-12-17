# T-108: the attack's noise without the strings' misfit — T-063's band powers refitted from what
# the frames resolve between the partials; docs/backlog/piano/t-108-bass-strings-noise.md.
#
#   julia --project=training -t 8 training/scripts/t108_attack_noise.jl fit     # the table
#   julia --project=training -t 8 training/scripts/t108_attack_noise.jl check   # against the recordings: T-063's measure and the level between the partials
#
# Needs T-012's residuals (`t012_soundboard.jl residual`, data/t012/) and the Salamander samples.
# Output: training/results/salamander/t108_attack/ (the table, CC BY 4.0), t108_levels.csv.

include(joinpath(@__DIR__, "t063_attack.jl"))

using InstrumentsTraining.Piano.Attack: blackman_harris, RING_RATES, RING_DELAYS, RING_ENERGY, fit_ring, ring_shape, ring_targets, decay_power
using InstrumentsTraining.Piano.ReferencePiano: f0_of, B_of, mode_freq, partial_freq

const SHAPE_KEYS = 5          # the shape below the resolved keys: from this many lowest resolved ones

"The frequencies of a sample's lines: its fitted partials with their partners, and the curves' partials where none was fitted."
function line_freqs(q, c, C)
    f = Float64[]
    for p in q.info[c].fits
        push!(f, p.f, p.f + p.beat)
    end
    fitted = copy(f); f0 = f0_of(C, q.key)
    for n in 1:10_000
        g = partial_freq(C, q.key, n)
        g < 0.45q.fs || break
        minimum(x -> abs(x - g), fitted) > f0 / 4 && push!(f, g)
    end
    return f
end

level(θ, b) = 10log10(sum(θ[b, :] .* RING_ENERGY))          # dB of the band's energy over time, as played

function ring_fits(qs, C)
    K = ring_targets([band_filter(fc, qs[1].fs) for fc in CENTRES], CENTRES, qs[1].fs)
    jobs = [(q, c) for q in qs for c in 1:2]
    run(shape) = begin
        out = Vector{Any}(undef, length(jobs))
        Threads.@threads :greedy for j in eachindex(jobs)
            q, c = jobs[j]
            out[j] = fit_ring(q.r[:, c], q.fs, q.on, CENTRES, line_freqs(q, c, C), K; shape = shape === nothing ? nothing : shape[c],
                              contact = contact_law(q.key, layer_vel(q.vel)))
        end
        out
    end
    free = run(nothing)
    # per mic and band: the shape the lowest keys share whose partials the short frames keep apart
    shape = map(1:2) do c
        S = fill(NaN, length(CENTRES), length(RING_RATES))
        for b in eachindex(CENTRES)
            ks = sort(unique(q.key for ((q, d), r) in zip(jobs, free) if d == c && r.short[b]))
            low = ks[1:min(SHAPE_KEYS, end)]
            isempty(low) && continue
            S[b, :] .= ring_shape([r for ((q, d), r) in zip(jobs, free) if d == c && r.short[b] && q.key in low])[b, :]
        end
        S
    end
    return jobs, free, run(shape), shape
end

const OUTLIER_DB = 10.0       # a band's level this far from its neighbours' median is set to it
const TRUSTED_HZ = 1000.0     # from here on the short frames give one note's band hundreds of independent values
const LOST_DB = 25.0          # a long-frame level this far below the resolved keys' is not a measurement
const ATTACK_DIR108 = joinpath(T006, "t108_attack")

"""
The decays [V, K', C][bands, rates]: each sample's fit, its bands checked against the same layer's
four nearest keys: a note has few independent bins in a narrow band, so a
single fit may put a band's energy into the next one or leave it out. A level more than
`OUTLIER_DB` from their median, and a band no frame resolved, take the median level and the
neighbours' shape; from `TRUSTED_HZ` on, where the short frames resolve the band, the fit stands
(the top keys' knock does differ from key to key). Long frames see little of the ring: where the strings' leftovers hide it, the
fit gives all to them and the ring's level falls to nothing. So a long-frame level more than
`LOST_DB` below the median of the `SHAPE_KEYS` lowest keys the short frames resolve counts as not
resolved (the same board; those keys' own silence, above 4 kHz, stays).
"""
function checked_decays(jobs, fin, skeys)
    raw = Dict((q.vel, q.key, c) => (; θ = copy(r.θ), r.short) for ((q, c), r) in zip(jobs, fin))
    nlost = 0
    for v in LAYERS, c in 1:2, b in eachindex(CENTRES)
        ks = [k for k in skeys if haskey(raw, (v, k, c))]
        ref = [level(raw[(v, k, c)].θ, b) for k in ks if raw[(v, k, c)].short[b]]
        isempty(ref) && continue
        lim = med(ref[1:min(SHAPE_KEYS, end)]) - LOST_DB
        for k in ks
            r = raw[(v, k, c)]
            r.short[b] || isnan(r.θ[b, 1]) || level(r.θ, b) >= lim || (r.θ[b, :] .= NaN; nlost += 1)
        end
    end
    out = Dict{Tuple{Int,Int,Int},Matrix{Float64}}()
    nset = 0
    for ((v, k, c), r) in raw
        θ = copy(r.θ)
        j = findfirst(==(k), skeys)
        near = sort([i for i in eachindex(skeys) if i != j && haskey(raw, (v, skeys[i], c))]; by = i -> abs(i - j))
        for b in axes(θ, 1)
            good = [raw[(v, skeys[i], c)] for i in near if !any(isnan, raw[(v, skeys[i], c)].θ[b, :])]
            good = good[1:min(4, end)]
            isempty(good) && (any(isnan, θ[b, :]) && error("no fit for $(CENTRES[b]) Hz near key $k"); continue)
            m = med(level(n.θ, b) for n in good)
            r.short[b] && CENTRES[b] >= TRUSTED_HZ && continue
            !any(isnan, θ[b, :]) && abs(level(θ, b) - m) <= OUTLIER_DB && continue
            near_m = [n for n in good if abs(level(n.θ, b) - m) <= OUTLIER_DB]       # no shape from a fit that is itself off
            isempty(near_m) && (near_m = good)
            s = sum(n.θ[b, :] ./ sum(n.θ[b, :] .* RING_ENERGY) for n in near_m) ./ length(near_m)
            θ[b, :] .= s .* exp10(m / 10)
            nset += 1
        end
        out[(v, k, c)] = θ
    end
    @printf("%d of %d bands set to their neighbours' level (%d hidden by the strings)\n", nset, length(raw) * length(CENTRES), nlost)
    return out
end

function fit108()
    C = curves()
    qs = load_all()
    t = @elapsed ((jobs, _, fin, _) = ring_fits(qs, C))
    skeys = sort(unique(q.key for q in qs))
    θs = checked_decays(jobs, fin, skeys)
    @printf("fit: %d samples in %.0f s\n", length(qs), t)
    fits = Dict((k, v) => permutedims(cat((10log10.(max.(decay_power(θs[(v, k, c)], RING_RATES, ATTACK_STEP, ATTACK_POINTS; delays = RING_DELAYS), 1e-20))
                                           for c in 1:2)...; dims = 3), (3, 1, 2)) for (k, v) in unique((q.key, q.vel) for q in qs))
    P = table_from(fits, skeys)
    rm(ATTACK_DIR108; recursive = true, force = true)
    write_model(ATTACK_DIR108; tensors = Dict("attack.keys" => UInt8.(skeys), "attack.band_hz" => Float32.(CENTRES),
                                             "attack.power_db" => Float16.(max.(P, -200.0))),
                manifest = Dict("architecture" => "t108-attack", "step_s" => ATTACK_STEP, "layers" => LAYERS,
                                "license" => "CC-BY-4.0",
                                "sources" => [Dict("name" => "Salamander Grand Piano V3", "author" => "Alexander Holm",
                                                   "license" => "CC-BY-3.0", "url" => "https://sfzinstruments.github.io/pianos/salamander")],
                                "description" => "T-108: band powers (dB re unit-power noise) of the attack, from between the partials only, [V, K', C, B, T]"))
    for f in ("LICENSE", "ATTRIBUTION.md")
        isfile(joinpath(ATTACK_DIR, f)) && cp(joinpath(ATTACK_DIR, f), joinpath(ATTACK_DIR108, f); force = true)
    end
    open(joinpath(T006, "t108_levels.csv"), "w") do io
        println(io, "key,velocity,channel,band_hz,short_frames,fit_db,table_db")
        for ((q, c), r) in sort(collect(zip(jobs, fin)); by = x -> (x[1][1].key, x[1][1].vel, x[1][2])), b in eachindex(CENTRES)
            @printf(io, "%d,%d,%d,%.1f,%d,%.2f,%.2f\n", q.key, q.vel, c, CENTRES[b], r.short[b], level(r.θ, b), level(θs[(q.vel, q.key, c)], b))
        end
    end
    println("wrote ", ATTACK_DIR108)
end

"""
What the noise must match: the level between the partials, recording against model, without any
noise, with T-063's and with T-108's table, in the shortest frames that see there, centred up to
0.5 s after the strike (long frames reach beyond). T-063's measure (`check`) compares whole bands, so it
rewards noise that stands in for a partial's misfit. Also the whole note's level in the first 100 ms.
"""
function between()
    T, _ = build_tables(); C = curves(); ton = onsets38()
    old = read_model(ATTACK_DIR); new = read_model(ATTACK_DIR108)
    tables = map((nothing, old, new)) do m
        m === nothing && return T
        with_attack(T, AttackTable(Int.(m.tensors["attack.keys"]), Float64.(m.tensors["attack.band_hz"]), m.manifest["step_s"],
                                   Float64.(m.tensors["attack.power_db"])))
    end
    qs = load_all(); res = Vector{Any}(undef, length(qs))
    frames = ((win = 2048, hop = 480), (win = 8192, hop = 960), (win = 16384, hop = 960), (win = 32768, hop = 960))
    Threads.@threads :greedy for j in eachindex(qs)
        q = qs[j]; fs = q.fs; N = size(q.rec, 1)
        ev = [Event(round(Int, ton[(q.note, q.vel)] * fs), ON, q.key, layer_vel(q.vel))]
        ys = [render_events(t, ev, N) for t in tables]
        out = Any[]
        for c in 1:2
            lines = line_freqs(q, c, C)
            gaps(x) = map(frames) do f
                long = f.win > 2048; start = long ? f.win ÷ 2 : 0
                w = long ? blackman_harris(f.win) : [0.5 - 0.5cospi(2i / f.win) for i in 0:f.win-1]
                n = (round(Int, 0.5fs) - start) ÷ f.hop
                gap_band_envelopes(x, fs, q.on + start, n, CENTRES, lines; f.hop, f.win, w, halfwidth = (long ? 4 : 2) * fs / f.win)
            end
            R = gaps(q.rec[:, c]); Ms = [gaps(y[:, c]) for y in ys]
            lev(x) = 10log10(sum(abs2, x[q.on:q.on+round(Int, 0.1fs)]))
            for b in eachindex(CENTRES)
                i = findfirst(E -> isfinite(E[b, 1]), R)                       # the shortest frames that see between them
                i === nothing && continue
                e = [10log10(sum(M[i][b, :]) / sum(R[i][b, :])) for M in Ms]
                push!(out, (; c, band = CENTRES[b], e))
            end
            push!(out, (; c, band = 0.0, e = [lev(y[:, c]) - lev(q.rec[:, c]) for y in ys]))
        end
        res[j] = (; q.note, q.vel, q.key, out)
    end
    open(joinpath(T006, "t108_between.csv"), "w") do io
        println(io, "note,key,velocity,channel,band_hz,none_db,t063_db,t108_db")
        for r in res, o in r.out
            @printf(io, "%s,%d,%d,%d,%.1f,%.2f,%.2f,%.2f\n", r.note, r.key, r.vel, o.c, o.band, o.e...)
        end
    end
    println("\n### Level between the partials, model less recording, 0–0.5 s (dB): median (median of |error|); none / T-063 / T-108\n")
    spans = ((0.5, 90.0), (90.0, 400.0), (400.0, 1100.0), (1100.0, 2200.0), (2200.0, 5200.0), (5200.0, 13000.0), (-1.0, 0.5))
    println("| keys | 31–80 Hz | 100–315 Hz | 400 Hz–1 kHz | 1.3–2 kHz | 2.5–5 kHz | 6.3–12.7 kHz | whole note, 0.1 s |\n| --- | --- | --- | --- | --- | --- | --- | --- |")
    for (k1, k2) in ((21, 27), (30, 36), (39, 54), (57, 78), (79, 96), (97, 108))
        print("| $(k1)–$(k2) |")
        for (lo, hi) in spans
            es = [o.e for r in res if k1 <= r.key <= k2 for o in r.out if lo <= o.band < hi]
            print(" ", isempty(es) ? "–" : join((@sprintf("%+.0f (%.0f)", med(e[i] for e in es), med(abs(e[i]) for e in es)) for i in 1:3), " / "), " |")
        end
        println()
    end
end

if abspath(PROGRAM_FILE) == @__FILE__
    mode = isempty(ARGS) ? "fit" : ARGS[1]
    mode == "fit" ? fit108() : mode == "check" ? (check(; csv = "t108_check.csv"); between()) : mode == "between" ? between() : error("unknown mode $mode (fit, check, between)")
end
