"""
Reference calculations for the tonewheel organ's engine (H-004), in f64 and by other methods than
the engine's: circuits by nodal analysis from a list of their parts, the rotor's sound by solving
for the moment at which it was sent out, the valve stage at a very high sample rate.

They check that the engine computes its model. Whether the model is right is another question; the
sources of the parts and which values are estimates are in `crates/tonewheel-organ/src/model.rs`.
"""
module TonewheelOrgan

using LinearAlgebra: norm

export response, golden

# ---------------------------------------------------------------- circuits

abstract type Part end
"A resistor, capacitor or inductor between two nodes. Node 0 is ground."
struct R <: Part; a::Int; b::Int; ohm::Float64; end
struct C <: Part; a::Int; b::Int; farad::Float64; end
struct L <: Part; a::Int; b::Int; henry::Float64; end
"A valve stage without load: the voltage at `out` is `gain` times that at `in`."
struct Amp <: Part; in::Int; out::Int; gain::Float64; end
"The signal: 1 V from `a` to `b`."
struct Source <: Part; a::Int; b::Int; end

nodes(p::Union{R,C,L,Source}) = (p.a, p.b)
nodes(p::Amp) = (p.in, p.out)
admittance(p::R, s) = 1 / p.ohm
admittance(p::C, s) = s * p.farad
admittance(p::L, s) = 1 / (s * p.henry)

"Complex voltages of all nodes at `hz`, by modified nodal analysis."
function response(parts, hz)
    s = 2im * pi * hz
    n = maximum(maximum(nodes(p)) for p in parts)
    forced = [p for p in parts if p isa Union{Amp,Source}]
    A = zeros(ComplexF64, n + length(forced), n + length(forced))
    rhs = zeros(ComplexF64, n + length(forced))
    add(i, j, y) = i > 0 && j > 0 && (A[i, j] += y)
    for p in parts
        p isa Union{Amp,Source} && continue
        y = admittance(p, s)
        add(p.a, p.a, y); add(p.b, p.b, y); add(p.a, p.b, -y); add(p.b, p.a, -y)
    end
    for (k, p) in enumerate(forced)
        row = n + k
        if p isa Source
            add(p.a, row, 1); add(p.b, row, -1); add(row, p.a, 1); add(row, p.b, -1)
            rhs[row] = 1
        else
            add(p.out, row, 1); add(row, p.out, 1); add(row, p.in, -p.gain)
        end
    end
    return (A \ rhs)[1:n]
end

# ---------------------------------------------------------------- preamplifier

const PREAMP_HZ = [50.0, 130.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0]

"First stage: fed from the transformer, R beside Rs + Cs from the anode back to the grid."
first_stage(r, rs, cs) = [Source(1, 0), R(1, 2, 227e3), R(2, 0, 270e3), R(2, 0, 1e6),
    C(2, 0, 470e-12), R(2, 3, r), R(2, 4, rs), C(4, 3, cs), Amp(2, 3, -150)]

"Second stage behind its coupling parts, which lead from node 1 to node 2."
second_stage(coupling) = [Source(1, 0), coupling..., R(2, 0, 1.8e6), C(2, 3, 51e-12), Amp(2, 3, -75)]

function preamp(hz)
    dry = response(first_stage(10e6, 1.8e6, 39e-12), hz)[3] *
          response(second_stage([R(1, 4, 820e3), R(1, 4, 3.9e6), C(4, 2, 30e-12)]), hz)[3]
    line = -response(first_stage(12.7e6, 4.7e6, 24e-12), hz)[3]
    scanner = -response(second_stage([C(1, 2, 30e-12)]), hz)[3]
    percussion = response([Source(1, 0), R(1, 2, 100e3), C(1, 2, 390e-12), C(2, 0, 3.3e-9),
        C(2, 3, 1e-9), R(3, 0, 390e3), C(3, 0, 150e-12)], hz)[3]
    dark = response([Source(1, 0), R(1, 2, 300e3), R(2, 3, 100e3), C(3, 0, 1e-9)], hz)[2]
    return [dry, line, scanner, percussion, dark]
end

"""
Complex gain of the channels dry, vibrato before the line, vibrato behind the scanner, percussion,
and of the tone control at its darkest. The first three are 1 at 130 Hz, the percussion is as loud
as the dry channel at 500 Hz.
"""
function preamp_table()
    at130, at500 = abs.(preamp(130.0)), abs.(preamp(500.0))
    scale = [1 / at130[1], 1 / at130[2], 1 / at130[3], at500[1] / at130[1] / at500[4], 1]
    return reduce(hcat, scale .* preamp(hz) for hz in PREAMP_HZ)
end

# ---------------------------------------------------------------- vibrato

const TAPS = ([0, 1, 2, 3, 4, 5, 6, 7, 8], [0, 1, 2, 4, 6, 8, 10, 11, 12], [0, 1, 3, 6, 9, 12, 15, 17, 18])
const DIVIDERS = [(27e3, 68e3), (56e3, 150e3), (39e3, 150e3), (33e3, 180e3), (18e3, 180e3), (12e3, 180e3)]

"Voltages at the 19 taps of the vibrato line against ground."
function line_taps(hz; chorus)
    rail = 20 # the line's return
    parts = Part[Source(1, 0), R(rail, 0, chorus ? 22e3 : 1e-6)]
    for k in 1:18
        push!(parts, L(k, k + 1, 0.5), C(k + 1, rail, k == 18 ? 1e-9 : 4e-9))
    end
    push!(parts, R(19, rail, 15e3))
    for (k, (up, down)) in enumerate(DIVIDERS)
        push!(parts, R(k, rail + k, up), R(rail + k, rail, down))
    end
    v = response(parts, hz)
    return [k <= 6 ? v[rail+k] : v[k] for k in 1:19]
