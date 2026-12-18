# T-066: where the model goes wrong on performances, by context
# (docs/backlog/piano/t-066-performance-error-measure.md).
#
#   julia --project=training training/scripts/t066_context.jl render [--model DIR] [--variant TEXT]  # every subset piece through the engine (~4 min)
#   julia --project=training -t 8 training/scripts/t066_context.jl measure  # errors and labels per frame, the table
#   julia --project=training training/scripts/t066_context.jl excerpts   # render beside recording, worst contexts
#
# Needs `download.jl maestro`, the MIDI taken out by `t048_velocity.jl measure` (data/t048/midi/)
# and `cargo build --release -p instruments-demos`. Renders, frames and excerpts go to data/t066/
# (MAESTRO-derived: never committed); the table to training/results/maestro/ (CC BY-NC-SA 4.0).

using InstrumentsTraining, InstrumentsTraining.PerformanceError
using InstrumentsTraining.Piano.Soundboard: band_envelopes, third_octaves
using InstrumentsTraining.Wav: read_wav, write_wav
using FFTW: rfft, irfft
const median = InstrumentsTraining.PerformanceError.median66
using Base.Threads: @threads
using Printf

const ROOT66 = normpath(joinpath(@__DIR__, "..", ".."))
const MAESTRO66 = joinpath(ROOT66, "data", "maestro")
const MIDI66 = joinpath(ROOT66, "data", "t048", "midi")
const OUT66 = joinpath(ROOT66, "data", "t066")
const EXCERPTS66 = joinpath(OUT66, "excerpts")
const RES66 = joinpath(ROOT66, "training", "results", "maestro")
const PRESET66 = joinpath(ROOT66, "presets", "maestro", "maestro-velocity.inpiano")
const MODEL66 = joinpath(ROOT66, "models", "piano", "salamander-c5", "2026-12-18")
const BIN66 = joinpath(ROOT66, "target", "release", "instruments-demos")

const WIN_S = 4096 / 48000          # frame length (T-012 What 6's late window) …
const HOP_S = 0.05                  # … and step
const LAG_HOP_S = 0.01               # frames for the alignment (whole samples at 44.1 and 48 kHz) …
const MAXLAG_S = 0.2                # … over ±200 ms
const CENTRES66 = third_octaves(31.5, 16000.0)
const LAG_BANDS = third_octaves(500.0, 16000.0)   # 20 ms frames: every band holds bins
const BAND_GROUPS66 = (
    bass = findall(f -> f < 250.0, CENTRES66),
    low_mid = findall(f -> 250.0 <= f < 1000.0, CENTRES66),
    high_mid = findall(f -> 1000.0 <= f < 4000.0, CENTRES66),
    treble = findall(f -> f >= 4000.0, CENTRES66),
)

"Per-key unique partial frequencies (Hz) from the current piano model."
function key_freqs66(dir = MODEL66)
    m = read_model(dir)
    pf = m.tensors["partial.freq_hz"]     # (88, S, Q, P)
    np = m.tensors["string.n_partials"]   # (88, S)
    first_midi = Int(m.manifest["keys"]["first_midi"])
    kf = Dict{Int,Vector{Float64}}()
    for k in axes(pf, 1)
        fs_k = Float64[]
        for s in axes(pf, 2)
            for p in 1:Int(np[k, s])
                f = Float64(pf[k, s, 1, p])
                f > 0 && push!(fs_k, f)
            end
        end
        sort!(fs_k)
        uniq = Float64[]
        for f in fs_k
            (isempty(uniq) || f - uniq[end] > 1.0) && push!(uniq, f)
        end
        kf[first_midi + k - 1] = uniq
    end
    return kf
end

"(year, id, wav, midi) of every subset piece with audio and MIDI."
function pieces66()
    out = Tuple{Int,String,String,String}[]
    for y in sort(filter(d -> isdir(joinpath(MAESTRO66, d)), readdir(MAESTRO66))), f in sort(readdir(joinpath(MAESTRO66, y)))
        endswith(f, ".wav") || continue
        mid = joinpath(MIDI66, y, f[1:end-4] * ".midi")
        isfile(mid) || (@warn "no MIDI for $f (run t048_velocity.jl measure)"; continue)
        push!(out, (parse(Int, y), "$y-" * f[1:end-4], joinpath(MAESTRO66, y, f), mid))
    end
    return out
