# julia --project=training -t 8 training/scripts/t091_pulses.jl inputDir outputDir
#
# T-091: reads a coupled physical v8 model (default source: models/piano/salamander-c5-physical/
# 2026-12-10), computes the coupled hammer's force pulses (88 keys x 17 velocities x 480 samples
# at 48 kHz, velocities 1, 8:8:120, 127) and writes a format v11 model with every original tensor
# kept plus `hammer.pulse`. Only format_version and model_version change in the manifest.
using InstrumentsTraining.Piano.PianoModelFile: validate_piano_model, write_piano_model,
    PULSE_VELOCITIES, PULSE_SAMPLES
using InstrumentsTraining.Piano.PhysicalPiano: hammer_pulses
using LinearAlgebra: BLAS
include(joinpath(@__DIR__, "t058_physical.jl"))   # physical_from_f32_tensors (module T058)

const PULSE_FS = 48000
const PULSE_MODEL_VERSION = "2026-12-14"

function main(input, output)
    BLAS.set_num_threads(1)
    src = validate_piano_model(input)
    src.manifest["model"] == "physical" && src.manifest["format_version"] == 8 ||
        error("t091_pulses.jl expects a physical format v8 model, got format_version $(src.manifest["format_version"])")
    model = T058.physical_from_f32_tensors(src.tensors, src.manifest)
    nk = length(model.keys)
    nk == 88 || error("expected 88 keys, got $nk")
    # 88 keys x 17 velocities simulations, spread over the threads
    table = zeros(Float32, nk, length(PULSE_VELOCITIES), PULSE_SAMPLES)
    Threads.@threads for i in 1:nk
        one = typeof(model)([model.keys[i]], model.soundboard, model.velocity_law,
            model.half_pedal_start, model.half_pedal_end, model.phantom, model.strings)
        table[i:i, :, :] = hammer_pulses(one, PULSE_VELOCITIES, PULSE_SAMPLES, PULSE_FS)
    end
    all(isfinite, table) && all(>=(0), table) || error("non-finite or negative hammer force")
    tensors = copy(src.tensors)
    haskey(tensors, "hammer.pulse") && error("input already has hammer.pulse")
    tensors["hammer.pulse"] = table
    manifest = deepcopy(src.manifest)
    delete!(manifest, "tensors")
    manifest["format_version"] = 11
    manifest["model_version"] = PULSE_MODEL_VERSION
    golden = src.golden
    golden["output"] = T058.render_physical_golden(model, tensors, manifest,
        golden["events.sample"], golden["events.kind"], golden["events.key"],
        golden["events.velocity"], size(golden["output"], 1), PULSE_FS)
    write_piano_model(output; tensors, manifest, golden)
    out = validate_piano_model(output)
    for (k, A) in src.tensors
        out.tensors[k] == A || error("tensor $k changed")
    end
    println("wrote ", output, ": ", length(out.tensors), " tensors, hammer.pulse ", size(out.tensors["hammer.pulse"]),
        ", peak force ", maximum(table), " N")
end

abspath(PROGRAM_FILE) == (@__FILE__) && (length(ARGS) == 2 || error("usage: t091_pulses.jl inputDir outputDir"); main(abspath(ARGS[1]), abspath(ARGS[2])))
