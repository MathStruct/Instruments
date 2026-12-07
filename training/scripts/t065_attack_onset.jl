# T-065: the attack's noise rises with the hammer contact. The model's parameters are r3's
# unchanged; only the reference (and so the golden vectors) changes: this script reads r3,
# renders the golden set with the gated attack and writes it as r4, then reports where the
# new golden output differs from r3's (only inside the notes' contacts).
#
#   julia --project=training training/scripts/t065_attack_onset.jl
#
# r3 is no longer in the tree (one model, T-039 H5): to rerun, restore it first with
#   git checkout 505167b -- models/piano/salamander-c5/2026-12-07-r3

include(joinpath(@__DIR__, "t051_soft_layers.jl"))

const R3 = joinpath(ROOT, "models", "piano", "salamander-c5", "2026-12-07-r3")
const R4 = joinpath(ROOT, "models", "piano", "salamander-c5", "2026-12-07-r4")

function main65()
    r3 = read_model(R3)
    T = read_tables51(R3, LAYERS51)
    golden, y = golden_set(T)
    old = Float64.(r3.golden["output"])
    d = abs.(y .- old)
    pk = maximum(abs, old)
    ev = r3.golden["events.sample"]; kind = r3.golden["events.kind"]
    ons = sort(Int.(ev[kind .== 0x01]))
    # samples that differ by more than the golden tolerance, and how far after a note-on they lie
    far = [t for t in axes(d, 1) if maximum(d[t, :]) > 5e-5 * pk]   # r3 read back renders r3 to 2.6e-5 (F32 tables)
    lag = [t - 1 - ons[findlast(<=(t - 1), ons)] for t in far if any(<=(t - 1), ons)]
    @printf("golden: %d note-ons; max |r4 − r3| %.3e of the peak; %d samples differ by > 5e-5 of the peak, at most %d samples after a note-on\n",
            length(ons), maximum(d) / pk, length(far), isempty(lag) ? 0 : maximum(lag))
    m = deepcopy(r3.manifest)
    delete!(m, "tensors")
    m["model_version"] = "2026-12-07-r4"
    push!(m["fit"]["tasks"], "T-065")
    write_piano_model(R4; tensors = r3.tensors, manifest = m, golden)
    for f in ("LICENSE", "ATTRIBUTION.md")
        isfile(joinpath(R4, f)) || cp(joinpath(R3, f), joinpath(R4, f))
    end
    validate_piano_model(R4)
    println("wrote ", R4)
end

main65()
