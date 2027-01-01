# julia --project=training training/scripts/t144_decay.jl
# Validation only. No path from these observations back to model generation.
module T144

import InstrumentsTraining.Piano.LiteraturePiano as LP
using InstrumentsTraining.NoteAnalysis: median
using Printf: @printf

const DEVELOPMENT = Dict("C2"=>36, "C3"=>48, "C5"=>72, "C6"=>84, "C7"=>96)
const TABLE = joinpath(@__DIR__, "../results/salamander/partials.csv")

# Bensa et al. (2003), Eqs. 8 and 37. Total equivalent amplitude loss [1/s],
# including the termination. Never add this to the explicit bridge loss.
effective(f0, length_m, n) = 0.0044*f0 - 0.04 + (1e-6*f0 + 1e-5)*(n*π/length_m)^2
band(f) = f < 1000 || f >= 8000 ? 0 : f < 2000 ? 1 : f < 4000 ? 2 : 4

function observations()
    rows = NamedTuple[]
    open(TABLE) do io
        header = Symbol.(split(readline(io), ','))
        for line in eachline(io)
            fields = split(line, ',')
            haskey(DEVELOPMENT, fields[1]) || continue
            r = NamedTuple{Tuple(header)}(Tuple(fields))
            r.velocity == "10" && r.kind in ("2", "3") || continue
            b = band(parse(Float64, r.f_hz))
            b == 0 && continue
            # Require both fitted components to clear the T-006 floor margin at onset.
            min(parse(Float64, r.a_p_db), parse(Float64, r.a_s_db)) >=
                parse(Float64, r.floor_db) + 6 || continue
            push!(rows, (; midi=DEVELOPMENT[r.note], channel=parse(Int, r.channel),
                n=parse(Int, r.n), b, prompt=parse(Float64, r.sigma_p),
                slow=parse(Float64, r.sigma_s)))
        end
    end
    rows
end

function report(io=stdout)
    rows = observations()
    println(io, "design,band_khz,channels_partials,keys,measured_prompt,measured_slow,intrinsic,unison_total,bensa_total")
    for d in LP.DESIGNS
        (; geometry, model) = LP.build_model(d)
        for b in (1, 2, 4)
            values = NTuple{5,Float64}[]
            keys = Set{Int}()
            for r in rows
                r.b == b || continue
                i = r.midi - 20
                k, g = model.keys[i], geometry[i]
                r.n <= k.n_partials || continue
                f = r.n*g.f0*sqrt(1 + g.B*r.n^2)
                band(f) == b || continue
                total = LP.T60/first(LP.decay_times(k, g, model.soundboard; partial=r.n))
                push!(values, (r.prompt, r.slow, k.sigma_int[1,1,r.n], total,
                    effective(g.f0, g.length_m, r.n)))
                push!(keys, r.midi)
            end
            isempty(values) && continue
            print(io, d.name, ",", b, "-", 2b, ",", length(values), ",", length(keys))
            for j in 1:5
                @printf(io, ",%.4f", median([v[j] for v in values]))
            end
            println(io)
        end
    end
end

end
abspath(PROGRAM_FILE) == (@__FILE__) && T144.report()
