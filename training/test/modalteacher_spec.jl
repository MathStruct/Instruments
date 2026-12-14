# Spec-driven tests of T-094 (InstrumentsTraining.Piano.ModalTeacher), written from the module
# specification before the implementation exists: this file has not been run against a passing
# implementation. It covers the frozen split constants, the leakage guard and the cell
# partition, the deterministic teacher grid and its CSV, the inherited licence and the
# provenance of teacher and student manifests (ADR-0007 / ADR-0010), the per-partial
# excitation extraction, the recording + teacher combination and validation-only candidate
# selection.
#
# Everything is synthetic (tiny `PianoTables`, small model directories in `mktempdir()`): no
# `data/salamander/` and no `models/piano/` is needed, so `Pkg.test()` runs offline.
using Test
using Random
using InstrumentsTraining
import SHA
import TOML

@testset "T-094 ModalTeacher" begin

MT = InstrumentsTraining.Piano.ModalTeacher
RP = InstrumentsTraining.Piano.ReferencePiano
PMF = InstrumentsTraining.Piano.PianoModelFile
EP = InstrumentsTraining.EvalProtocol

cells(ks, ls) = [(k, l) for k in ks for l in ls]
bits(A) = reinterpret(UInt64, vec(A))

# --- fixtures: synthetic tables -----------------------------------------------------------

f0_of_key(k) = 440.0 * 2.0^((k - 69) / 12)

# 88 keys, 5 exactly harmonic partials each (well separated), only component 1 sounds (its
# complex gains over the two channels have unit joint norm, as in `expand`'s factorisation),
# four velocity layers, no attack, no noises. `contact = 0` is the impulse.
function synth_tables(; fs = 48000.0, P = 5, contact = 0.0, shift = 0.0)
    K, S, C, V = 88, 3, 2, 4
    layer_vel = [30.0, 60.0, 90.0, 120.0]
    layers = [4, 8, 12, 16]
    npart = fill(P, K)
    has_damper = [k + 20 < 90 for k in 1:K]
    freq = zeros(K, S, P); decay = zeros(K, S, P); damped = zeros(K, S, P)
    E = fill(RP.DB_FLOOR, V, K, S, P)
    G = zeros(ComplexF64, C, K, S, P)
    for i in 1:K, n in 1:P
        f = n * f0_of_key(i + 20)
        for s in 1:S
            freq[i, s, n] = f
            decay[i, s, n] = 1.5 + 0.8n
            damped[i, s, n] = has_damper[i] ? max(decay[i, s, n], 23.0) : decay[i, s, n]
        end
        for v in 1:V
            E[v, i, 1, n] = -25.0 - 3n + 0.1 * layer_vel[v] + 0.05 * (i - 40) + 0.7 * sin(i + n + v) + shift
        end
        G[1, i, 1, n] = 0.8 * cis(0.3 + 0.1n)
        G[2, i, 1, n] = 0.6 * cis(-0.5 + 0.05n)
    end
    return RP.PianoTables(fs, layer_vel, layers, npart, has_damper, freq, decay, damped, E, G,
        fill(contact, V, K))
end

seg(c) = Dict{String,Any}("segments" => [Dict{String,Any}("lo" => 0.0, "hi" => 1000.0, "coeffs" => [c])])
CURVES = RP.Curves(
    Dict{String,Any}("cents_et" => seg(0.0), "log10_B" => seg(-4.0)),
    Dict{String,Any}("log_alpha_s" => seg(0.0), "log_beta_s" => seg(-8.0),
        "log_alpha_d" => seg(0.5), "log_beta_d" => seg(-8.0)))

SAL_SOURCE = Dict{String,Any}("name" => "Salamander Grand Piano", "author" => "Alexander Holm",
    "license" => "CC-BY-3.0", "url" => "https://example.org/salamander",
    "attribution" => "Salamander samples by Alexander Holm (CC-BY-3.0)")
NC_SOURCE = Dict{String,Any}("name" => "IRCAM Test Set", "author" => "IRCAM",
    "license" => "CC-BY-NC-SA-4.0", "attribution" => "IRCAM test samples, non-commercial share-alike")
CC0_SOURCE = Dict{String,Any}("name" => "Public Domain Notes", "license" => "CC0-1.0",
    "attribution" => "Public domain notes")
MIT_SOURCE = Dict{String,Any}("name" => "MIT Tool Output", "license" => "MIT")

# A valid teacher model directory (format v8, measured-modal) with the given licence and sources.
function write_teacher(dir; license, sources, name = "teacher-synth", version = "2026-12-01",
        commit = "cafe1234")
    T = synth_tables(; contact = 0.002)
    fit = Dict{String,Any}("commit" => commit, "julia_manifest_sha256" => "ab"^32, "tasks" => ["T-087"])
    man = RP.piano_manifest(T; name = name, model_version = version, channel_names = ["l", "r"],
        license = license, sources = sources, fit = fit,
        damper = Dict{String,Any}("placeholder" => false))
    PMF.write_piano_model(dir; tensors = RP.piano_tensors(T, CURVES), manifest = man)
    return dir
end

TNAME = "teacher-synth"
TVER = "2026-12-01"
TENTRY_NAME = "$TNAME/$TVER"

# Rewrite `dir`'s manifest.toml after `f!(manifest)`.
function edit_manifest!(dir, f!)
    path = joinpath(dir, "manifest.toml")
    man = TOML.parsefile(path)
    f!(man)
    open(io -> TOML.print(io, man), path, "w")
    return dir
end

# =========================================================================================
@testset "1. frozen split constants" begin
    @test MT.T094_ALL_KEYS isa Vector{Int}
    @test MT.T094_ALL_KEYS == collect(21:108)
    @test length(MT.T094_ALL_KEYS) == 88

    @test MT.T094_HELD_OUT_KEYS isa Vector{Int}
    @test MT.T094_HELD_OUT_KEYS == [30, 51, 60, 69, 78]
    @test MT.T094_HELD_OUT_KEYS == EP.SALAMANDER_HELD_OUT_KEYS
    @test MT.T094_HELD_OUT_LAYERS isa Vector{Int}
    @test MT.T094_HELD_OUT_LAYERS == [3, 6, 10, 14]
    @test MT.T094_HELD_OUT_LAYERS == EP.SALAMANDER_HELD_OUT_LAYERS

    @test MT.T094_RECORDING_LAYERS isa Vector{Int}
    @test MT.T094_RECORDING_LAYERS == [1, 2, 4, 8, 12, 16]
    @test MT.T094_TEACHER_EXTRA_LAYERS isa Vector{Int}
    @test MT.T094_TEACHER_EXTRA_LAYERS == [5, 7, 9, 11, 13, 15]

    @test MT.T094_TRAIN_LAYERS isa Vector{Int}
    @test MT.T094_TRAIN_LAYERS == [1, 2, 4, 5, 7, 8, 9, 11, 12, 13, 15, 16]
    @test length(MT.T094_TRAIN_LAYERS) == 12
    @test issorted(MT.T094_TRAIN_LAYERS)
    @test isempty(intersect(MT.T094_TRAIN_LAYERS, MT.T094_HELD_OUT_LAYERS))
    @test MT.T094_TRAIN_LAYERS == sort(union(MT.T094_RECORDING_LAYERS, MT.T094_TEACHER_EXTRA_LAYERS))
    # the three layer groups tile 1:16 with no overlap
    @test sort(vcat(MT.T094_TRAIN_LAYERS, MT.T094_HELD_OUT_LAYERS)) == collect(1:16)
    @test isempty(intersect(MT.T094_RECORDING_LAYERS, MT.T094_TEACHER_EXTRA_LAYERS))

    @test MT.T094_LAYER_VELOCITIES isa Vector{Float64}
    @test MT.T094_LAYER_VELOCITIES == [13.5, 30.5, 35.5, 40.0, 45.0, 48.5, 53.5, 60.5, 68.5, 76.5,
        84.5, 92.5, 100.5, 108.5, 116.5, 124.0]
    @test length(MT.T094_LAYER_VELOCITIES) == 16
    @test all(diff(MT.T094_LAYER_VELOCITIES) .> 0)

    @test MT.T094_RECORDING_KEYS isa Vector{Int}
    @test MT.T094_RECORDING_KEYS == setdiff(collect(21:3:105), MT.T094_HELD_OUT_KEYS)
    @test length(MT.T094_RECORDING_KEYS) == 24
    @test issorted(MT.T094_RECORDING_KEYS)
    @test all(k -> k in EP.SALAMANDER_VALID_KEYS, MT.T094_RECORDING_KEYS)

    @test MT.T094_TEACHER_ONLY_KEYS isa Vector{Int}
    @test MT.T094_TEACHER_ONLY_KEYS == setdiff(collect(21:108), collect(21:3:105))
    @test length(MT.T094_TEACHER_ONLY_KEYS) == 59
    @test 108 in MT.T094_TEACHER_ONLY_KEYS
    @test 22 in MT.T094_TEACHER_ONLY_KEYS
    @test isempty(intersect(MT.T094_TEACHER_ONLY_KEYS, MT.T094_RECORDING_KEYS))
    @test isempty(intersect(MT.T094_TEACHER_ONLY_KEYS, MT.T094_HELD_OUT_KEYS))

    @test MT.T094_TRAIN_KEYS isa Vector{Int}
    @test MT.T094_TRAIN_KEYS == setdiff(collect(21:108), MT.T094_HELD_OUT_KEYS)
    @test length(MT.T094_TRAIN_KEYS) == 83
    @test issorted(MT.T094_TRAIN_KEYS)
    @test isempty(intersect(MT.T094_TRAIN_KEYS, MT.T094_HELD_OUT_KEYS))
    @test sort(vcat(MT.T094_RECORDING_KEYS, MT.T094_TEACHER_ONLY_KEYS, MT.T094_HELD_OUT_KEYS)) == MT.T094_ALL_KEYS
    @test sort(vcat(MT.T094_RECORDING_KEYS, MT.T094_TEACHER_ONLY_KEYS)) == MT.T094_TRAIN_KEYS