end

"The preset's *Velocity curve* and *Hardest touch*."
function preset66()
    v = Dict{String,Float64}()
    for line in eachline(PRESET66)
        m = match(r"^\"(\d+)\"\s*=\s*([-0-9.]+)", line)
        m === nothing || (v[m[1]] = parse(Float64, m[2]))
    end
    return v["4"], v["9"]
end

function render_options66(args)
    options = Dict{String,String}()
    for pair in Iterators.partition(args, 2)
        flag = first(pair)
        flag in ("--model", "--variant") || error("unexpected argument $flag")
        haskey(options, flag) && error("duplicate option $flag")
        length(pair) == 2 && !startswith(last(pair), "--") || error("$flag requires a value")
        options[flag] = last(pair)
    end
    return (; model = get(options, "--model", nothing), variant = get(options, "--variant", nothing))
end

function measure_command66(mid, out, curve, hardest; model = nothing, variant = nothing)
    options = String[]
    model === nothing || append!(options, ["--model", model])
    variant === nothing || append!(options, ["--variant", variant])
    return `$BIN66 measure $mid $out --curve $curve --hardest $hardest $options`
end

function render66(; model = nothing, variant = nothing)
    isfile(BIN66) || error("build it first: cargo build --release -p instruments-demos")
    curve, hardest = preset66()
    for (_, id, _, mid) in pieces66()
        run(measure_command66(mid, joinpath(OUT66, id), curve, hardest; model, variant))
    end
end

"Band energies of both channels summed, frames centred at (j−1)·HOP_S + shift seconds."
function energies(x, fs, nframes; shift = 0.0, hop_s = HOP_S, win_s = WIN_S, centres = CENTRES66)
    hop = hop_s * fs
    hop == round(hop) || error("hop $(hop_s) s is not whole samples at $fs Hz")
    win = 2 * round(Int, win_s * fs / 2)
    start = round(Int, shift * fs) + 1
    sum(band_envelopes(view(x, :, c), fs, start, nframes, centres; hop = Int(hop), win) for c in axes(x, 2))
end

"Pedal travel of `kind` (`:sustain` or `:soft`) at each sorted time (0 before first event or after `:all_off`)."
function pedal_at66(events, times, kind::Symbol)
    pts = [(e.t, e.kind === :all_off ? 0.0 : e.value) for e in events if e.kind === kind || e.kind === :all_off]
    out = zeros(length(times))
    j = 0; v = 0.0
    for (i, t) in enumerate(times)
        while j < length(pts) && pts[j+1][1] <= t
            j += 1; v = pts[j][2]
        end
        out[i] = v
    end
    return out
end

