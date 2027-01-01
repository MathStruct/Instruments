# cargo build --release -p instruments-demos
# julia --project=training training/scripts/t144_bands.jl > /tmp/t144.csv
# Requires the Salamander V3 48 kHz samples. Diagnostic swaps never ship.
module T144Bands

using FFTW: rfft
using InstrumentsTraining: read_model
using InstrumentsTraining.Piano.PianoModelFile: write_piano_model
using InstrumentsTraining.Wav: read_wav
import InstrumentsTraining.Piano.LiteraturePiano as LP

const RATE = 48000
const KEYS = (36, 48, 72, 84, 96)
const SAMPLES = joinpath(LP.ROOT, "data/salamander/samples/SalamanderGrandPianoV3_48khz24bit/48khz24bit")
const SWAPS = ("hammer", "loss", "board", "gamma", "mass", "coupling",
               "coupling_loss", "coupling_board", "stiff")

function spectrum(x)
    n = size(x, 1)
    window = sinpi.((0:n-1) ./ (n-1)).^2
    power = vec(sum(abs2, rfft(x .* window, 1); dims=2))
    power[2:end-1] .*= 2
    edges = [cld(f*n, RATE)+1 for f in (1000, 2000, 4000, 8000)]
    bands = [sum(@view power[edges[j]:edges[j+1]-1]) for j in 1:3]
    bands, sum(power)
end

function share(x)
    bands, total = spectrum(x)
    10 .* log10.(bands ./ total)
end

function metrics(x)
    # Nine 100 ms windows centred about the fifth. Convert log power slope
    # to amplitude decay (/s) with -1/2, using centred least squares.
    times = collect(-4:4) ./ 10
    logs = [log.(first(spectrum(@view x[4800i+1:4800(i+1), :]))) for i in 1:9]
    decay = -sum(times .* logs) / (2sum(abs2, times))
    vcat(share(x[1:4800, :]), share(x[4801:RATE, :]), decay)
end

function measure(path)
    x, rate = read_wav(path)
    rate == RATE && size(x, 2) == 2 && all(isfinite, x) || error("invalid audio: $path")
    peak = maximum(abs, x)
    start = findfirst(i -> max(abs(x[i,1]), abs(x[i,2])) > 0.01peak, axes(x,1))
    !isnothing(start) && start+RATE-1 <= size(x,1) || error("silent or short: $path")
    y = metrics(@view x[start:start+RATE-1, :])
    all(isfinite, y) || error("invalid band power: $path")
    y
end

function swap(dir, original, donor, tag)
    tag in SWAPS || error("unknown swap $tag")
    t, m = copy(original.tensors), copy(original.manifest)
    delete!(m, "golden")
    delete!(m, "tensors")
    # PhysicalExport lays out [key, string, polarisation, partial].
    for table in (t, donor.tensors), field in ("freq_hz", "bridge_gamma", "sigma_int", "sigma_damped")
        size(table["partial.$field"]) == (88, 3, 2, 60) || error("unexpected v8 layout")
    end
    if tag != "stiff"
        m["license"] = donor.manifest["license"]
        m["sources"] = vcat(m["sources"], donor.manifest["sources"])
    end
    if tag == "hammer"
        for field in ("hammer_mass_kg", "felt_k", "felt_p", "felt_alpha", "width_ratio")
            t["key.$field"] = donor.tensors["key.$field"]
        end
    end
    if tag == "mass" || startswith(tag, "coupling")
        t["key.modal_mass_kg"] = donor.tensors["key.modal_mass_kg"]
    end
    both = (t["partial.freq_hz"] .> 0) .& (donor.tensors["partial.freq_hz"] .> 0)
    for field in ("bridge_gamma", "sigma_int", "sigma_damped")
        replace_field = field == "bridge_gamma" ?
            (tag == "gamma" || startswith(tag, "coupling")) : endswith(tag, "loss")
        if replace_field
            k = "partial.$field"
            t[k] = ifelse.(both, donor.tensors[k], t[k])
        end
    end
    if endswith(tag, "board")
        for (k,v) in donor.tensors
            startswith(k, "soundboard.") && (t[k] = v)
        end
        for field in ("coupled_soundboard_modes", "soundboard_modes", "bridge")
            m[field] = donor.manifest[field]
        end
    elseif tag == "stiff"
        gamma = t["partial.bridge_gamma"]
        b = 10.0 .^ Float64.(t["curve.log10_B.values"])
        n = reshape(1:size(gamma,4), 1, 1, 1, :)
        t["partial.bridge_gamma"] = Float32.(gamma .* sqrt.(1 .+ b .* n.^2))
    end
    write_piano_model(dir; tensors=t, manifest=m)
    dir