end

# =========================================================================================
@testset "2a. assert_t094_no_leakage" begin
    chk = MT.assert_t094_no_leakage
    @testset "clean inputs return nothing" begin
        @test chk([(21, 1), (24, 2), (105, 16)], [(22, 5), (108, 7)]) === nothing
        @test chk(Tuple{Int,Int}[], Tuple{Int,Int}[]) === nothing
        @test chk([(21, 1)], Tuple{Int,Int}[]) === nothing
        @test chk(Tuple{Int,Int}[], [(108, 16)]) === nothing
        # every recording cell of the frozen split and every teacher-fill cell
        rec = cells(MT.T094_RECORDING_KEYS, MT.T094_RECORDING_LAYERS)
        teach = cells(MT.T094_TEACHER_ONLY_KEYS, MT.T094_TRAIN_LAYERS)
        @test chk(rec, teach) === nothing
        # generic iterables
        @test chk(((k, 1) for k in (21, 24, 27)), Set([(22, 2), (23, 4)])) === nothing
        @test chk(Tuple{Int,Int}[(21, 1)], ((108, l) for l in MT.T094_TRAIN_LAYERS)) === nothing
    end

    @testset "boundary keys and layers" begin
        # keys 21 and 108, layers 1 and 16 are the edge of the legal range (teacher side)
        @test chk(Tuple{Int,Int}[], [(21, 1), (108, 16)]) === nothing
        for bad in (20, 109, 0, -1, 1000)
            @test_throws ArgumentError chk([(bad, 1)], Tuple{Int,Int}[])
            @test_throws ArgumentError chk(Tuple{Int,Int}[], [(bad, 1)])
        end
        for bad in (0, 17, -3, 100)
            @test_throws ArgumentError chk([(21, bad)], Tuple{Int,Int}[])
            @test_throws ArgumentError chk(Tuple{Int,Int}[], [(24, bad)])
        end
    end

    @testset "held-out keys and layers" begin
        for k in MT.T094_HELD_OUT_KEYS
            @test_throws ArgumentError chk([(k, 1)], Tuple{Int,Int}[])
            @test_throws ArgumentError chk(Tuple{Int,Int}[], [(k, 5)])
            @test_throws ArgumentError chk([(21, 1)], [(22, 2), (k, 7)])
        end
        for l in MT.T094_HELD_OUT_LAYERS
            @test_throws ArgumentError chk([(21, l)], Tuple{Int,Int}[])
            @test_throws ArgumentError chk(Tuple{Int,Int}[], [(22, l)])
            @test_throws ArgumentError chk([(24, 1), (27, l)], [(22, 2)])
        end
        # custom held-out sets replace the frozen ones
        @test_throws ArgumentError chk([(24, 1)], Tuple{Int,Int}[]; held_out_keys = [24])
        @test chk([(30, 1)], Tuple{Int,Int}[]; held_out_keys = [24]) === nothing
        @test_throws ArgumentError chk([(21, 1)], Tuple{Int,Int}[]; held_out_layers = [1])
        @test chk([(21, 3)], [(22, 6)]; held_out_layers = [1]) === nothing
        @test chk([(30, 3)], [(51, 6)]; held_out_keys = Int[], held_out_layers = Int[]) === nothing
    end

    @testset "recording keys must be Salamander-recorded keys (21:3:105)" begin
        for bad in (22, 23, 108, 107, 106, 100)
            @test_throws ArgumentError chk([(bad, 1)], Tuple{Int,Int}[])
        end
        # the same keys are fine as teacher-only cells
        for k in (22, 23, 106, 107, 108)
            @test chk(Tuple{Int,Int}[], [(k, 1)]) === nothing
        end
        # also with the held-out sets switched off
        @test_throws ArgumentError chk([(108, 1)], Tuple{Int,Int}[]; held_out_keys = Int[], held_out_layers = Int[])
        @test_throws ArgumentError chk([(22, 1)], Tuple{Int,Int}[]; held_out_keys = Int[], held_out_layers = Int[])
    end

    @testset "duplicates" begin
        @test_throws ArgumentError chk([(21, 1), (21, 1)], Tuple{Int,Int}[])
        @test_throws ArgumentError chk([(21, 1), (24, 2), (21, 1)], Tuple{Int,Int}[])
        @test_throws ArgumentError chk(Tuple{Int,Int}[], [(22, 5), (22, 5)])
        @test_throws ArgumentError chk([(21, 1)], [(108, 7), (23, 2), (108, 7)])
        # same key with different layers, or same layer with different keys, is not a duplicate
        @test chk([(21, 1), (21, 2), (24, 1)], [(22, 5), (22, 7), (23, 5)]) === nothing
    end
end

# =========================================================================================
@testset "2b. partition_fitting_cells" begin
    part = MT.partition_fitting_cells
    full_grid(keys_ = MT.T094_TRAIN_KEYS, layers_ = MT.T094_TRAIN_LAYERS) =
        [(k, l) for k in sort(keys_) for l in sort(layers_)]

    @testset "frozen split" begin
        rec = cells(MT.T094_RECORDING_KEYS, MT.T094_RECORDING_LAYERS)
        p = part(rec)
        @test keys(p) == (:recording_cells, :teacher_fill_cells, :anchor_cells)
        @test p.recording_cells isa Vector{Tuple{Int,Int}}
        @test p.teacher_fill_cells isa Vector{Tuple{Int,Int}}
        @test p.anchor_cells isa Vector{Tuple{Int,Int}}
        @test length(p.recording_cells) == 24 * 6
        @test p.recording_cells == sort(rec)
        @test p.anchor_cells == p.recording_cells
        @test issorted(p.recording_cells) && issorted(p.teacher_fill_cells) && issorted(p.anchor_cells)
        @test isempty(intersect(p.recording_cells, p.teacher_fill_cells))
        @test length(p.teacher_fill_cells) == 83 * 12 - 24 * 6
        @test sort(vcat(p.recording_cells, p.teacher_fill_cells)) == full_grid()
        # nothing held-out on either side
        @test all(c -> !(c[1] in MT.T094_HELD_OUT_KEYS) && !(c[2] in MT.T094_HELD_OUT_LAYERS),
            vcat(p.recording_cells, p.teacher_fill_cells))
        # the teacher fill covers all teacher-only keys at every training layer
        for k in MT.T094_TEACHER_ONLY_KEYS, l in MT.T094_TRAIN_LAYERS
            @test (k, l) in p.teacher_fill_cells
        end
        # and the extra layers at recording keys
        for k in MT.T094_RECORDING_KEYS, l in MT.T094_TEACHER_EXTRA_LAYERS
            @test (k, l) in p.teacher_fill_cells
        end
    end

    @testset "input order does not matter" begin
        rec = cells(MT.T094_RECORDING_KEYS, MT.T094_RECORDING_LAYERS)
        ref = part(rec)
        for seed in 1:3
            p = part(shuffle(MersenneTwister(seed), rec))
            @test p.recording_cells == ref.recording_cells
            @test p.teacher_fill_cells == ref.teacher_fill_cells
            @test p.anchor_cells == ref.anchor_cells
        end
        p = part(reverse(rec); train_keys = reverse(MT.T094_TRAIN_KEYS), train_layers = reverse(MT.T094_TRAIN_LAYERS))
        @test p.teacher_fill_cells == ref.teacher_fill_cells
        @test p.recording_cells == ref.recording_cells
    end

    @testset "partial recordings and empty recordings" begin
        rec = shuffle(MersenneTwister(7), cells(MT.T094_RECORDING_KEYS, MT.T094_RECORDING_LAYERS))[1:50]
        p = part(rec)
        @test p.recording_cells == sort(rec)
        @test p.anchor_cells == p.recording_cells
        @test isempty(intersect(p.recording_cells, p.teacher_fill_cells))
        @test sort(vcat(p.recording_cells, p.teacher_fill_cells)) == full_grid()
        @test length(p.teacher_fill_cells) == 996 - 50

        p0 = part(Tuple{Int,Int}[])
        @test isempty(p0.recording_cells)
        @test isempty(p0.anchor_cells)
        @test p0.teacher_fill_cells == full_grid()
        @test p0.recording_cells isa Vector{Tuple{Int,Int}}
    end

    @testset "custom train grid" begin
        p = part([(24, 2), (21, 1)]; train_keys = [24, 22, 21], train_layers = [2, 1])
        @test p.recording_cells == [(21, 1), (24, 2)]
        @test p.anchor_cells == [(21, 1), (24, 2)]
        @test p.teacher_fill_cells == [(21, 2), (22, 1), (22, 2), (24, 1)]
        @test sort(vcat(p.recording_cells, p.teacher_fill_cells)) == full_grid([21, 22, 24], [1, 2])
        # a single-cell grid fully recorded leaves nothing to fill
        p1 = part([(21, 1)]; train_keys = [21], train_layers = [1])
        @test p1.recording_cells == [(21, 1)]
        @test isempty(p1.teacher_fill_cells)
        @test p1.anchor_cells == p1.recording_cells
    end

    @testset "refusals" begin
        rec = [(21, 1), (24, 2)]
        # recording cells
        for k in MT.T094_HELD_OUT_KEYS
            @test_throws ArgumentError part([(k, 1)])
        end
        for l in MT.T094_HELD_OUT_LAYERS
            @test_throws ArgumentError part([(21, l)])
        end
        @test_throws ArgumentError part([(108, 1)])          # not a recorded key
        @test_throws ArgumentError part([(22, 1)])
        @test_throws ArgumentError part([(20, 1)])
        @test_throws ArgumentError part([(21, 0)])
        @test_throws ArgumentError part([(21, 17)])
        @test_throws ArgumentError part([(21, 1), (21, 1)])  # duplicates
        # train keys
        for k in MT.T094_HELD_OUT_KEYS
            @test_throws ArgumentError part(rec; train_keys = vcat(MT.T094_TRAIN_KEYS, k))
        end
        @test_throws ArgumentError part(rec; train_keys = vcat(MT.T094_TRAIN_KEYS, 20))
        @test_throws ArgumentError part(rec; train_keys = vcat(MT.T094_TRAIN_KEYS, 109))
        # train layers
        for l in MT.T094_HELD_OUT_LAYERS
            @test_throws ArgumentError part(rec; train_layers = vcat(MT.T094_TRAIN_LAYERS, l))
        end
        @test_throws ArgumentError part(rec; train_layers = vcat(MT.T094_TRAIN_LAYERS, 0))
        @test_throws ArgumentError part(rec; train_layers = vcat(MT.T094_TRAIN_LAYERS, 17))
        # a custom held-out set is honoured
        @test_throws ArgumentError part([(24, 2)]; train_keys = [21, 24], train_layers = [1, 2], held_out_keys = [24])
        @test_throws ArgumentError part([(21, 2)]; train_keys = [21, 24], train_layers = [1, 2], held_out_layers = [2])
    end