"One piece: per-frame error, signed error (full, by frequency band, on/off partials), labels; lag in seconds."
function measure_piece66(wav, dir, kf)
    rec, fr = read_wav(wav)
    ren, fm = read_wav(joinpath(dir, "render.wav"))
    events = read_events(joinpath(dir, "events.csv"); fs = fm)
    # the lag: broadband energy on short frames
    nl = floor(Int, min(size(rec, 1) / fr, size(ren, 1) / fm) / LAG_HOP_S) - 1
    a = vec(energies(rec, fr, nl; hop_s = LAG_HOP_S, win_s = 2LAG_HOP_S, centres = LAG_BANDS) |> m -> sum(m; dims = 1))
    b = vec(energies(ren, fm, nl; hop_s = LAG_HOP_S, win_s = 2LAG_HOP_S, centres = LAG_BANDS) |> m -> sum(m; dims = 1))
    lag = best_lag(a, b; maxlag = round(Int, MAXLAG_S / LAG_HOP_S)) * LAG_HOP_S
    nf = floor(Int, (min(size(rec, 1) / fr - max(lag, 0), size(ren, 1) / fm) - WIN_S) / HOP_S)
    Er = energies(rec, fr, nf; shift = lag)
    Em = energies(ren, fm, nf)
    be = band_error(Er, Em)
    bge = band_group_error(Er, Em, BAND_GROUPS66)
    times = [(j - 1) * HOP_S for j in 1:nf]
    spans = note_spans(events)
    ctx = contexts(spans, events, times; win = WIN_S)
    soft_pedal = BitVector(pedal_at66(events, times, :soft) .>= 0.5)
    hop_r = round(Int, HOP_S * fr); win_r = 2 * round(Int, WIN_S * fr / 2)
    hop_m = round(Int, HOP_S * fm); win_m = 2 * round(Int, WIN_S * fm / 2)
    pr = partial_band_envelopes(rec, fr, round(Int, lag * fr) + 1, nf, CENTRES66, spans, times, kf;
                                hop = hop_r, win = win_r, win_s = WIN_S)
    pm = partial_band_envelopes(ren, fm, 1, nf, CENTRES66, spans, times, kf;
                                hop = hop_m, win = win_m, win_s = WIN_S)
    be_on = band_error(pr.on, pm.on)
    be_off = band_error(pr.off, pm.off)
    bge_on = band_group_error(pr.on, pm.on, BAND_GROUPS66)
    bge_off = band_group_error(pr.off, pm.off, BAND_GROUPS66)
    return (; be..., band_signed = bge.signed, on_signed = be_on.signed, off_signed = be_off.signed,
            on_band = bge_on.signed, off_band = bge_off.signed, ctx, soft_pedal, times, lag, spans = length(spans))
end

const SHOWN = (:isolated, :overlap, :onset, :restrike, :pedal_up, :half_pedal, :pedal_down, :after_release, :silent)

function measure66()
    ps = filter(p -> isfile(joinpath(OUT66, p[2], "render.wav")), pieces66())
    isempty(ps) && error("no renders under $OUT66: run `render` first")
    kf = key_freqs66()
    res = Vector{Any}(undef, length(ps))
    @threads for j in eachindex(ps)
        _, id, wav, _ = ps[j]
        r = measure_piece66(wav, joinpath(OUT66, id), kf)
        res[j] = r
        open(joinpath(OUT66, id, "frames.csv"), "w") do io
            println(io, "t,err,signed,on_signed,off_signed,sounding,soft_pedal,", join(SHOWN, ","))
            for i in eachindex(r.times)
                println(io, @sprintf("%.3f,%.3f,%.3f,%.3f,%.3f,%d,%d,", r.times[i], r.err[i], r.signed[i],
                                     r.on_signed[i], r.off_signed[i], r.ctx.sounding[i], Int(r.soft_pedal[i])),
                        join((Int(r.ctx[c][i]) for c in SHOWN), ","))
            end
        end
        @printf("%-60s lag %+5.0f ms, %4d notes, isolated %4d frames\n", first(id, 60), 1000r.lag, r.spans,
                count(r.ctx.isolated .& isfinite.(r.err)))
    end
    # per piece: excess of each context over the piece's isolated frames
    tables = [context_table(r.err, NamedTuple{SHOWN}(Tuple(r.ctx[c] for c in SHOWN))) for r in res]
    signeds = [context_table(r.signed, NamedTuple{SHOWN}(Tuple(r.ctx[c] for c in SHOWN))) for r in res]
    mkpath(RES66)
    open(joinpath(RES66, "t066_pieces.csv"), "w") do io
        println(io, "piece,lag_ms,context,frames,err_db,excess_db,signed_db,signed_excess_db")
        for (p, r, t, s) in zip(ps, res, tables, signeds), (row, srow) in zip(t, s)
            println(io, @sprintf("%s,%.0f,%s,%d,%.3f,%.3f,%.3f,%.3f", p[2], 1000r.lag, row.context, row.frames,
                                 row.mean, row.excess, srow.mean, srow.excess))
        end
    end
    minframes = 20   # a piece counts for a context only with this many frames of it and of the baseline
    println("\ncontext         pieces  frames   err dB  excess dB (median [q25, q75] over pieces)  signed excess dB")
    rows = String[]
    for (k, c) in enumerate(SHOWN)
        use = [i for i in eachindex(res) if tables[i][k].frames >= minframes && tables[i][1].frames >= minframes]
        isempty(use) && continue
        ex = [tables[i][k].excess for i in use]
        q(v, p) = sort(v)[clamp(round(Int, p * length(v) + 0.5), 1, length(v))]
        line = @sprintf("%-14s %6d %7d %8.2f %8.2f [%5.2f, %5.2f] %16.2f", c, length(use), sum(tables[i][k].frames for i in use),
                        median([tables[i][k].mean for i in use]), median(ex), q(ex, 0.25), q(ex, 0.75),
                        median([signeds[i][k].excess for i in use]))
        println(line); push!(rows, line)
    end
    open(joinpath(RES66, "t066_context.txt"), "w") do io
        println(io, "# T-066, $(length(res)) MAESTRO pieces (CC BY-NC-SA 4.0). Per piece, context error minus the isolated frames' error;")
        println(io, "# median over pieces with ≥ $minframes frames of both. err: energy-weighted mean |dB| over third octaves within 50 dB, levels aligned per band.")
        println(io, "context         pieces  frames   err dB  excess dB (median [q25, q75] over pieces)  signed excess dB")
        foreach(l -> println(io, l), rows)
        println(io)
        foreach(l -> println(io, l), costs66(res))
    end
