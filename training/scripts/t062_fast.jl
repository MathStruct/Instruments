# T-062: a fast fourth component for partials 1–2 (P-007), decided with T-012 (maintainer,
# 2026-12-07); docs/backlog/piano/t-062-fast-fourth-component.md.
#
#   julia --project=training -t 4 training/scripts/t062_fast.jl fit     # free fit, smoothed rate, refit (~10 min)
#   julia --project=training -t 4 training/scripts/t062_fast.jl check   # partials 1–2 against the recordings, old and new tables
#
# Needs the Salamander samples and the committed results (t038_partials.csv, curves). Output:
# training/results/salamander/t062_fast_free.csv (step 1), t062_fast.toml (step 2: the rate per
# key), t062_fast.csv (step 3: the amplitudes the tables take), t062_check.csv (CC BY 4.0).

include(joinpath(@__DIR__, "t012_soundboard.jl"))

using InstrumentsTraining.Piano.ReferencePiano: FAST_PARTIALS

const T062_SECONDS = 6.0       # fitted from the strike on, at most this long …
const FADE_S = 1.5             # … and never into the samples' fade-out
const MIN_GAIN_DB = 1.0        # a free fit counts for the curve if the fast component lowers the band's residual this much
const HALFWIDTH_MAX = 40.0    # Hz: a partial's band (±), wide enough for a component decaying at σf_max, narrow enough to be quick in the treble
const MAXDF_CENTS = 1.0        # the frequency's freedom around D3′'s fit: 1 cent, at least MAXDF_MIN Hz (more lets
const MAXDF_MIN = 0.3          # a treble partial wander onto its neighbours' energy in the band)
const MAX_RESID_DB = -10.0     # a fit is used only where it describes its band (residual at most this)
const FREE_CSV = joinpath(T006, "t062_fast_free.csv")

"Per sample `(note, vel)`: per `(n, c)` the row of `t038_partials.csv`."
function rows38()
    d = Dict{Tuple{String,Int},Dict{Tuple{Int,Int},Any}}()
    for r in read_csv(PARTIALS38)
        n = parse(Int, r["n"]); n <= FAST_PARTIALS || continue
        get!(d, (r["note"], parse(Int, r["velocity"])), Dict{Tuple{Int,Int},Any}())[(n, parse(Int, r["channel"]))] = r
    end
    return d
end

"""
D3′'s own fit of each partial (`data/t012/cache`, T-012 step 2) where there is one: per
channel a list of `(f, beat)`; its frequency is the partial's own, closer than T-037's curve.
"""
function d3_starts(note, vel)
    path = joinpath(OUT12, "cache", "$(note)v$(vel).csv")
    isfile(path) || return nothing
    out = [Tuple{Float64,Float64}[], Tuple{Float64,Float64}[]]
    for l in readlines(path)[2:end]
        v = split(l, ",")
        push!(out[parse(Int, v[1])], (parse(Float64, v[2]), parse(Float64, v[3])))
    end
    return out
end

"The start of partial `n` in channel `c`: D3′'s fit within 20 cents of T-037's, else T-037's."
function start_of(r, d3, c)
    f, b = num(r, "f_hz"), num(r, "beat_hz")
    d3 === nothing && return f, b
    j = argmin([abs(log2(q[1] / f)) for q in d3[c]])
    return abs(1200log2(d3[c][j][1] / f)) < 20 ? d3[c][j] : (f, b)
end

"The recording of one sample from T-037's window start, cut before its fade; the strike as a fractional index."
function sample_window(note, vel, ton)
    x, fs = read_wav(joinpath(SAMPLES, "$(note)v$(vel).wav"))
    ons = [find_onset(view(x, :, c), fs) for c in 1:2]
    s0 = max(1, minimum(ons) - round(Int, PRE * fs))
    t0 = ton * fs + 1
    N = min(ceil(Int, t0) + round(Int, T062_SECONDS * fs), size(x, 1) - s0 + 1 - round(Int, FADE_S * fs))
    return Float64.(x[s0:s0+N-1, :]), Float64(fs), t0
