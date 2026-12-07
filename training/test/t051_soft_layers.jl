module TestSoftLayers51

using Test
include(joinpath(@__DIR__, "..", "scripts", "t051_soft_layers.jl"))

@testset "T-051 curve loaders round-trip the original writers" begin
    # The upstream writers target T006. Give them a temporary repository with just the
    # tuning and T-037 comparison curves they read, so this test never writes to the vault.
    mktempdir() do root
        scripts = joinpath(root, "training", "scripts")
        results = joinpath(root, "training", "results", "salamander")
        mkpath(scripts)
        mkpath(results)
        for file in ("t036_fit_real_note.jl", "t037_fit_keyboard.jl", "t038_slow_tail.jl")
            cp(joinpath(@__DIR__, "..", "scripts", file), joinpath(scripts, file))
        end
        cp(joinpath(T006, "curves.toml"), joinpath(results, "curves.toml"))
        writers = Module(:SoftLayerCurveWriters)
        Core.eval(writers, :(include(path) = Base.include(@__MODULE__, path)))
        Base.include(writers, joinpath(scripts, "t038_slow_tail.jl"))

        θ37 = load_curves37_51()
        θ38 = load_curves38_51()
        # Perturb every coefficient to distinguish the generated files from the originals.
        θ37 .+= eachindex(θ37) ./ 1000
        θ38 .+= eachindex(θ38) ./ 1000
        Base.invokelatest() do
            writers.write_results([], [], [], θ37, [])
            writers.write_curves38(θ38)
        end
        @test load_curves37_51(joinpath(results, "t037_curves.toml")) == θ37
        @test load_curves38_51(joinpath(results, "t038_curves.toml")) == θ38
    end
end

@testset "T-051 adds excitation layers over the four-layer modal basis" begin
    shipped_samples = load_samples38()
    C = curves()
    shipped, _ = build_tables(shipped_samples, C; attack = true)
    explicit, _ = build_tables(shipped_samples, C; layers = [4, 8, 12, 16],
                               layer_vel = [40.0, 60.5, 92.5, 124.0], attack = true)
    @test shipped.layers == [4, 8, 12, 16]
    @test shipped.layer_vel == [40.0, 60.5, 92.5, 124.0]
    @test size(shipped.excite_db, 1) == 4
    unadorned, _ = expand(shipped_samples, C; fast_rate = fast_law())
    @test unadorned.layers == shipped.layers
    @test unadorned.layer_vel == shipped.layer_vel
    @test unadorned.excite_db == shipped.excite_db
    expected = piano_tensors(shipped, C; extra_curves = damper_curves())
    @test expected == piano_tensors(explicit, C; extra_curves = damper_curves())
    # T-064: the shipped model is the six-layer build
    six_shipped, _ = build_tables6()
    expected = piano_tensors(six_shipped, C; extra_curves = damper_curves())
    on_disk = read_model(MODEL_DIR).tensors
    @test keys(expected) == keys(on_disk)
    @testset "$name" for (name, tensor) in expected
        same = isequal(tensor, on_disk[name])
        @test same
    end

    # The soft fit for C4 deliberately contains an extra high partial.
    ref = only(s for s in shipped_samples if s.key == 60 && s.layer == 8)
    A = cat(ref.A ./ 4, ref.A[:, :, end:end] ./ 4; dims = 3)
    soft = [SampleFit(60, 1, A, vcat(ref.fb, 0.1)), SampleFit(60, 2, ref.A ./ 2, ref.fb)]
    six = with_soft_layers(shipped_samples, soft, C, shipped)
    @test six.layers == [1, 2, 4, 8, 12, 16]
    @test six.layer_vel == [13.5, 30.5, 40.0, 60.5, 92.5, 124.0]
    @test size(six.excite_db, 1) == 6
    @test six.excite_db[3:end, :, :, :] == shipped.excite_db
    @test six.npart == shipped.npart
    @test six.freq == shipped.freq
    @test six.decay == shipped.decay
    @test six.damped == shipped.damped
    @test six.out_gain == shipped.out_gain
    @test excitation_db(six, 60, 13.5) == six.excite_db[1, 60-FIRST_KEY+1, :, :]
    @test excitation_db(six, 60, 13.5)[1, 1] ≈ 20log10(sqrt(sum(abs2, A[:, :, 1])))
    @test all(excitation_db(six, k, 40) == excitation_db(shipped, k, 40) for k in 21:108)
    @test all(isfinite, model_levels51(read_tables51(MODEL_DIR, LAYERS51), 60, 13.5, 1))
    for v in (1, 13.5, 20, 30.5, 40, 100, 127), k in (21, 60, 61, 108)
        @test contact_s(six, k, v) == contact_s(shipped, k, v)
        @test ReferencePiano.attack_db(six, k, v) ≈ ReferencePiano.attack_db(shipped, k, v)
    end
end

end
