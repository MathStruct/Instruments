using Test
using InstrumentsTraining: tensor_list
include(joinpath(@__DIR__, "../scripts/t096_literature_piano.jl"))
import InstrumentsTraining.Piano.LiteraturePiano as LP
import InstrumentsTraining.Piano.PhysicalPiano as Phys
using InstrumentsTraining.Piano.PianoModelFile: read_model, validate_piano_model

@testset "T-115 listening clips" begin
    # The dead spots are the evaluation page's table (docs/evaluation/t096-literature-pianos.md).
    expected = Dict(
        "german-classical-piano-1" => [27 => 1.7782, 41 => 1.7427, 48 => 1.8095],
        "japanese-jazz-piano-1" => [27 => 1.7212, 42 => 1.1087, 48 => 1.6925],
        "parlour-grand-piano-1" => [30 => 0.9836, 31 => 0.6762, 44 => 1.2292, 45 => 0.6850, 52 => 1.4564],
        "studio-upright-piano-1" => [33 => 0.8811, 34 => 0.6070, 45 => 1.7906, 48 => 0.9226,
            49 => 0.6398, 54 => 1.2231, 55 => 0.9407, 68 => 1.9102, 69 => 1.8147, 70 => 1.7236,
            71 => 1.6369, 72 => 1.5544])
    for d in LP.DESIGNS
        spots = LP.dead_spots(d)
        @test all(s -> s.midi <= 72 && s.t60 < 2.0, spots)
        if haskey(expected, d.name)
            @test [s.midi for s in spots] == first.(expected[d.name])
            @test [s.t60 for s in spots] ≈ last.(expected[d.name]) atol = 1e-4
        else
            @test length(spots) == 40   # the hybrid's estimate; its sustain is fitted, not designed
        end
        notes = LP.listening_notes(d)
        keys = [n.key for n in notes]
        @test keys[1:9] == [21, 24, 36, 48, 60, 72, 84, 96, 108]
        @test keys[10:end] == (d.hybrid ? Int[] : [s.midi for s in spots])
        @test allunique(n.id for n in notes)
        @test issorted(n.id for n in notes)
        @test all(n -> n.velocity == 80 && n.release_s < n.duration_s, notes)
    end
    chord = LP.listening_chord()
    @test chord.pedal == []
    @test length(chord.notes) == 5 && all(n -> n.on == 0.0, chord.notes)
    phrase = LP.listening_phrase()
    @test issorted(first.(phrase.pedal)) && last.(phrase.pedal) == repeat([true, false], 4)
    @test all(n -> n.off > n.on && 21 <= n.key <= 108 && 1 <= n.vel <= 127, phrase.notes)
    # pedal changes: each lift lands after the next harmony's bass, the new press just after it
    @test all(p -> any(n -> n.on < first(p) && first(p) - n.on < 0.2, phrase.notes), phrase.pedal[2:2:end-2])
end

