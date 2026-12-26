"""
    FittedPianos

E-016: a Tine Piano from what the fit of a recorded keyboard told ([`BarFit`](@ref),
`training/scripts/e016_fit.jl`), smoothed over the keys (Electric piano 12, step 2). What the
recordings do not tell stays as in [`PublishedPianos`](@ref).
"""
module FittedPianos

using ..BarPiano: BarKey, clamped_bar
using ..BarAnalysis: bell_harmonics
using ..NoteAnalysis: median
using ..PublishedPianos: BarModel, Value, tine_piano, tine_strike, unit_swing, bar_modes

export read_table, robust_line, through, velocity_law, fitted_tine_piano, loudness

"A CSV file with a head line as a vector of `Dict(column => number)`; empty cells are left out."
function read_table(path)
    lines = readlines(path)
    names = split(lines[1], ',')
    return [Dict(String(n) => parse(Float64, c) for (n, c) in zip(names, split(l, ',')) if !isempty(c)) for l in lines[2:end]]
end

"The line `(offset, slope)` through the points whose slope is the median of all pairs' (Theil and Sen)."
function robust_line(x, y)
    slope = median([(y[j] - y[i]) / (x[j] - x[i]) for i in eachindex(x) for j in i+1:length(x)])
    return median(y .- slope .* x), slope
end

"Straight lines through the points, level beyond the ends."
function through(x, y, at)
    at <= x[1] && return y[1]
    at >= x[end] && return y[end]
    j = searchsortedlast(x, at)
    return y[j] + (at - x[j]) / (x[j+1] - x[j]) * (y[j+1] - y[j])
end

# The sampler's map: layers 1 to 5 answer velocities 112-127, 96-111, 73-95, 48-72 and 1-47. The last
# range is too wide to stand for one velocity.
const VELOCITY = Dict(1 => 119.5, 2 => 103.5, 3 => 84.0, 4 => 60.0)
# From here up the recordings no longer tell the swing: it moves with the assumed equaliser.
const TOLD = 62
# The highest key with a rest position that the recordings tell.
const REST_TOLD = 71

"""
The longest contact at the hardest strike, in periods of the fundamental. A softer strike lasts longer
(by 4 times at velocity 1), and a half-sine pulse of 1.5 periods moves a mode not at all: with the
estimates of `tine_piano` the top octaves nearly vanish at some soft velocity and sound louder below it.
"""
const LONGEST_CONTACT = 0.3

"The exponent of `swing ∝ velocity^p`: the median over keys and neighbouring layers."
function velocity_law(strokes)
    swing = Dict((s["key"], s["layer"]) => s["swing"] for s in strokes if s["key"] <= TOLD)
    p = [log(swing[(k, l)] / swing[(k, l + 1)]) / log(VELOCITY[l] / VELOCITY[l+1]) for (k, l) in keys(swing) if l < 4 && haskey(swing, (k, l + 1))]
    return median(p)
end

"RMS of the output for a sinusoidal swing, in widths, at `f` Hz, behind the passive network's pole at `corner` Hz."
loudness(swing, rest, f, corner) =
    2π * f * sqrt(sum(abs2(a) / (1 + (k * f / corner)^2) for (k, a) in enumerate(bell_harmonics(swing, rest, 40))) / 2)

"What a half-sine pulse of `contact` gives a mode at `f`, over what a very short one of its area gives."
function pulse_gain(f, contact)
    x = 2f * contact                                          # ωc/π
    abs(x - 1) < 1e-6 && return π / 4
    envelope = 1 / abs(1 - x^2)
    # Between the zeros of the exact spectrum the contact time, an estimate, would decide everything:
    # there the mean course counts.
    return x < 2 ? abs(cospi(x / 2)) * envelope : envelope / sqrt(2)
end

