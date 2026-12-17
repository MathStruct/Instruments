# T-012: soundboard radiation responses — the residual of the recordings after the fitted
# reference piano. Decisions D1–D6 (maintainer, 2026-12-06) on
# docs/backlog/piano/t-012-spike-soundboard-radiation-responses.md.
#
#   julia --project=training -t 4 training/scripts/t012_soundboard.jl align     # D2 (c), D3: four keys, reference vs refit (~1 min)
#   julia --project=training -t 4 training/scripts/t012_soundboard.jl residual  # D3′, D2 (a): every fitted sample
#
# Needs the Salamander samples and the committed results (t038_partials.csv, curves). Output:
# training/results/salamander/t012_align.csv, t012_align_bands.csv, t012_residual.csv,
# t012_residual_bands.csv (CC BY 4.0); residuals (wav) and the per-partial fits in data/t012/.

include(joinpath(@__DIR__, "t007_reference_piano.jl"))

using InstrumentsTraining.Piano.Soundboard
using FFTW: rfft
using InstrumentsTraining.Piano.ReferencePiano: contact_s, f0_of, B_of, mode_freq, partial_freq, rates

const OUT12 = joinpath(ROOT, "data", "t012")
const ALIGN_KEYS = ["C1", "C3", "C4", "C6"]            # D2 (c)
const SPANS = ((0.0, 0.05), (0.05, 0.3), (0.3, 2.0))   # s after the onset (D2)
const SPAN_NAMES = ("0–50 ms", "50–300 ms", "0.3–2 s")
const XCORR_S = 0.05                                    # D3 (a): the first 50 ms are correlated …
const MAXLAG_S = 0.002                                  # … within ±2 ms
const TAIL = 4096                                       # rendered past the end, cut after the shift

"The fitted onset (s from the window start) of each sample in `t038_partials.csv`."
function onsets38()
    d = Dict{Tuple{String,Int},Float64}()
    for r in read_csv(PARTIALS38)
        d[(r["note"], parse(Int, r["velocity"]))] = num(r, "t_on_ms") / 1000
    end
    return d
end

"""
    residuals(T, note, vel, ton) -> NamedTuple

One sample: the recording from its window start (T-037's: the earlier mic's onset − `PRE`),
the reference note struck at the fitted onset `ton`, shifted per mic by `fine_shift` over the
first 50 ms (D3 (a)); and the best case (D3 (b)): the same modes and contact refitted to the
first 2 s per mic, at the shifted onset.
"""
function residuals(T, note, vel, ton)
    x, fs = read_wav(joinpath(SAMPLES, "$(note)v$(vel).wav"))
    @assert fs == FS
    ons = [find_onset(view(x, :, c), fs) for c in 1:2]
    s0 = max(1, minimum(ons) - round(Int, PRE * fs))
    t0 = round(Int, ton * fs)                       # 0-based sample of the note-on in the window
    on = t0 + 1                                     # its 1-based index
    N = min(on + round(Int, SPANS[end][2] * fs), size(x, 1) - s0 + 1)
    k = note_midi(note); v = layer_vel(vel); i = k - FIRST_KEY + 1
    y = render_events(T, [Event(t0, ON, k, v)], N + TAIL)
    L = contact_s(T, k, v) * fs
    m = T.npart[i]
    freqs = vec(T.freq[i, :, 1:m]); rates = vec(T.decay[i, :, 1:m])
    lag = round(Int, MAXLAG_S * fs)
    xc = round(Int, XCORR_S * fs)
    rec = zeros(N, 2); ref = zeros(N, 2); fit = zeros(N, 2); d = zeros(2)
    for c in 1:2
        xr = Float64.(x[s0:s0+N-1, c])
        r = max(1, on - lag):on+xc
        d[c] = fine_shift(xr[r], y[r, c]; maxlag = lag)
        ref[:, c] .= frac_shift(y[:, c], d[c])[1:N]
        fit[:, c] .= first(mode_refit(xr, fs, freqs, rates, on + d[c], L))
        rec[:, c] .= xr
    end
    return (; note, vel, key = k, fs, on, rec, ref, fit, shift = d, contact_ms = 1000L / fs)