end

# =========================================================================================
@testset "3a. build_teacher_grid" begin
    grid = MT.build_teacher_grid
    @testset "default grid" begin
        rows = grid()
        @test length(rows) == 83 * 12 == 996
        @test all(r -> r isa NamedTuple, rows)
        @test keys(rows[1]) == (:id, :key, :layer, :velocity, :duration_s)
        @test all(r -> r.id isa String && r.key isa Int && r.layer isa Int &&
            r.velocity isa Float64 && r.duration_s isa Float64, rows)
        @test issorted(rows; by = r -> (r.key, r.layer))
        @test all(r -> r.id == "k$(r.key)_v$(r.layer)", rows)
        @test all(r -> r.velocity == MT.T094_LAYER_VELOCITIES[r.layer], rows)
        @test all(r -> r.duration_s == 2.5, rows)
        @test length(unique(r.id for r in rows)) == 996
        @test !any(r -> r.key in (30, 51, 60, 69, 78), rows)
        @test !any(r -> r.layer in (3, 6, 10, 14), rows)
        @test sort(unique(r.key for r in rows)) == MT.T094_TRAIN_KEYS
        @test sort(unique(r.layer for r in rows)) == MT.T094_TRAIN_LAYERS
        @test rows[1] == (; id = "k21_v1", key = 21, layer = 1, velocity = 13.5, duration_s = 2.5)
        @test rows[end] == (; id = "k108_v16", key = 108, layer = 16, velocity = 124.0, duration_s = 2.5)
        @test grid() == rows                                   # deterministic
    end

    @testset "input order does not matter" begin
        ref = grid()
        @test grid(; keys = reverse(MT.T094_TRAIN_KEYS), layers = reverse(MT.T094_TRAIN_LAYERS)) == ref
        for seed in 1:4
            rng = MersenneTwister(seed)
            @test grid(; keys = shuffle(rng, MT.T094_TRAIN_KEYS), layers = shuffle(rng, MT.T094_TRAIN_LAYERS)) == ref
        end
        a = grid(; keys = [40, 22, 108], layers = [16, 1, 5])
        b = grid(; keys = [108, 40, 22], layers = [5, 16, 1])
        @test a == b
        @test [(r.key, r.layer) for r in a] == cells([22, 40, 108], [1, 5, 16])
    end

    @testset "duration, subsets, relaxed held-out sets" begin
        rows = grid(; keys = [21, 108], layers = [1, 16], duration_s = 1)
        @test length(rows) == 4
        @test all(r -> r.duration_s === 1.0, rows)
        rows = grid(; keys = [22], layers = [2, 4], duration_s = 0.75f0)
        @test all(r -> r.duration_s == 0.75 && r.duration_s isa Float64, rows)
        @test [r.id for r in rows] == ["k22_v2", "k22_v4"]
        @test [r.velocity for r in rows] == [30.5, 40.0]
        # the held-out sets are parameters: switched off, held-out cells are accepted
        rows = grid(; keys = [30], layers = [3], held_out_keys = Int[], held_out_layers = Int[])
        @test rows == [(; id = "k30_v3", key = 30, layer = 3, velocity = 35.5, duration_s = 2.5)]
        @test_throws ArgumentError grid(; keys = [30], layers = [3], held_out_keys = Int[])
        @test_throws ArgumentError grid(; keys = [30], layers = [3], held_out_layers = Int[])
        @test_throws ArgumentError grid(; keys = [24], layers = [1], held_out_keys = [24])
    end

    @testset "refusals" begin
        @test_throws ArgumentError grid(; keys = Int[])
        @test_throws ArgumentError grid(; layers = Int[])
        @test_throws ArgumentError grid(; keys = Int[], layers = Int[])
        for d in (0.0, -1.0, -2.5, NaN, Inf, -Inf, 0)
            @test_throws ArgumentError grid(; duration_s = d)
        end
        for k in MT.T094_HELD_OUT_KEYS
            @test_throws ArgumentError grid(; keys = vcat(MT.T094_TRAIN_KEYS, k))
            @test_throws ArgumentError grid(; keys = [k])
        end
        for l in MT.T094_HELD_OUT_LAYERS
            @test_throws ArgumentError grid(; layers = vcat(MT.T094_TRAIN_LAYERS, l))
            @test_throws ArgumentError grid(; layers = [l])
        end
        for k in (20, 109, 0, -5)
            @test_throws ArgumentError grid(; keys = [21, k])
        end
        for l in (0, 17, -1)
            @test_throws ArgumentError grid(; layers = [1, l])
        end
    end
end

# =========================================================================================
@testset "3b. grid CSV" begin
    rows = MT.build_teacher_grid()
    csv = MT.format_grid_csv(rows)

    @testset "format" begin
        @test csv isa String
        @test endswith(csv, "\n")
        @test !endswith(csv, "\n\n")
        @test !occursin('\r', csv)
        lines = split(chomp(csv), '\n')
        @test lines[1] == "id,key,velocity,duration_s"
        @test length(lines) == length(rows) + 1
        for (line, r) in zip(lines[2:end], rows)
            f = split(line, ',')
            @test length(f) == 4
            @test f[1] == r.id
            @test parse(Int, f[2]) == r.key
            @test parse(Float64, f[3]) == r.velocity
            @test parse(Float64, f[4]) == r.duration_s
        end
        # a subset: header only for no rows, one line per row otherwise
        @test MT.format_grid_csv(rows[1:0]) == "id,key,velocity,duration_s\n"
        two = MT.format_grid_csv(rows[1:2])
        @test count(==('\n'), two) == 3
        @test startswith(two, "id,key,velocity,duration_s\nk21_v1,21,")
    end

    @testset "byte-identical" begin
        @test MT.format_grid_csv(rows) == csv
        @test codeunits(MT.format_grid_csv(MT.build_teacher_grid())) == codeunits(csv)
        for seed in 1:3
            rng = MersenneTwister(seed)
            shuffled = MT.build_teacher_grid(; keys = shuffle(rng, MT.T094_TRAIN_KEYS),
                layers = shuffle(rng, MT.T094_TRAIN_LAYERS))
            @test codeunits(MT.format_grid_csv(shuffled)) == codeunits(csv)
        end
        small_a = MT.build_teacher_grid(; keys = [40, 22], layers = [5, 1], duration_s = 3)
        small_b = MT.build_teacher_grid(; keys = [22, 40], layers = [1, 5], duration_s = 3.0)
        @test MT.format_grid_csv(small_a) == MT.format_grid_csv(small_b)
    end

    @testset "write_grid_csv" begin
        mktempdir() do dir
            path = joinpath(dir, "nested", "deeper", "grid.csv")
            @test !isdir(dirname(path))
            @test MT.write_grid_csv(path, rows) == path
            @test isfile(path)
            @test read(path, String) == csv
            @test read(path) == codeunits(csv)
            # writing again (also to an existing directory) gives the same bytes
            @test MT.write_grid_csv(path, rows) == path
            @test read(path) == codeunits(csv)
            path2 = joinpath(dir, "flat.csv")
            @test MT.write_grid_csv(path2, rows[1:5]) == path2
            @test read(path2, String) == MT.format_grid_csv(rows[1:5])
        end
    end
end

# =========================================================================================
@testset "4a. inherited_license" begin
    il = MT.inherited_license
    NC = ("CC-BY-NC-SA-2.0", "CC-BY-NC-SA-2.0-FR", "CC-BY-NC-SA-3.0", "CC-BY-NC-SA-4.0")

    @testset "permissive only" begin
        @test il(["MIT"]) == "MIT"
        @test il(["CC0-1.0"]) == "MIT"
        @test il(["MIT", "CC0-1.0"]) == "MIT"
        @test il(["CC0-1.0", "CC0-1.0", "MIT"]) == "MIT"
        @test il(["MIT"]) isa String
    end

    @testset "attribution licences" begin
        @test il(["CC-BY-3.0"]) == "CC-BY-4.0"
        @test il(["CC-BY-4.0"]) == "CC-BY-4.0"
        @test il(["CC-BY-3.0", "CC-BY-4.0"]) == "CC-BY-4.0"
        @test il(["MIT", "CC-BY-3.0"]) == "CC-BY-4.0"
        @test il(["CC0-1.0", "CC-BY-4.0", "MIT"]) == "CC-BY-4.0"
    end

    @testset "non-commercial share-alike wins" begin
        for nc in NC
            @test il([nc]) == "CC-BY-NC-SA-4.0"
            @test il(["MIT", nc]) == "CC-BY-NC-SA-4.0"
            @test il([nc, "CC-BY-4.0"]) == "CC-BY-NC-SA-4.0"
            @test il(["CC-BY-3.0", "CC0-1.0", nc, "MIT"]) == "CC-BY-NC-SA-4.0"
        end
        @test il(["CC-BY-NC-SA-2.0", "CC-BY-NC-SA-4.0"]) == "CC-BY-NC-SA-4.0"
    end

    @testset "order independence and iterables" begin
        pool = ["MIT", "CC0-1.0", "CC-BY-3.0", "CC-BY-4.0", "CC-BY-NC-SA-3.0"]
        for seed in 1:5
            sub = shuffle(MersenneTwister(seed), pool)[1:3]
            @test il(sub) == il(reverse(sub))
            @test il(sub) == il(Tuple(sub))
            @test il(sub) == il(Set(sub))
            @test il(sub) == il(s for s in sub)
        end
        @test il(("MIT", "CC0-1.0")) == "MIT"
        @test il(s for s in ["CC-BY-3.0", "MIT"]) == "CC-BY-4.0"
    end

    @testset "refusals" begin
        @test_throws ArgumentError il(String[])
        @test_throws ArgumentError il(())
        @test_throws ArgumentError il(s for s in String[])
        for bad in ("", "UNKNOWN", "UIOWA", "Proprietary", "  ", "cc-by-4.0", "GPL-3.0-only")
            @test_throws ArgumentError il([bad])
            # an unknown licence is never absorbed by a more restrictive one
            @test_throws ArgumentError il(["MIT", bad])
            @test_throws ArgumentError il(["CC-BY-NC-SA-4.0", bad])
            @test_throws ArgumentError il([bad, "CC-BY-4.0"])
        end
    end
