# E-008: write the electric pianos' model files.
#
#   julia -t auto --project=training training/scripts/e008_export.jl export VERSION
#   julia -t auto --project=training training/scripts/e008_export.jl fitted VERSION
#   julia --project=training training/scripts/e008_export.jl fixtures
#
# `export` writes the two pianos of E-009, made from published values, to models/electric-piano/;
# `fitted` the Tine Piano of E-016, from the tables that e016_fit.jl wrote.
# Commit the code first: the manifest names the commit. `fixtures` writes the small made-up models
# that the Rust reader is tested with; they describe no instrument.

using InstrumentsTraining.FittedPianos, InstrumentsTraining.PublishedPianos, InstrumentsTraining.EPianoModelFile, InstrumentsTraining.ClavinetString
using SHA

const ROOT = normpath(joinpath(@__DIR__, "..", ".."))
const FIXTURES = joinpath(ROOT, "crates", "electric-piano", "tests", "fixtures")

# Three seconds with what an engine can get wrong: a hard low note, a chord caught by the pedal, a
# key struck again while it sounds, soft notes high up. Keys lie within both pianos.
const NOTES = [PlayedNote(33, 127, 0.0, 0.7), PlayedNote(60, 90, 0.25, 0.8), PlayedNote(64, 80, 0.25, 0.8),
    PlayedNote(67, 70, 0.3, 0.9), PlayedNote(60, 110, 1.25, 1.4), PlayedNote(60, 60, 1.5, 2.6),
    PlayedNote(96, 40, 1.75, 2.0), PlayedNote(45, 100, 2.0, 2.4), PlayedNote(84, 20, 2.25, 2.9)]
const PEDAL = [(0.5, 1.8)]

source(name, used; url = nothing) = merge(
    Dict{String,Any}("name" => name, "license" => "published law or value, cited", "attribution" => "Used for: $used."),
    url === nothing ? Dict{String,Any}() : Dict{String,Any}("url" => url))

const TINE_SOURCES = [
    source("Rhodes Service Manual, CBS Musical Instruments (1979)", "range, strike line, tip hardness, pickup gaps and voicing"),
    source("G. Shear, master's thesis, University of California, Santa Barbara (2011)", "tine lengths, Q of five keys"),
    source("G. Shear & M. Wright, Proc. NIME (2011)", "displacement of the longest and the shortest tine"),
    source("T. Sønderbo, master's thesis, Aalborg University", "two overtone ratios of one tine, quoted from Gabrielli et al. (2020)"),
    source("F. Pfeifle & M. Münster, DAGA 2017, pp. 556-559", "nearly sinusoidal motion of the tip"),
    source("D. Morrin, repair notes on the Rhodes", "inductance and resistance of a Stage piano's pickups")]
const REED_SOURCES = [
    source("Wurlitzer 200/200A service manual, The Wurlitzer Company", "range, load of the reeds' supply"),
    source("F. Pfeifle & M. Münster, DAGA 2017, pp. 556-559", "unequal fall of the capacitance on both sides"),
    source("groupdiy.com, thread \"Wurlitzer 200A preamp\"", "capacitance of the reeds"),
    source("G. Shear, master's thesis, University of California, Santa Barbara (2011)", "Q of five tines, halved for the reeds")]

# The recordings, and what the fitted model keeps of the published one.
const FITTED_SOURCES = [
    Dict{String,Any}("name" => "jRhodes3d", "author" => "Jeff Learman", "license" => "CC-BY-4.0",
        "url" => "https://github.com/sfzinstruments/jlearman.jRhodes3d",
        "attribution" => "jRhodes3d by Jeff Learman (CC BY 4.0), commit 4508215. Changes: decays, rest positions, swings and upper modes were estimated from the recordings and smoothed over the keys; no audio is included."),
    TINE_SOURCES[1], TINE_SOURCES[3], source("G. Shear, master's thesis, University of California, Santa Barbara (2011)", "tine lengths, for the strike point of the third mode"),
    TINE_SOURCES[6]]