@testset "T-096 literature pianos" begin
    @testset "Bibliography" begin
        verified = ("https://arxiv.org/abs/1210.5109", "https://arxiv.org/abs/1212.2323",
            "https://arxiv.org/abs/1210.5688")
        @test all(entry -> isempty(entry[4]) || entry[4] in verified, T096.BIBLIOGRAPHY)
    end
    @testset "Resistive bridge termination" begin
        g = LP.string_scale(first(LP.DESIGNS))[40]
        gamma = LP.bridge_gamma(g.tension, g.length_m)
        key = Phys.build_key_physical(; midi=60, n_strings=1, has_damper=false,
            f0_hz=260.0, B=0.0, n_partials=1, sigma_int=0.10, sigma_damped=0.10,
            gamma_v=gamma, gamma_h_ratio=0.0)
        function measured_rate(y0)
            board = Phys.SoundboardModal(y0, 0, Float64[], Float64[], Float64[],
                zeros(2,0), zeros(2,0), zeros(2))
            model = Phys.PhysicalPianoModel([key], board, LP.VELOCITY)
            state = Phys.PhysicalState(model, LP.RATE)
            Phys.set_mode_state!(state, 60, 1, 1, 1, 0.0, 1.0)
            start = Phys.mechanical_energy(state)
            for _ in 1:(LP.RATE ÷ 4)
                Phys.step_sample!(state)
            end
            return -2log(Phys.mechanical_energy(state)/start)
        end
        y0 = 0.0007
        @test isapprox(measured_rate(y0) - measured_rate(0.0), g.tension/g.length_m*y0; rtol=0.05)
    end

    source = read_model(LP.SALAMANDER)
    @test length(unique(d.bass_length for d in LP.DESIGNS)) == 5
    @test LP.hammer(LP.DESIGNS[2], 60).felt_k > LP.hammer(LP.DESIGNS[1], 60).felt_k
    german, japanese, parlour, upright, _ = LP.DESIGNS
    bass_B(d) = getproperty.(LP.string_scale(d)[1:16], :B)
    for concert in (german, japanese)
        @test all(bass_B(concert) .< bass_B(parlour))
    end
    @test all(bass_B(parlour) .< bass_B(upright))
    @test all(k -> LP.hammer(japanese, k).strike_pos < LP.hammer(german, k).strike_pos, LP.MIDI)
    for d in LP.DESIGNS
        @testset "$(d.name)" begin
            (; model, geometry) = LP.build_model(d)
            @test all(g -> g.wound ? 500 <= g.tension <= 2000 : 500 <= g.tension <= 1100, geometry)
            @test all(g -> g.stress <= 0.70LP.STEEL_TENSILE, geometry)
            @test all(g -> !g.wound || g.winding_diameter > 0, geometry)
            a0, c4, c6, c8 = geometry[[1,40,64,88]]
            if d == upright
                @test c4.B <= 9e-4
                @test a0.B <= 1e-3
            else
                @test 1.8e-4 <= c4.B <= 5e-4
                @test 1e-3 <= c6.B <= 4e-3
                @test 8e-3 <= c8.B <= 2.5e-2
                @test 1e-4 <= a0.B <= 5e-4
            end
            @test 5e-5 <= minimum(g.B for g in geometry) <= (d == upright ? 2e-4 : 1.2e-4)
            heard_cents(g) = 1200log2(g.f1 / LP.et(g.midi))
            @test -35 <= heard_cents(a0) <= -10
            @test 20 <= heard_cents(c8) <= 50
            @test abs(heard_cents(c4)) <= 4
            @test issorted(heard_cents.(geometry))
            for (keys, lo, hi) in ((21:35, 0.12, 0.13), (36:84, 0.12, 0.125),
                    (97:108, 1/16, 1/12))
                @test all(k -> lo <= LP.hammer(d, k).strike_pos <= hi, keys)
            end
            @test geometry[69-20].f1 == 440.0
            partial(g,n) = n*g.f0*sqrt(1+n^2*g.B)
            for (k,n) in zip(21:12:93, (3,3,2,2,2,1,1))
                lo, hi = geometry[k-20], geometry[k+12-20]
                @test partial(lo,2n) ≈ partial(hi,n)
            end

            for (g,k) in zip(geometry, model.keys)
                @test k.modal_mass_kg ≈ g.density*g.length_m/2
                @test all(isfinite,k.freq_hz) && maximum(k.freq_hz) < 18000
                @test k.n_partials <= 60
                @test k.has_damper == (g.midi <= d.last_damped)
                @test all(k.sigma_damped .>= k.sigma_int)
                @test k.has_damper || k.sigma_damped == k.sigma_int
            end
            @test all(kp -> length(kp.freq_hz) <= 4 && maximum(kp.freq_hz) < 5000,
                values(model.phantom.keys))
            @test all(f -> real(Phys.board_admittance(model.soundboard, f)) >= 0,
                range(25, 10000; length=100))

            sb = model.soundboard
            for (g,k) in zip(geometry, model.keys)
                for p in (1, k.n_partials)
                    f = partial(g, p)
                    bridge = g.tension/g.length_m*k.n_strings*real(Phys.board_admittance(sb, f))
                    free, damped = LP.decay_times(k, g, sb; partial=p)
                    @test free ≈ LP.T60/(k.sigma_int[1,1,p] + bridge)
                    @test damped ≈ LP.T60/(k.sigma_damped[1,1,p] + bridge)
                end
                if !d.hybrid && g.midi <= 72
                    @testset "MIDI $(g.midi) fundamental sustain" begin
                        # Near a low board mode a fundamental drains fast (a dead spot, as on real
                        # pianos); what must never happen is the 0.1 s drain of T-096 review #1.
                        @test first(LP.decay_times(k, g, sb)) >= 0.5
                    end
                end
            end
            if !d.hybrid
                # Prompt T60 of C4's fundamental: a measured ~2 m grand gives 4.6 s (T-096 F5 note);
                # grands 2.5–8 s, the upright shorter.
                @testset "C4 prompt sustain" begin
                    i = 60 - first(LP.MIDI) + 1
                    lo, hi = occursin("upright", d.name) ? (1.5, 6.0) : (2.5, 8.0)
                    @test lo <= first(LP.decay_times(model.keys[i], geometry[i], sb)) <= hi
                end
            end
            if !d.hybrid
                @test all((sb.bridge_mu .!= 0) .== (sb.freq_hz .< 200.0))
                a, b = d.board_size
                h = d.board_thickness
                rigidity = (1.65 * 11.5e9) * h^3 / (12 * (1 - 0.30^2))
                surface_mass = (1.18 * 430.0) * h
                plate_y = 1 / (8 * sqrt(rigidity * surface_mass))
                bridge_mass = 0.45 * a * b / 2.2
                expected_y0 = real(inv(inv(plate_y) + im * 2π * 400 * bridge_mass))
                @test isapprox(sb.y0, expected_y0; rtol=1e-9, atol=0)
                @test 2e-4 <= sb.y0 <= 2e-3
                @test allunique(Float32.(sb.freq_hz[1:sb.n_coupled]))
                for i in 1:sb.n_coupled, k in model.keys, f in k.freq_hz[:,:,1]
                    @test abs(f - sb.freq_hz[i])*2π >= 2.5sb.sigma[i]
                end
                @testset "Octave radiation power" begin
                    full = LP.plate(d; max_modes=typemax(Int))
                    kept = LP.plate(d)
                    if d in (german, japanese)
                        density(board) = count(f -> 1000 <= f < 5000, board.freq_hz)/4000
                        @test 0.035 <= density(full) <= 0.07
                        @test 0.035 <= density(kept) <= 0.07
                    end
                    @test length(kept.freq_hz) <= 400
                    for lo in (400, 800, 1600, 3200, 6400), channel in 1:2
                        power(board) = sum(abs2(board.out_re[channel,i]) + abs2(board.out_im[channel,i])
                            for i in eachindex(board.freq_hz) if lo <= board.freq_hz[i] < 2lo)
                        @test abs(10log10(power(kept)/power(full))) <= 1
                    end
                end
                y = Phys.render_physical(model, [Phys.PhysicalEvent(1, Phys.PHYS_ON, 60, 80.0)],
                    LP.RATE ÷ 4, LP.RATE)
                @test maximum(abs, y) ≈ 0.28
            end
            contact = [LP.contact_time(model.keys[k-20], model.velocity_law) for k in (21,36,48,60,72,84,96,108)]
            # With the strike farther along the string, the lowest note can
            # stay in contact longer than C2. Both should still be a few ms.
            @test 0.003 <= first(contact) <= 0.00625
            @test 0.002 <= contact[2] <= 0.004
            @test 0 < last(contact) < 0.001
            @test all(<=(0.0005), diff(contact))

            dir = joinpath(LP.ROOT,"models/piano",d.name,"2026-12-19")
            validate_piano_model(dir)
            raw = read_model(dir)
            @test all(t -> all(isfinite,t), values(raw.tensors))
            @test raw.tensors["curve.cents_et.values"] ==
                Float32[1200log2(g.f0 / LP.et(g.midi)) for g in geometry]
            @testset "Export matches generator" begin
                rebuilt = T096.model_tables(d)
                @test keys(raw.tensors) == keys(rebuilt.tensors)
                for (name, tensor) in rebuilt.tensors
                    @test eltype(raw.tensors[name]) == eltype(tensor)
                    @test isequal(raw.tensors[name], tensor)
                end
                rebuilt.manifest["tensors"] = tensor_list(rebuilt.tensors)
                for m in (rebuilt.manifest, raw.manifest), field in ("commit", "julia_manifest_sha256")
                    delete!(m["fit"], field)
                end
                # The board's Float64 direct gain differs in the last bits between CPUs (sums
                # reassociated); the tensors above stay bit-identical.
                @test rebuilt.manifest["bridge"]["direct_gain"] ≈ raw.manifest["bridge"]["direct_gain"] rtol = 1e-12
                without_gain(m) = (m = deepcopy(m); delete!(m["bridge"], "direct_gain"); m)
                @test without_gain(rebuilt.manifest) == without_gain(raw.manifest)
            end
            @test raw.manifest["license"] == (d.hybrid ? "CC-BY-4.0" : "MIT")
            @test any(s -> occursin("Salamander",s["name"]),raw.manifest["sources"]) == d.hybrid
            @test haskey(raw.manifest,"attack") == haskey(raw.manifest,"noises") == d.hybrid
            if !d.hybrid
                @test read(joinpath(dir, "LICENSE")) == read(joinpath(LP.ROOT, "LICENSE"))
                for (name, tensor) in source.tensors
                    startswith(name, "soundboard.") || continue
                    @test raw.tensors[name] != tensor
                end
            else
                for field in ("channel_names","bridge","attack","noises")
                    @test raw.manifest[field] == source.manifest[field]
                end
                for (name,t) in source.tensors
                    if startswith(name,"soundboard.") || startswith(name,"attack.") ||
                            (startswith(name,"noise.") && name != "noise.pedal_breath_excite_db")
                        @test raw.tensors[name] == t
                    end
                end
            end
        end
    end
end