end

# =========================================================================================
@testset "4b. teacher_source_entry" begin
    @testset "CC-BY-4.0 teacher" begin
        mktempdir() do root
            tdir = write_teacher(joinpath(root, "t"); license = "CC-BY-4.0", sources = [SAL_SOURCE])
            e = MT.teacher_source_entry(tdir)
            @test e isa Dict{String,Any}
            @test issubset(keys(e), keys(PMF.SOURCE_FIELDS))
            @test haskey(e, "name") && haskey(e, "license")
            @test e["name"] == TENTRY_NAME
            @test e["license"] == "CC-BY-4.0"
            @test occursin(r"^[0-9a-f]{64}$", e["sha256"])
            @test e["sha256"] == bytes2hex(open(SHA.sha256, joinpath(tdir, "model.safetensors")))
            @test occursin("measured-modal", e["author"])
            @test occursin("reference", e["author"])
            @test occursin("fitted", e["author"])
            @test occursin("cafe1234", e["author"])
            for part in (TNAME, TVER, "cafe1234", "reference", "fitted", SAL_SOURCE["attribution"])
                @test occursin(part, e["attribution"])
            end
            # deterministic
            @test MT.teacher_source_entry(tdir) == e
        end
    end

    @testset "non-commercial teacher" begin
        mktempdir() do root
            tdir = write_teacher(joinpath(root, "t"); license = "CC-BY-NC-SA-4.0", sources = [NC_SOURCE])
            e = MT.teacher_source_entry(tdir)
            @test e["license"] == "CC-BY-NC-SA-4.0"
            @test occursin(NC_SOURCE["attribution"], e["attribution"])
            @test issubset(keys(e), keys(PMF.SOURCE_FIELDS))
        end
    end

    @testset "the most restrictive of manifest and sources wins" begin
        mktempdir() do root
            # manifest says CC-BY-4.0 but a source is non-commercial
            t1 = write_teacher(joinpath(root, "t1"); license = "CC-BY-4.0", sources = [SAL_SOURCE, NC_SOURCE])
            @test MT.teacher_source_entry(t1)["license"] == "CC-BY-NC-SA-4.0"
            # manifest says MIT but a source needs attribution
            t2 = write_teacher(joinpath(root, "t2"); license = "MIT", sources = [CC0_SOURCE, SAL_SOURCE])
            @test MT.teacher_source_entry(t2)["license"] == "CC-BY-4.0"
            # only permissive
            t3 = write_teacher(joinpath(root, "t3"); license = "MIT", sources = [CC0_SOURCE, MIT_SOURCE])
            @test MT.teacher_source_entry(t3)["license"] == "MIT"
        end
    end

    @testset "quality and variant" begin
        mktempdir() do root
            tdir = write_teacher(joinpath(root, "t"); license = "CC-BY-4.0", sources = [SAL_SOURCE])
            e = MT.teacher_source_entry(tdir; quality = "draft", variant = "smoothed")
            @test occursin("draft", e["author"]) && occursin("smoothed", e["author"])
            @test occursin("draft", e["attribution"]) && occursin("smoothed", e["attribution"])
            @test e["sha256"] == MT.teacher_source_entry(tdir)["sha256"]
        end
    end

    @testset "sha256 follows the weights file" begin
        mktempdir() do root
            tdir = write_teacher(joinpath(root, "t"); license = "CC-BY-4.0", sources = [SAL_SOURCE])
            before = MT.teacher_source_entry(tdir)["sha256"]
            copy_dir = joinpath(root, "copy")
            cp(tdir, copy_dir)
            @test MT.teacher_source_entry(copy_dir)["sha256"] == before
            open(joinpath(copy_dir, "model.safetensors"), "a") do io
                write(io, 0x00)
            end
            after = MT.teacher_source_entry(copy_dir)["sha256"]
            @test after != before
            @test after == bytes2hex(open(SHA.sha256, joinpath(copy_dir, "model.safetensors")))
        end
    end

    @testset "refusals" begin
        mktempdir() do root
            @test_throws ArgumentError MT.teacher_source_entry(joinpath(root, "does-not-exist"))
            empty_dir = mkpath(joinpath(root, "empty"))
            @test_throws ArgumentError MT.teacher_source_entry(empty_dir)

            tdir = write_teacher(joinpath(root, "t"); license = "CC-BY-4.0", sources = [SAL_SOURCE])
            no_model = joinpath(root, "no_model"); cp(tdir, no_model)
            rm(joinpath(no_model, "model.safetensors"))
            @test_throws ArgumentError MT.teacher_source_entry(no_model)
            no_manifest = joinpath(root, "no_manifest"); cp(tdir, no_manifest)
            rm(joinpath(no_manifest, "manifest.toml"))
            @test_throws ArgumentError MT.teacher_source_entry(no_manifest)

            for (what, f!) in (
                    "name" => m -> delete!(m, "name"),
                    "model_version" => m -> delete!(m, "model_version"),
                    "license" => m -> delete!(m, "license"),
                    "sources" => m -> delete!(m, "sources"),
                    "fit" => m -> delete!(m, "fit"),
                    "fit.commit" => m -> delete!(m["fit"], "commit"),
                    "fit.julia_manifest_sha256" => m -> delete!(m["fit"], "julia_manifest_sha256"))
                broken = joinpath(root, "broken-" * replace(what, r"\W" => "_"))
                cp(tdir, broken)
                edit_manifest!(broken, f!)
                @test_throws ArgumentError MT.teacher_source_entry(broken)
            end

            # an unshippable licence in the teacher's sources is refused, not passed on
            bad_lic = joinpath(root, "bad_lic"); cp(tdir, bad_lic)
            edit_manifest!(bad_lic, m -> m["sources"][1]["license"] = "UIOWA")
            @test_throws ArgumentError MT.teacher_source_entry(bad_lic)
        end
    end
end