end

"The fits of partials 1–2 of every sample, both mics; `σf(k, n)` holds the fast rate (step 3), `nothing` frees it (step 1)."
function fit_all(T, C; σf = nothing)
    ton = onsets38(); rows = rows38()
    cases = sort([q for q in keys(rows) if !(q in EXCLUDED)]; by = q -> (note_midi(q[1]), q[2]))
    out = Vector{Any}(undef, length(cases))
    Threads.@threads :greedy for j in eachindex(cases)
        note, vel = cases[j]
        k = note_midi(note)
        x, fs, t0 = sample_window(note, vel, ton[(note, vel)])
        L = contact_s(T, k, layer_vel(vel)) * fs
        fits = Any[]
        d3 = d3_starts(note, vel)
        for n in 1:FAST_PARTIALS, c in 1:2
            r = rows[(note, vel)][(n, c)]
            σp, σs = rates(C, k, n)
            f, _ = start_of(r, d3, c)
            b = num(r, "beat_hz")        # held: the tables render T-038's beat, and the pair's amplitudes are only right for it
            hw = min(f0_of(C, k) / 2, HALFWIDTH_MAX)
            q = fast_refit(view(x, :, c), fs, t0, L, f, b, σp, σs; halfwidth = hw,
                           maxdf = min(max(MAXDF_MIN, f * (exp2(MAXDF_CENTS / 1200) - 1)), hw / 2),
                           beat_free = false, σf = σf === nothing ? nothing : σf(k, n))
            push!(fits, (; n, c, σp, σs, q...))
        end
        out[j] = (; note, vel, key = k, fits)
    end
    return out
end

"""
Whether the four components of partial `n` of sample `s` are a candidate for the tables: at
both mics the fit describes its band (residual at most `MAX_RESID_DB`), and over the two the fast
component lowers it by at least `MIN_GAIN_DB` (mean). [`select!`](@ref) then keeps a key's
candidates only where the tables reproduce the recordings better with them.
"""
function accepted(s, n)
    qs = [q for q in s.fits if q.n == n]
    g = sum(q.resid3_db - q.resid_db for q in qs) / length(qs)
    return all(q.resid_db <= MAX_RESID_DB for q in qs) && g >= MIN_GAIN_DB
end

function write_fits(path, res)
    open(path, "w") do io
        println(io, "note,velocity,channel,n,f_hz,beat_hz,sigma_p,sigma_s,sigma_f,a_p_db,phi_p,a_s_db,phi_s,a_b_db,phi_b,a_f_db,phi_f,resid_db,resid3_db,use")
        for s in res, q in s.fits
            amp = join((@sprintf("%.4f,%.5f", 20log10(abs(a) + 1e-300), angle(a)) for a in q.a), ",")
            @printf(io, "%s,%d,%d,%d,%.5f,%.5f,%.5f,%.5f,%.5f,%s,%.3f,%.3f,%d\n", s.note, s.vel, q.c, q.n, q.f, q.beat, q.σp, q.σs, q.σf, amp,
                    q.resid_db, q.resid3_db, accepted(s, q.n))
        end
    end
end

"""
Step 2: the fast rate per partial over the keys. Per sampled key the median of log σf over the
layers whose free fit is [`accepted`](@ref); a key without one takes its
neighbours'; then a 3-key running median and a (1, 2, 1) smoothing over the sampled keys.
"""
function smooth_rates(res)
    skeys = sort(unique(s.key for s in res))
    out = Dict{String,Any}()
    for n in 1:FAST_PARTIALS
        per = map(skeys) do k
            v = [log(q.σf) for s in res if s.key == k && accepted(s, n) for q in s.fits if q.n == n]
            isempty(v) ? NaN : med(v)
        end
        good = findall(!isnan, per)
        y = [isnan(per[i]) ? per[good[argmin(abs.(good .- i))]] : per[i] for i in eachindex(per)]
        m = [med(y[max(1, i - 1):min(end, i + 1)]) for i in eachindex(y)]
        s = [(m[max(1, i - 1)] + 2m[i] + m[min(end, i + 1)]) / 4 for i in eachindex(m)]
        out["partial_$n"] = Dict("knots" => skeys, "log_sigma" => round.(s; digits = 4),
                                 "keys_with_fast" => [count(s_ -> s_.key == k && accepted(s_, n), res) for k in skeys])
    end
    out["min_gain_db"] = MIN_GAIN_DB
    out["max_resid_db"] = MAX_RESID_DB
    return out
