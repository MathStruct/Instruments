# E-009: listening clips of the two electric pianos made from published values, and their harmonics
# beside free recordings. The comparison is a report: no value is tuned to it.
#
#   julia -t4 --project=training training/scripts/e009_clips.jl [out]
#
# Writes WAV files to `out` (default data/e009). The comparison needs ffmpeg and data/jrhodes3d
# (J. Learman, CC BY 4.0) and data/sullivan_ep200 (G. Sullivan, CC BY 3.0); it is left out without.

using InstrumentsTraining.PublishedPianos, InstrumentsTraining.BarAnalysis, InstrumentsTraining.Wav
using Printf

const ROOT = joinpath(@__DIR__, "..", "..")
const FS = 44_100

"Notes `keys` in turn, one every `step` s."
line(keys, velocity, step; hold = 0.9, at = 0.0) =
    [PlayedNote(k, velocity, at + (i - 1) * step, at + (i - 1 + hold) * step) for (i, k) in enumerate(keys)]

chord(keys, velocity, on, off) = [PlayedNote(k, velocity, on, off) for k in keys]

"Each clip: name, notes, pedal, seconds."
function clips(lo, hi)
    keyboard = line(lo:3:hi, 80, 0.45)
    sweep = [PlayedNote(k, v, 1.5 * (i - 1) + 12.5 * (j - 1), 1.5 * i - 0.2 + 12.5 * (j - 1))
             for (j, k) in enumerate((41, 60, 79)) for (i, v) in enumerate((15, 30, 45, 60, 75, 90, 108, 127))]
    # Four bars of slow chords with a bass, at three loudnesses, then a figure on top.
    chords = [(41, (57, 60, 64, 67)), (46, (56, 60, 62, 67)), (39, (55, 58, 62, 65)), (44, (55, 58, 60, 63))]
    played, pedal = PlayedNote[], Tuple{Float64,Float64}[]
    for (round_, v) in enumerate((50, 80, 112)), (i, (bass, upper)) in enumerate(chords)
        t = 2.0 * (4 * (round_ - 1) + i - 1)
        push!(played, PlayedNote(bass, v, t, t + 1.2))
        append!(played, chord(upper, v - 8, t + 0.02, t + 0.7))
        append!(played, chord(upper[2:4], v - 14, t + 1.25, t + 1.6))
        push!(pedal, (t + 0.15, t + 1.9))
    end
    top = [(72, 0.0), (75, 0.25), (79, 0.5), (77, 1.0), (75, 1.25), (72, 1.5), (74, 2.0), (77, 2.5), (74, 3.0), (70, 3.5),
        (72, 4.0), (70, 4.25), (67, 4.5), (70, 5.0), (72, 5.5), (75, 6.0), (72, 6.5), (70, 7.0)]
    append!(played, [PlayedNote(k, 100, 16 + t, 16 + t + 0.22) for (k, t) in top])
    return [("keyboard", keyboard, [], last(keyboard).off + 1.5), ("loudness", sweep, [], 38.0),
        ("chords", played, pedal, 27.0)]
end

function render_clips(model, name, out)
    lo, hi = model.first, model.first + length(model.keys) - 1
    done = [(n, render_notes(model, notes, FS, dur; pedal)) for (n, notes, pedal, dur) in clips(lo, hi)]
    # One gain for all clips of an instrument, so that they compare.
    top = maximum(maximum(abs, x) for (_, x) in done)
    for (n, x) in done
        write_wav(joinpath(out, "$name-$n.wav"), 0.8 .* x ./ top, FS)
        @printf("%s-%s.wav  %.1f s, peak %.1f dB, mean %.1f dB\n", name, n, length(x) / FS,
            20log10(0.8maximum(abs, x) / top), 20log10(0.8sqrt(sum(abs2, x) / length(x)) / top))
    end
end

function read_flac(path)
    raw = read(`ffmpeg -v error -i $path -ac 1 -ar $FS -f f32le -`)
    return Float64.(reinterpret(Float32, raw))
end

"Levels of harmonics 2–5 in dB over the first, averaged over 0.2–0.6 s."
function harmonics(x, m)
    l = harmonic_lines(x, FS, 440 * 2^((m - 69) / 12))
    use = findall(t -> 0.2 <= t <= 0.6, l.t)
    a = [sum(l.amp[use, k]) / length(use) for k in axes(l.amp, 2)]
    return 20log10.(a[2:end] ./ a[1])
end

function compare(model, m, velocity, path)
    x = [zeros(500); render_notes(model, [PlayedNote(m, velocity, 0.0, 2.0)], FS, 1.5)]
    show_(h) = join([@sprintf("%6.1f", v) for v in h], " ")
    println("  key $m  model v$velocity ", show_(harmonics(x, m)), "   recording ", show_(harmonics(read_flac(path), m)))
end

function main(out)
    mkpath(out)
    tine, reed = tine_piano(), reed_piano()
    render_clips(tine, "tine-piano", out)
    render_clips(reed, "reed-piano", out)
    for model in (tine, reed)
        println("\n", model.name)
        foreach(v -> println("  ", rpad(v.status, 9), v.name, ": ", v.value), model.values)
    end
    rhodes = joinpath(ROOT, "data", "jrhodes3d")
    wurli = joinpath(ROOT, "data", "sullivan_ep200", "Wurlitzer EP200", "Samples")
    if isdir(rhodes)
        println("\nharmonics 2-5 in dB over the first, jRhodes3d (its equaliser is unknown): loudest, then a soft layer")
        files = [joinpath(d, f) for (d, _, fs) in walkdir(rhodes) for f in fs if endswith(f, ".flac")]
        for m in (29, 40, 50, 59, 65, 76, 86), (layer, v) in ((1, 127), (4, 45))
            f = filter(p -> occursin(Regex("_0*$(m)__.*_$(layer)\\.flac\$"), basename(p)), files)
            isempty(f) || compare(tine, m, v, first(f))
        end
    end
    if isdir(wurli)
        println("\nthe same, Sullivan's EP200 series (chain unknown): ff or f, then pp or mp")
        for (n, m) in (("a1", 33), ("e3", 52), ("ab3", 56), ("db4", 61), ("db5", 73), ("db6", 85)),
            (layers, v) in ((("ff", "f"), 127), (("pp", "mp"), 40))

            k = findfirst(l -> isfile(joinpath(wurli, "$n$l.flac")), layers)
            k === nothing || compare(reed, m, v, joinpath(wurli, "$n$(layers[k]).flac"))
        end
    end
end

main(isempty(ARGS) ? joinpath(ROOT, "data", "e009") : ARGS[1])