# =========================================================================================
@testset "4c. student_manifest and the model file" begin
    T_student = synth_tables(; contact = 0.003, shift = 2.0)
    student_tensors() = RP.piano_tensors(T_student, CURVES)
    mk(tdir, recs; kw...) = MT.student_manifest(T_student, recs, tdir; name = "student-synth",
        model_version = "2026-12-14", commit = "deadbeef", julia_manifest_sha256 = "0"^64, kw...)
    full_manifest(m) = merge(m, Dict{String,Any}("tensors" => InstrumentsTraining.tensor_list(student_tensors())))

    @testset "CC-BY-4.0 teacher, CC-BY-3.0 recordings" begin
        mktempdir() do root
            tdir = write_teacher(joinpath(root, "t"); license = "CC-BY-4.0", sources = [SAL_SOURCE])
            recs = [SAL_SOURCE]
            m = mk(tdir, recs)
            @test m isa Dict{String,Any}
            @test m["format"] == "piano-modal"
            @test m["format_version"] == 8
            @test m["model"] == "measured-modal"
            @test m["name"] == "student-synth"
            @test m["model_version"] == "2026-12-14"
            @test m["license"] == "CC-BY-4.0"
            @test m["fit"]["commit"] == "deadbeef"
            @test m["fit"]["julia_manifest_sha256"] == "0"^64
            @test "T-094" in m["fit"]["tasks"]
            @test m["damper"] == Dict("placeholder" => false)
            @test !haskey(m, "golden")
            @test !haskey(m, "tensors")
            entry = MT.teacher_source_entry(tdir)
            @test all(r -> any(==(r), m["sources"]), recs)
            @test any(==(entry), m["sources"])
            @test any(s -> s["name"] == TENTRY_NAME, m["sources"])
            # the manifest passes the piano model checks once `[tensors]` is added
            @test (PMF.check_manifest(full_manifest(m)); true)
        end
    end

    @testset "non-commercial teacher forces the student's licence" begin
        mktempdir() do root
            tdir = write_teacher(joinpath(root, "t"); license = "CC-BY-NC-SA-4.0", sources = [NC_SOURCE])
            m = mk(tdir, [SAL_SOURCE])                     # recordings alone would be CC-BY
            @test m["license"] == "CC-BY-NC-SA-4.0"
            @test any(s -> s["name"] == TENTRY_NAME && s["license"] == "CC-BY-NC-SA-4.0", m["sources"])
            @test any(==(SAL_SOURCE), m["sources"])
            @test (PMF.check_manifest(full_manifest(m)); true)
        end
    end

    @testset "licence matrix" begin
        mktempdir() do root
            by_teacher = write_teacher(joinpath(root, "by"); license = "CC-BY-4.0", sources = [SAL_SOURCE])
            nc_teacher = write_teacher(joinpath(root, "nc"); license = "CC-BY-NC-SA-4.0", sources = [NC_SOURCE])
            hidden = write_teacher(joinpath(root, "hidden"); license = "CC-BY-4.0", sources = [SAL_SOURCE, NC_SOURCE])
            mit_teacher = write_teacher(joinpath(root, "mit"); license = "MIT", sources = [CC0_SOURCE])
            # recordings that are non-commercial: even a permissive teacher cannot lower it
            @test mk(by_teacher, [NC_SOURCE])["license"] == "CC-BY-NC-SA-4.0"
            @test mk(by_teacher, [SAL_SOURCE, NC_SOURCE])["license"] == "CC-BY-NC-SA-4.0"
            # the teacher's own sources count, not just its headline licence
            @test mk(hidden, [CC0_SOURCE])["license"] == "CC-BY-NC-SA-4.0"
            # permissive all the way
            @test mk(mit_teacher, [CC0_SOURCE, MIT_SOURCE])["license"] == "MIT"
            # an attribution licence anywhere raises it to CC-BY-4.0
            @test mk(mit_teacher, [SAL_SOURCE])["license"] == "CC-BY-4.0"
            @test mk(by_teacher, [CC0_SOURCE])["license"] == "CC-BY-4.0"
            # an unshippable recording licence is refused
            bad = Dict{String,Any}("name" => "UIOWA Notes", "license" => "UIOWA")
            @test_throws ArgumentError mk(by_teacher, [bad])
        end
    end

    @testset "options" begin
        mktempdir() do root
            tdir = write_teacher(joinpath(root, "t"); license = "CC-BY-4.0", sources = [SAL_SOURCE])
            m = mk(tdir, [SAL_SOURCE]; quality = "draft", variant = "smoothed", tasks = ["T-094", "T-087"])
            @test m["fit"]["tasks"] == ["T-094", "T-087"]
            entry = MT.teacher_source_entry(tdir; quality = "draft", variant = "smoothed")
            @test any(==(entry), m["sources"])
            g = Dict{String,Any}("rate_hz" => 48000, "seconds" => 0.01, "max_abs_error_rel_peak" => 1e-4,
                "block_sizes" => [1, 64, 513])
            m = mk(tdir, [SAL_SOURCE]; golden = g, damper = Dict{String,Any}("placeholder" => true, "damped_t60_s" => 0.3))
            @test m["golden"] == g
            @test m["damper"] == Dict("placeholder" => true, "damped_t60_s" => 0.3)
        end
    end

    @testset "write and validate a student model ($label)" for (label, tlic, tsrc, want) in (
            ("CC-BY-4.0 teacher", "CC-BY-4.0", SAL_SOURCE, "CC-BY-4.0"),
            ("CC-BY-NC-SA-4.0 teacher", "CC-BY-NC-SA-4.0", NC_SOURCE, "CC-BY-NC-SA-4.0"))
        mktempdir() do root
            tdir = write_teacher(joinpath(root, "t"); license = tlic, sources = [tsrc])
            m = mk(tdir, [SAL_SOURCE])
            sdir = joinpath(root, "student")
            PMF.write_piano_model(sdir; tensors = student_tensors(), manifest = m)
            r = PMF.validate_piano_model(sdir)
            @test r.manifest["license"] == want
            @test r.manifest["model"] == "measured-modal"
            @test r.manifest["format_version"] == 8
            @test "T-094" in r.manifest["fit"]["tasks"]
            @test r.manifest["fit"]["commit"] == "deadbeef"

            lic = read(joinpath(sdir, "LICENSE"), String)
            @test occursin(want, lic)
            att = read(joinpath(sdir, "ATTRIBUTION.md"), String)
            @test occursin(want, att)
            @test occursin(TENTRY_NAME, att)                  # the teacher
            @test occursin("cafe1234", att)                   # the teacher's fit commit
            @test occursin("Salamander Grand Piano", att)     # a recording source
            @test occursin(tsrc["attribution"], att)          # the teacher's inherited attribution
            entry_sha = MT.teacher_source_entry(tdir)["sha256"]
            @test any(s -> get(s, "sha256", "") == entry_sha, r.manifest["sources"])
        end
    end
end

# =========================================================================================
@testset "5. extract_partial_excitation_db" begin
    T = synth_tables()
    fs = T.fs_ref
    render(key, vel; secs = 1.0) =
        RP.render_events(T, [RP.Event(0, RP.ON, key, vel)], round(Int, secs * fs))
    extract = MT.extract_partial_excitation_db
    truth(key, vel) = RP.excitation_db(T, key, vel)[1, 1:T.npart[key-20]]

    @testset "output shape" begin
        y = render(60, 75.0)
        E = extract(y, fs, T, 60, 75.0)
        @test E isa Vector{Float64}
        @test length(E) == T.npart[60-20] == 5
        @test all(isfinite, E)
        # the length follows the key's partial count
        T2 = synth_tables(; P = 5)
        npart2 = copy(T2.npart); npart2[96-20] = 3
        T3 = RP.PianoTables(T2.fs_ref, T2.layer_vel, T2.layers, npart2, T2.has_damper, T2.freq, T2.decay,
            T2.damped, T2.excite_db, T2.out_gain, T2.contact)
        y3 = RP.render_events(T3, [RP.Event(0, RP.ON, 96, 75.0)], 48000)
        @test length(extract(y3, fs, T3, 96, 75.0)) == 3
    end

    @testset "self-consistency round trip (< 0.5 dB)" begin
        for key in (36, 60, 96), vel in (45.0, 75.0, 105.0)
            y = render(key, vel)
            E = extract(y, fs, T, key, vel)
            t = truth(key, vel)
            @test length(E) == length(t)
            @test maximum(abs.(E .- t)) < 0.5
        end
        # a shorter window recovers the same excitations
        y = render(60, 75.0)
        for w in (0.25, 0.5)
            E = extract(y, fs, T, 60, 75.0; window_s = w)
            @test maximum(abs.(E .- truth(60, 75.0))) < 0.5
        end
        # the layer velocities themselves and values above the loudest layer
        for vel in (30.0, 60.0, 120.0, 127.0)
            E = extract(render(60, vel), fs, T, 60, vel)
            @test maximum(abs.(E .- truth(60, vel))) < 0.5
        end
        # another table with different levels gives correspondingly different excitations
        Tq = synth_tables(; shift = -12.0)
        yq = RP.render_events(Tq, [RP.Event(0, RP.ON, 60, 75.0)], 48000)
        Eq = extract(yq, fs, Tq, 60, 75.0)
        @test maximum(abs.(Eq .- RP.excitation_db(Tq, 60, 75.0)[1, 1:5])) < 0.5
    end

    @testset "linearity: scaling the audio shifts every partial by the gain" begin
        y = render(60, 75.0)
        base = extract(y, fs, T, 60, 75.0)
        for g in (6.0, -13.5, 40.0, -60.0)
            E = extract(y .* 10^(g / 20), fs, T, 60, 75.0)
            @test maximum(abs.(E .- (base .+ g))) < 1e-6
        end
        # holds for arbitrary audio, not only for a rendered note
        noise = randn(MersenneTwister(94), 24000, 2)
        En = extract(noise, fs, T, 48, 80.0)
        for g in (3.0, -20.0)
            @test maximum(abs.(extract(noise .* 10^(g / 20), fs, T, 48, 80.0) .- (En .+ g))) < 1e-6
        end
        # single-precision audio gives the same answer
        @test maximum(abs.(extract(Float32.(y), fs, T, 60, 75.0) .- base)) < 0.01
    end

    @testset "L1 regression: out-of-band partials and short-window midpoint clamping" begin
        # Partial above Nyquist (7 kHz at 13 kHz sample rate) must return DB_FLOOR even with a 6 kHz tone
        fs_lo = 13_000.0
        n_lo = 6500
        t_lo = (0:n_lo-1) ./ fs_lo
        tone6k = repeat(sin.(2π * 6000.0 .* t_lo), 1, 2)
        T_nyq = synth_tables(; fs = fs_lo, P = 3)
        T_nyq.freq[60 - 20, :, 1] .= 6000.0
        T_nyq.freq[60 - 20, :, 2] .= 7000.0
        T_nyq.freq[60 - 20, :, 3] .= 9000.0
        ex_nyq = extract(tone6k, fs_lo, T_nyq, 60, 64.0; window_s = 0.5)
        @test ex_nyq[1] > -50.0
        @test ex_nyq[2] == RP.DB_FLOOR
        @test ex_nyq[3] == RP.DB_FLOOR

        # Short window where +/-3 FFT bins would cross the midpoint between adjacent partials
        # f1 = 100 Hz, f2 = 130 Hz (midpoint = 115 Hz); window 0.04 s -> nfft=4096, df=11.7 Hz -> 3 bins = 35 Hz > 15 Hz
        fs_s = 48_000.0
        n_s = 1920
        t_s = (0:n_s-1) ./ fs_s
        tone100 = repeat(sin.(2π * 100.0 .* t_s), 1, 2)
        T_close = synth_tables(; fs = fs_s, P = 3)
        T_close.freq[21 - 20, :, 1] .= 100.0
        T_close.freq[21 - 20, :, 2] .= 130.0
        T_close.freq[21 - 20, :, 3] .= 260.0
        ex_close = extract(tone100, fs_s, T_close, 21, 64.0; window_s = 0.04)
        # Before midpoint-clamping after +/-3-bin expansion this leaked to 0.95 dB; with clamping > 4.0 dB
        @test ex_close[1] - ex_close[2] > 3.5
    end

    @testset "refusals" begin
        y = render(60, 75.0; secs = 0.6)
        for bad in (NaN, Inf, -Inf)
            yb = copy(y); yb[17, 1] = bad
            @test_throws ArgumentError extract(yb, fs, T, 60, 75.0)
            yb = copy(y); yb[end, 2] = bad
            @test_throws ArgumentError extract(yb, fs, T, 60, 75.0)
        end
        @test_throws ArgumentError extract(y[:, 1:1], fs, T, 60, 75.0)
        @test_throws ArgumentError extract(hcat(y, y[:, 1]), fs, T, 60, 75.0)
        for bad_fs in (0.0, -48000.0, -1.0, 0)
            @test_throws ArgumentError extract(y, bad_fs, T, 60, 75.0)
        end
        for bad_key in (20, 109, 0, -1, 1000)
            @test_throws ArgumentError extract(y, fs, T, bad_key, 75.0)
        end
        for bad_vel in (0.0, -1.0, -75.0, 0)
            @test_throws ArgumentError extract(y, fs, T, 60, bad_vel)
        end
        for bad_w in (0.0, -0.5, -1.0)
            @test_throws ArgumentError extract(y, fs, T, 60, 75.0; window_s = bad_w)
        end
        # the boundary keys themselves are accepted
        for key in (21, 108)
            @test length(extract(render(key, 75.0; secs = 0.6), fs, T, key, 75.0)) == T.npart[key-20]
        end
    end
