# E-015: swing and rest position of every note of jRhodes3d, in widths of its pickup's bell.
#
#   julia -t4 --project=training training/scripts/e015_jrhodes3d.jl
#
# Needs `data/jrhodes3d` (training/scripts/download.jl) and ffmpeg to read FLAC. The recordings
# went through an unknown equaliser, so every harmonic has a free gain. Samples by J. Learman,
# CC BY 4.0. Writes training/results/epiano/e015_jrhodes3d.csv.

using InstrumentsTraining.BarAnalysis, InstrumentsTraining.NoteAnalysis, Printf

const DIR = joinpath(@__DIR__, "..", "..", "data", "jrhodes3d")
const OUT = joinpath(@__DIR__, "..", "results", "epiano", "e015_jrhodes3d.csv")
const FS = 44_100.0

readflac(path) = Float64.(reinterpret(Float32, read(`ffmpeg -v error -i $path -ac 1 -ar 44100 -f f32le -`)))

function row(path)
    name = basename(path)
    m = match(r"([A-G][#b]?-?\d)", name)
    m === nothing && return nothing
    x = readflac(path)
    l = harmonic_lines(x, FS, et_frequency(note_midi(m[1])))
    a, b = fit_pickup(l; equalised = true), fit_pickup(l)
    modes = upper_modes(x, FS, l)
    (; key = note_midi(m[1]), name, f0 = l.f0, a, b, modes)
end

files = [joinpath(d, f) for (d, _, fs) in walkdir(DIR) for f in fs if endswith(lowercase(f), ".flac") || endswith(lowercase(f), ".wav")]
rows = filter(!isnothing, fetch.([Threads.@spawn(row(f)) for f in files]))
sort!(rows; by = r -> (r.key, r.name))
mkpath(dirname(OUT))
open(OUT, "w") do io
    println(io, "file,key,f0_hz,swing,rest,t60_s,rms_db,values,determined,swing_no_eq,rest_no_eq,rms_no_eq_db,determined_no_eq,upper_ratio_1,upper_db_1,upper_ratio_2,upper_db_2,second_may_mirror_first")
    for r in rows
        fit(p) = p === nothing ? ",,,,," : @sprintf("%.3f,%.3f,%.2f,%.2f,%d,%d", p.swing, p.rest, p.t60, p.rms_db, p.points, p.determined)
        plain = r.b === nothing ? ",,," : @sprintf("%.3f,%.3f,%.2f,%d", r.b.swing, r.b.rest, r.b.rms_db, r.b.determined)
        up(i) = i <= length(r.modes) ? @sprintf("%.3f,%.1f", r.modes[i].f / r.f0, r.modes[i].level_db) : ","
        mirror = length(r.modes) > 1 ? string(Int(r.modes[2].mirror)) : ""
        println(io, join([r.name, r.key, @sprintf("%.3f", r.f0), fit(r.a), plain, up(1), up(2), mirror], ","))
    end
end
print(read(OUT, String))
