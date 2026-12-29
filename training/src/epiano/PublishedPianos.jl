"""
    PublishedPianos

E-009: the first Tine Piano (after a Rhodes Stage 73) and Reed Piano (after a Wurlitzer 200A), made
from published values without any recording, and an offline renderer for notes and pedal.

Each key is a [`BarPiano`](@ref) key. The ratios between its modes follow from the bar, its tip mass
and the strike point. How far the tip swings at the hardest strike is a value of its own (`swing`, in
widths of the pickup's bell), because no source gives hammer masses or speeds. What is an estimate
says so in `values`; none was chosen by comparing with a recording.

The hammer does not feel the bar, so a repeated note adds its pulse to the motion that is left.
Tremolo, preamp and amplifier are not part of it: the signal is the one at the harp's volume control
(tine) or at the preamp's input (reed).
"""
module PublishedPianos

using FFTW: rfft, irfft
using ..BarPiano: clamped_bar, BarKey, pickup, pulse_integral, pulse_state

export Value, BarModel, PlayedNote, tine_piano, reed_piano, strike, strike_motion, render_notes

"One entry of a model's table. `status` is `:sourced`, `:derived`, `:estimate` or `:fitted`."
struct Value
    name::String
    value::String
    status::Symbol
    source::String
end

"""
A bar piano. `keys[m - first + 1]` is MIDI key `m` with `contact` at the hardest strike; `impulse` is
that strike's; a strike with velocity `v` has `(v/127)^velocity_exponent` of it, `r`, and its contact
lasts `r^(-contact_exponent)` times as long. Velocities below 1 count as 1. `corner` (Hz) is the pole of the passive network,
`damping` the damper's rate (1/s), `gain` each key's level.
"""
struct BarModel
    name::String
    first::Int
    keys::Vector{BarKey}
    impulse::Vector{Float64}
    damping::Vector{Float64}
    velocity_exponent::Float64
    contact_exponent::Float64
    corner::Float64
    gain::Vector{Float64}
    values::Vector{Value}
end

"""
A played note: MIDI key, velocity 1–127, times (s) of key down and key up. A new note on the same key
ends the one before, even if that one was to be held longer: a key is down only once.
"""
struct PlayedNote
    key::Int
    velocity::Float64
    on::Float64
    off::Float64
end

"""
The longest contact at the hardest strike, in periods of the fundamental. A softer strike lasts longer
(4.7 times at velocity 1), and a half-sine pulse of 1.5 periods leaves an undamped mode without any swing: with longer
contacts the top octaves nearly vanish at some soft velocity and sound louder below it.
"""
const LONGEST_CONTACT = 0.3

"`a` at `s = 0`, `b` at `s = 1`, by equal ratios between."
between(a, b, s) = a * (b / a)^s

"The peak swing that an undamped mode of unit `amp` gets from a unit impulse."
unit_swing(f, contact) = (ω = 2π * f; π / 2contact / ω * abs(pulse_integral(π / contact, complex(0, ω), contact)))

"Bar modes (frequencies, tip velocities per impulse relative to the first) for a strike at `z`."
function bar_modes(f0, tip_mass, z; top = 20_000.0)
    ratios, shape = clamped_bar(3; tip_mass)
    # Modal mass, in bar masses, for shapes that are 1 at the tip.
    mass(i) = sum(shape(i, (j - 0.5) / 400)^2 for j in 1:400) / 400 + tip_mass
    use = [i for i in 1:3 if f0 * ratios[i] < top]
    amp = [shape(i, z) / mass(i) for i in use]
    return f0 .* ratios[use], amp ./ amp[1]
end

function build(name, range; tip_mass, strike_at, t60, upper_t60, contact, swing, rest, width_far,
    damping, corner, values)
    keys, impulse, rates = BarKey[], Float64[], Float64[]
    for m in range
        s = (m - first(range)) / (length(range) - 1)
        f0 = 440 * 2^((m - 69) / 12)
        freq, amp = bar_modes(f0, tip_mass, strike_at(m))
        decay = [i == 1 ? t60(m) : upper_t60(s) / (i - 1) for i in eachindex(freq)]
        touch = min(contact(s), LONGEST_CONTACT / f0)
        push!(keys, BarKey(; freq, t60 = decay, amp, contact = touch, rest, width = 1.0, width_far))
        push!(impulse, swing(s) / unit_swing(f0, touch))
        push!(rates, damping(s))
    end
    # One gain for the whole instrument: the loudest harmonic-free swing of the middle key gives 0.1.
    mid = keys[length(keys)÷2]
    gain = 0.1 / (2π * mid.freq[1])
    return BarModel(name, first(range), keys, impulse, rates, 1.6, 1 / 5, corner, fill(gain, length(keys)), values)
