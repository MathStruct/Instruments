# julia --project=training -t 4 training/scripts/t070_board_ir.jl [working-directory]
include("t058_physical.jl")

using InstrumentsTraining.Piano.BoardResponse
using InstrumentsTraining.Piano.PhysicalFit
using InstrumentsTraining.Piano.PianoModelFile: write_piano_model, validate_piano_model
using InstrumentsTraining.Piano.PhysicalPiano: render_physical
using FFTW: rfft
using Printf: @printf
using Statistics: mean
import Statistics
using LinearAlgebra: BLAS

# T-022's onset, render and score paths, with the same sibling data fallback as T-058.
if !haskey(ENV, "INSTRUMENTS_EVAL_DATA") && !isdir(joinpath(T058.ROOT, "data", "salamander"))
    ENV["INSTRUMENTS_EVAL_DATA"] = joinpath(dirname(T058.ROOT), "Instruments", "data")
end
include("t022_eval.jl")

const FS = T058.FS
const SOURCE = joinpath(T058.ROOT, "models/piano/salamander-c5-physical/2026-12-10")
const DEST = joinpath(T058.ROOT, "models/piano/salamander-c5-physical-conv/2026-12-13")
const BANDS = third_octaves(31.25, 16000.0)
const REFERENCE_RANGE_DB = 45.0
const UPDATES = 3

function training_rows()
    assert_no_leakage(T061_TRAIN_KEYS, T061_TRAIN_LAYERS)
    T058.LAYERS == T061_TRAIN_LAYERS && T058.VELOCITIES == T061_TRAIN_VELOCITIES ||
        error("T-058 attack grid differs from the training split")
    velocities = layer_velocities()
    velocities[T061_TRAIN_LAYERS] == T061_TRAIN_VELOCITIES ||
        error("T-022 velocities differ from the training split")
    [(; id=note_id(key, layer), key, layer, velocity, duration_s=2.5)
        for key in T061_TRAIN_KEYS for (layer, velocity) in zip(T061_TRAIN_LAYERS, T061_TRAIN_VELOCITIES)]
end

function band_power(clip)
    # Centre Hann frames across the full 0–2 s window, including the strike.
    # This window has multiple FFT bins even in the bottom third-octave band.
    win, hop = 16384, 4096
    nframes = cld(size(clip, 1), hop) + 1
    hcat([vec(sum(band_envelopes(view(clip, :, c), FS, 1, nframes, BANDS; hop, win); dims=2))
        for c in axes(clip, 2)]...)
end

function training_targets(rows)
    map(rows) do row
        clip = onset_clip(note_path(row.key, row.layer), 2.0)
        power = band_power(clip)
        (; clip, power, relative_db=10log10.(power ./ maximum(power)),
            centroid=spectral_centroid(clip, FS))
    end
end

function band_voters(refs)
    # Use the same notes for both mics. In quiet edge bands, use the eight
    # notes with the strongest weaker mic relative to broadband note level.
    map(eachindex(BANDS)) do b
        audibility = [min(ref.relative_db[b, 1], ref.relative_db[b, 2]) for ref in refs]
        audible = findall(>=(-REFERENCE_RANGE_DB), audibility)
        length(audible) >= 8 ? audible : partialsortperm(audibility, 1:8; rev=true)
    end
end

function measure_training(rows, refs, voters, dir)
    errors = Vector{Matrix{Float64}}(undef, length(rows))
    render_power = similar(errors)
    scores = Vector{NTuple{4,Float64}}(undef, length(rows))
    Threads.@threads for j in eachindex(rows)
        ref = refs[j]
        est = onset_clip(joinpath(dir, rows[j].id * ".wav"), 2.0)
        power = band_power(est)
        stft = mrstft_distance(ref.clip, est, FS)
        floor = maximum(ref.power) * 1e-10
        # A shared T-022 gain leaves the recorded inter-mic balance in the target.
        errors[j] = 10log10.(max.(ref.power, floor) ./ max.(power, floor)) .- stft.gain_db
        render_power[j] = power ./ sum(power)
        scores[j] = (stft.raw_db, stft.aligned_db, stft.gain_db, 1200log2(spectral_centroid(est, FS)/ref.centroid))
    end
    residual = [Statistics.median([errors[j][b, c] for j in voters[b]])
        for b in eachindex(BANDS), c in 1:2]
    band_mae = mean(abs(errors[j][b, c]) for b in eachindex(BANDS) for j in voters[b] for c in 1:2)
    stereo_mae = mean(abs(errors[j][b, 2] - errors[j][b, 1]) for b in eachindex(BANDS) for j in voters[b])
    raw, aligned, gain, bias = ntuple(i -> mean(s -> s[i], scores), 4)
    (; residual, band_mae, stereo_mae, render_power, raw, aligned, gain, bias)
end

function report_board(label, measure, correction, voters)
    println("\n### ", label, "\n")
    @printf("Training means (%d notes). Raw MRSTFT %.3f dB, gain-aligned MRSTFT %.3f dB, band MAE %.3f dB, R−L band MAE %.3f dB, centroid bias %+.1f cents, gain %+.3f dB.\n\n",
        length(measure.render_power), measure.raw, measure.aligned, measure.band_mae, measure.stereo_mae, measure.bias, measure.gain)
    println("| Band (Hz) | Notes | Applied L (dB) | Applied R (dB) | Median target − render L (dB) | Median target − render R (dB) |")
    println("| ---: | ---: | ---: | ---: | ---: | ---: |")
    for (i, band) in enumerate(BANDS)
        @printf("| %.1f | %d | %+.2f | %+.2f | %+.2f | %+.2f |\n",
            band, length(voters[i]), correction[i, 1], correction[i, 2], measure.residual[i, 1], measure.residual[i, 2])
    end
    flush(stdout)
