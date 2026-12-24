# The tonewheel organ's golden vectors (H-004).
#
#   julia --project=training training/scripts/h004_tonewheel.jl
#
# writes crates/tonewheel-organ/tests/golden.safetensors, which the crate's tests read.
using InstrumentsTraining
using InstrumentsTraining: TonewheelOrgan

const FILE = normpath(joinpath(@__DIR__, "..", "..", "crates", "tonewheel-organ", "tests", "golden.safetensors"))
InstrumentsTraining.write_safetensors(FILE, TonewheelOrgan.golden())
println(FILE, ": ", filesize(FILE), " bytes")