end

"A key's place between tone bar 1 (A0, 0) and 88 (C8, 1)."
tone_bar(m) = (m - 21) / 87

"Where the hammer strikes the tine of MIDI key `m`, over its length."
tine_strike(m) = between(57.0, 3.2, tone_bar(m)) / between(157.0, 18.0, tone_bar(m))

"""
    tine_piano() -> BarModel

73 keys, E1–E7. Sources in square brackets are those of Electric piano 15.
"""
function tine_piano()
    # Swing over width: 50 mm (read as peak to peak) to 1 mm over 88 keys, bell 5 to 2 mm wide.
    ratio(s) = (b = tone_bar(28 + 72s); between(25.0, 0.5, b) / between(5.0, 2.0, b))
    inductance, coil, pot = 0.85, 2.1e3, 10e3
    values = [
        Value("range", "E1–E7", :sourced, "[RSM ch. 6]"),
        Value("tuning", "equal temperament, A4 = 440 Hz", :sourced, "not stretched at the factory [RSM ch. 5]"),
        Value("tip mass", "0.21 bar masses", :estimate, "between 0.23 and 0.19, which fit the ratios 7.11 and 20.25 of one key [G20 in AAU]; the same assumed for all keys"),
        Value("strike point", "0.36 to 0.18 of the length over 88 keys", :derived, "strike line [RSM ch. 4] over length [SH11]; equal ratios between the ends"),
        Value("decay of the fundamental", "9.3 s at E♭4, divided by 1.59 per octave", :derived, "least-squares line through five keys' Q [SH11]"),
        Value("decay of the upper modes", "0.5 to 0.1 s; the third in half the time", :estimate, "called quick or extremely short, without figures [SH11, PM17b]"),
        Value("contact time at the hardest strike", "2.5 to 0.11 ms: by equal ratios towards 0.35 ms, but at most 0.3 periods of the fundamental", :estimate, "tip hardness rises from 30 to over 90 durometer [RSM ch. 4]; no time published; with longer contacts very soft strikes in the top octaves would sound louder than less soft ones"),
        Value("tip swing at the hardest strike", "25 to 0.5 mm over 88 keys", :estimate, "[SW11]: up to 50 mm to under 1 mm; read as peak to peak, which it does not say"),
        Value("shape of the pickup's curve", "(1 + u²)^(-3/2)", :derived, "axial field of a point pole seen from a fixed distance"),
        Value("width of the pickup's curve", "5 to 2 mm over 88 keys", :estimate, "for a point pole the width is its distance: the gap, 0.5–3.2 mm [RSM ch. 4], plus its depth in the pole piece"),
        Value("rest position", "0.3 widths", :estimate, "\"slightly above dead center\" [RSM ch. 4]"),
        Value("damper", "60 to 150 per second", :estimate, "no figure published"),
        Value("passive network", "one pole at 2.27 kHz", :derived, "0.85 H and 2.1 kΩ into the 10 kΩ volume control [MOR]; no cable"),
        Value("velocity", "swing ∝ (velocity/127)^1.6, contact ∝ swing^(-1/5)", :estimate, "contact time by Hertz's law"),
    ]
    return build("tine-piano-published", 28:100; tip_mass = 0.21,
        strike_at = tine_strike,
        t60 = m -> 9.35 * exp(-0.462 * (m - 63) / 12),
        upper_t60 = s -> between(0.5, 0.1, s), contact = s -> between(2.5e-3, 0.35e-3, s),
        swing = ratio, rest = 0.3, width_far = 1.0, damping = s -> between(60.0, 150.0, s),
        corner = (coil + pot) / (2π * inductance), values)
end

