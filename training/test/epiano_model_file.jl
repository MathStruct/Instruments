using InstrumentsTraining: read_model, tensor_list
using InstrumentsTraining.PublishedPianos, InstrumentsTraining.EPianoModelFile, InstrumentsTraining.ClavinetString

@testset "electric piano: model files" begin
    fit = Dict{String,Any}("commit" => "test", "julia_manifest_sha256" => "test", "tasks" => ["E-008"])
    sources = [Dict{String,Any}("name" => "synthetic", "license" => "MIT")]
    about = (; model_version = "test", license = "MIT", sources, fit)
    same(a, b) = all(getfield(a, f) == getfield(b, f) for f in fieldnames(typeof(a)))

    piano = reed_piano()
    notes = [PlayedNote(40, 100, 0.0, 0.1), PlayedNote(60, 80, 0.05, 0.2)]
    spec, golden = golden_vectors(piano, notes, [(0.15, 0.25)]; seconds = 0.3, max_abs_error_rel_peak = 1e-3, block_sizes = [64])
    bars = (bar_manifest(piano; about..., golden = spec), bar_tensors(piano), golden)

    strings = [ClavichordKey(StiffString(length = 0.5 - 0.1i, anvil = 0.08, tension = 100.0, mass = 1e-3, bending = 1e-4),
        Tip(press = 1e-3), [0.03, 0.1], [1.0, 0.8]) for i in 0:2]
    clavichord = (clavichord_manifest("synthetic", 60, strings; pickups = ["bridge", "centre"],
            velocity = (exponent = 1.5, min = 0.3, max = 4.0, lift = 1.0), values = [Value("all", "made up", :estimate, "test")],
            about...), clavichord_tensors(strings), nothing)

    @testset "written, read and the same" begin
        mktempdir() do dir
            write_epiano(dir; manifest = bars[1], tensors = bars[2], golden)
            m = read_epiano(dir)
            back = bar_model(m.manifest, m.tensors)
            @test all(same(a, b) for (a, b) in zip(back.keys, piano.keys))
            @test render_notes(back, notes, 48_000, 0.3; pedal = [(0.15, 0.25)]) ≈ vec(m.golden["output"]) rtol = 1e-6
            @test m.golden["events.kind"] == [1, 1, 2, 3, 2, 4]
        end
        mktempdir() do dir
            write_epiano(dir; manifest = clavichord[1], tensors = clavichord[2])
            m = read_epiano(dir)
            back = clavichord_keys(m.manifest, m.tensors)
            @test all(same(a.string, b.string) && same(a.tip, b.tip) && a.distance == b.distance && a.gain == b.gain
                      for (a, b) in zip(back, strings))
        end
    end

    @testset "golden output follows from the events alone" begin
        make(notes, pedal = []) = golden_vectors(piano, notes, pedal; seconds = 0.2, max_abs_error_rel_peak = 1e-3, block_sizes = [64])[2]
        # Struck again while held: the first key-up belongs to a note that is over.
        a = make([PlayedNote(60, 90, 0.0, 0.15), PlayedNote(60, 80, 0.05, 0.3)])
        @test a["events.kind"] == [1, 2, 1] && a["events.sample"] == [0, 2400, 2400]
        # What lies at the end or beyond is neither written nor heard.
        b = make([PlayedNote(60, 90, 0.0, 0.05), PlayedNote(64, 90, 0.2, 0.3)], [(0.1, 0.25), (0.21, 0.3)])
        @test b["events.kind"] == [1, 2, 3]
        @test b["output"] == make([PlayedNote(60, 90, 0.0, 0.05)], [(0.1, 9.0)])["output"]
        @test make([PlayedNote(60, 100 + 1e-6, 0.0, 0.1)]) == make([PlayedNote(60, 100, 0.0, 0.1)])
        @test all(isempty(make(PlayedNote[])[k]) for k in ("events.sample", "events.kind"))
    end

    @testset "what violates the format is refused" begin
        # `change!(manifest, tensors)` on a copy that was valid.
        function refused(model, change!)
            m, t, g = deepcopy.(model)
            m["tensors"] = tensor_list(t)
            validate_epiano(m, t, g)
            change!(m, t)
            m["tensors"] = tensor_list(t)
            try
                validate_epiano(m, t, g)
                return false
            catch e
                e isa ArgumentError || rethrow()
                return true
            end
        end
        for model in (bars, clavichord), change! in (
            (m, t) -> m["format_version"] = 2, (m, t) -> m["format"] = "piano-modal", (m, t) -> m["model"] = "other",
            (m, t) -> m["typo"] = 1, (m, t) -> delete!(m, "units"), (m, t) -> m["license"] = " ",
            (m, t) -> empty!(m["sources"]), (m, t) -> m["values"][1]["status"] = "guess", (m, t) -> m["keys"]["count"] += 1,
            (m, t) -> m["keys"]["first_midi"] = 126, (m, t) -> m["velocity"]["exponent"] = 0,
            (m, t) -> m["stages"] = [Dict("kind" => "fuzz", "corner_hz" => 100.0)],
            (m, t) -> m["stages"] = fill(Dict{String,Any}("kind" => "one-pole-lowpass", "corner_hz" => 100.0), 17), (m, t) -> t["extra"] = [1.0],
            (m, t) -> delete!(t, "pickup.gain"), (m, t) -> t["pickup.gain"] = Float32.(t["pickup.gain"]),
            (m, t) -> t["pickup.gain"][1] = NaN)
            @test refused(model, change!)
        end
        for change! in ((m, t) -> t["bar.freq_hz"][1, 2] = 1.0, (m, t) -> t["bar.n_modes"][1] = 9,
            (m, t) -> t["bar.n_modes"][1] = 1, (m, t) -> t["bar.t60_s"][1, 1] = 0, (m, t) -> t["bar.amp"][1, 1] = 0,
            (m, t) -> t["pickup.width"][3] = 0, (m, t) -> t["damper.rate"][1] = 400, (m, t) -> delete!(m, "golden"),
            (m, t) -> m["golden"]["seconds"] = 0.2, (m, t) -> m["pickup"] = "other",
            (m, t) -> m["velocity"]["contact_exponent"] = 0.9)
            @test refused(bars, change!)
        end
        for change! in ((m, t) -> t["string.anvil_m"][1] = 0.6, (m, t) -> t["yarn.to_m"][1] = 0.09,
            (m, t) -> t["pickup.distance_m"][1, 2] = 0.45, (m, t) -> t["string.tension_n"][1] = 0.0,
            (m, t) -> m["velocity"]["min_m_s"] = 5.0, (m, t) -> m["pickups"][2]["name"] = "bridge")
            @test refused(clavichord, change!)
        end
        for change! in ((m, g) -> g["events.kind"][4] = 5, (m, g) -> g["events.key"][4] = 60,
            (m, g) -> g["events.velocity"][3] = NaN, (m, g) -> g["events.sample"][1:end] .= 0,
            (m, g) -> g["events.kind"] = reshape(g["events.kind"], :, 1), (m, g) -> m["golden"]["rate_hz"] = 44_100,
            (m, g) -> m["tensors"]["bar.n_modes"]["shape"] = [64.0])
            m, t, g = deepcopy.(bars)
            m["tensors"] = tensor_list(t)
            validate_epiano(m, t, g)
            change!(m, g)
            @test_throws ArgumentError validate_epiano(m, t, g)
        end
        @test_throws ArgumentError golden_vectors(piano, [PlayedNote(60, 80, 1e-5, 0.1)], []; seconds = 0.1,
            max_abs_error_rel_peak = 1e-3, block_sizes = [64])
    end
end
