# The pipe organ's reference model (O-002, O-003).
#
#   julia -t auto --project=training training/scripts/o002_pipe_organ.jl export VERSION
#   julia -t auto --project=training training/scripts/o002_pipe_organ.jl report
using InstrumentsTraining
using InstrumentsTraining.PipeOrgan: PipeOrgan, VOICES, DIVISIONS
using Printf

const ROOT = normpath(joinpath(@__DIR__, "..", ".."))

const REPORT_KEYS = (36, 48, 60, 72, 84, 91)

function report(rate = 48000)
    jobs, results = PipeOrgan.build(rate; only = REPORT_KEYS)
    println("stop                  key      Hz   cents  purity  speech ms  +10 % wind  harmonics dB")
    for (j, r) in zip(jobs, results)
        v = VOICES[j.rank.voice]
        f = PipeOrgan.pipe_hz(j.rank, j.key)
        seconds = PipeOrgan.settle_seconds(f)
        out, inner, fs = PipeOrgan.render(v, r.p, seconds, rate)
        period = ceil(Int, fs / f)
        env = [maximum(abs, @view inner[i:min(end, i + period)]) for i in 1:max(1, period ÷ 4):length(inner)-period]
        speech = 1000 * (findfirst(>=(0.7env[end]), env) - 1) * max(1, period ÷ 4) / fs
        _, blown, _ = PipeOrgan.render(v, r.p, seconds, rate; pressure = 1.1 * j.d.pressure)
        pull = PipeOrgan.cents(PipeOrgan.pitch(blown, fs, f), f)
        h = PipeOrgan.harmonics(out, fs, f, min(10, floor(Int, rate / 2 / f)))
        @printf("%-21s %3d %8.1f %6.2f %6.1f %9.0f %10.1f   %s\n", j.rank.stop, j.key, f, r.cents,
            r.purity, speech, pull, join(round.(Int, 20log10.(h ./ maximum(h))), " "))
    end
end

if get(ARGS, 1, "") == "export" && length(ARGS) == 2
    commit = readchomp(`git -C $ROOT rev-parse HEAD`)
    dir = joinpath(ROOT, "models", "pipe-organ", "small-organ", ARGS[2])
    println(PipeOrgan.export_model(dir; version = ARGS[2], commit))
elseif get(ARGS, 1, "") == "report"
    report()
else
    error("usage: o002_pipe_organ.jl export VERSION | report")
end