"""
    reed_piano() -> BarModel

64 keys, A1–C7. Far less is published than for the tine piano: most of it is estimated.
"""
function reed_piano()
    load, capacitance = 1 / (1 / 1e6 + 1 / 490e3), 460e-12
    values = [
        Value("range", "A1–C7", :sourced, "[WSM p. 1]"),
        Value("tuning", "equal temperament, A4 = 440 Hz", :estimate, "no stretch assumed"),
        Value("tip mass", "0.3 bar masses", :estimate, "solder, mass unknown; page 05 supposes a few tenths"),
        Value("strike point", "0.4 of the length", :estimate, "adjustable; no figure published"),
        Value("decay of the fundamental", "half of the tine's at the same pitch", :estimate, "no tonebar; no figure published"),
        Value("decay of the upper modes", "0.3 to 0.06 s; the third in half the time", :estimate, "no figure published"),
        Value("contact time at the hardest strike", "2 to 0.14 ms: by equal ratios towards 0.4 ms, but at most 0.3 periods of the fundamental", :estimate, "felt; no figure published; the limit as for the tine piano"),
        Value("tip swing at the hardest strike", "2.5 to 0.15 widths", :estimate, "no figure published"),
        Value("shape of the pickup's curve", "(1 + u²)^(-3/2), 1.4 times wider beyond its middle", :estimate, "falls unequally on both sides [PM17b, without scale]"),
        Value("rest position", "0.25 widths", :estimate, "maximum near, not at, the rest position [PM17b]"),
        Value("damper", "80 to 200 per second", :estimate, "no figure published"),
        Value("passive network", "one pole at 1.05 kHz", :derived, "240 pF [GDIY] and 220 pF into 1 MΩ ∥ 490 kΩ [WSM 200A schematic]; rough, see page 15"),
        Value("velocity", "swing ∝ (velocity/127)^1.6, contact ∝ swing^(-1/5)", :estimate, "contact time by Hertz's law"),
    ]
    return build("reed-piano-published", 33:96; tip_mass = 0.3, strike_at = m -> 0.4,
        t60 = m -> 9.35 / 2 * exp(-0.462 * (m - 63) / 12),
        upper_t60 = s -> between(0.3, 0.06, s), contact = s -> between(2e-3, 0.4e-3, s),
        swing = s -> between(2.5, 0.15, s), rest = 0.25, width_far = 1.4,
        damping = s -> between(80.0, 200.0, s), corner = 1 / (2π * load * capacitance), values)
end

"Impulse and contact time of a strike with `velocity` on MIDI key `m`."
function strike(model::BarModel, m, velocity)
    i = m - model.first + 1
    checkbounds(Bool, model.keys, i) || throw(ArgumentError("$(model.name) has no key $m"))
    0 < velocity <= 127 || throw(ArgumentError("velocity above 0 and up to 127, not $velocity"))
    r = (max(velocity, 1) / 127)^model.velocity_exponent      # softer, the contact would grow without end
    return model.impulse[i] * r, model.keys[i].contact * r^-model.contact_exponent
end