"""
    fitted_tine_piano(keys, strokes; name) -> BarModel

`keys` and `strokes` are the tables `e016_keys.csv` and `e016_strokes.csv` ([`read_table`](@ref)).
"""
function fitted_tine_piano(tones, strokes; name = "tine-piano-jrhodes3d")
    base = tine_piano()
    column(c; upto = 127) = ([t["key"] for t in tones if haskey(t, c) && t["key"] <= upto], [t[c] for t in tones if haskey(t, c) && t["key"] <= upto])
    exponent = velocity_law(strokes)

    x, y = column("top_swing"; upto = TOLD)
    y = log.(y .* (127 / VELOCITY[1])^exponent)
    offset, slope = robust_line(x, y)
    swing(m) = exp(m <= x[end] ? through(x, y, m) : y[end] + (offset + slope * m - y[end]) * min((m - x[end]) / 9, 1))
    rests = column("rest"; upto = REST_TOLD)
    decays = column("t60_s")
    low, high = column("low_ratio"), column("high_ratio")
    lines = Dict(c => robust_line(column(c)[1], f.(column(c)[2])) for (c, f) in
        (("low_level_db", identity), ("low_t60_s", log), ("high_level_db", identity), ("high_t60_s", log)))
    line(c, m) = lines[c][1] + lines[c][2] * m
    # The third mode was not measured: beam theory puts it above the second one, for the tip mass
    # whose second mode lies where it was measured.
    tip_mass = argmin(q -> abs(clamped_bar(2; tip_mass = q)[1][2] - median(high[2])), 0.0:0.005:0.6)

    keys_, impulse, gain = BarKey[], Float64[], Float64[]
    for (i, old) in enumerate(base.keys)
        m = base.first + i - 1
        f0 = 440 * 2^((m - 69) / 12)
        contact = min(old.contact, LONGEST_CONTACT / f0)
        freq, t60, amp = [f0], [exp(through(decays[1], log.(decays[2]), m))], [1.0]
        # `level` dB of the first mode's swing: a mode's swing is amp/ω times what the pulse gives it.
        add(f, level, seconds) = f < 20_000 && (push!(freq, f); push!(t60, seconds);
            push!(amp, 10^(level / 20) * f / f0 * pulse_gain(f0, contact) / pulse_gain(f, contact)))
        m <= low[1][end] && add(f0 * through(low..., m), line("low_level_db", m), exp(line("low_t60_s", m)))
        ratio, seconds = through(high..., m), exp(line("high_t60_s", m))
        add(f0 * ratio, line("high_level_db", m), seconds)
        beam_f, beam_amp = bar_modes(f0, tip_mass, tine_strike(m))
        if length(beam_f) == 3 && length(amp) > 1 && f0 * ratio * beam_f[3] / beam_f[2] < 20_000
            push!(freq, f0 * ratio * beam_f[3] / beam_f[2])
            push!(t60, seconds / 2)
            push!(amp, amp[end] * abs(beam_amp[3] / beam_amp[2]))
        end
        rest, s = through(rests..., m), swing(m)
        push!(keys_, BarKey(; freq, t60, amp, contact, rest, width = 1.0, width_far = 1.0))
        push!(impulse, s / unit_swing(f0, contact))
        old_swing = base.impulse[i] * unit_swing(f0, old.contact)
        push!(gain, base.gain[i] * loudness(old_swing, old.rest, f0, base.corner) / loudness(s, rest, f0, base.corner))
    end
    kept(n) = only(v for v in base.values if v.name == n)
    set = "jRhodes3d, 15 keys in up to 5 strokes; one 1977 Stage 73 after an unknown equaliser"
    text(a) = string(round(a; sigdigits = 3))
    values = [
        kept("range"), kept("tuning"),
        Value("decay of the fundamental", "$(text(keys_[1].t60[1])) to $(text(keys_[end].t60[1])) s, by equal ratios between recorded keys", :fitted, set),
        Value("rest position", "$(text(minimum(k.rest for k in keys_))) to $(text(maximum(k.rest for k in keys_))) widths, straight between recorded keys up to B4, then as there", :fitted, set * "; its sign cannot be known"),
        Value("tip swing at the hardest strike, E1–D4", "$(text(swing(28))) to $(text(swing(62))) widths of the bell", :fitted, set * "; it assumes an equaliser held down by a penalty with a scale of 6 dB"),
        Value("tip swing at the hardest strike, above D4", "falling to $(text(swing(100))) widths", :estimate, "continues the line through the lower keys: there the recordings do not tell swing from equaliser"),
        Value("velocity", "impulse ∝ (velocity/127)^$(text(exponent)); the swing follows it but for the contact, which grows as strikes get softer", :fitted, "the swings of four layers over the middle of the velocities to which the sampler's author gave them, not over measured hammer speeds"),
        Value("second line of the bar", "$(text(maximum(low[2]))) to $(text(minimum(low[2]))) times the fundamental, up to B4", :fitted, set * "; not a mode of a clamped bar, perhaps one of tine and tone bar together"),
        Value("upper mode", "$(text(minimum(high[2]))) to $(text(maximum(high[2]))) times the fundamental", :fitted, set),
        Value("levels and decays of both", "straight lines over the keys, robust", :fitted, set * "; levels above 1.5 kHz depend on the assumed equaliser by 10 dB and more"),
        Value("third mode", "from beam theory, relative to the second; half its decay", :derived, "tip mass $(text(tip_mass)) bar masses, which fits the upper mode's ratio; not measured"),
        Value("contact time at the hardest strike", "2.5 to 0.11 ms", :estimate, "as in tine-piano-published, but at most 0.3 periods of the fundamental: with longer ones very soft strikes in the top octaves would sound louder than less soft ones"),
        Value("contact over velocity", "contact ∝ swing^(-1/5)", :estimate, "contact time by Hertz's law"),
        kept("shape of the pickup's curve"),
        Value("width of the pickup's curve", "1", :derived, "unit of swing and rest position: only their ratio to it can be known"),
        Value("level of each key", "RMS of the hardest strike as in tine-piano-published, without the upper modes", :estimate, "the recordings are normalised: they do not tell levels between keys"),
        kept("damper"), kept("passive network"),
    ]
    return BarModel(name, base.first, keys_, impulse, copy(base.damping), exponent, base.contact_exponent, base.corner, gain, values)
end

end