end

"The pooled regression: each context's cost over one note sounding with the pedal up."
function costs66(res)
    col(f) = reduce(vcat, [f(r) for r in res])
    s = col(r -> r.ctx.sounding)
    cols = (notes_2to3 = BitVector(2 .<= s .<= 3), notes_4to7 = BitVector(4 .<= s .<= 7), notes_8plus = BitVector(s .>= 8),
            silent = col(r -> r.ctx.silent), onset = col(r -> r.ctx.onset), restrike = col(r -> r.ctx.restrike),
            half_pedal = col(r -> r.ctx.half_pedal), pedal_down = col(r -> r.ctx.pedal_down),
            soft_pedal = col(r -> r.soft_pedal), after_release = col(r -> r.ctx.after_release))
    group = reduce(vcat, [fill(i, length(r.err)) for (i, r) in enumerate(res)])
    ce = context_costs(col(r -> r.err), cols, group)
    cs = context_costs(col(r -> r.signed), cols, group)
    c_bass = context_costs(col(r -> r.band_signed.bass), cols, group)
    c_lmid = context_costs(col(r -> r.band_signed.low_mid), cols, group)
    c_hmid = context_costs(col(r -> r.band_signed.high_mid), cols, group)
    c_treb = context_costs(col(r -> r.band_signed.treble), cols, group)
    c_on = context_costs(col(r -> r.on_signed), cols, group)
    c_off = context_costs(col(r -> r.off_signed), cols, group)
    c_on_lm = context_costs(col(r -> r.on_band.low_mid), cols, group)
    c_off_lm = context_costs(col(r -> r.off_band.low_mid), cols, group)
    c_on_hm = context_costs(col(r -> r.on_band.high_mid), cols, group)
    c_off_hm = context_costs(col(r -> r.off_band.high_mid), cols, group)
    base = col(r -> r.ctx.isolated .& .!r.ctx.onset)
    fmt(v) = isnan(v) ? "     NaN" : @sprintf("%8.2f", v)
    lines = ["Regression over all frames (per-piece intercepts): cost in dB over one note sounding, pedal up, no onset",
             @sprintf("baseline-like frames (isolated, no onset): %d", count(base)),
             "context         frames   cost |dB|   cost signed dB"]
    for (a, b) in zip(ce, cs)
        push!(lines, @sprintf("%-14s %7d %10.2f %14.2f", a.context, a.frames, a.cost, b.cost))
    end
    push!(lines, "")
    push!(lines, "Signed cost split by frequency band and on/off sounding partials (dB; negative = model too quiet):")
    push!(lines, @sprintf("valid frames: all %d, on-partial %d, off-partial %d",
                          count(isfinite, col(r -> r.signed)),
                          count(isfinite, col(r -> r.on_signed)),
                          count(isfinite, col(r -> r.off_signed))))
    push!(lines, "context            all   <250Hz   250-1k     1-4k     >=4k   on-prt  off-prt  on250-1k off250-1k  on1-4k  off1-4k")
    for i in eachindex(cs)
        push!(lines, @sprintf("%-14s", cs[i].context) *
                     fmt(cs[i].cost) * fmt(c_bass[i].cost) * fmt(c_lmid[i].cost) *
                     fmt(c_hmid[i].cost) * fmt(c_treb[i].cost) * fmt(c_on[i].cost) * fmt(c_off[i].cost) *
                     " " * fmt(c_on_lm[i].cost) * " " * fmt(c_off_lm[i].cost) *
                     fmt(c_on_hm[i].cost) * fmt(c_off_hm[i].cost))
    end
    foreach(println, lines)
    return lines
