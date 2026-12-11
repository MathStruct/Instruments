# T-035 step 1: the spectral tilt of all 16 Salamander velocity layers relative to layer v4 (the
# model's first layer, MIDI 40), from two sources, and the law below the first layer (D1, D3).
#
#   julia --project=training -t 8 training/scripts/t035_tilt.jl measure   # ~1 min, needs the samples
#   julia --project=training training/scripts/t035_tilt.jl fit            # reads the CSV and data/t048/model.csv
#   julia --project=training -t 8 training/scripts/t035_tilt.jl check     # the model's renders against the recordings
#   julia --project=training training/scripts/t035_tilt.jl hammer          # D2: felt exponent and strike position (analysis only)
#
# Sources of the per-partial level difference d_n = L(layer, n) − L(v4, n):
#   fits  — T-006's component fits (partials.csv): level at the onset, sum of the components' amplitudes;
#   audio — band power of harmonic n in 10–110 ms after the onset (T-048's feature, more harmonics).
# The tilt is a Huber line of d_n on log2 n over n ≤ NMAX35 (dB per octave of partial number).
# Salamander is CC BY 4.0, so the results may go into the model (ADR-0007).

include(joinpath(@__DIR__, "t050_layers.jl"))

using InstrumentsTraining.Piano.ReleaseFit: huber_line

const NMAX35 = 12                     # partials in the tilt
const NMAX35_CHECK = 24               # fits only: the same over more partials, to see the law's shape
const FMAX35 = 8000.0                 # audio bands below this
const MIN_PARTIALS35 = 4
const KNOTS35 = [36.0, 48.0, 66.0, 78.0, 90.0]   # D1 (b): the tilt's slope over the keys
const FLOOR35_DB = 10.0               # audio: a band must be this far above the floor next to it

"Onset level (dB) per (note, layer, channel) → Dict(n => dB), from T-006's component fits."
function fit_levels35()
    L = Dict{Tuple{String,Int,Int},Dict{Int,Float64}}()
    for r in csv48(joinpath(RES50, "partials.csv"))
        r.kind in ("", "0") && continue
        a = sum((10^(parse(Float64, x) / 20) for x in (r.a_p_db, r.a_s_db, r.a_b_db) if !isempty(x)); init = 0.0)
        a > 0 || continue
        get!(L, (r.note, parse(Int, r.velocity), parse(Int, r.channel)), Dict{Int,Float64}())[parse(Int, r.n)] = 20log10(a)
    end
    return L
end

"Tilt (dB/octave) of `d` (n => dB) over n ≤ nmax, or NaN with fewer than MIN_PARTIALS35 partials."
function tilt35(d, nmax)
    ns = sort([n for n in keys(d) if n <= nmax])
    length(ns) < MIN_PARTIALS35 && return (NaN, NaN, 0)
    x = log2.(ns); y = [d[n] for n in ns]
    a, b = huber_line(x, y)
    r = sort(abs.(y .- (a .+ b .* x)))
    return (b, 1.4826 * r[(length(r) + 1) ÷ 2], length(ns))
end