end

function align()
    T, _ = build_tables()
    ton = onsets38()
    cases = [(n, v) for n in ALIGN_KEYS for v in LAYERS if haskey(ton, (n, v))]
    res = Vector{Any}(undef, length(cases))
    t = @elapsed Threads.@threads :greedy for j in eachindex(cases)
        n, v = cases[j]
        res[j] = residuals(T, n, v, ton[(n, v)])
    end
    @printf("align: %d samples in %.0f s\n", length(res), t)
    mkpath(OUT12)
    bands = third_octaves()
    open(joinpath(T006, "t012_align.csv"), "w") do io
        println(io, "note,velocity,channel,shift_samples,contact_ms,model,span,rec_db,resid_db")
        for r in res, c in 1:2, (name, y) in (("reference", r.ref), ("refit", r.fit))
            lr = span_levels(r.rec[:, c], r.fs, r.on, SPANS)
            le = span_levels(r.rec[:, c] .- y[:, c], r.fs, r.on, SPANS)
            for s in eachindex(SPANS)
                @printf(io, "%s,%d,%d,%.3f,%.3f,%s,%s,%.2f,%.2f\n", r.note, r.vel, c, r.shift[c], r.contact_ms, name,
                        SPAN_NAMES[s], lr[s], le[s])
            end
        end
    end
    open(joinpath(T006, "t012_align_bands.csv"), "w") do io
        println(io, "note,velocity,channel,model,span,band_hz,rec_db,resid_db")
        for r in res, c in 1:2, (name, y) in (("reference", r.ref), ("refit", r.fit)), s in eachindex(SPANS)
            a, b = SPANS[s]
            rr = r.on+round(Int, a * r.fs):min(size(r.rec, 1), r.on + round(Int, b * r.fs) - 1)
            br = band_levels(r.rec[:, c], r.fs, rr, bands)
            be = band_levels(r.rec[:, c] .- y[:, c], r.fs, rr, bands)
            for (q, fc) in enumerate(bands)
                @printf(io, "%s,%d,%d,%s,%s,%.1f,%.2f,%.2f\n", r.note, r.vel, c, name, SPAN_NAMES[s], fc, br[q], be[q])
            end
        end
    end
    for r in res
        base = joinpath(OUT12, "$(r.note)v$(r.vel)")
        write_wav(base * "_recording.wav", r.rec, r.fs)
        write_wav(base * "_resid_reference.wav", r.rec .- r.ref, r.fs)
        write_wav(base * "_resid_refit.wav", r.rec .- r.fit, r.fs)
    end
    println("\n### Residual energy relative to the recording (dB), reference / refit, mics L | R\n")
    println("| sample | shift L, R (samples) | ", join(SPAN_NAMES, " | "), " |")
    println("| --- | --- | ", join(fill("---", length(SPANS)), " | "), " |")
    for r in res
        cells = map(eachindex(SPANS)) do s
            join(map(1:2) do c
                lr = span_levels(r.rec[:, c], r.fs, r.on, SPANS)[s]
                a = span_levels(r.rec[:, c] .- r.ref[:, c], r.fs, r.on, SPANS)[s] - lr
                b = span_levels(r.rec[:, c] .- r.fit[:, c], r.fs, r.on, SPANS)[s] - lr
                @sprintf("%+.1f / %+.1f", a, b)
            end, " \\| ")
        end
        @printf("| %sv%d | %+.2f, %+.2f | %s |\n", r.note, r.vel, r.shift..., join(cells, " | "))
    end
    println("\nresiduals for listening in $(OUT12)")
end

# ---------------------------------------------------------------------------------------
# residual (D3′): the recording minus the per-partial free refit, every fitted sample

const ADD_PROMINENCE_DB = 10.0       # a partial above the sample's fit is added if its peak stands out this far
const SHARE_HALFWIDTH = 1.5          # Hz: "at a partial" in the 0.3–2 s span (resolution 0.6 Hz)