end

# =========================================================================================
# Fixtures of the combination: V layers, 88 keys, S components, P partials.
V, S, P = 6, 2, 3
LV = [13.5, 35.5, 53.5, 76.5, 100.5, 124.0]            # uneven on purpose
HELD = [30, 51, 60, 69, 78]
TRAIN = setdiff(collect(21:108), HELD)
REC = [21, 33, 45, 57, 66, 75, 87, 99, 105]            # all in 21:3:105, none held out
NP_UNI = fill(P, 88)
NP_VAR = [i <= 30 ? 3 : (i <= 60 ? 2 : 1) for i in 1:88]

function make_mask(patterns)
    mask = falses(V, 88)
    for (j, k) in enumerate(REC), v in patterns[mod1(j, length(patterns))]
        mask[v, k-20] = true
    end
    return mask
end
MASK_136 = make_mask([[1, 3, 6]])
MASK_MIXED = make_mask([[1, 3, 6], [1, 2, 4, 6], [2, 5], [1, 6]])

comb(Er, Et, mask; npart = NP_UNI, kw...) = MT.combine_excitations(Er, Et, mask, LV;
    train_keys = TRAIN, held_out_keys = HELD, rec_keys = REC, npart = npart, kw...)

function zero_invalid!(E, npart)
    for i in 1:88, n in (npart[i]+1):size(E, ndims(E))
        if ndims(E) == 4
            E[:, i, :, n] .= 0.0
        else
            E[:, i, n] .= 0.0
        end
    end
    return E
end

valid_finite(E, npart) = all(isfinite(E[v, i, s, n]) for v in axes(E, 1), i in 1:88, s in axes(E, 3) for n in 1:npart[i])
invalid_floor(E, npart) = all(E[v, i, s, n] == RP.DB_FLOOR for v in axes(E, 1), i in 1:88, s in axes(E, 3) for n in (npart[i]+1):size(E, 4))
preserved(Eo, Er, mask, npart) = all(Eo[v, i, s, n] == Er[v, i, s, n]
    for v in axes(mask, 1), i in 1:88, s in axes(Er, 3) if mask[v, i] for n in 1:npart[i])

rng94 = MersenneTwister(94)
E_REC_RAND = -40 .+ 10 .* randn(rng94, V, 88, S, P)
E_TEACH_RAND = -40 .+ 10 .* randn(rng94, V, 88, P)

# a smooth, clearly non-linear truth in velocity and key (never more than a few dB from linear)
Etrue_fun(vel, k, n) = -30.0 - 4n + 0.08 * (vel - 60) + 0.04 * (k - 60) +
    1.2 * sin(vel / 17 + 0.5n) * cos(k / 11) + 0.9 * sin(k / 7 + 0.03 * vel + n)
E_TRUE = [Etrue_fun(LV[v], i + 20, n) for v in 1:V, i in 1:88, n in 1:P]       # [V, 88, P]
function rec_from(Etrue, mask)
    E = fill(999.0, V, 88, S, P)                                               # junk where not recorded
    for v in 1:V, i in 1:88, s in 1:S, n in 1:P
        mask[v, i] && (E[v, i, s, n] = Etrue[v, i, n])
    end
    return E
end
E_REC_SMOOTH = rec_from(E_TRUE, MASK_136)

@testset "6a. combine_excitations: refusals" begin
    ok = comb(E_REC_RAND, E_TEACH_RAND, MASK_MIXED)
    @test ok isa Array{Float64,4}
    @test size(ok) == (V, 88, S, P)

    for mode in (:foo, :delta_x, :Delta, :teacher)
        @test_throws ArgumentError comb(E_REC_RAND, E_TEACH_RAND, MASK_MIXED; mode = mode)
    end
    for mode in (:delta, :direct, :teacher_only)
        @test comb(E_REC_RAND, E_TEACH_RAND, MASK_MIXED; mode = mode) isa Array{Float64,4}
    end
    for bad in (-0.1, 1.1, 2.0, -1.0, NaN, Inf, -Inf)
        @test_throws ArgumentError comb(E_REC_RAND, E_TEACH_RAND, MASK_MIXED; lambda_vel = bad)
        @test_throws ArgumentError comb(E_REC_RAND, E_TEACH_RAND, MASK_MIXED; lambda_key = bad)
    end
    for good in (0.0, 0.5, 1.0)
        @test comb(E_REC_RAND, E_TEACH_RAND, MASK_MIXED; lambda_vel = good, lambda_key = good) isa Array{Float64,4}
    end
    @test_throws ArgumentError comb(E_REC_RAND, E_TEACH_RAND, MASK_MIXED; delta_clamp_db = -1.0)
    @test_throws ArgumentError comb(E_REC_RAND, E_TEACH_RAND, MASK_MIXED; delta_clamp_db = -1e-9)
    @test comb(E_REC_RAND, E_TEACH_RAND, MASK_MIXED; delta_clamp_db = 0.0) isa Array{Float64,4}

    # a recording at a held-out key is a leak
    for k in HELD, v in (1, 3, 6)
        m = copy(MASK_MIXED); m[v, k-20] = true
        @test_throws ArgumentError comb(E_REC_RAND, E_TEACH_RAND, m)
    end
    # the held-out set is a parameter
    m = copy(MASK_MIXED)
    @test_throws ArgumentError MT.combine_excitations(E_REC_RAND, E_TEACH_RAND, m, LV;
        train_keys = TRAIN, held_out_keys = [33], rec_keys = REC, npart = NP_UNI)

    # shape mismatches
    @test_throws ArgumentError comb(E_REC_RAND, E_TEACH_RAND[1:V-1, :, :], MASK_MIXED)
    @test_throws ArgumentError comb(E_REC_RAND, E_TEACH_RAND[:, 1:87, :], MASK_MIXED)
    @test_throws ArgumentError comb(E_REC_RAND, E_TEACH_RAND[:, :, 1:P-1], MASK_MIXED)
    @test_throws ArgumentError comb(E_REC_RAND, E_TEACH_RAND, MASK_MIXED[1:V-1, :])
    @test_throws ArgumentError comb(E_REC_RAND, E_TEACH_RAND, MASK_MIXED[:, 1:87])
    @test_throws ArgumentError comb(E_REC_RAND[:, 1:87, :, :], E_TEACH_RAND, MASK_MIXED)
    @test_throws ArgumentError comb(E_REC_RAND[1:V-1, :, :, :], E_TEACH_RAND, MASK_MIXED)
    @test_throws ArgumentError comb(E_REC_RAND[:, :, :, 1:P-1], E_TEACH_RAND, MASK_MIXED)
    @test_throws ArgumentError MT.combine_excitations(E_REC_RAND, E_TEACH_RAND, MASK_MIXED, LV[1:V-1];
        train_keys = TRAIN, held_out_keys = HELD, rec_keys = REC, npart = NP_UNI)
    @test_throws ArgumentError comb(E_REC_RAND, E_TEACH_RAND, MASK_MIXED; npart = NP_UNI[1:87])
end

@testset "6b. combine_excitations: recording preservation (T-087 D4)" begin
    for npart in (NP_UNI, NP_VAR), mask in (MASK_136, MASK_MIXED)
        Er = zero_invalid!(copy(E_REC_RAND), npart)
        Et = zero_invalid!(copy(E_TEACH_RAND), npart)
        for (mode, lv, lk) in ((:delta, 1.0, 1.0), (:delta, 0.0, 0.0), (:delta, 0.5, 0.3),
                (:delta, 1.0, 0.0), (:direct, 1.0, 1.0), (:direct, 0.4, 0.6), (:direct, 0.0, 0.0))
            E = comb(Er, Et, mask; npart = npart, mode = mode, lambda_vel = lv, lambda_key = lk)
            @test size(E) == size(Er)
            @test preserved(E, Er, mask, npart)
            @test valid_finite(E, npart)
        end
        # a tiny clamp must not touch recordings either
        @test preserved(comb(Er, Et, mask; npart = npart, delta_clamp_db = 0.0), Er, mask, npart)
    end
    # junk (but finite) values where no recording exists never reach the output of a recorded cell
    Er = copy(E_REC_RAND)
    for v in 1:V, i in 1:88
        MASK_136[v, i] || (Er[v, i, :, :] .= 1e6)
    end
    E = comb(Er, E_TEACH_RAND, MASK_136)
    @test preserved(E, Er, MASK_136, NP_UNI)
    @test maximum(E) < 1e5          # nothing of the junk leaked into the interpolated cells
end