end

"Exact band-limited FFT resampling of a short matrix (samples × channels) from `fs_in` to `fs_out`."
function resample_fft(x::AbstractMatrix, fs_in::Real, fs_out::Real)
    fs_in == fs_out && return Float64.(x)
    n_in, nc = size(x)
    n_out = round(Int, n_in * fs_out / fs_in)
    # make lengths even so rfft/irfft round-trips cleanly
    n_in_e = iseven(n_in) ? n_in : n_in - 1
    n_out_e = iseven(n_out) ? n_out : n_out - 1
    out = zeros(n_out_e, nc)
    n_copy = min(n_in_e ÷ 2, n_out_e ÷ 2) + 1
    scale = n_out_e / n_in_e
    for c in 1:nc
        X = rfft(Float64.(view(x, 1:n_in_e, c)))
        Y = zeros(ComplexF64, n_out_e ÷ 2 + 1)
        Y[1:n_copy] .= X[1:n_copy] .* scale
        if n_out_e > n_in_e
            Y[n_copy] *= 0.5
        elseif n_out_e < n_in_e
            Y[n_copy] = complex(2 * real(Y[n_copy]), 0.0)
        end
        out[:, c] .= irfft(Y, n_out_e)
    end
    return out
end

"Apply a cosine fade-in/out of `fade_s` seconds to `x` (in place)."
function fade_edges!(x::AbstractMatrix, fs::Real; fade_s = 0.02)
    nf = min(round(Int, fade_s * fs), size(x, 1) ÷ 2)
    for i in 1:nf
        g = 0.5 * (1 - cospi((i - 1) / nf))
        x[i, :] .*= g
        x[end - i + 1, :] .*= g
    end
    return x
end

"Read a piece's `frames.csv` written by `measure`."
function read_frames66(path)
    lines = readlines(path)
    hdr = Symbol.(split(lines[1], ','))
    n = length(lines) - 1
    t = zeros(n); err = zeros(n); signed = zeros(n); sounding = zeros(Int, n); soft_pedal = falses(n)
    flags = Dict(c => falses(n) for c in SHOWN)
    idx = Dict(h => i for (i, h) in enumerate(hdr))
    for i in 1:n
        parts = split(lines[i + 1], ',')
        t[i] = parse(Float64, parts[idx[:t]])
        err[i] = parse(Float64, parts[idx[:err]])
        signed[i] = parse(Float64, parts[idx[:signed]])
        sounding[i] = parse(Int, parts[idx[:sounding]])
        haskey(idx, :soft_pedal) && (soft_pedal[i] = parse(Int, parts[idx[:soft_pedal]]) != 0)
        for c in SHOWN
            haskey(idx, c) && (flags[c][i] = parse(Int, parts[idx[c]]) != 0)
        end
    end
    return (; t, err, signed, sounding, soft_pedal, flags)
end

"Read piece lags (seconds) from `t066_pieces.csv`."
function read_lags66()
    lags = Dict{String,Float64}()
    path = joinpath(RES66, "t066_pieces.csv")
    isfile(path) || error("no $path: run `measure` first")
    for (i, line) in enumerate(eachline(path))
        i == 1 && continue
        isempty(strip(line)) && continue
        parts = split(line, ',')
        lags[parts[1]] = parse(Float64, parts[2]) / 1000.0
    end
    return lags
