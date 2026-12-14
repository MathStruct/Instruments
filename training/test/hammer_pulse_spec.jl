# Spec-driven tests of T-091: model-file format v11 (the coupled v8 physical model plus the required
# `hammer.pulse` tensor, F32, disk shape [88, 17, 480]) and the pulse table generator.
# Shared physical fixture from physical_file_fixture.jl.
using Test
using InstrumentsTraining.Piano.PianoModelFile
using InstrumentsTraining.Piano.PhysicalPiano

@testset "T-091 hammer pulses" begin

pulse_values() = Float32[0.01f0 * k + 0.5f0 * v + 0.001f0 * t for k in 1:88, v in 1:17, t in 1:480]

function v11_physical(; pulse = true)
    t, m = v10_physical(; version = 11, strings = nothing)
    pulse === true ? (t["hammer.pulse"] = pulse_values()) : pulse === false || (t["hammer.pulse"] = pulse)
    return t, m
end

function refused(why; edit = (t, m) -> nothing, pulse = true, version = 11)
    t, m = v11_physical(; pulse)
    edit(t, m)
    m["format_version"] = version
    mktempdir() do dir
        err = try
            write_piano_model(dir; tensors = t, manifest = ucopy(m)); nothing
        catch e
            e
        end
        ok = err isa ArgumentError && occursin(why, err.msg)
        ok || @warn "refused for another reason" why err
        @test ok
        @test isempty(readdir(dir))
    end
end

@testset "format" begin
    @test PIANO_FORMAT_VERSION == 11
    @test PianoModelFile.PULSE_VELOCITIES == Float32[1; 8:8:120; 127]
    @test length(PianoModelFile.PULSE_VELOCITIES) == 17
    @test PianoModelFile.PULSE_SAMPLES == 480
end

@testset "round trip keeps every tensor; disk layout is [88, 17, 480] row-major" begin
    t, m = v11_physical()
    mktempdir() do dir
        write_piano_model(dir; tensors = t, manifest = m)
        r = validate_piano_model(dir)
        @test r.manifest["format_version"] == 11
        @test sort(collect(keys(r.tensors))) == sort(collect(keys(t)))
        for (k, A) in t
            @test r.tensors[k] == A
        end
        @test size(r.tensors["hammer.pulse"]) == (88, 17, 480)
        bytes = read(joinpath(dir, "model.safetensors"))
        n = Int(reinterpret(UInt64, bytes[1:8])[1])
        header = String(bytes[9:8+n])
        @test occursin(r"\"hammer.pulse\":\{[^}]*\"shape\":\[88,\s*17,\s*480\]", header)
        mm = match(r"\"hammer.pulse\":\{[^}]*\"data_offsets\":\[(\d+),\s*(\d+)\]", header)
        @test mm !== nothing
        raw = reinterpret(Float32, bytes[9+n+parse(Int, mm[1]):8+n+parse(Int, mm[2])])
        # element [k-1][v-1][t-1] of a [88,17,480] row-major tensor
        @test raw[((5 - 1) * 17 + (3 - 1)) * 480 + 7] == t["hammer.pulse"][5, 3, 7]
        @test raw[((88 - 1) * 17 + (17 - 1)) * 480 + 480] == t["hammer.pulse"][88, 17, 480]
    end
end

@testset "v11 refusals" begin
    refused("48000 Hz"; edit = (t, m) -> m["reference_rate_hz"] = 44100)
    refused("finite values"; pulse = fill(-1f0, 88, 17, 480))
    refused("missing tensor `hammer.pulse`"; pulse = false)
    refused("`hammer.pulse` has dtype F64"; pulse = Float64.(pulse_values()))
    refused("[88, 17, 479]"; pulse = pulse_values()[:, :, 1:479])
    refused("[88, 16, 480]"; pulse = pulse_values()[:, 1:16, :])
    refused("[87, 17, 480]"; pulse = pulse_values()[1:87, :, :])
    refused("[480, 17, 88]"; pulse = permutedims(pulse_values(), (3, 2, 1)))
    refused("hammer.pulse must contain finite values"; pulse = (p = pulse_values(); p[3, 4, 5] = NaN32; p))
    refused("hammer.pulse must contain finite values"; pulse = (p = pulse_values(); p[88, 17, 480] = Inf32; p))
    refused("strings is not allowed"; edit = (t, m) -> m["strings"] = "coupled")
    refused("board_response is not allowed"; edit = (t, m) -> begin
        m["board_response"] = Dict("rate_hz" => 48000, "seconds" => 0.01)
        t["board_response.ir"] = zeros(Float32, 480, 2)
    end)
    refused("attack.fitted_for_board is not allowed"; edit = (t, m) -> m["attack"]["fitted_for_board"] = "modal")
    refused("format_version must be"; version = 12)
    refused("unknown field"; edit = (t, m) -> m["pulse"] = Dict("x" => 1))
end

@testset "hammer.pulse only in v11" begin
    for v in (8, 9, 10)
        t, m = v10_physical(; version = v, strings = v >= 10 ? "coupled" : nothing)
        t["hammer.pulse"] = pulse_values()
        mktempdir() do dir
            err = try
                write_piano_model(dir; tensors = t, manifest = m); nothing
            catch e
                e
            end
            @test err isa ArgumentError && occursin("hammer.pulse", err.msg)
            @test isempty(readdir(dir))
        end
    end
    t, m = v10_physical(; version = 10, strings = "coupled")   # older versions stay valid without it
    mktempdir() do dir
        write_piano_model(dir; tensors = t, manifest = m)
        @test validate_piano_model(dir).manifest["format_version"] == 10
    end
end

@testset "pulse table generator" begin
    key = build_key_physical(midi = 60, n_strings = 2, f0_hz = 261.6, B = 0.0, n_partials = 6,
        sigma_int = 0.4, sigma_damped = 0.8, gamma_v = 0.0, gamma_h_ratio = 0.0, has_damper = false,
        detune_cents = nothing, pol_detune_cents = 0.0,
        hammer = HammerParams(strike_pos = 0.12, width_ratio = 0.01))
    board = SoundboardModal(0.0, 0, Float64[], Float64[], Float64[], zeros(2, 0), zeros(2, 0), [0.0, 0.0])
    model = PhysicalPianoModel([key], board, VelocityLaw(0.4, 6.0, 2.5))
    vels = PianoModelFile.PULSE_VELOCITIES
    tab = hammer_pulses(model, vels, 480, 48000)
    @test size(tab) == (1, 17, 480)        # (model keys, velocities, samples)
    @test eltype(tab) == Float32
    @test all(isfinite, tab) && all(>=(0), tab)
    # equals the engine's recorded hammer force for a lone note-on at sample 1
    for v in (1, 9, 17)
        ref = simulate_physical(model, [PhysicalEvent(1, PHYS_ON, 60, Float64(vels[v]))], 480, 48000;
            record_hammer = true).hammer_force[60]
        @test Float64.(tab[1, v, :]) ≈ ref atol = 1e-3 * maximum(ref) rtol = 1e-6
    end
    peak = vec(maximum(tab[1, :, :]; dims = 2))
    @test peak[17] > peak[9] > peak[1] > 0
    @test iszero(tab[1, 9, end])            # a contact: the pulse has ended inside the window
    @test hammer_pulses(model, vels, 480, 48000) == tab
end

end
