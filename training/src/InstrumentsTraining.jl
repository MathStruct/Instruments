"""
    InstrumentsTraining

Training and fitting code for the Instruments plugins. The only thing that crosses to
Rust is a model directory written by [`write_model`](@ref) (ADR-0003):

    model.safetensors   tensors, little-endian, row-major (C order)
    manifest.toml       architecture, hyperparameters, provenance, tensor list
    golden.safetensors  optional test inputs/outputs
    LICENSE             licence of the model file (ADR-0007)
    ATTRIBUTION.md      the sources it was fitted from

Layout rule: a Julia array `A` with `size(A) == (m, n, …)` is stored with safetensors
shape `[m, n, …]` and its elements in row-major order, i.e. the bytes are those of
`permutedims(A, ndims(A):-1:1)`. Index `A[i, j]` is element `[i-1][j-1]` in Rust or
NumPy. SafeTensors.jl does exactly this; the tests check it by hand.
"""
module InstrumentsTraining

using SafeTensors: SafeTensors
using TOML: TOML

export write_model, read_model

const MODEL_FILE = "model.safetensors"
const GOLDEN_FILE = "golden.safetensors"
const MANIFEST_FILE = "manifest.toml"

const DTYPE_NAMES = Dict(
    Float32 => "F32", Float64 => "F64", Float16 => "F16",
    UInt8 => "U8", UInt16 => "U16", UInt32 => "U32", UInt64 => "U64",
    Int8 => "I8", Int16 => "I16", Int32 => "I32", Int64 => "I64", Bool => "BOOL",
)

const LICENSE_URLS = Dict(
    "CC-BY-4.0" => "https://creativecommons.org/licenses/by/4.0/",
    "CC-BY-3.0" => "https://creativecommons.org/licenses/by/3.0/",
    "CC-BY-NC-SA-4.0" => "https://creativecommons.org/licenses/by-nc-sa/4.0/",
    "CC-BY-NC-SA-2.0-FR" => "https://creativecommons.org/licenses/by-nc-sa/2.0/fr/",
    "CC0-1.0" => "https://creativecommons.org/publicdomain/zero/1.0/",
    "MIT" => "https://opensource.org/licenses/MIT",
)

nonempty_string(x) = x isa AbstractString && !isempty(strip(x))

function check_manifest(manifest::AbstractDict)
    nonempty_string(get(manifest, "license", nothing)) ||
        throw(ArgumentError("manifest needs a non-empty `license` (ADR-0007)"))
    sources = get(manifest, "sources", nothing)
    (sources isa AbstractVector && !isempty(sources)) ||
        throw(ArgumentError("manifest needs a non-empty `sources` list (ADR-0007)"))
    for s in sources
        (s isa AbstractDict && nonempty_string(get(s, "name", nothing)) &&
         nonempty_string(get(s, "license", nothing))) ||
            throw(ArgumentError("every source needs a `name` and a `license`; got $s"))
    end
    haskey(manifest, "tensors") &&
        throw(ArgumentError("`tensors` is written by write_model; leave it out of the manifest"))
    return nothing
end

function check_tensors(tensors::AbstractDict, what)
    isempty(tensors) && throw(ArgumentError("$what: no tensors"))
    for (name, A) in tensors
        name isa AbstractString && !isempty(name) ||
            throw(ArgumentError("$what: tensor names must be non-empty strings"))
        haskey(DTYPE_NAMES, eltype(A)) ||
            throw(ArgumentError("$what: tensor `$name` has unsupported eltype $(eltype(A))"))
    end
    return nothing
end

tensor_list(tensors) = Dict{String,Any}(
    String(name) => Dict{String,Any}("dtype" => DTYPE_NAMES[eltype(A)], "shape" => collect(size(A)))
    for (name, A) in tensors)

function write_safetensors(path, tensors)
    data = Dict{String,AbstractArray}(String(k) => v for (k, v) in tensors)
    SafeTensors.serialize(path, data; mmap = false)
end

