# How long the model's pipes take to speak, in periods of their own pitch (O-007).
#
#   julia -t auto --project=training training/scripts/o007_speech.jl
#
# The envelope is that of the sound outside the pipe, one maximum per period, from the opening of
# the valve (10 ms). `none` means the share was not reached for good within the rendering.
using InstrumentsTraining
using InstrumentsTraining.PipeOrgan: PipeOrgan, VOICES
using Printf
using Statistics

const KEYS = (36, 48, 60, 72, 84)
const SHARES = (0.5, 0.7, 0.9)

function main(rate = 48000)
    jobs, results = PipeOrgan.build(rate; only = KEYS)
    rows = Vector{Any}(nothing, length(jobs))
    Threads.@threads for i in eachindex(jobs)
        j, r = jobs[i], results[i]
        f = PipeOrgan.pipe_hz(j.rank, j.key)
        out, _, fs = PipeOrgan.render(VOICES[j.rank.voice], r.p, clamp(160 / f, 0.15, 5.0), rate)
        period = fs / f
        env = [maximum(abs, @view out[round(Int, (k - 1) * period)+1:round(Int, k * period)])
               for k in 1:floor(Int, length(out) / period)]
        final = median(env[end-end÷5:end])
        # the last period below the share, so that an overshoot does not end the attack early
        times = [something(findlast(<(s * final), env), 0) for s in SHARES]
        rows[i] = (; j.rank.stop, j.key, f, times, over = maximum(env) / final, n = length(env))
    end
    println("stop                  key      Hz | periods to 50 %  70 %  90 % | s to 90 %  peak/steady")
    for r in rows
        t = [x >= r.n - 1 ? "none" : string(x) for x in r.times]
        @printf("%-21s %3d %8.1f | %12s %6s %5s | %8.3f %10.2f\n", r.stop, r.key, r.f, t..., r.times[3] / r.f, r.over)
    end
end

main()