function measure35()
    T = build_tables()[1]
    Lf = fit_levels35()
    rows = Vector{Vector{String}}(undef, length(NAMES50))
    @threads for j in eachindex(NAMES50)
        name = NAMES50[j]
        key = note_midi(name)
        i = key - FIRST_KEY + 1
        c = [f for f in T.freq[i, 1, 1:min(NMAX35, T.npart[i])] if 0 < f < FMAX35]
        hw = hw48(c[1])
        mids = vcat(c[1] / 2, [(c[n] + c[n+1]) / 2 for n in 1:length(c)-1], c[end] + (c[end] - c[end-1]) / 2)
        out = String[]
        P = Vector{Vector{Float64}}(undef, NLAYER50)
        F = Vector{Vector{Float64}}(undef, NLAYER50)
        for l in 1:NLAYER50
            x, fs = read_wav(joinpath(SAMPLES50, "48khz24bit", "$(name)v$l.wav"))
            t = (find_onset(vec(sum(x; dims = 2)), fs) - 1) / fs
            P[l] = sum(band_power(view(x, :, ch), fs, (t .+ POST48)..., c, hw) for ch in axes(x, 2)) ./ size(x, 2)
            # the floor next to each harmonic, halfway to its neighbours (as T-006): the louder side
            Q = sum(band_power(view(x, :, ch), fs, (t .+ POST48)..., mids, hw) for ch in axes(x, 2)) ./ size(x, 2)
            F[l] = [max(Q[n], Q[n+1]) for n in eachindex(c)]
        end
        for l in 1:NLAYER50
            # a band within FLOOR35_DB of the floor next to it (in this layer or in v4) is left out
            d = Dict(n => 10log10(P[l][n] / P[4][n]) for n in eachindex(c)
                     if P[l][n] > 10^(FLOOR35_DB / 10) * F[l][n] && P[4][n] > 10^(FLOOR35_DB / 10) * F[4][n])
            s, sc, m = tilt35(d, NMAX35)
            push!(out, join((name, key, l, "audio", NMAX35, repr(s), repr(sc), m), ","))
            for (src, nmax) in (("fits", NMAX35), ("fits", NMAX35_CHECK))
                ss = Float64[]; scs = Float64[]; ms = 0
                for ch in 1:2
                    a = get(Lf, (name, l, ch), nothing); b = get(Lf, (name, 4, ch), nothing)
                    (a === nothing || b === nothing) && continue
                    d = Dict(n => a[n] - b[n] for n in keys(a) if haskey(b, n))
                    s, sc, m = tilt35(d, nmax)
                    isnan(s) || (push!(ss, s); push!(scs, sc); ms += m)
                end
                s = isempty(ss) ? NaN : sum(ss) / length(ss)
                sc = isempty(scs) ? NaN : sum(scs) / length(scs)
                push!(out, join((name, key, l, src, nmax, repr(s), repr(sc), ms), ","))
            end
        end
        rows[j] = out
    end
    open(joinpath(RES50, "t035_tilt.csv"), "w") do io
        println(io, "note,key,layer,source,nmax,tilt_db_per_octave,scale_db,partials")
        foreach(r -> foreach(l -> println(io, l), r), rows)
    end
    println("wrote t035_tilt.csv ($(length(NAMES50)) keys × $NLAYER50 layers × 3 sources)")
end

"tilt[key][layer] for one source and nmax."
function read_tilt35(source, nmax)
    D = Dict{Int,Vector{Float64}}()
    for r in csv48(joinpath(RES50, "t035_tilt.csv"))
        (r.source == source && parse(Int, r.nmax) == nmax) || continue
        v = get!(D, parse(Int, r.key), fill(NaN, NLAYER50))
        v[parse(Int, r.layer)] = parse(Float64, r.tilt_db_per_octave)
    end
    return D
end