@testset "6c. combine_excitations: zero held-out key leakage" begin
    for mode in (:delta, :direct, :teacher_only), (lv, lk) in ((1.0, 1.0), (0.5, 0.5), (1.0, 0.0), (0.0, 0.0)),
            npart in (NP_UNI, NP_VAR)
        Er = zero_invalid!(copy(E_REC_RAND), npart)
        Et = zero_invalid!(copy(E_TEACH_RAND), npart)
        base = comb(Er, Et, MASK_MIXED; npart = npart, mode = mode, lambda_vel = lv, lambda_key = lk)
        @test valid_finite(base, npart)
        for poison in (NaN, 999.0, -999.0, Inf)
            Ep = copy(Et)
            for k in HELD
                Ep[:, k-20, :] .= poison
            end
            out = comb(Er, Ep, MASK_MIXED; npart = npart, mode = mode, lambda_vel = lv, lambda_key = lk)
            @test bits(out) == bits(base)                          # exact, bit for bit
            @test valid_finite(out, npart)
        end
        # one held-out key at a time
        for k in HELD
            Ep = copy(Et); Ep[:, k-20, :] .= 123.0
            out = comb(Er, Ep, MASK_MIXED; npart = npart, mode = mode, lambda_vel = lv, lambda_key = lk)
            @test bits(out) == bits(base)
        end
    end
    # the output at a held-out key is finite although no recording nor teacher backs it
    E = comb(E_REC_RAND, E_TEACH_RAND, MASK_MIXED)
    for k in HELD
        @test all(isfinite, E[:, k-20, :, :])
    end
    # a poisoned teacher at a *training* key does change the output (the test above is not vacuous)
    Ep = copy(E_TEACH_RAND); Ep[:, 40-20, :] .+= 5.0
    @test bits(comb(E_REC_RAND, Ep, MASK_MIXED)) != bits(comb(E_REC_RAND, E_TEACH_RAND, MASK_MIXED))
end

@testset "6d. combine_excitations: zero-weight baseline is pure linear interpolation" begin
    base = comb(E_REC_RAND, E_TEACH_RAND, MASK_MIXED; lambda_vel = 0.0, lambda_key = 0.0)
    @test valid_finite(base, NP_UNI)
    for seed in 1:3
        other = -40 .+ 25 .* randn(MersenneTwister(seed), V, 88, P)
        out = comb(E_REC_RAND, other, MASK_MIXED; lambda_vel = 0.0, lambda_key = 0.0)
        @test bits(out) == bits(base)
    end
    @test bits(comb(E_REC_RAND, zeros(V, 88, P), MASK_MIXED; lambda_vel = 0.0, lambda_key = 0.0)) == bits(base)
    @test bits(comb(E_REC_RAND, E_TEACH_RAND, MASK_MIXED; lambda_vel = 0.0, lambda_key = 0.0, delta_clamp_db = 3.0)) == bits(base)
    # a zero clamp removes the teacher as well
    @test maximum(abs.(comb(E_REC_RAND, E_TEACH_RAND, MASK_MIXED; delta_clamp_db = 0.0) .- base)) < 1e-10

    # linear in velocity (uneven layer_vel!) and in key: an affine truth is reproduced exactly
    affine(vel, k, n) = -20.0 - 2n + 0.13 * vel - 0.07 * (k - 60)
    A = [affine(LV[v], i + 20, n) for v in 1:V, i in 1:88, n in 1:P]
    Er = fill(999.0, V, 88, S, P)
    for v in 1:V, i in 1:88, s in 1:S, n in 1:P
        MASK_136[v, i] && (Er[v, i, s, n] = A[v, i, n])
    end
    out = comb(Er, E_TEACH_RAND, MASK_136; lambda_vel = 0.0, lambda_key = 0.0)
    err = maximum(abs(out[v, k-20, s, n] - A[v, k-20, n]) for k in TRAIN, v in 1:V, s in 1:S, n in 1:P if k <= 105)
    @test err < 1e-10

    @testset "L2 regression: zero weights never read E_teach (even NaN) and empty rec_key mask interpolates" begin
        # One recorded layer at -35 dB and NaN in missing layer's E_teach: zero weights must stay finite (-35 dB)
        mask_one = falses(V, 88)
        mask_one[1, REC[1] - 20] = true
        for k in REC[2:end]
            mask_one[1, k - 20] = true
            mask_one[V, k - 20] = true
        end
        Er_one = fill(-35.0, V, 88, S, P)
        Et_nan = fill(NaN, V, 88, P)
        out_zero = comb(Er_one, Et_nan, mask_one; mode = :delta, lambda_vel = 0.0, lambda_key = 0.0)
        @test valid_finite(out_zero, NP_UNI)
        @test all(out_zero[v, REC[1] - 20, s, n] == -35.0 for v in 1:V, s in 1:S, n in 1:P)

        # Declared rec_key with an all-false mask column must interpolate from remaining recorded keys, not read E_teach
        mask_drop = copy(MASK_136)
        mask_drop[:, REC[2] - 20] .= false
        out_drop = comb(Er_one, Et_nan, mask_drop; mode = :delta, lambda_vel = 0.0, lambda_key = 0.0)
        @test valid_finite(out_drop, NP_UNI)
        @test all(out_drop[v, REC[2] - 20, s, n] == -35.0 for v in 1:V, s in 1:S, n in 1:P)
    end
end

@testset "6e. combine_excitations: teacher bias invariance (:delta)" begin
    lam = ((1.0, 1.0), (0.5, 0.25), (1.0, 0.0), (0.0, 1.0))
    for (lv, lk) in lam
        ref = comb(E_REC_RAND, E_TEACH_RAND, MASK_MIXED; mode = :delta, lambda_vel = lv, lambda_key = lk)
        for C in (37.25, -1234.5, 0.001)
            out = comb(E_REC_RAND, E_TEACH_RAND .+ C, MASK_MIXED; mode = :delta, lambda_vel = lv, lambda_key = lk)
            @test maximum(abs.(out .- ref)) < 1e-10
        end
    end

    # per-partial constants (the same for every velocity and key)
    ref = comb(E_REC_SMOOTH, E_TRUE, MASK_136)
    Cn = reshape([11.0, -3.5, 40.0], 1, 1, P)
    @test maximum(abs.(comb(E_REC_SMOOTH, E_TRUE .+ Cn, MASK_136) .- ref)) < 1e-10

    # offsets per key and partial, constant across velocity:
    # with lambda_key = 0 nothing of the teacher's key dependence is used, whatever it is
    Ckn = 20 .* randn(MersenneTwister(5), 1, 88, P)
    ref0 = comb(E_REC_RAND, E_TEACH_RAND, MASK_MIXED; lambda_vel = 1.0, lambda_key = 0.0)
    out0 = comb(E_REC_RAND, E_TEACH_RAND .+ Ckn, MASK_MIXED; lambda_vel = 1.0, lambda_key = 0.0)
    @test maximum(abs.(out0 .- ref0)) < 1e-10
    # with lambda_key = 1 the cells of recording keys (velocity direction only) are still invariant
    ref1 = comb(E_REC_RAND, E_TEACH_RAND, MASK_MIXED; lambda_vel = 1.0, lambda_key = 1.0)
    out1 = comb(E_REC_RAND, E_TEACH_RAND .+ Ckn, MASK_MIXED; lambda_vel = 1.0, lambda_key = 1.0)
    for k in REC
        @test maximum(abs.(out1[:, k-20, :, :] .- ref1[:, k-20, :, :])) < 1e-10
    end
end

@testset "6f. combine_excitations: exact recovery of missing cells (:delta, lambda = 1)" begin
    for (label, bias) in (("no bias", 0.0), ("global bias", 31.7), ("per-partial bias", reshape([5.0, -3.0, 11.0], 1, 1, P)))
        out = comb(E_REC_SMOOTH, E_TRUE .+ bias, MASK_136; mode = :delta, lambda_vel = 1.0, lambda_key = 1.0)
        # missing velocity layers of the recording keys
        err_vel = maximum(abs(out[v, k-20, s, n] - E_TRUE[v, k-20, n])
            for k in REC, v in 1:V, s in 1:S, n in 1:P if !MASK_136[v, k-20])
        @test err_vel < 1e-10
        # all cells of the unrecorded training keys
        unrec = setdiff(TRAIN, REC)
        err_key = maximum(abs(out[v, k-20, s, n] - E_TRUE[v, k-20, n])
            for k in unrec, v in 1:V, s in 1:S, n in 1:P)
        @test err_key < 1e-10
        # recordings untouched
        @test preserved(out, E_REC_SMOOTH, MASK_136, NP_UNI)
        @test valid_finite(out, NP_UNI)
    end

    # the truth is far enough from linear that the recovery is the teacher's doing
    lin = comb(E_REC_SMOOTH, E_TEACH_RAND, MASK_136; lambda_vel = 0.0, lambda_key = 0.0)
    gap = maximum(abs(lin[v, k-20, 1, n] - E_TRUE[v, k-20, n]) for k in setdiff(TRAIN, REC), v in 1:V, n in 1:P)
    @test gap > 0.05
    gap_v = maximum(abs(lin[v, k-20, 1, n] - E_TRUE[v, k-20, n]) for k in REC, v in 1:V, n in 1:P)
    @test gap_v > 0.05

    # mixed recording patterns (different layers per key) recover as well
    mask = make_mask([[1, 3, 6], [1, 2, 4, 6], [1, 6]])
    Er = rec_from(E_TRUE, mask)
    out = comb(Er, E_TRUE .+ 8.0, mask)
    err = maximum(abs(out[v, k-20, s, n] - E_TRUE[v, k-20, n]) for k in TRAIN, v in 1:V, s in 1:S, n in 1:P if k <= 105)
    @test err < 1e-10

    # lambda halves the correction on the recording keys: E(0.5) is the mean of E(0) and E(1)
    e0 = comb(E_REC_SMOOTH, E_TRUE, MASK_136; lambda_vel = 0.0, lambda_key = 0.0)
    e1 = comb(E_REC_SMOOTH, E_TRUE, MASK_136; lambda_vel = 1.0, lambda_key = 1.0)
    eh = comb(E_REC_SMOOTH, E_TRUE, MASK_136; lambda_vel = 0.5, lambda_key = 0.5)
    for k in REC
        @test maximum(abs.(eh[:, k-20, :, :] .- (e0[:, k-20, :, :] .+ e1[:, k-20, :, :]) ./ 2)) < 1e-10
    end
end

