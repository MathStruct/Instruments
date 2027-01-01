using InstrumentsTraining
using Test

const LICENSED = Dict{String,Any}(
    "architecture" => "test-v1",
    "license" => "CC-BY-4.0",
    "sources" => [Dict{String,Any}(
        "name" => "Salamander Grand Piano",
        "author" => "Alexander Holm",
        "license" => "CC-BY-3.0",
        "url" => "https://example.org/salamander",
    )],
)

# Parse a safetensors file by hand (independent of the writer's library).
function raw_safetensors(path)
    bytes = read(path)
    n = Int(ltoh(reinterpret(UInt64, bytes[1:8])[1]))
    header = String(bytes[9:8+n])
    return header, bytes[9+n:end]
end

@testset "InstrumentsTraining" begin
    @testset "round trip $T, $(N)-d" for T in (Float32, UInt8, UInt16), N in 1:4
        shape = ntuple(i -> i + 1, N)            # (2,), (2,3), (2,3,4), (2,3,4,5): all non-square
        A = T <: AbstractFloat ? rand(T, shape) : rand(T(0):T(200), shape)
        b = T <: AbstractFloat ? rand(T, 3) : rand(T(0):T(200), 3)
        mktempdir() do dir
            write_model(dir; tensors = Dict("a" => A, "b" => b), manifest = LICENSED)
            m = read_model(dir)
            @test m.tensors["a"] == A
            @test eltype(m.tensors["a"]) == T
            @test size(m.tensors["a"]) == shape
            @test m.tensors["b"] == b
            @test m.golden === nothing
        end
    end

    @testset "non-square matrix is row-major on disk" begin
        A = Float32[1 2 3; 4 5 6]                # Julia 2×3; memory order 1 4 2 5 3 6
        mktempdir() do dir
            write_model(dir; tensors = Dict("w" => A), manifest = LICENSED)
            header, data = raw_safetensors(joinpath(dir, "model.safetensors"))
            @test occursin(r"\"shape\":\[2,3\]", header)
            @test occursin(r"\"dtype\":\"F32\"", header)
            @test reinterpret(Float32, data) == Float32[1, 2, 3, 4, 5, 6]
            @test read_model(dir).tensors["w"] == A
        end
        B = UInt16[1 2; 3 4; 5 6]                # 3×2, other orientation and dtype
        mktempdir() do dir
            write_model(dir; tensors = Dict("w" => B), manifest = LICENSED)
            header, data = raw_safetensors(joinpath(dir, "model.safetensors"))
            @test occursin(r"\"shape\":\[3,2\]", header)
            @test ltoh.(reinterpret(UInt16, data)) == UInt16[1, 2, 3, 4, 5, 6]
        end
    end

    @testset "manifest, golden, licence files" begin
        mktempdir() do dir
            g = Dict("input" => Float32[0.5, -0.5], "output" => Float32[1 2; 3 4])
            write_model(dir; tensors = Dict("w" => Float32[1 2 3; 4 5 6]),
                manifest = LICENSED, golden = g)
            m = read_model(dir)
            @test m.golden["output"] == g["output"]
            @test m.golden["input"] == g["input"]
            @test m.manifest["architecture"] == "test-v1"
            @test m.manifest["license"] == "CC-BY-4.0"
            @test m.manifest["tensors"]["w"]["shape"] == [2, 3]
            @test m.manifest["tensors"]["w"]["dtype"] == "F32"
            @test isfile(joinpath(dir, "LICENSE"))
            @test occursin("CC-BY-4.0", read(joinpath(dir, "LICENSE"), String))
            attribution = read(joinpath(dir, "ATTRIBUTION.md"), String)
            @test occursin("Salamander Grand Piano", attribution)
            @test occursin("Alexander Holm", attribution)
        end
    end

    @testset "refusals" begin
        t = Dict("w" => Float32[1, 2])
        for drop in ("license", "sources")
            mktempdir() do dir
                bad = copy(LICENSED)
                delete!(bad, drop)
                @test_throws ArgumentError write_model(dir; tensors = t, manifest = bad)
                @test isempty(readdir(dir))      # nothing written
            end
        end
        mktempdir() do dir
            @test_throws ArgumentError write_model(dir; tensors = t,
                manifest = merge(LICENSED, Dict("license" => "")))
            @test_throws ArgumentError write_model(dir; tensors = t,
                manifest = merge(LICENSED, Dict("sources" => [])))
            @test_throws ArgumentError write_model(dir; tensors = t,
                manifest = merge(LICENSED, Dict("sources" => [Dict("name" => "x")])))
            @test_throws ArgumentError write_model(dir; tensors = t,
                manifest = merge(LICENSED, Dict("tensors" => Dict())))
            @test isempty(readdir(dir))
        end
    end

    include("notefit.jl")
    include("pairfit.jl")
    include("keyboardfit.jl")
    include("datasets.jl")
    include("noteanalysis.jl")
    include("tailfit.jl")
    include("referencepiano.jl")
    include("releasefit.jl")
    include("pianomodelfile.jl")
    include("velocityfit.jl")
    include("strikevariation.jl")
    include("dampers.jl")
    include("pitchglide.jl")
    include("soundboard.jl")
    include("performanceerror.jl")
    include("attack.jl")
    include("t051_soft_layers.jl")
    include("t109_low_bass.jl")
    include("physicalpiano.jl")
    include("phantom_spec.jl")
    include("board_response.jl")
    include("evalprotocol_spec.jl")
    include("physicalfit_spec.jl")
    include("literaturepiano_spec.jl")
    include("t144_decay.jl")
    include("micmodel.jl")
    include("roommodel.jl")
    include("t076_calibration.jl")
    include("uncoupled_spec.jl")
    include("hammer_pulse_spec.jl")
    include("modalteacher_spec.jl")
    include("pipeorgan_spec.jl")
    include("bar_analysis.jl")
    include("bar_fit.jl")
    include("published_pianos.jl")
    include("fitted_pianos.jl")
    include("tonewheelorgan_spec.jl")
    include("clavinet_string.jl")
    include("epiano_model_file.jl")
end