end

"Pick worst excerpts for the worst contexts (ranked dynamically by measured |signed cost|)."
function excerpts66(targets = String[]; dur = 6.0, per_context = 2, n_contexts = 5, min_frames = 30, margin = 2.0)
    lags = read_lags66()
    ps = filter(p -> isfile(joinpath(OUT66, p[2], "frames.csv")) && haskey(lags, p[2]), pieces66())
    isempty(ps) && error("no measured pieces under $OUT66: run `measure` first")
    frames_by = [read_frames66(joinpath(OUT66, p[2], "frames.csv")) for p in ps]
    # Rank contexts and directions from the actual measured signed costs
    signed_all = reduce(vcat, [f.signed for f in frames_by])
    s_all = reduce(vcat, [f.sounding for f in frames_by])
    cols_all = (notes_2to3 = BitVector(2 .<= s_all .<= 3), notes_4to7 = BitVector(4 .<= s_all .<= 7),
                notes_8plus = BitVector(s_all .>= 8),
                silent = reduce(vcat, [f.flags[:silent] for f in frames_by]),
                onset = reduce(vcat, [f.flags[:onset] for f in frames_by]),
                restrike = reduce(vcat, [f.flags[:restrike] for f in frames_by]),
                half_pedal = reduce(vcat, [f.flags[:half_pedal] for f in frames_by]),
                pedal_down = reduce(vcat, [f.flags[:pedal_down] for f in frames_by]),
                soft_pedal = reduce(vcat, [f.soft_pedal for f in frames_by]),
                after_release = reduce(vcat, [f.flags[:after_release] for f in frames_by]))
    group_all = reduce(vcat, [fill(i, length(f.signed)) for (i, f) in enumerate(frames_by)])
    measured = context_costs(signed_all, cols_all, group_all)
    cost_by = Dict(r.context => r.cost for r in measured)
    specs = if isempty(targets)
        # Keep only the worst polyphony bucket so one family does not take three slots
        poly_names = (:notes_2to3, :notes_4to7, :notes_8plus)
        best_poly = argmax(c -> isfinite(cost_by[c]) ? abs(cost_by[c]) : -1.0, poly_names)
        ranked = filter(r -> r.context !== :silent && isfinite(r.cost) &&
                             (!(r.context in poly_names) || r.context === best_poly), measured)
        sort!(ranked; by = r -> -abs(r.cost))
        [(r.context, r.cost >= 0 ? +1 : -1) for r in ranked[1:min(n_contexts, length(ranked))]]
    else
        [(Symbol(c), get(cost_by, Symbol(c), -1.0) >= 0 ? +1 : -1) for c in targets]
    end
    mkpath(EXCERPTS66)
    # remove stale wavs so README matches the directory
    for f in readdir(EXCERPTS66)
        (endswith(f, ".wav") || f == "README.txt") && rm(joinpath(EXCERPTS66, f))
    end
    readme = String[
        "# T-066 listening excerpts (MAESTRO-derived: CC BY-NC-SA 4.0, kept out of main)",
        "# Each excerpt is $(dur) s: *_rec.wav (recording, lag-aligned, 48 kHz), *_ren.wav (engine render),",
        "# and *_pair.wav (recording, 0.6 s silence, render). Render is level-matched to the recording",
        "# by whole-piece RMS so context-dependent loudness differences stay audible; the pair peaks at -1 dBFS.",
        "",
    ]
    for (ctx_name, dir_sign) in specs
        cands = NamedTuple[]
        for (pi, (_, id, wav, _)) in enumerate(ps)
            f = frames_by[pi]
            mask = if ctx_name === :notes_8plus
                BitVector(f.sounding .>= 8) .& .!f.soft_pedal
            elseif ctx_name === :notes_4to7
                BitVector(4 .<= f.sounding .<= 7) .& .!f.soft_pedal
            elseif ctx_name === :notes_2to3
                BitVector(2 .<= f.sounding .<= 3) .& .!f.soft_pedal
            elseif ctx_name === :pedal_down
                f.flags[:pedal_down] .& .!f.soft_pedal
            elseif ctx_name === :soft_pedal
                f.soft_pedal
            elseif haskey(f.flags, ctx_name)
                f.flags[ctx_name]
            else
                error("unknown context $ctx_name")
            end
            sc = dir_sign .* f.signed
            best = select_excerpt(f.t, sc, mask; dur, min_frames, margin)
            best === nothing && continue
            # Also report mean |err| and mean signed over active frames in the window
            in_win = [i for i in eachindex(f.t) if best.start <= f.t[i] <= best.stop && mask[i] && isfinite(f.signed[i])]
            mean_signed = sum(f.signed[in_win]) / length(in_win)
            mean_err = sum(f.err[in_win]) / length(in_win)
            push!(cands, (; id, wav, lag = lags[id], best.start, best.stop, best.score, best.frames, mean_signed, mean_err))
        end
        sort!(cands; by = c -> -c.score)
        chosen = cands[1:min(per_context, length(cands))]
        for (rank, c) in enumerate(chosen)
            rec, fr = read_wav(c.wav)
            ren, fm = read_wav(joinpath(OUT66, c.id, "render.wav"))
            # Whole-piece RMS match (render scaled to recording)
            rms(x) = sqrt(sum(abs2, x) / length(x))
            ren_scale = rms(rec) / max(rms(ren), 1e-12)
            # Slice recording (lag-aligned) and render
            r0 = clamp(round(Int, (c.start + c.lag) * fr) + 1, 1, size(rec, 1))
            r1 = clamp(r0 + round(Int, dur * fr) - 1, r0, size(rec, 1))
            m0 = clamp(round(Int, c.start * fm) + 1, 1, size(ren, 1))
            m1 = clamp(m0 + round(Int, dur * fm) - 1, m0, size(ren, 1))
            rec_sl = resample_fft(rec[r0:r1, :], fr, fm)
            ren_sl = Float64.(ren[m0:m1, :]) .* ren_scale
            # Match channel counts (mono → stereo if ever needed)
            if size(rec_sl, 2) == 1 && size(ren_sl, 2) == 2
                rec_sl = hcat(rec_sl, rec_sl)
            elseif size(ren_sl, 2) == 1 && size(rec_sl, 2) == 2
                ren_sl = hcat(ren_sl, ren_sl)
            end
            fade_edges!(rec_sl, fm)
            fade_edges!(ren_sl, fm)
            peak = max(maximum(abs, rec_sl), maximum(abs, ren_sl), 1e-12)
            gain = 10^(-1.0 / 20.0) / peak
            rec_sl .*= gain
            ren_sl .*= gain
            gap = zeros(round(Int, 0.6 * fm), size(rec_sl, 2))
            pair = vcat(rec_sl, gap, ren_sl)
            stem = @sprintf("%s_%d", ctx_name, rank)
            write_wav(joinpath(EXCERPTS66, stem * "_rec.wav"), rec_sl, fm)
            write_wav(joinpath(EXCERPTS66, stem * "_ren.wav"), ren_sl, fm)
            write_wav(joinpath(EXCERPTS66, stem * "_pair.wav"), pair, fm)
            line = @sprintf("%-16s t=%.1f..%.1fs (lag %+.0fms)  active=%3d frames  signed=%+6.2f dB  |err|=%.2f dB  piece=%s",
                            stem, c.start, c.stop, 1000c.lag, c.frames, c.mean_signed, c.mean_err, c.id)
            println(line)
            push!(readme, line)
        end
    end
    open(joinpath(EXCERPTS66, "README.txt"), "w") do io
        foreach(l -> println(io, l), readme)
    end
    println("Wrote excerpts to $EXCERPTS66")
end

(isinteractive() || abspath(PROGRAM_FILE) != @__FILE__) || begin
    cmd = get(ARGS, 1, "")
    cmd == "render" ? render66(; render_options66(ARGS[2:end])...) :
    cmd == "measure" ? measure66() :
    cmd == "excerpts" ? excerpts66(ARGS[2:end]) :
    error("usage: t066_context.jl render [--model DIR] [--variant TEXT] | measure | excerpts [context ...]")
end
