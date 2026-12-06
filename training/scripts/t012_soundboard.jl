# T-012: soundboard radiation responses — the residual of the recordings after the fitted
# reference piano. Decisions D1–D6 (maintainer, 2026-12-06) on
# docs/backlog/piano/t-012-spike-soundboard-radiation-responses.md.
#
#   julia --project=training -t 4 training/scripts/t012_soundboard.jl align   # D2 (c), D3: four keys, reference vs refit (~2 min)
#
# Needs the Salamander samples and the committed results (t038_partials.csv, curves). Output:
# training/results/salamander/t012_align.csv, t012_align_bands.csv (CC BY 4.0); residuals for
# listening in data/t012/.

include(joinpath(@__DIR__, "t007_reference_piano.jl"))

using InstrumentsTraining.Soundboard
using InstrumentsTraining.ReferencePiano: contact_s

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

function main12(args)
    mode = isempty(args) ? "align" : args[1]
    mode == "align" ? align() : error("unknown mode $mode (align)")
end

if abspath(PROGRAM_FILE) == @__FILE__
    main12(ARGS)
end