"""
    starts_for(T, C, rows, k, c, seg, fs) -> (starts, nfit, nadd)

D3′'s starts for MIDI key `k`, mic `c`: the sample's own T-038 parameters for the partials it
fitted (unless its frequency is > 20 cents off the reference's, shifted to the sample's own
fundamental: a mis-tracked partial), the
reference's for the rest of the table; above the table, the curves' partials up to 0.45 fs where
the recording's spectrum (`seg`, from the onset) has a peak `ADD_PROMINENCE_DB` above the
median of its band.
"""
function starts_for(T, C, rows, k, c, seg, fs)
    i = k - FIRST_KEY + 1
    own = Dict(parse(Int, r["n"]) => r for r in rows if r["channel"] == string(c))
    # the table shifted to the sample's own fundamental: a detuned note (C8 is 48 cents above the
    # curves) keeps its fit, a partial that disagrees with the table's spacing does not
    detune = haskey(own, 1) ? num(own[1], "f_hz") / T.freq[i, 1, 1] : 1.0
    starts = PartialStart[]
    nfit = 0
    for n in 1:T.npart[i]
        f = T.freq[i, 1, n]
        f < 0.45fs || break
        r = get(own, n, nothing)
        if r !== nothing && abs(1200log2(num(r, "f_hz") / (detune * f))) < 20
            σp, σs = num(r, "sigma_p"), num(r, "sigma_s")
            push!(starts, PartialStart(num(r, "f_hz"), num(r, "beat_hz"), max(σp, σs), min(σp, σs)))
            nfit += 1
        else
            push!(starts, PartialStart(f, T.freq[i, 3, n] - f, max(T.decay[i, 1, n], T.decay[i, 2, n]), T.decay[i, 2, n]))
        end
    end
    f0 = f0_of(C, k)
    P = abs2.(rfft(seg)); M = length(seg)
    df = fs / M
    nadd = 0
    for n in T.npart[i]+1:10_000
        f = partial_freq(C, k, n)
        f < 0.45fs || break
        w = max(1.0, f * (exp2(5 / 1200) - 1))
        near = max(1, floor(Int, (f - w) / df)):ceil(Int, (f + w) / df)
        band = max(1, floor(Int, (f - f0 / 2) / df)):ceil(Int, (f + f0 / 2) / df)
        last(near) < length(P) && last(band) < length(P) || break
        10log10(maximum(P[near .+ 1]) / med(P[band .+ 1])) >= ADD_PROMINENCE_DB || continue
        σp, σs = rates(C, k, n)
        push!(starts, PartialStart(f, 0.0, max(σp, σs), min(σp, σs)))
        nadd += 1
    end
    return starts, nfit, nadd
end

"The share `partial_share` would give for white noise: the bins within `SHARE_HALFWIDTH` of the partials."
noise_share(freqs, fs, n) = min(1.0, length(freqs) * (2SHARE_HALFWIDTH + fs / n) / (fs / 2))

# per sample: the residual and the recording's excerpt as float wav (32 bit), the fits as CSV
# (`cache`: a header line `note,vel,key,fs,on,secs,nfit1,nadd1,nfit2,nadd2`, then one line per fit)
function save_sample(path, q; out = OUT12)
    base = joinpath(out, "resid", "$(q.note)v$(q.vel)")
    write_wav(base * ".wav", q.r, q.fs; bits = 32, float = true)
    write_wav(base * "_recording.wav", q.rec, q.fs; bits = 32, float = true)
    open(path * ".tmp", "w") do io
        println(io, join((q.note, q.vel, q.key, q.fs, q.on, q.secs, q.info[1].nfit, q.info[1].nadd, q.info[2].nfit, q.info[2].nadd), ","))
        for c in 1:2, p in q.info[c].fits
            println(io, join((c, repr(p.f), repr(p.beat), repr(p.σp), repr(p.σs),
                              (repr(x) for a in p.a for x in (real(a), imag(a)))..., repr(p.band_resid_db)), ","))
        end
    end
    mv(path * ".tmp", path; force = true)              # a killed run leaves no half-written cache
end