end

const VIBRATO_HZ = [300.0, 1000.0, 3000.0]
const VIBRATO_TIMES = 4800:7:12000

"""
A steady sine through line and scanner. The scanner turns 412 times a minute past 16 plates, wired
up the line and down again, and fades evenly from each to the next.
"""
function vibrato(depth, chorus, hz, rate)
    taps = line_taps(hz; chorus)[TAPS[depth].+1]
    plates = [taps; taps[8:-1:2]]
    return map(VIBRATO_TIMES) do n
        place = mod(16 * 412 / 60 * n / rate, 16)
        k = floor(Int, place)
        v = (1 - (place - k)) * plates[k+1] + (place - k) * plates[mod(k + 1, 16)+1]
        imag(v * cispi(2hz * n / rate))
    end
end

# ---------------------------------------------------------------- rotor

"Speed, radius, corner between the bands and level behind it, for horn and drum."
const ROTORS = ((400 / 60, 0.15, 1100.0, (0.62, 0.47)), (342 / 60, 0.18, 250.0, (0.85, 0.35)))
const SOUND = 343.0
"Mirrors and shifts of the source in x and y, and the gain: direct, back wall, two side walls."
const PATHS = ((1, 0.0, 1, 0.0, 1.0), (1, 0.0, -1, -0.54, 0.35), (-1, -0.68, 1, 0.0, 0.35), (-1, 0.68, 1, 0.0, 0.35))
const ROTOR_HZ = [200.0, 1000.0]
"One microphone before both side walls (0.34 m), one beside the cabinet."
const ROTOR_MICS = ([0.2, 0.4], [0.4, 0.2])
const ROTOR_TIMES = 4800:7:14000

"A wall reflects only to a microphone in front of it."
seen(mic) = [p for p in PATHS if p[2] == 0 || mic[1] * sign(p[2]) < 0.34]

"""
What a microphone hears of a sine from a turning source: each path's sound left at the moment `t`
for which `t` plus the way from there gives now. The time for `near` metres is left out.
"""
function rotor(model, hz, rate; mic, near = norm(mic) - model[2], paths = seen(mic))
    speed, radius, corner, back = model
    low = 1 / (1 + im * hz / corner)
    return map(ROTOR_TIMES) do n
        now = (n - 1) / rate # the engine's delay line adds one sample
        sum(paths) do (mx, sx, my, sy, gain)
            place(t) = (a = 2pi * speed * (t + 1 / rate); [mx * cos(a), my * sin(a)])
            way(t) = mic .- (radius .* place(t) .+ [sx, sy])
            t = now
            for _ in 1:60 # contracts by the source's speed over that of sound
                t = now - (norm(way(t)) - near) / SOUND
            end
            facing = 0.5 + 0.5 * sum(way(t) .* place(t)) / norm(way(t))
            heard = low * (back[1] + (1 - back[1]) * facing^2) +
                    (1 - low) * (back[2] + (1 - back[2]) * facing^12)
            gain * imag(heard * cispi(2hz * t)) / norm(way(t))
        end
    end
end

# ---------------------------------------------------------------- valve stage

"Bias, its shift and the supply's sag per unit of level: preamplifier and speaker amplifier."
const STAGES = ((0.25, 0.15, 0.0), (0.1, 0.1, 0.25))
const STAGE_LEVELS = [0.1, 0.5, 2.0]
const STAGE_HZ = 500.0

"""
Harmonics 1 to 8 (complex, against the input's sine) of a stage driven with a sine. Its level
follows the input's absolute value, at most 4, with 50 ms.
"""
function stage((bias, shift, sag), amplitude; rate = 64 * 48_000)
    period = round(Int, rate / STAGE_HZ)
    level, follow = 0.0, 1 - exp(-1 / (0.05 * rate))
    sums = zeros(ComplexF64, 8)
    cycles, counted = 300, 10
    for n in 0:cycles*period-1
        x = amplitude * sinpi(2n / period)
        level += (min(abs(x), 4) - level) * follow
        b = bias + shift * level
        y = (tanh(x + b) - tanh(b)) / (sech(b)^2 * (1 + sag * level))
        if n >= (cycles - counted) * period
            for k in 1:8
                sums[k] += y * cispi(-2k * n / period)
            end
        end
    end
    return 2im .* sums ./ (counted * period)
end

# ---------------------------------------------------------------- file

split(z) = cat(real.(z), imag.(z); dims = ndims(z) + 1)

"The tensors that the Rust tests read. All at 48 kHz."
function golden(; rate = 48_000)
    stack2(rows) = permutedims(reduce(hcat, rows))
    return Dict{String,Array}(
        "preamp.hz" => PREAMP_HZ,
        "preamp.gain" => split(preamp_table()),
        "vibrato.hz" => VIBRATO_HZ,
        "vibrato.times" => Float64.(collect(VIBRATO_TIMES)),
        "vibrato.wave" => stack2([vibrato(d, c, f, rate) for c in (false, true) for d in 1:3 for f in VIBRATO_HZ]),
        "rotor.hz" => ROTOR_HZ,
        "rotor.mics" => stack2(ROTOR_MICS),
        "rotor.times" => Float64.(collect(ROTOR_TIMES)),
        "rotor.wave" => stack2([rotor(r, f, rate; mic) for r in ROTORS for mic in ROTOR_MICS for f in ROTOR_HZ]),
        "stage.levels" => STAGE_LEVELS,
        "stage.harmonics" => split(stack2([stage(s, a) for s in STAGES for a in STAGE_LEVELS])),
    )
end

end # module
