"""
    InstrumentsTraining.Piano

The piano's models and their fits; they build on the instrument-free modules of
`InstrumentsTraining`, which never use this one (ADR-0009).
"""
module Piano

include("PianoModelFile.jl")
include("KeyboardFit.jl")
include("TailFit.jl")
include("Soundboard.jl")
include("Attack.jl")
include("ReferencePiano.jl")
include("ModalTeacher.jl")
include("ReleaseFit.jl")
include("VelocityFit.jl")
include("StrikeVariation.jl")
include("Dampers.jl")
include("PitchGlide.jl")
include("PhysicalPiano.jl")
include("BoardResponse.jl")
include("PhysicalExport.jl")
include("LiteraturePiano.jl")
include("PhysicalFit.jl")

end # module