end

function set_board!(tensors, manifest, ir)
    tensors["board_response.ir"] = ir
    manifest["board_response"] = Dict("rate_hz" => FS, "seconds" => size(ir, 1)/FS)
end

function fit_response(oracle, tensors, manifest, rows, work)
    refs = training_targets(rows)
    voters = band_voters(refs)
    provisional = deepcopy(manifest)
    delete!(provisional, "golden")
    candidates = []
    correction = zeros(length(BANDS), 2)
    for i in 0:UPDATES
        ir = i == 0 ? Float32.(oracle) : shape_board_response(oracle, FS, BANDS, correction)
        set_board!(tensors, provisional, ir)
        model_dir = joinpath(work, "candidate-$i")
        render_dir = joinpath(work, "renders-$i")
        write_piano_model(model_dir; tensors, manifest=provisional)
        stamp = model_stamp(model_dir, BIN66, "board-conv")
        render_notes(rows, render_dir, model_dir, BIN66, "board-conv", stamp; reuse=true)
        measure = measure_training(rows, refs, voters, render_dir)
        report_board(i == 0 ? "Oracle" : "Iteration $i", measure, correction, voters)
        push!(candidates, (; ir, correction, measure, i))
        i < UPDATES && (correction = update_correction(correction, measure, first(candidates).measure.gain))
    end
    # Select on training notes alone. Apply the requested centroid tolerance
    # before ranking updates by their whole-note raw MRSTFT.
    shaped = candidates[2:end]
    best = argmin(c -> (max(0.0, abs(c.measure.bias) - 100), c.measure.raw), shaped)
    println("\nSelected iteration ", best.i, " using training scores. Oracle ", size(oracle, 1),
        " taps, selected response ", size(best.ir, 1), " taps at ", FS, " Hz.")
    (; best.ir, best.correction, refs, voters)
end

function main()
    BLAS.set_num_threads(1)
    rows = training_rows()
    work = isempty(ARGS) ? mktempdir(; prefix="t070-refit-") : abspath(only(ARGS))
    source = validate_piano_model(SOURCE)
    tensors = copy(source.tensors)
    manifest = deepcopy(source.manifest)
    model = T058.physical_from_f32_tensors(tensors, manifest)

    delete!(manifest, "tensors")
    manifest["format_version"] = 9
    manifest["name"] = "salamander-c5-physical-conv"
    manifest["model_version"] = "2026-12-13"
    manifest["attack"]["fitted_for_board"] = "convolution"
    push!(manifest["fit"]["tasks"], "T-070")
    manifest["fit"]["commit"] = T058.git_commit()
    manifest["fit"]["julia_manifest_sha256"] = T058.file_sha(joinpath(T058.ROOT, "training/Manifest.toml"))
    delete!(manifest["fit"], "loss")

    oracle = feed_forward_board_ir(model.soundboard, FS)
    ir, correction, refs, voters = fit_response(oracle, tensors, manifest, rows, work)

    # Refit missing attack power against the exact selected response using D5's
    # alignment, partial mask, solver and dB interpolation.
    nfft = nextpow(2, round(Int, 0.6FS) + size(ir, 1) - 1)
    H = rfft(vcat(ir, zeros(nfft - size(ir, 1), 2)), 1)
    function render_note(m, events, n, fs)
        force = render_physical(m, events, n, fs)[:, 1]
        apply_board(force, H, nfft)
    end
    knock = T058.fit_residual_knock(force_model(model), dirname(note_path(first(rows).key, first(rows).layer)),
        T061_TRAIN_KEYS, Float64.(tensors["attack.band_hz"]); render_note, score=true)
    for (w, label) in enumerate(("Weighted", "Unweighted"))
        a = [mean(filter(isfinite, vec(knock.scores[:, :, :, i, w]))) for i in 1:2]
        @printf("D5 %s attack error (0–0.3 s) %.3f → %.3f dB\n", label, a...)
    end

    set_board!(tensors, manifest, ir)
    tensors["attack.power_db"] = knock.power_db
    g = copy(source.golden)
    g["output"] = T058.render_physical_golden(model, tensors, manifest, g["events.sample"],
        g["events.kind"], g["events.key"], g["events.velocity"], size(g["output"], 1), FS; board_ir=ir)
    write_piano_model(DEST; tensors, manifest, golden=g)
    for file in ("ATTRIBUTION.md", "LICENSE")
        cp(joinpath(SOURCE, file), joinpath(DEST, file); force=true)
    end
    validate_piano_model(DEST)
    println("Validated v9 model and Julia golden vectors in ", DEST)
    render_dir = joinpath(work, "renders-final")
    render_notes(rows, render_dir, DEST, BIN66, "board-conv", ""; reuse=false)
    report_board("Selected response after D5", measure_training(rows, refs, voters, render_dir), correction, voters)
end

abspath(PROGRAM_FILE) == (@__FILE__) && main()