end

function fit()
    T, _ = build_tables(; fast = false)
    C = curves()
    t = @elapsed res = fit_all(T, C)
    @printf("step 1 (free): %d samples in %.0f s\n", length(res), t)
    write_fits(FREE_CSV, res)
    law = smooth_rates(res)
    open(FAST_TOML, "w") do io
        println(io, "# T-062 step 2: log fast rate σf (1/s) of partials 1–2 at the sampled keys (t062_fast.jl fit)")
        TOML.print(io, law)
    end
    fr = fast_law(law)
    t = @elapsed res2 = fit_all(T, C; σf = fr)
    @printf("step 3 (held): %d samples in %.0f s\n", length(res2), t)
    write_fits(FAST_CSV, res2)
    println("\n### Fast rate and the band's residual (partials 1–2, medians over layers and mics)\n")
    println("| key | σf₁ (1/s) | gain₁ free / held (dB) | σf₂ | gain₂ free / held | prompt σ₁ | used₁ / used₂ |")
    println("| --- | --- | --- | --- | --- | --- | --- |")
    for k in sort(unique(s.key for s in res))
        g(rs, n) = med(q.resid3_db - q.resid_db for s in rs if s.key == k for q in s.fits if q.n == n)
        u(n) = count(s -> s.key == k && accepted(s, n), res2)
        @printf("| %s | %.1f | %.1f / %.1f | %.1f | %.1f / %.1f | %.2f | %d / %d |\n", midi_name(k), fr(k, 1), g(res, 1), g(res2, 1),
                fr(k, 2), g(res, 2), g(res2, 2), rates(C, k, 1)[1], u(1), u(2))
    end
    select!()
    println("\nwrote $(FREE_CSV), $(FAST_TOML), $(FAST_CSV)")
end

# ---------------------------------------------------------------------------------------
# check: partials 1–2 against the recordings, the tables without and with the fast component

"Envelope error (dB) of partials 1–2 per span: the model's band envelope against the recording's."
function partial_errors(x, y, fs, on, f0, spans)
    out = Float64[]
    for n in 1:FAST_PARTIALS
        er = partial_envelopes(x, fs, on, [n * f0], f0; stop = length(x))
        em = partial_envelopes(y, fs, on, [n * f0], f0; stop = length(y))
        for (a, b) in spans
            sel = findall(t -> a <= t < b, er.t)
            ref = maximum(er.amp[:, 1])
            d = [20log10(max(em.amp[i, 1], 1e-3ref) / max(er.amp[i, 1], 1e-3ref)) for i in sel]
            push!(out, sqrt(sum(abs2, d) / length(d)))
        end
    end
    return out
end

const CHECK_SPANS = ((0.0, 0.5), (0.5, 3.0))

"Per sample the envelope errors of partials 1–2 (`CHECK_SPANS`, mean over mics) with the tables `T3` and `T4`."
function check_errors(T3, T4)
    ton = onsets38()
    cases = sort([q for q in keys(ton) if !(q in EXCLUDED)]; by = q -> (note_midi(q[1]), q[2]))
    rows = Vector{Any}(undef, length(cases))
    Threads.@threads :greedy for j in eachindex(cases)
        note, vel = cases[j]
        k = note_midi(note)
        x, fs, t0 = sample_window(note, vel, ton[(note, vel)])
        n = size(x, 1)
        start = ceil(Int, t0)
        ev = [Event(start - 1, ON, k, layer_vel(vel))]
        y3 = render_events(T3, ev, n); y4 = render_events(T4, ev, n)
        f0 = T3.freq[k-FIRST_KEY+1, 2, 1]
        e3 = sum(partial_errors(x[:, c], y3[:, c], fs, start, f0, CHECK_SPANS) for c in 1:2) ./ 2
        e4 = sum(partial_errors(x[:, c], y4[:, c], fs, start, f0, CHECK_SPANS) for c in 1:2) ./ 2
        rows[j] = (; note, vel, key = k, e3, e4)
    end
    return rows