function license_text(manifest)
    license = manifest["license"]
    url = get(LICENSE_URLS, license, nothing)
    io = IOBuffer()
    println(io, "This model file (the files in this directory) is licensed under $license.")
    url === nothing || println(io, "Licence text: $url")
    println(io)
    println(io, "It was fitted or trained from the sources listed in ATTRIBUTION.md;")
    println(io, "its licence is the most restrictive among theirs (ADR-0007).")
    return String(take!(io))
end

function attribution_text(manifest)
    io = IOBuffer()
    println(io, "# Attribution\n")
    println(io, "Licence of this model file: $(manifest["license"]).\n")
    println(io, "Fitted or trained from:\n")
    for s in manifest["sources"]
        line = "- **$(s["name"])**"
        haskey(s, "author") && (line *= " by $(s["author"])")
        line *= " ($(s["license"]))"
        haskey(s, "url") && (line *= ", <$(s["url"])>")
        println(io, line)
        haskey(s, "attribution") && println(io, "  $(s["attribution"])")
    end
    return String(take!(io))
end

"""
    write_model(dir; tensors, manifest, golden = nothing)

Write a model directory: `model.safetensors` from `tensors`, `manifest.toml` from
`manifest` plus a generated `[tensors]` table (dtype and shape of each tensor),
optionally `golden.safetensors`, and `LICENSE` / `ATTRIBUTION.md`.

`manifest` must have a non-empty `license` (an SPDX id such as `"CC-BY-4.0"`) and a
non-empty `sources` list, each source a table with at least `name` and `license`
(optional: `author`, `url`, `attribution`). Without them nothing is written
(ADR-0007). Arrays are stored row-major with their Julia shape; see the module docs.
"""
function write_model(dir::AbstractString; tensors::AbstractDict{<:AbstractString,<:AbstractArray},
        manifest::AbstractDict, golden::Union{Nothing,AbstractDict{<:AbstractString,<:AbstractArray}} = nothing)
    check_manifest(manifest)
    check_tensors(tensors, MODEL_FILE)
    golden === nothing || check_tensors(golden, GOLDEN_FILE)

    full = Dict{String,Any}(String(k) => v for (k, v) in manifest)
    full["tensors"] = tensor_list(tensors)

    mkpath(dir)
    write_safetensors(joinpath(dir, MODEL_FILE), tensors)
    golden === nothing || write_safetensors(joinpath(dir, GOLDEN_FILE), golden)
    open(io -> TOML.print(io, full; sorted = true), joinpath(dir, MANIFEST_FILE), "w")
    write(joinpath(dir, "LICENSE"), license_text(full))
    write(joinpath(dir, "ATTRIBUTION.md"), attribution_text(full))
    return dir
end

read_safetensors(path) = Dict{String,Array}(SafeTensors.load_safetensors(path; mmap = false))

"""
    read_model(dir) -> (; tensors, manifest, golden)

Read a directory written by [`write_model`](@ref), inverting its layout rule:
the arrays come back with their Julia shape and indices. `golden` is `nothing` when
the directory has no `golden.safetensors`.
"""
function read_model(dir::AbstractString)
    tensors = read_safetensors(joinpath(dir, MODEL_FILE))
    manifest = TOML.parsefile(joinpath(dir, MANIFEST_FILE))
    golden_path = joinpath(dir, GOLDEN_FILE)
    golden = isfile(golden_path) ? read_safetensors(golden_path) : nothing
    return (; tensors, manifest, golden)
end

# Shared by all instruments; none of these uses an instrument's module (ADR-0009).
include("NoteFit.jl")
include("PairFit.jl")
include("Wav.jl")
include("NoteAnalysis.jl")
include("Datasets.jl")
include("PerformanceError.jl")
include("EvalProtocol.jl")
include("MicModel.jl")
export MicModel
include("RoomModel.jl")
export RoomModel

# One submodule per instrument.
include("piano/Piano.jl")
include("organ/PipeOrgan.jl")
export PipeOrgan
include("epiano/BarPiano.jl")
include("epiano/PublishedPianos.jl")
include("epiano/BarAnalysis.jl")
include("epiano/BarFit.jl")
include("epiano/FittedPianos.jl")
include("organ/TonewheelOrgan.jl")
export TonewheelOrgan
include("epiano/ClavinetString.jl")
include("epiano/EPianoModelFile.jl")

end # module
