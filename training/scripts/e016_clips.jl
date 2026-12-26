# E-016: the fitted Tine Piano beside the recordings and beside the first model, to hear and in numbers.
#
#   julia -t auto --project=training training/scripts/e016_clips.jl
#
# Needs e016_fit.jl's tables, data/jrhodes3d and ffmpeg. Writes to data/e016/ (not in the repository,
# since some files hold the recordings themselves, by J. Learman, CC BY 4.0):
#   pairs-*.wav    each recorded stroke, then the model at the velocity the sampler gives that stroke
#   phrase-*.wav   the same notes on the fitted and on the first model, without the equaliser

using InstrumentsTraining, InstrumentsTraining.BarAnalysis, InstrumentsTraining.BarFit, InstrumentsTraining.NoteAnalysis
using InstrumentsTraining.FittedPianos, InstrumentsTraining.PublishedPianos, FFTW, Printf
using InstrumentsTraining.Wav: write_wav
using Statistics: median

const DIR = joinpath(@__DIR__, "..", "..", "data", "jrhodes3d", "jRhodes3d-mono")
const OUT = mkpath(joinpath(@__DIR__, "..", "..", "data", "e016"))
const RESULTS = joinpath(@__DIR__, "..", "results", "epiano")
const FS = 44_100.0
readflac(path) = Float64.(reinterpret(Float32, read(`ffmpeg -v error -i $path -ac 1 -ar 44100 -f f32le -`)))
mid(v) = median(v)

fitted = fitted_tine_piano(read_table(joinpath(RESULTS, "e016_keys.csv")), read_table(joinpath(RESULTS, "e016_strokes.csv")))
first_model = tine_piano()
velocity = Dict(1 => 119.5, 2 => 103.5, 3 => 84.0, 4 => 60.0, 5 => 24.0)

notes = map(filter(endswith(".flac"), readdir(DIR; join = true))) do path
    m = match(r"_([A-G][#b]?-?\d)_(\d)\.flac$", basename(path))
    key, layer = note_midi(m[1]), parse(Int, m[2])
    x = readflac(path)
    l = harmonic_lines(x, FS, et_frequency(key); harmonics = 10)
    (; key, layer, x, onset = l.onset, s = stroke(key, layer, l))
end
strokes = [n.s for n in notes]
bars_of(model) = Dict(s.key => (k = model.keys[s.key-model.first+1]; (k.rest, 3log(10) / k.t60[1])) for s in strokes)
# Each model with the equaliser that suits it best over all strokes, found the same way. It stands for
# the whole chain, so the model's own passive network is taken out again below.
equalisers = Dict(map((fitted, first_model)) do model
    bars = bars_of(model)
    fit = polish(strokes, fit_keyboard(strokes; bars); bars)
    model.name => (f -> equaliser(fit, f))
end)

"One stroke of a model through its equaliser, 0.1 s of silence before it."
function played(model, key, layer, seconds)
    x = [zeros(4410); render_notes(model, [PlayedNote(key, velocity[layer], 0.0, 1e3)], FS, seconds)]
    X = rfft([x; zeros(length(x))])
    for k in 2:length(X)
        f = (k - 1) * FS / 2length(x)
        X[k] *= 10^(equalisers[model.name](f) / 20) * abs(1 + im * f / model.corner)
    end
    return irfft(X, 2length(x))[1:length(x)]
end

println("As played: the swing comes from the velocity, only the volume of each stroke is free.")
println("These strokes were in the fit; for unseen ones see e016_fit.jl. A5 to C7 have no layer 1: there the")
println("sampler's layer 2 also serves velocities 112-127, but it counts as 103.5 here.")
println("model | register | median |error| of a stroke's harmonics 1-5 over the first 2 s, averaged over the strokes, dB")
for model in (fitted, first_model)
    errors = Dict{Int,Vector{Float64}}()
    for n in notes
        y = played(model, n.key, n.layer, 2.3)
        l = harmonic_lines(y, FS, et_frequency(n.key))
        e = [20log10(l.amp[argmin(abs.(l.t .- t)), k] + 1e-12) - n.s.level[i, k]
             for (i, t) in enumerate(n.s.t) if t < 2 for k in 1:min(5, size(l.amp, 2)) if !isnan(n.s.level[i, k])]
        isempty(e) || push!(get!(errors, n.key, Float64[]), mid(abs.(e .- mid(e))))
    end
    for (name, range) in (("F1-A2", 29:45), ("D3-F4", 50:65), ("B4-C7", 71:96), ("all", 29:96))
        @printf("%-22s | %-5s | %5.2f\n", model.name, name, (v = reduce(vcat, [v for (k, v) in errors if k in range]); sum(v) / length(v)))
    end
end

loud(x) = 0.5 .* x ./ maximum(abs, x)
for key in (29, 40, 50, 59, 71)
    parts = Vector{Float64}[]
    for n in filter(n -> n.key == key, notes)
        cut = min(length(n.x), n.onset + round(Int, 2.5FS))
        a = n.x[max(1, n.onset - 441):cut]
        fade = min(4410, length(a))
        a[end-fade+1:end] .*= range(1, 0; length = fade)
        b = played(fitted, key, n.layer, 2.5)
        b[end-4409:end] .*= range(1, 0; length = 4410)
        append!(parts, [loud(a), zeros(4410), loud(b), zeros(13230)])
    end
    write_wav(joinpath(OUT, "pairs-$key.wav"), reduce(vcat, parts), 44_100)
end
phrase = PlayedNote[]
for (i, (chord, v)) in enumerate((((40, 55, 59, 62, 66), 70), ((45, 55, 60, 64, 67), 85), ((38, 54, 57, 60, 64), 100), ((43, 53, 59, 62, 69), 115)))
    append!(phrase, [PlayedNote(k, v, 2.0(i - 1), 2.0i - 0.1) for k in chord])
end
append!(phrase, [PlayedNote(k, v, 8.2 + 0.3(i - 1), 8.45 + 0.3(i - 1)) for (i, (k, v)) in enumerate(zip((64, 67, 71, 74, 76, 79, 83, 86, 88, 91), (50, 60, 70, 80, 90, 100, 110, 120, 125, 127)))])
append!(phrase, [PlayedNote(k, v, 11.6 + 0.8(i - 1), 12.35 + 0.8(i - 1)) for (i, (k, v)) in enumerate(zip((28, 33, 28, 40), (60, 90, 120, 127)))])
for model in (fitted, first_model)
    write_wav(joinpath(OUT, "phrase-$(model.name).wav"), loud(render_notes(model, phrase, FS, 16.0)), 44_100)
end
println("clips in ", normpath(OUT))