end

function report(io=stdout)
    bin = joinpath(LP.ROOT, "target/release/instruments-demos")
    refs = [measure(joinpath(SAMPLES, "C$(k÷12-1)v10.wav")) for k in KEYS]
    donor = read_model(LP.SALAMANDER)
    models = joinpath(LP.ROOT, "models/piano")
    println(io, "model,swap,midi,attack_1_2_db,attack_2_4_db,attack_4_8_db,sustain_1_2_db,sustain_2_4_db,sustain_4_8_db,decay_1_2_per_s,decay_2_4_per_s,decay_4_8_per_s")
    mktempdir() do work
        spec = joinpath(work, "notes.csv")
        write(spec, "id,key,velocity,duration_s\n" * join(("$k,$k,80,1.3\n" for k in KEYS)))
        function render(path, name, tag)
            out = joinpath(work, name, tag)
            run(pipeline(`$bin eval-notes $spec $out --model $path --quality ultra`; stdout=devnull))
            for (k, ref) in zip(KEYS, refs)
                delta = measure(joinpath(out, "$k.wav")) - ref
                println(io, name, ",", tag, ",", k, ",", join(round.(delta; digits=5), ","))
            end
        end
        render(joinpath(models, "salamander-c5/2026-12-18"), "salamander-c5", "base")
        render(LP.SALAMANDER, "salamander-c5-physical", "base")
        for d in sort(collect(LP.DESIGNS); by=d -> !d.hybrid)
            path = joinpath(models, d.name, LP.model_version(d))
            render(path, d.name, "base")
            original = read_model(path)
            for tag in SWAPS
                scratch = swap(joinpath(work, "swap"), original, donor, tag)
                render(scratch, d.name, tag)
            end
        end
    end
end

# Accept a separate directory of full Julia exports, one subdirectory per design.
# The historical F♯ set is for reproducing this decision only.
function holdout(candidates, io=stdout)
    keys = (30, 42, 54, 66, 78, 90)
    refs = [measure(joinpath(SAMPLES, "F#$(k÷12-1)v10.wav")) for k in keys]
    bin = joinpath(LP.ROOT, "target/release/instruments-demos")
    mktempdir() do work
        spec = joinpath(work, "notes.csv")
        write(spec, "id,key,velocity,duration_s\n" * join(("$k,$k,80,1.3\n" for k in keys)))
        for d in sort(collect(LP.DESIGNS); by=d -> d.name)
            original = joinpath(LP.ROOT, "models/piano", d.name, LP.model_version(d))
            candidate = joinpath(candidates, d.name)
            base = read_model(original).tensors["partial.bridge_gamma"]
            trial = read_model(candidate)
            trial.manifest["name"] == d.name || error("wrong design: $candidate")
            trial.tensors["partial.bridge_gamma"] != base || error("unchanged coupling: $candidate")
            for (tag, path) in (("original", original), ("stiff", candidate))
                out = joinpath(work, d.name, tag)
                run(pipeline(`$bin eval-notes $spec $out --model $path --quality ultra`; stdout=devnull))
                bias = sum((measure(joinpath(out, "$k.wav")) - ref)[1:6]
                           for (k, ref) in zip(keys, refs)) / length(keys)
                println(io, d.name, ",", tag, ",", join(round.(bias; digits=2), ","),
                        ",", maximum(abs, bias) <= 3)
            end
        end
    end
end
end

if abspath(PROGRAM_FILE) == (@__FILE__)
    isempty(ARGS) ? T144Bands.report() : T144Bands.holdout(only(ARGS))
end