function load_sample(path; out = OUT12)
    lines = readlines(path)
    h = split(lines[1], ",")
    fits = [PartialFit[], PartialFit[]]
    for l in lines[2:end]
        v = split(l, ",")
        x = parse.(Float64, v[2:end])
        push!(fits[parse(Int, v[1])], PartialFit(x[1:4]..., (complex(x[5], x[6]), complex(x[7], x[8]), complex(x[9], x[10])), x[11]))
    end
    note = String(h[1]); vel = parse(Int, h[2])
    base = joinpath(out, "resid", "$(note)v$(vel)")
    r, _ = read_wav(base * ".wav"); rec, _ = read_wav(base * "_recording.wav")
    info = [(; nfit = parse(Int, h[6+2c-1]), nadd = parse(Int, h[6+2c]), fits = fits[c]) for c in 1:2]
    return (; note, vel, key = parse(Int, h[3]), fs = parse(Float64, h[4]), on = parse(Int, h[5]),
            rec = Float64.(rec), r = Float64.(r), info, secs = parse(Float64, h[6]))
end

function residual()
    T, _ = build_tables()
    C = curves()
    ton = onsets38()
    rows38 = read_csv(PARTIALS38)
    byrow = Dict{Tuple{String,Int},Vector{Any}}()
    for r in rows38
        push!(get!(byrow, (r["note"], parse(Int, r["velocity"])), []), r)
    end
    cases = sort(collect(keys(ton)); by = q -> (note_midi(q[1]), q[2]))
    bands = third_octaves()
    res = Vector{Any}(undef, length(cases))
    mkpath(joinpath(OUT12, "resid")); mkpath(joinpath(OUT12, "cache"))
    t = @elapsed Threads.@threads :greedy for j in eachindex(cases)
        note, vel = cases[j]
        cache = joinpath(OUT12, "cache", "$(note)v$(vel).csv")
        if isfile(cache)                                   # resumable: a finished sample is read back
            res[j] = load_sample(cache)
            continue
        end
        t1 = time()
        x, fs = read_wav(joinpath(SAMPLES, "$(note)v$(vel).wav"))
        ons = [find_onset(view(x, :, c), fs) for c in 1:2]
        s0 = max(1, minimum(ons) - round(Int, PRE * fs))
        t0 = ton[(note, vel)] * fs + 1                    # fractional 1-based index of the strike
        on = round(Int, t0)
        N = min(on + round(Int, SPANS[end][2] * fs), size(x, 1) - s0 + 1)
        k = note_midi(note); v = layer_vel(vel)
        L = contact_s(T, k, v) * fs
        rec = zeros(N, 2); r = zeros(N, 2)
        info = Any[]
        for c in 1:2
            xr = Float64.(x[s0:s0+N-1, c])
            st, nfit, nadd = starts_for(T, C, byrow[(note, vel)], k, c, xr[ceil(Int, t0):end], fs)
            y, fits = partial_refit(xr, fs, t0, L, st; halfwidth = f0_of(C, k) / 2)
            rec[:, c] .= xr; r[:, c] .= xr .- y
            push!(info, (; nfit, nadd, fits))
        end
        res[j] = (; note, vel, key = k, fs, on, rec, r, info, secs = time() - t1)
        save_sample(cache, res[j])
        @printf("  %sv%d: %d+%d / %d+%d partials, %.0f s\n", note, vel, info[1].nfit, info[1].nadd, info[2].nfit,
                info[2].nadd, time() - t1)
        flush(stdout)
    end
    @printf("residual: %d samples in %.0f s\n", length(res), t)
    open(joinpath(OUT12, "fits.csv"), "w") do io
        println(io, "note,velocity,channel,i,f_hz,beat_hz,sigma_p,sigma_s,a_p_db,a_s_db,a_b_db,band_resid_db")
        for q in res, c in 1:2, (i, p) in enumerate(q.info[c].fits)
            @printf(io, "%s,%d,%d,%d,%.5f,%.5f,%.4f,%.4f,%.2f,%.2f,%.2f,%.2f\n", q.note, q.vel, c, i, p.f, p.beat, p.σp, p.σs,
                    (20log10(abs(a) + 1e-300) for a in p.a)..., p.band_resid_db)
        end
    end
    open(joinpath(T006, "t012_residual.csv"), "w") do io
        println(io, "note,velocity,channel,partials_own,partials_added,span,rec_db,resid_db,share_at_partials,share_noise")
        for q in res, c in 1:2
            lr = span_levels(q.rec[:, c], q.fs, q.on, SPANS)
            le = span_levels(q.r[:, c], q.fs, q.on, SPANS)
            freqs = [p.f for p in q.info[c].fits]
            for s in eachindex(SPANS)
                sh = sn = NaN
                if s == length(SPANS)
                    a, b = SPANS[s]
                    rr = q.on+round(Int, a * q.fs):min(size(q.r, 1), q.on + round(Int, b * q.fs) - 1)
                    sh = partial_share(q.r[:, c], q.fs, rr, freqs; halfwidth = SHARE_HALFWIDTH)
                    sn = noise_share(freqs, q.fs, length(rr))
                end
                @printf(io, "%s,%d,%d,%d,%d,%s,%.2f,%.2f,%.3f,%.3f\n", q.note, q.vel, c, q.info[c].nfit, q.info[c].nadd,
                        SPAN_NAMES[s], lr[s], le[s], sh, sn)
            end
        end
    end
    open(joinpath(T006, "t012_residual_bands.csv"), "w") do io
        println(io, "note,velocity,channel,span,band_hz,rec_db,resid_db")
        for q in res, c in 1:2, s in eachindex(SPANS)
            a, b = SPANS[s]
            rr = q.on+round(Int, a * q.fs):min(size(q.r, 1), q.on + round(Int, b * q.fs) - 1)
            br = band_levels(q.rec[:, c], q.fs, rr, bands)
            be = band_levels(q.r[:, c], q.fs, rr, bands)
            for (i, fc) in enumerate(bands)
                @printf(io, "%s,%d,%d,%s,%.1f,%.2f,%.2f\n", q.note, q.vel, c, SPAN_NAMES[s], fc, br[i], be[i])
            end
        end
    end
    println("\n### Residual energy relative to the recording (dB), median over layers and mics [min, max]\n")
    println("| key | partials own + added | ", join(SPAN_NAMES, " | "), " | at partials, 0.3–2 s (noise would be) |")
    println("| --- | --- | ", join(fill("---", length(SPANS)), " | "), " | --- |")
    for k in sort(unique(q.key for q in res))
        qs = filter(q -> q.key == k, res)
        cells = map(eachindex(SPANS)) do s
            d = [span_levels(q.r[:, c], q.fs, q.on, SPANS)[s] - span_levels(q.rec[:, c], q.fs, q.on, SPANS)[s] for q in qs for c in 1:2]
            @sprintf("%+.1f [%+.0f, %+.0f]", med(d), minimum(d), maximum(d))
        end
        sh = Float64[]; sn = Float64[]
        for q in qs, c in 1:2
            a, b = SPANS[end]
            rr = q.on+round(Int, a * q.fs):min(size(q.r, 1), q.on + round(Int, b * q.fs) - 1)
            freqs = [p.f for p in q.info[c].fits]
            push!(sh, partial_share(q.r[:, c], q.fs, rr, freqs; halfwidth = SHARE_HALFWIDTH))
            push!(sn, noise_share(freqs, q.fs, length(rr)))
        end
        @printf("| %s | %d + %d | %s | %.2f (%.2f) |\n", qs[1].note, med(q.info[1].nfit for q in qs), med(q.info[1].nadd for q in qs),
                join(cells, " | "), med(sh), med(sn))
    end
    println("\nresiduals in $(joinpath(OUT12, "resid")), fits in $(joinpath(OUT12, "fits.csv"))")
end

function main12(args)
    mode = isempty(args) ? "align" : args[1]
    mode == "align" ? align() : mode == "residual" ? residual() : error("unknown mode $mode (align, residual)")
end

if abspath(PROGRAM_FILE) == @__FILE__
    main12(ARGS)
end
