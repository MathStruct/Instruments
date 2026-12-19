using Test
import InstrumentsTraining.Piano.LiteraturePiano as LP
import InstrumentsTraining.Piano.PhysicalPiano as Phys
using InstrumentsTraining.Piano.PianoModelFile: read_model, validate_piano_model

@testset "T-096 literature pianos" begin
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
            @test -35 <= a0.cents <= -10
            @test 20 <= c8.cents <= 50
            @test abs(c4.cents) <= 4
            @test issorted(getproperty.(geometry, :cents))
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

            for (midi,limits) in ((21,(8,60)),(60,(8,30)),(96,(0.8,6)))
                free, damped = LP.decay_times(model.keys[midi-20], geometry[midi-20], model.soundboard.y0)
                @test limits[1] <= free <= limits[2]
                @test damped <= free
            end
            contact = [LP.contact_time(model.keys[k-20], model.velocity_law) for k in (21,36,48,60,72,84,96,108)]
            @test 0.003 <= first(contact) <= 0.005
            @test 0 < last(contact) < 0.001
            @test all(<=(0.0005), diff(contact))

            dir = joinpath(LP.ROOT,"models/piano",d.name,"2026-12-19")
            validate_piano_model(dir)
            raw = read_model(dir)
            @test all(t -> all(isfinite,t), values(raw.tensors))
            @test raw.manifest["license"] == (d.hybrid ? "CC-BY-4.0" : "MIT")
            @test any(s -> occursin("Salamander",s["name"]),raw.manifest["sources"]) == d.hybrid
            @test haskey(raw.manifest,"attack") == haskey(raw.manifest,"noises") == d.hybrid
            if d.hybrid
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
