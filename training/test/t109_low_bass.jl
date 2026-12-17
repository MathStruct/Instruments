module TestLowBass109

using Test
include(joinpath(@__DIR__, "..", "scripts", "t109_low_bass.jl"))

@testset "the shipped model is T-109's build from the committed results" begin
    @test MODEL109 == MODEL_DIR
    T, C = tables109_6()
    expected = piano_tensors(T, C; extra_curves = damper_curves())
    on_disk = read_model(MODEL_DIR).tensors
    @test keys(expected) == keys(on_disk)
    @testset "$name" for (name, tensor) in expected
        same = isequal(tensor, on_disk[name])
        @test same
    end

    # From D#2 up the strings are those of the six-layer build without T-109 (T-064)
    T0, _ = build_tables6(); up = REJOIN_KEY-FIRST_KEY+1:88; P = 1:size(T0.freq, 3)
    @test T.npart[up] == T0.npart[up]
    @test T.freq[up, :, P] == T0.freq[up, :, P]
    @test T.decay[up, :, P] == T0.decay[up, :, P]
    @test T.damped[up, :, P] == T0.damped[up, :, P]
    @test T.excite_db[:, up, :, P] == T0.excite_db[:, up, :, P]
    @test T.out_gain[:, up, :, P] == T0.out_gain[:, up, :, P]
end

end