end

"""
Step 4: per sampled key and partial, the candidates ([`accepted`](@ref)) stay in `t062_fast.csv`
(`use`) only where the tables with them lower the key's envelope error (early plus late, mean
over its layers) against the tables without. The tables factor a key's layers with one set of
phases (the reference layer's), so four components fitted well per sample can still render
worse when the layers split the energy between prompt and fast differently (D#2). In-sample, as
the check: the tables at a sampled key are built from its own samples.
"""
function select!()
    rows = check_errors(first(build_tables(; fast = false)), first(build_tables()))
    drop = Set{Tuple{String,Int}}()
    for k in unique(r.key for r in rows), n in 1:FAST_PARTIALS
        rs = filter(r -> r.key == k, rows)
        old = sum(r.e3[2n-1] + r.e3[2n] for r in rs); new = sum(r.e4[2n-1] + r.e4[2n] for r in rs)
        new < old || push!(drop, (rs[1].note, n))
    end
    lines = readlines(FAST_CSV)
    head = split(lines[1], ","); iu = findfirst(==("use"), head); i_n = findfirst(==("n"), head)
    kept = 0
    open(FAST_CSV, "w") do io
        println(io, lines[1])
        for l in lines[2:end]
            v = split(l, ",")
            (String(v[1]), parse(Int, v[i_n])) in drop && (v[iu] = "0")
            kept += v[iu] == "1"
            println(io, join(v, ","))
        end
    end
    @printf("step 4 (select): %d key-partials dropped, %d rows (sample, mic, partial) use the fast fit\n", length(drop), kept)
end

function check()
    T3, _ = build_tables(; fast = false)
    T4, _ = build_tables()
    rows = check_errors(T3, T4)
    open(joinpath(T006, "t062_check.csv"), "w") do io
        println(io, "note,velocity,p1_early_old,p1_late_old,p2_early_old,p2_late_old,p1_early_new,p1_late_new,p2_early_new,p2_late_new")
        for r in rows
            @printf(io, "%s,%d,%s,%s\n", r.note, r.vel, join((@sprintf("%.2f", v) for v in r.e3), ","),
                    join((@sprintf("%.2f", v) for v in r.e4), ","))
        end
    end
    println("\n### Envelope error of partials 1–2 (RMS dB, mean over mics, median over layers): old → new\n")
    println("| key | p1 0–0.5 s | p1 0.5–3 s | p2 0–0.5 s | p2 0.5–3 s |")
    println("| --- | --- | --- | --- | --- |")
    for k in sort(unique(r.key for r in rows))
        rs = filter(r -> r.key == k, rows)
        @printf("| %s | %s |\n", midi_name(k), join((@sprintf("%.1f → %.1f", med(r.e3[i] for r in rs), med(r.e4[i] for r in rs)) for i in 1:4), " | "))
    end
    @printf("| all | %s |\n", join((@sprintf("%.1f → %.1f", med(r.e3[i] for r in rows), med(r.e4[i] for r in rows)) for i in 1:4), " | "))
end

midi_name(k) = ("C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B")[mod(k, 12)+1] * string(k ÷ 12 - 1)

function main62(args)
    mode = isempty(args) ? "fit" : args[1]
    mode == "fit" ? fit() : mode == "check" ? check() : error("unknown mode $mode (fit, check)")
end

if abspath(PROGRAM_FILE) == @__FILE__
    main62(ARGS)
end