table(name) = read_table(joinpath(ROOT, "training", "results", "epiano", name))
fitted_tines() = fitted_tine_piano(table("e016_keys.csv"), table("e016_strokes.csv"))

"`models` holds (model, sources, licence, tasks, largest error over the peak)."
function export_models(version, models)
    isempty(readchomp(`git -C $ROOT status --porcelain -- training/src training/scripts training/results/epiano training/Manifest.toml`)) ||
        error("commit training/ first: the manifest names the commit")
    for (model, sources, license, tasks, max_abs_error_rel_peak) in models
        fit = Dict{String,Any}("commit" => readchomp(`git -C $ROOT rev-parse HEAD`),
            "julia_manifest_sha256" => bytes2hex(open(sha256, joinpath(ROOT, "training", "Manifest.toml"))), "tasks" => tasks)
        dir = joinpath(ROOT, "models", "electric-piano", model.name, version)
        ispath(dir) && error("$dir exists; a committed model never changes in place")
        spec, golden = golden_vectors(model, NOTES, PEDAL; seconds = 3.0, max_abs_error_rel_peak,
            block_sizes = [1, 64, 256, 1000])
        manifest = bar_manifest(model; model_version = version, license, sources, fit, golden = spec)
        println(write_epiano(dir; manifest, tensors = bar_tensors(model), golden))
    end
end

function export_fixtures()
    about = (; model_version = "synthetic", license = "MIT", fit = Dict{String,Any}("commit" => "none",
            "julia_manifest_sha256" => "none", "tasks" => ["E-008"]),
        sources = [Dict{String,Any}("name" => "made up for tests", "license" => "MIT")])
    values = [Value("all", "made up", :estimate, "test")]

    reed = reed_piano()
    piano = typeof(reed)("synthetic-bars", 60, reed.keys[28:30], reed.impulse[28:30], reed.damping[28:30],
        reed.velocity_exponent, reed.contact_exponent, reed.corner, reed.gain[28:30], values)
    spec, golden = golden_vectors(piano, [PlayedNote(60, 100, 0.0, 0.02)], [(0.01, 0.03)]; seconds = 0.05,
        max_abs_error_rel_peak = 1e-3, block_sizes = [64])
    println(write_epiano(joinpath(FIXTURES, "synthetic-bars"); golden, tensors = bar_tensors(piano),
        manifest = bar_manifest(piano; about..., golden = spec)))

    strings = [ClavichordKey(StiffString(length = 0.5 - 0.1i, anvil = 0.08, tension = 100.0, mass = 1e-3, bending = 1e-4),
        Tip(press = 1e-3), [0.03, 0.1], [1.0, 0.8]) for i in 0:2]
    println(write_epiano(joinpath(FIXTURES, "synthetic-strings"); tensors = clavichord_tensors(strings),
        manifest = clavichord_manifest("synthetic-strings", 60, strings; pickups = ["bridge", "centre"], values,
            velocity = (exponent = 1.5, min = 0.3, max = 4.0, lift = 1.0), about...)))
end

if get(ARGS, 1, "") == "export" && length(ARGS) == 2
    tasks = ["E-008", "E-009"]
    export_models(ARGS[2], [(tine_piano(), TINE_SOURCES, "MIT", tasks, 1e-3), (reed_piano(), REED_SOURCES, "MIT", tasks, 1e-3)])
elseif get(ARGS, 1, "") == "fitted" && length(ARGS) == 2
    export_models(ARGS[2], [(fitted_tines(), FITTED_SOURCES, "CC-BY-4.0", ["E-015", "E-016"], 2e-4)])
elseif ARGS == ["fixtures"]
    export_fixtures()
else
    error("usage: e008_export.jl export VERSION | fitted VERSION | fixtures")
end