function fit35()
    lv = layer_vel50()
    first = lv[4]
    soft = 1:3
    res = Dict{String,Any}()
    for (src, nmax) in (("fits", NMAX35), ("audio", NMAX35), ("fits", NMAX35_CHECK))
        D = read_tilt35(src, nmax)
        ks = sort(collect(keys(D)))
        println("\n### Tilt relative to v4 (dB/octave of partial number), $src, n ≤ $nmax\n")
        println("| key | " * join(["v$l" for l in 1:NLAYER50], " | ") * " |")
        println("|" * " --- |"^(NLAYER50 + 1))
        for k in ks
            println("| $k | " * join(fmt48.(D[k]; d = 1), " | ") * " |")
        end
        ok(l) = [D[k][l] for k in ks if !isnan(D[k][l])]
        println("| mean | " * join([fmt48(sum(ok(l)) / length(ok(l)); d = 1) for l in 1:NLAYER50], " | ") * " |")
        vel = [lv[l] for k in ks for l in soft if !isnan(D[k][l])]
        til = [D[k][l] for k in ks for l in soft if !isnan(D[k][l])]
        f = fit_below_first(vel, til, first)
        perkey = [(k, fit_below_first([lv[l] for l in soft if !isnan(D[k][l])], [D[k][l] for l in soft if !isnan(D[k][l])], first).per_velocity) for k in ks if count(l -> !isnan(D[k][l]), soft) >= 2]
        println("\nbelow v4: s = $(fmt48(f.per_velocity; d = 4)) dB/octave per velocity step, RMS $(fmt48(f.rms_velocity)) dB/octave ($(length(til)) points)")
        println("per key: " * join(["$k $(fmt48(s; d = 3))" for (k, s) in perkey], ", "))
        res["$(src)_$(nmax)"] = (f = f, perkey = perkey)
    end
    # D1 (b): the slope as a curve over the keys, on both sources' points together
    pts = [(k, lv[l], D[k][l]) for (src, nmax) in (("fits", NMAX35), ("audio", NMAX35))
           for D in (read_tilt35(src, nmax),) for k in keys(D) for l in soft if !isnan(D[k][l])]
    cf = fit_tilt_curve(getindex.(pts, 1), getindex.(pts, 2), getindex.(pts, 3), lv[4], KNOTS35)
    sk(k) = curve_value(cf.knots, cf.values, k)
    println("\nD1 (b) curve, both sources ($(length(pts)) points): knots $(Int.(cf.knots)), values $(fmt48.(cf.values; d = 3)), RMS $(fmt48(cf.rms)) dB/octave")
    # D3: the pivot that keeps T-048/T-050's band level (harmonics 1–6 below 5 kHz) at velocities below
    # v4. Without the tilt every mode below the first layer has the first layer's spectrum, so the
    # spectra are the model's at velocity 40 (the same whether model.csv has the tilt or not).
    Pm = read_model48()
    v1 = round(Int, lv[4])
    P = Vector{Vector{Float64}}(); t = Float64[]; vv = Int[]
    for k in sort(collect(keys(Pm))), v in 1:v1
        push!(P, Pm[k][:, v1]); push!(t, sk(k) * (v - lv[4])); push!(vv, v)
    end
    c = tilt_pivot(P, t)
    ch = [10log10(sum(p[n] * 10^(ti * (log2(n) - c) / 10) for n in eachindex(p)) / sum(p)) for (p, ti) in zip(P, t)]
    stat(x) = "mean $(fmt48(sum(x) / length(x); d = 3)), RMS $(fmt48(sqrt(sum(abs2, x) / length(x)))), range $(fmt48(minimum(x))) … $(fmt48(maximum(x))) dB"
    println("\nD3 pivot c = $(fmt48(c; d = 3)) octaves (partial $(fmt48(2^c; d = 2))); band level change, keys 36–96:")
    println("- velocities 1–40: ", stat(ch))
    println("- velocities 13–40: ", stat(ch[vv .>= 13]))
    open(joinpath(RES50, "t035_tilt.toml"), "w") do io
        println(io, "# T-035 (D1 b, D3): the spectral tilt below the model's first layer, fitted on Salamander v1–v3 (CC BY 4.0)")
        println(io, "# tilt (dB per octave of partial number) = s(key) (vel − first layer); s linear between the knots (MIDI), held outside")
        println(io, "below_first_layer_tilt_knots = $(repr(cf.knots))")
        println(io, "below_first_layer_tilt_db_per_octave_per_velocity = $(repr(round.(cf.values; digits = 4)))")
        println(io, "below_first_layer_tilt_pivot_octaves = $(repr(round(c; digits = 3)))")
        println(io, "rms_db_per_octave = $(repr(round(cf.rms; digits = 3)))")
        for (name, r) in res
            println(io, "keyboard_wide_$(name) = $(repr(round(r.f.per_velocity; digits = 4)))")
        end
        println(io, "band_level_change_rms_db = $(repr(round(sqrt(sum(abs2, ch) / length(ch)); digits = 3)))")
        println(io, "partials = $NMAX35")
    end
    println("\nwrote t035_tilt.toml")
end