"""
    strike_motion(key, strikes, damped, rate, fs, n) -> (x, ẋ)

The tip's motion at `n` times `0, 1/fs, …`. `strikes` holds `(time, impulse, contact)`, `damped` the
intervals `(from, to)` in which the damper lies on the bar. Both in order; no contact may overlap
another or a damped interval. Exact in closed form from one change to the next.
"""
function strike_motion(key::BarKey, strikes, damped, rate, fs, n)
    for (i, (t, _, c)) in enumerate(strikes)
        i == length(strikes) || t + c <= strikes[i+1][1] || throw(ArgumentError("two contacts overlap"))
        any(d -> d[1] < t + c && d[2] > t, damped) && throw(ArgumentError("the damper falls while the hammer still touches"))
    end
    edges = sort!(unique!([0.0; [s[1] for s in strikes]; [s[1] + s[3] for s in strikes];
        [d[1] for d in damped]; [d[2] for d in damped]]))
    filter!(e -> 0 <= e < n / fs, edges)
    x, v = zeros(n), zeros(n)
    for (f, t60, amp) in zip(key.freq, key.t60, key.amp)
        x0 = v0 = 0.0
        σ0 = 3log(10) / t60
        ω2 = (2π * f)^2 + σ0^2
        for (j, from) in enumerate(edges)
            to = j < length(edges) ? edges[j+1] : n / fs
            mid = (from + to) / 2
            hit = findfirst(s -> s[1] < mid < s[1] + s[3], strikes)
            σ = any(d -> d[1] < mid < d[2], damped) ? σ0 + rate : σ0
            ω2 > σ^2 || throw(ArgumentError("the damper stops the mode at $f Hz without a swing"))
            ω = sqrt(ω2 - σ^2)
            a = hit === nothing ? 0.0 : π / strikes[hit][3]
            push_ = hit === nothing ? 0.0 : strikes[hit][2] * a / 2 * amp / ω
            p = complex(-σ, ω)
            free = complex(x0, -(v0 + σ * x0) / ω)            # x = Re(free·e^(pt))
            state(τ) = begin
                e = exp(p * τ)
                z = free * e
                push_ == 0 && return real(z), real(p * z)
                y = push_ * pulse_state(a, p, τ)
                (real(z) + imag(y), real(p * z) + imag(p * y))
            end
            for i in max(ceil(Int, from * fs), 0):min(ceil(Int, to * fs) - 1, n - 1)
                dx, dv = state(i / fs - from)
                x[i+1] += dx
                v[i+1] += dv
            end
            x0, v0 = state(to - from)
        end
    end
    return x, v
end

"When the damper of one key lies on the bar: from key up, or pedal up if later, to the next strike."
function damped_intervals(notes, contacts, pedal, stop)
    out = Tuple{Float64,Float64}[]
    for (i, note) in enumerate(notes)
        next = i < length(notes) ? notes[i+1].on : stop
        up = max(note.off, note.on + contacts[i])
        for (down, lift) in pedal                             # in order, so one pass is enough
            down <= up < lift && (up = lift)
        end
        # A pedal pressed later lifts the damper again.
        while up < next
            k = findfirst(p -> p[1] >= up && p[2] > up, pedal)
            down = k === nothing ? next : min(pedal[k][1], next)
            down > up && push!(out, (up, down))
            up = k === nothing ? next : pedal[k][2]
        end
    end
    return out
end

"""
    render_notes(model, notes, fs, dur; pedal = [], over = 8) -> Vector

The model's signal for `dur` seconds. `pedal` holds the intervals `(down, up)` of the sustain pedal,
in order. Keys only add up: each has its own pickup curve, and what follows is linear.
"""
function render_notes(model::BarModel, notes, fs, dur; pedal = Tuple{Float64,Float64}[], over = 8)
    n = round(Int, dur * fs)
    isempty(notes) && return zeros(n)
    m = nextpow(2, n + round(Int, 0.05fs))                    # room, so that the end does not wrap
    used = sort!(unique(note.key for note in notes))
    # Refuse what is out of range before the threads start.
    foreach(note -> strike(model, note.key, note.velocity), notes)
    for m in used
        maximum(model.keys[m-model.first+1].freq) < over * fs / 4 ||
            throw(ArgumentError("a mode of key $m is too high for over = $over"))
    end
    parts = Vector{Vector{ComplexF64}}(undef, length(used))
    Threads.@threads for u in eachindex(used)
        i = used[u] - model.first + 1
        mine = sort(filter(note -> note.key == used[u], notes); by = note -> note.on)
        hits = [(note.on, strike(model, note.key, note.velocity)...) for note in mine]
        damped = damped_intervals(mine, [h[3] for h in hits], pedal, m / fs)
        x, v = strike_motion(model.keys[i], hits, damped, model.damping[i], over * fs, m * over)
        y = [pickup(model.keys[i], a)[2] * b for (a, b) in zip(x, v)]
        fade = round(Int, 0.02fs) * over
        y[end-fade+1:end] .*= range(1, 0; length = fade)
        parts[u] = rfft(y)[1:m÷2+1] .* model.gain[i]
    end
    total = sum(parts)
    for k in eachindex(total)
        total[k] /= (1 + im * (k - 1) * fs / m / model.corner)
    end
    total[end] = 0
    return irfft(total, m)[1:n] ./ over
end

end