@testset "6g. combine_excitations: clamping" begin
    function spiked(spike; clamp_db = 12.0, v = 2, k = 33, n = 1, kw...)
        Et = copy(E_TRUE)
        Et[v, k-20, n] += spike
        lin = comb(E_REC_SMOOTH, Et, MASK_136; lambda_vel = 0.0, lambda_key = 0.0)
        out = comb(E_REC_SMOOTH, Et, MASK_136; lambda_vel = 1.0, lambda_key = 1.0, delta_clamp_db = clamp_db, kw...)
        return out, lin
    end
    # +100 dB at a missing cell of a recording key
    out, lin = spiked(100.0)
    for s in 1:S
        @test abs(out[2, 33-20, s, 1] - lin[2, 33-20, s, 1]) <= 12.0 + 1e-10
        @test isapprox(out[2, 33-20, s, 1] - lin[2, 33-20, s, 1], 12.0; atol = 1e-9)
    end
    # -100 dB
    out, lin = spiked(-100.0)
    @test isapprox(out[2, 33-20, 1, 1] - lin[2, 33-20, 1, 1], -12.0; atol = 1e-9)
    # the other partials of the same cell are not spiked and are recovered exactly
    out, lin = spiked(100.0)
    @test abs(out[2, 33-20, 1, 2] - E_TRUE[2, 33-20, 2]) < 1e-10
    # another clamp
    out, lin = spiked(100.0; clamp_db = 3.0)
    @test isapprox(out[2, 33-20, 1, 1] - lin[2, 33-20, 1, 1], 3.0; atol = 1e-9)
    # a huge clamp leaves the spike through
    out, lin = spiked(100.0; clamp_db = 1e6)
    @test out[2, 33-20, 1, 1] - lin[2, 33-20, 1, 1] > 90.0

    # on the recording keys every correction is within the clamp, whatever the teacher says
    for clamp_db in (0.5, 3.0, 12.0)
        lin = comb(E_REC_RAND, E_TEACH_RAND, MASK_MIXED; lambda_vel = 0.0, lambda_key = 0.0)
        out = comb(E_REC_RAND, E_TEACH_RAND, MASK_MIXED; lambda_vel = 1.0, lambda_key = 1.0, delta_clamp_db = clamp_db)
        for k in REC
            @test maximum(abs.(out[:, k-20, :, :] .- lin[:, k-20, :, :])) <= clamp_db + 1e-10
        end
    end
end

@testset "6h. combine_excitations: invalid partials" begin
    for mode in (:delta, :direct, :teacher_only), (lv, lk) in ((1.0, 1.0), (0.0, 0.0), (0.5, 0.5))
        Er = zero_invalid!(copy(E_REC_RAND), NP_VAR)
        Et = zero_invalid!(copy(E_TEACH_RAND), NP_VAR)
        E = comb(Er, Et, MASK_MIXED; npart = NP_VAR, mode = mode, lambda_vel = lv, lambda_key = lk)
        @test invalid_floor(E, NP_VAR)
        @test valid_finite(E, NP_VAR)
        @test RP.DB_FLOOR == -200.0
        # whatever finite junk sits in the invalid partials of the inputs, they stay at the floor
        Ej = copy(Er); Tj = copy(Et)
        for i in 1:88, n in (NP_VAR[i]+1):P
            Ej[:, i, :, n] .= 321.0; Tj[:, i, n] .= -321.0
        end
        Ej2 = comb(Ej, Tj, MASK_MIXED; npart = NP_VAR, mode = mode, lambda_vel = lv, lambda_key = lk)
        @test invalid_floor(Ej2, NP_VAR)
        @test valid_finite(Ej2, NP_VAR)
    end
end

@testset "6i. combine_excitations: purity and determinism" begin
    Er = copy(E_REC_RAND); Et = copy(E_TEACH_RAND); m = copy(MASK_MIXED); lv = copy(LV)
    a = comb(Er, Et, m)
    b = comb(Er, Et, m)
    @test bits(a) == bits(b)
    @test Er == E_REC_RAND && Et == E_TEACH_RAND && m == MASK_MIXED && lv == LV     # inputs untouched
    @test a !== Er
    # a view / non-contiguous mask type is accepted as an AbstractMatrix{Bool}
    mv = view(BitMatrix(MASK_MIXED), :, :)
    @test bits(comb(Er, Et, mv)) == bits(a)
    @test bits(comb(Er, Et, Matrix{Bool}(MASK_MIXED))) == bits(a)
    # layer velocities and npart may be of other numeric types
    b32 = MT.combine_excitations(Er, Et, m, Float32.(LV); train_keys = TRAIN, held_out_keys = HELD,
        rec_keys = REC, npart = Int32.(NP_UNI))
    @test size(b32) == size(a)
    @test valid_finite(b32, NP_UNI)
    @test preserved(b32, Er, m, NP_UNI)
end

# =========================================================================================
@testset "7. select_best_candidate" begin
    sel = MT.select_best_candidate
    cand(mode, lv, lk, val, teach) = (; mode, lambda_vel = lv, lambda_key = lk, val_score = val, teacher_score = teach)

    @testset "minimal validation score" begin
        cs = [cand(:delta, 1.0, 1.0, 0.9, 0.1), cand(:delta, 0.5, 0.5, 0.5, 0.3), cand(:direct, 1.0, 1.0, 0.7, 0.2)]
        @test sel(cs) == cs[2]
        @test sel(reverse(cs)) == cs[2]
        @test sel([cs[1]]) == cs[1]
        @test sel(cs; tie_tol = 0.0) == cs[2]
        @test sel(cs).mode == :delta && sel(cs).val_score == 0.5
        # extra fields are fine
        ex = [(; cand(:delta, 1.0, 1.0, 0.4, 0.0)..., note = "a"), (; cand(:direct, 0.0, 0.0, 0.8, 0.0)..., note = "b")]
        @test sel(ex).note == "a"
    end

    @testset "the teacher score is ignored" begin
        great_teacher = cand(:direct, 1.0, 1.0, 0.8, 1e9)
        zero_teacher = cand(:delta, 0.0, 0.0, 1.5, 0.0)
        better_val = cand(:delta, 1.0, 1.0, 0.5, 1e12)
        @test sel([zero_teacher, better_val]) == better_val
        @test sel([better_val, zero_teacher]) == better_val
        @test sel([zero_teacher, great_teacher, better_val]) == better_val
        # whatever the teacher scores are, the choice is the same
        rng = MersenneTwister(11)
        base = [cand(:delta, 1.0, 1.0, 0.9, 0.0), cand(:delta, 0.5, 0.0, 0.4, 0.0), cand(:direct, 0.0, 0.0, 0.6, 0.0)]
        for _ in 1:20
            cs = [cand(c.mode, c.lambda_vel, c.lambda_key, c.val_score, 10^(6 * randn(rng))) for c in base]
            @test sel(cs).val_score == 0.4
            @test sel(cs; tie_tol = 0.0).val_score == 0.4
        end
        # even NaN or negative teacher scores do not matter
        @test sel([cand(:delta, 1.0, 1.0, 0.3, NaN), cand(:delta, 0.0, 0.0, 0.9, -5.0)]).val_score == 0.3
    end

    @testset "ties prefer the smallest teacher influence" begin
        cs = [cand(:delta, 1.0, 1.0, 1.00, 0.5), cand(:delta, 0.5, 0.0, 1.01, 0.5), cand(:delta, 0.0, 0.0, 1.05, 0.5)]
        @test sel(cs) == cs[2]                           # within the default 0.02 of the best, least lambda
        @test sel(reverse(cs)) == cs[2]
        @test sel(cs; tie_tol = 0.1) == cs[3]             # a wider tolerance admits the zero-lambda candidate
        @test sel(cs; tie_tol = 0.0) == cs[1]             # no tolerance: strictly the best score
        chain = [cand(:delta, 1.0, 1.0, 1.000, 0.0), cand(:delta, 0.5, 0.5, 1.015, 0.0),
                 cand(:delta, 0.25, 0.25, 1.019, 0.0), cand(:delta, 0.0, 0.0, 1.030, 0.0)]
        @test sel(chain) == chain[3]
        # exactly equal scores: the lower lambda sum wins
        eq = [cand(:delta, 1.0, 1.0, 0.7, 0.0), cand(:delta, 0.5, 0.0, 0.7, 0.0), cand(:delta, 1.0, 0.5, 0.7, 0.0)]
        @test sel(eq) == eq[2]
        @test sel(eq; tie_tol = 0.0) == eq[2]
        # fully tied candidates: some member of the tie, the same one every time
        tie = [cand(:delta, 1.0, 0.0, 0.5, 0.0), cand(:delta, 0.0, 1.0, 0.5, 9.0)]
        @test sel(tie) in tie
        @test sel(tie) == sel(tie)
        @test all(sel(tie) == sel(copy(tie)) for _ in 1:5)
    end

    @testset "non-finite validation scores" begin
        cs = [cand(:delta, 0.0, 0.0, NaN, 0.0), cand(:delta, 0.0, 0.0, Inf, 0.0),
              cand(:delta, 0.0, 0.0, -Inf, 0.0), cand(:delta, 1.0, 1.0, 0.7, 5.0)]
        @test sel(cs) == cs[4]
        @test sel(reverse(cs)) == cs[4]
        @test_throws ArgumentError sel([cand(:delta, 0.0, 0.0, NaN, 0.0)])
        @test_throws ArgumentError sel([cand(:delta, 0.0, 0.0, NaN, 0.0), cand(:direct, 0.0, 0.0, Inf, 0.0)])
        @test_throws ArgumentError sel([cand(:delta, 0.0, 0.0, -Inf, 0.0)])
    end

    @testset "refusals" begin
        @test_throws ArgumentError sel(typeof(cand(:delta, 0.0, 0.0, 1.0, 1.0))[])
        @test_throws ArgumentError sel([])
        cs = [cand(:delta, 1.0, 1.0, 0.9, 0.1), cand(:direct, 0.5, 0.5, 0.5, 0.3)]
        @test_throws ArgumentError sel(cs; tie_tol = -0.01)
        @test_throws ArgumentError sel(cs; tie_tol = -1.0)
        @test sel(cs; tie_tol = 0.0) == cs[2]
    end
end

end