"""
The listening check: every sampled key C2–C7 rendered by the reference model at the velocities of
the layers v1–v4, its tilt against its own v4 render measured exactly like the recording's (same
harmonics, those the recording keeps above its floor), into t035_check.csv; and C4, C6 at
velocities of v1, v2, v4 written to data/t035/ next to Salamander's v1, v2, v4 to listen to.
"""
function check35()
    T = build_tables()[1]
    lv = layer_vel50()
    fs = T.fs_ref
    nsamp = round(Int, 0.5fs)
    rows = Vector{Vector{String}}(undef, length(NAMES50))
    @threads for j in eachindex(NAMES50)
        name = NAMES50[j]
        key = note_midi(name)
        i = key - FIRST_KEY + 1
        c = [f for f in T.freq[i, 1, 1:min(NMAX35, T.npart[i])] if 0 < f < FMAX35]
        hw = hw48(c[1])
        mids = vcat(c[1] / 2, [(c[n] + c[n+1]) / 2 for n in 1:length(c)-1], c[end] + (c[end] - c[end-1]) / 2)
        rec = map(1:4) do l
            x, xfs = read_wav(joinpath(SAMPLES50, "48khz24bit", "$(name)v$l.wav"))
            t = (find_onset(vec(sum(x; dims = 2)), xfs) - 1) / xfs
            P = sum(band_power(view(x, :, ch), xfs, (t .+ POST48)..., c, hw) for ch in axes(x, 2)) ./ size(x, 2)
            Q = sum(band_power(view(x, :, ch), xfs, (t .+ POST48)..., mids, hw) for ch in axes(x, 2)) ./ size(x, 2)
            (P, [max(Q[n], Q[n+1]) for n in eachindex(c)])
        end
        ren = map(1:4) do l
            y = render_events(T, [Event(0, ON, key, lv[l])], nsamp)
            sum(band_power(y[:, ch], fs, POST48..., c, hw) for ch in axes(y, 2)) ./ size(y, 2)
        end
        out = String[]
        for l in 1:3
            keep = [n for n in eachindex(c) if rec[l][1][n] > 10^(FLOOR35_DB / 10) * rec[l][2][n] &&
                                               rec[4][1][n] > 10^(FLOOR35_DB / 10) * rec[4][2][n]]
            if length(keep) < MIN_PARTIALS35
                push!(out, join((name, key, l, "NaN", "NaN", length(keep)), ","))
                continue
            end
            dr = Dict(n => 10log10(rec[l][1][n] / rec[4][1][n]) for n in keep)
            dm = Dict(n => 10log10(ren[l][n] / ren[4][n]) for n in keep)
            push!(out, join((name, key, l, repr(tilt35(dr, NMAX35)[1]), repr(tilt35(dm, NMAX35)[1]), length(keep)), ","))
        end
        rows[j] = out
    end
    open(joinpath(RES50, "t035_check.csv"), "w") do io
        println(io, "note,key,layer,recording_tilt,model_tilt,partials")
        foreach(r -> foreach(l -> println(io, l), r), rows)
    end
    R = [split(l, ",") for r in rows for l in r]
    println("### Tilt against v4 (dB/octave): recording, model (the old model's is 0 by construction)\n")
    println("| layer | keys | recording mean | model mean | mean |model − recording| |")
    println("| --- | --- | --- | --- | --- |")
    for l in 1:3
        sel = [(parse(Float64, r[4]), parse(Float64, r[5])) for r in R if r[3] == string(l) && r[4] != "NaN"]
        a = first.(sel); b = last.(sel)
        println("| v$l ($(lv[l])) | $(length(sel)) | $(fmt48(sum(a) / length(a))) | $(fmt48(sum(b) / length(b))) | $(fmt48(sum(abs.(b .- a)) / length(a))) |")
    end
    dir = joinpath(ROOT, "data", "t035"); mkpath(dir)
    # at the recordings' own velocities, so each pair compares like with like (review, Codex 2026-12-04)
    for name in ("C4", "C6"), (l, v) in ((1, lv[1]), (2, lv[2]), (4, lv[4]))
        y = render_events(T, [Event(0, ON, note_midi(name), v)], 4FS)
        write_wav(joinpath(dir, "$(name)_model_v$(l)_vel$(v).wav"), y, FS)
    end
    for name in ("C4", "C6"), l in (1, 2, 4)
        cp(joinpath(SAMPLES50, "48khz24bit", "$(name)v$l.wav"), joinpath(dir, "$(name)_salamander_v$l.wav"); force = true)
    end
    println("\nwrote t035_check.csv and the renders in data/t035/ (model at the velocities of v1, v2, v4 next to Salamander's v1, v2, v4; one gain for all model files)")
end

# ------------------------------------------------------------------------------- D2: the hammer

"""
Per-harmonic levels (dB) of the audio source for every key and layer, from the samples (as
`measure`: band power in 10–110 ms, harmonics below FMAX35 and n ≤ NMAX35), and which bands are
above their floor: key => (f, L[layer, n], ok[layer, n]).
"""
function audio_levels35(T)
    out = Dict{Int,Any}()
    lk = ReentrantLock()
    @threads for j in eachindex(NAMES50)
        name = NAMES50[j]
        key = note_midi(name)
        i = key - FIRST_KEY + 1
        c = [f for f in T.freq[i, 1, 1:min(NMAX35, T.npart[i])] if 0 < f < FMAX35]
        hw = hw48(c[1])
        mids = vcat(c[1] / 2, [(c[n] + c[n+1]) / 2 for n in 1:length(c)-1], c[end] + (c[end] - c[end-1]) / 2)
        L = fill(NaN, NLAYER50, length(c)); ok = falses(NLAYER50, length(c))
        for l in 1:NLAYER50
            x, fs = read_wav(joinpath(SAMPLES50, "48khz24bit", "$(name)v$l.wav"))
            t = (find_onset(vec(sum(x; dims = 2)), fs) - 1) / fs
            P = sum(band_power(view(x, :, ch), fs, (t .+ POST48)..., c, hw) for ch in axes(x, 2)) ./ size(x, 2)
            Q = sum(band_power(view(x, :, ch), fs, (t .+ POST48)..., mids, hw) for ch in axes(x, 2)) ./ size(x, 2)
            L[l, :] = 10log10.(P)
            ok[l, :] = [P[n] > 10^(FLOOR35_DB / 10) * max(Q[n], Q[n+1]) for n in eachindex(c)]
        end
        lock(lk) do
            out[key] = (c, L, ok)
        end
    end
    return out
end

"""
D2, felt: the pulse a hammer with felt law ``F = K x^p`` gives is shorter at higher hammer speed
``V``, ``\\tau \\propto V^{-q}`` with ``q = (p-1)/(p+1)``. Its spectrum is taken as Gaussian,
``20 \\log_{10} |P(f)| = -c_G (f \\tau)^2`` (a smooth low-pass without the nulls of a half-sine;
``c_G = 20\\cdot 2\\pi^2/\\ln 10``), and ``V`` from the fundamental's level (below the pulse's corner the
string's response is proportional to ``V``). Per key, over all 16 layers relative to v4:
``d_l(n) = a_l - c_G f_n^2 (\\tau_l^2 - \\tau_4^2)``, ``\\tau_l = \\tau_4 (V_l/V_4)^{-q}``, with a free
level ``a_l`` per layer; ``\\tau_4`` and ``q`` on a grid, ``a_l`` in closed form. Compared with a free
tilt per layer (the measured model's way, one number per layer).
"""
function felt_fit35(c, L, ok)
    cG = 20 * 2π^2 / log(10)
    # the speed proxy is the fundamental's level, so it must be above its floor in the layer and in v4
    # (review, Codex 2026-12-04: otherwise C2's and D#2's fits rested on the floor)
    lay = [l for l in 1:NLAYER50 if l != 4 && ok[l, 1] && ok[4, 1] && count(ok[l, :] .& ok[4, :]) >= MIN_PARTIALS35]
    length(lay) < 6 && return nothing
    V = [10^((L[l, 1] - L[4, 1]) / 20) for l in 1:NLAYER50]
    function sse(τ4, q)
        e = 0.0; m = 0
        for l in lay
            ns = findall(ok[l, :] .& ok[4, :])
            τl = τ4 * V[l]^(-q)
            r = [L[l, n] - L[4, n] + cG * c[n]^2 * (τl^2 - τ4^2) for n in ns]
            a = sum(r) / length(r)
            e += sum(abs2, r .- a); m += length(r)
        end
        return e, m
    end
    best = (Inf, 0.0, 0.0, 0)
    for τ4 in exp.(range(log(5e-5), log(3e-3); length = 120)), q in range(0.0, 0.9; length = 91)
        e, m = sse(τ4, q)
        e < best[1] && (best = (e, τ4, q, m))
    end
    e, τ4, q, m = best
    # the free tilt per layer: a line in log2 n per layer
    et = 0.0
    for l in lay
        ns = findall(ok[l, :] .& ok[4, :])
        x = log2.(ns); y = [L[l, n] - L[4, n] for n in ns]
        mx, my = sum(x) / length(x), sum(y) / length(y)
        b = sum((x .- mx) .* (y .- my)) / max(sum(abs2, x .- mx), 1e-12)
        et += sum(abs2, y .- (my .+ b .* (x .- mx)))
    end
    return (τ4 = τ4, q = q, p = (1 + q) / (1 - q), rms = sqrt(e / m), rms_tilt = sqrt(et / m),
            layers = length(lay), points = m, edge = q >= 0.89 || q <= 0.011 || τ4 >= 2.9e-3 || τ4 <= 5.2e-5)
end

"""
D2, strike position: a string struck at ``\\beta L`` excites partial ``n`` with ``|\\sin(n \\pi \\beta)|``.
Per key, the onset levels of the component fits (T-006, `partials.csv`) averaged over layers v8–v16
and both mics, ``L(n) = a + b \\log_2 n + c (\\log_2 n)^2 + 20 \\log_{10} \\max(|\\sin(n \\pi \\beta)|, 10^{-1.5})``,
``\\beta`` on a grid (1/20 … 1/5) and the rest by least squares; against the same without the comb.
Only keys with at least 16 partials (notches at ``n \\approx 1/\\beta`` need room).
"""
function strike_fit35(Lf, name)
    acc = Dict{Int,Vector{Float64}}()
    for l in 8:NLAYER50, ch in 1:2
        d = get(Lf, (name, l, ch), nothing)
        d === nothing && continue
        for (n, v) in d
            push!(get!(acc, n, Float64[]), v)
        end
    end
    ns = sort([n for n in keys(acc) if length(acc[n]) >= 6 && n <= 40])
    length(ns) < 16 && return nothing
    y = [sort(acc[n])[(length(acc[n]) + 1) ÷ 2] for n in ns]          # median over layers and mics
    X0 = hcat(ones(length(ns)), log2.(ns), log2.(ns) .^ 2)
    r0 = y .- X0 * (X0 \ y)
    rms0 = sqrt(sum(abs2, r0) / length(ns))
    best = (Inf, 0.0)
    for β in range(1 / 20, 1 / 5; length = 301)
        comb = [20log10(max(abs(sin(n * π * β)), 10^-1.5)) for n in ns]
        r = (y .- comb) .- X0 * (X0 \ (y .- comb))
        e = sqrt(sum(abs2, r) / length(ns))
        e < best[1] && (best = (e, β))
    end
    return (β = best[2], rms = best[1], rms_nocomb = rms0, partials = length(ns))
end

function hammer35()
    T = build_tables()[1]
    A = audio_levels35(T)
    Lf = fit_levels35()
    open(joinpath(RES50, "t035_hammer.csv"), "w") do io
        println(io, "note,key,tau4_ms,q,felt_p,rms_felt_db,rms_free_tilt_db,points,at_grid_edge,strike_beta,rms_comb_db,rms_nocomb_db,partials")
        println("### D2: felt exponent (audio, all 16 layers) and strike position (component fits, v8–v16)\n")
        println("| key | τ(v4) ms | p | RMS felt dB | RMS free tilt dB | β | 1/β | RMS comb dB | RMS no comb dB |")
        println("| --- | --- | --- | --- | --- | --- | --- | --- | --- |")
        for name in NAMES50
            key = note_midi(name)
            f = felt_fit35(A[key]...)
            s = strike_fit35(Lf, name)
            fv = f === nothing ? ("NaN", "NaN", "NaN", "NaN", "NaN", 0, false) :
                 (repr(1e3f.τ4), repr(f.q), repr(f.p), repr(f.rms), repr(f.rms_tilt), f.points, f.edge)
            sv = s === nothing ? ("NaN", "NaN", "NaN", 0) : (repr(s.β), repr(s.rms), repr(s.rms_nocomb), s.partials)
            println(io, join((name, key, fv..., sv...), ","))
            println("| $name | ", f === nothing ? "– | – | – | –" :
                    "$(fmt48(1e3f.τ4; d = 3)) | $(fmt48(f.p; d = 2))$(f.edge ? " (edge)" : "") | $(fmt48(f.rms)) | $(fmt48(f.rms_tilt))",
                    " | ", s === nothing ? "– | – | – | –" :
                    "$(fmt48(s.β; d = 4)) | $(fmt48(1 / s.β; d = 1)) | $(fmt48(s.rms)) | $(fmt48(s.rms_nocomb))", " |")
        end
    end
    println("\nwrote t035_hammer.csv")
end

function main35(args)
    isempty(args) && error("usage: t035_tilt.jl measure | fit | check | hammer")
    args[1] == "measure" ? measure35() : args[1] == "fit" ? fit35() : args[1] == "check" ? check35() : args[1] == "hammer" ? hammer35() :
        error("unknown mode $(args[1])")
end

if abspath(PROGRAM_FILE) == @__FILE__
    main35(ARGS)
end
