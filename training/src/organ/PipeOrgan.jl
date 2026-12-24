"""
    PipeOrgan

The reference model of the pipe organ (Spec 005, tasks O-002 and O-003): self-oscillating flue
and reed pipes, the scaling of every rank, and the export of `models/pipe-organ/`.

No recording enters this file. Three kinds of numbers appear, and the comments keep them apart:

- **published**: a law or value from the literature named beside it;
- **estimate**: a plausible value of the right order, not measured on this organ's pipes;
- **voicing**: chosen from the spectrum and the speech time, not measured; nobody has judged it by ear yet.

Every pipe runs at one of the calibrated rates [`RATES`](@ref). `crates/pipe-organ/src/dsp/` is the
real-time counterpart of [`flue`](@ref) and [`reed`](@ref); the golden vectors keep both equal.
"""
module PipeOrgan

using ..InstrumentsTraining: write_model
using Statistics: median

const C = 343.0          # speed of sound, m/s (20 °C)
const RHO = 1.2          # density of air, kg/m³
const RATES = (44100, 48000)
const REED_OVERSAMPLING = 2
const FOOT_RAMP_S = 0.010      # pallet opening used for calibration and golden vectors
const CONVECTION = 0.4         # published: jet waves travel at 0.4–0.5 of the jet speed
const VORTEX = 0.6             # published: vena contracta factor at the labium (Verge 1997)

const FLUE_FIELDS = ["bore", "loop_pole", "reflection", "jet_travel", "jet_coef",
    "edge_coef", "jet_gain", "jet_half", "offset", "jet_flow", "drive", "admittance", "vortex",
    "top_reach", "top_gain", "radiation", "noise", "foot_coef", "wind_flow", "frequency",
    "pressure", "pan"]
const REED_FIELDS = ["bore", "loop_pole", "reflection", "cone", "slit", "stiffness", "rest",
    "damping", "inverse_mass", "contact", "smoothing", "radiation", "foot_coef", "wind_flow",
    "frequency", "pressure", "pan"]
index(fields) = Dict(name => i for (i, name) in enumerate(fields))
const F = index(FLUE_FIELDS)
const R = index(REED_FIELDS)

# ---------------------------------------------------------------------------------------------
# Kernels. State and arithmetic are those of crates/pipe-organ/src/dsp/{flue,reed}.rs.

"Third-order Lagrange read `d ≥ 1` samples before the sample about to be written at `n`."
function lagrange(buffer, n, d)
    k = floor(Int, d)
    t = d - k
    at(j) = (i = n - j; i < 1 ? 0.0 : buffer[i])
    k < 1 && return (1 - t) * at(k) + t * at(k + 1)
    a, b, c, e = at(k - 1), at(k), at(k + 1), at(k + 2)
    return -t * (t - 1) * (t - 2) / 6 * a + (t + 1) * (t - 1) * (t - 2) / 2 * b -
           (t + 1) * t * (t - 2) / 2 * c + (t + 1) * t * (t - 1) / 6 * e
end

next_noise(seed::UInt32) = seed * 0x0019660d + 0x3c6ef35f
noise_value(seed::UInt32) = reinterpret(Int32, seed) / 2.0^31

"""
    flue(p, seconds, rate; pressure, noise) -> (; out, wave)

A flue pipe with the coefficients `p` (order [`FLUE_FIELDS`](@ref)), blown from rest: `out` is
the levelled sound, `wave` the pressure wave inside the pipe at the mouth (Pa).
"""
function flue(p, seconds, rate; pressure = p[F["pressure"]], noise = true, seed = UInt32(1),
        off = Inf)
    n = round(Int, seconds * rate)
    up, jet, out, wave = zeros(n), zeros(n), zeros(n), zeros(n)
    bore, pole, refl = p[1], p[2], p[3]
    travel, jet_coef, edge_coef = p[4], p[5], p[6]
    gain, half, offset, flow, drive = p[7], p[8], p[9], p[10], p[11]
    adm, vort, reach, topg, rad, nlev, fc = p[12], p[13], p[14], p[15], p[16], p[17], p[18]
    foot = lp = e1 = e2 = q = qold = rold = ns = 0.0
    for i in 1:n
        t = i / rate
        target = t < off ? pressure * min(1.0, t / FOOT_RAMP_S) :
                 pressure * max(0.0, 1 - (t - off) / FOOT_RAMP_S)
        foot += fc * (target - foot)
        speed = sqrt(2foot / RHO)
        lp += (1 - pole) * (lagrange(up, i, bore) - lp)
        down = refl * lp
        delay = clamp(travel / (speed + 1e-3), 1.0, JET_LINE - 4.0)
        ec = min(0.98, jet_coef * speed)                 # the whole jet scales with its speed
        ed = min(0.98, edge_coef * speed)
        seed = next_noise(seed)
        ns += 0.3 * (noise_value(seed) - ns)
        e1 += ec * (gain * lagrange(jet, i, delay) + (noise ? nlev * ns : 0.0) - e1)
        e2 += ec * (e1 - e2)
        q += ed * (flow * speed * (1 + tanh(e2 / half - offset)) - q)
        dp = drive * (q - qold)
        qold = q
        x = adm * (dp - 2down)
        v = 2x / (1 + sqrt(1 + 4adm * vort * abs(x)))    # vortex loss, solved exactly
        up[i] = v / adm + down
        jet[i] = v
        r = topg * lagrange(up, i, reach) - v
        out[i] = rad * (r - rold)
        rold = r
        wave[i] = up[i]
    end
    return (; out, wave)
end
const JET_LINE = 4096

"""
    reed(p, seconds, rate; pressure) -> (; out, opening)

A beating reed on a truncated-cone or cylindrical resonator, at `REED_OVERSAMPLING * rate`.
"""
function reed(p, seconds, rate; pressure = p[R["pressure"]], off = Inf)
    fs = REED_OVERSAMPLING * rate
    n = round(Int, seconds * fs)
    up, out, opening = zeros(n), zeros(n), zeros(n)
    bore, pole, refl, k, slit = p[1], p[2], p[3], p[4], p[5]
    stiff, rest, damp, im, contact, eps, rad, fc = p[6], p[7], p[8], p[9], p[10], p[11], p[12], p[13]
    foot = lp = psi = pold = v = rold = 0.0
    x = rest
    for i in 1:n
        t = i / fs
        target = t < off ? pressure * min(1.0, t / FOOT_RAMP_S) :
                 pressure * max(0.0, 1 - (t - off) / FOOT_RAMP_S)
        foot += fc * (target - foot)
        g = lagrange(up, i, bore)
        lp += (1 - pole) * (g - lp)
        down = refl * lp
        open = 0.5 * (x + sqrt(x * x + eps * eps))
        # p (1 + k) = 2 down + slit·open·√Δp − ψ − k p_old: a quadratic in √Δp
        d = foot - (2down - psi - k * pold) / (1 + k)
        a = slit * open / (1 + k)
        s = 2abs(d) / (a + sqrt(a * a + 4abs(d)) + 1e-12)
        delta = copysign(s * s, d)
        ps = foot - delta
        psi += k * (ps + pold)
        pold = ps
        up[i] = ps - down
        force = -delta * im - stiff * (x - rest) - damp * v
        x < 0 && (force -= contact * (stiff * x) + 1.8 * sqrt(stiff) * v)
        v += force / fs
        x += v / fs
        r = g - down
        out[i] = rad * (r - rold)
        rold = r
        opening[i] = x
    end
    return (; out, opening)
end

# ---------------------------------------------------------------------------------------------
# Design: from a rank's voicing to the coefficients of one pipe.

"One family of flue pipes. Diameters follow Töpfer's normal scale: half on the 17th pipe."
Base.@kwdef struct FlueVoice
    stopped::Bool = false
    diameter::Float64          # m, of a pipe sounding C2 (65.4 Hz) with an open body
    mouth::Float64             # mouth width / circumference (published: about 1/4)
    phase::Float64             # voicing: jet travel in periods; with it the cut-up
    growth::Float64            # voicing: growth of the fundamental per period at the start
    offset::Float64            # voicing: labium offset in jet half-widths (even harmonics)
    rolloff::Float64           # estimate: harmonic above which the jet stops amplifying
    edge::Float64              # voicing: harmonic above which the jet's edge crossing blurs
    noise::Float64             # voicing: breath noise, jet half-widths
    level::Float64             # voicing: RMS level at 1 m, C4, dB re 20 µPa
end

"One family of reed pipes with conical resonators."
Base.@kwdef struct ReedVoice
    throat::Float64            # estimate: resonator radius at the shallot for C2, m
    bell::Float64              # estimate: radius at the top for C2, m
    closure::Float64           # voicing: static closing by the wind, in rest openings
    tongue::Float64            # voicing: tongue's own frequency / sounding frequency
    level::Float64
end

const VOICES = Dict{String,Union{FlueVoice,ReedVoice}}(
    "principal" => FlueVoice(diameter = 0.155, mouth = 0.25, phase = 0.25, growth = 0.25,
        offset = 1.2, rolloff = 2.5, edge = 2.0, noise = 0.10, level = 77),
    "mixture" => FlueVoice(diameter = 0.145, mouth = 0.25, phase = 0.25, growth = 0.25,
        offset = 1.1, rolloff = 2.5, edge = 2.0, noise = 0.08, level = 71),
    "flute" => FlueVoice(diameter = 0.20, mouth = 0.20, phase = 0.29, growth = 0.20,
        offset = 0.5, rolloff = 2.2, edge = 1.3, noise = 0.22, level = 74),
    "string" => FlueVoice(diameter = 0.085, mouth = 0.25, phase = 0.24, growth = 0.35,
        offset = 1.0, rolloff = 2.3, edge = 6.0, noise = 0.14, level = 70),
    "gedackt" => FlueVoice(stopped = true, diameter = 0.14, mouth = 0.22, phase = 0.30,
        growth = 0.20, offset = 0.3, rolloff = 2.2, edge = 1.1, noise = 0.22, level = 74),
    "trumpet" => ReedVoice(throat = 4e-3, bell = 0.050, closure = 1.2, tongue = 1.0, level = 79),
    "oboe" => ReedVoice(throat = 2.6e-3, bell = 0.035, closure = 1.05, tongue = 1.0, level = 74),
)

"""
A rank: `footage` as a rational length in feet, or for a mixture's rank one footage per octave
of the compass (its repetitions).
"""
struct Rank
    stop::String
    voice::String
    footage::Vector{Rational{Int}}
    cents::Float64
end
Rank(stop, voice, footage::Real; cents = 0.0) =
    Rank(stop, voice, [Rational{Int}(footage)], cents)

const MANUAL_KEYS = 36:91        # C2–G6, 56 keys
const PEDAL_KEYS = 36:65         # C2–F4 written, 30 keys

"The disposition: division, compass, ranks. A stop may own several ranks."
const DIVISIONS = [
    (id = "great", keys = MANUAL_KEYS, pressure = 700.0, ranks = [
        Rank("great_principal_8", "principal", 8), Rank("great_gedackt_8", "gedackt", 8),
        Rank("great_octave_4", "principal", 4), Rank("great_quint_2_2_3", "principal", 8 // 3),
        Rank("great_superoctave_2", "principal", 2),
        Rank("great_mixture_3", "mixture", [4 // 3, 2, 8 // 3, 4, 16 // 3], 0.0),
        Rank("great_mixture_3", "mixture", [1, 4 // 3, 2, 8 // 3, 4], 0.0),
        Rank("great_mixture_3", "mixture", [2 // 3, 1, 4 // 3, 2, 8 // 3], 0.0),
        Rank("great_trumpet_8", "trumpet", 8)]),
    (id = "swell", keys = MANUAL_KEYS, pressure = 700.0, ranks = [
        Rank("swell_flute_8", "flute", 8), Rank("swell_salicional_8", "string", 8),
        Rank("swell_celeste_8", "string", 8; cents = 9.0), Rank("swell_flute_4", "flute", 4),
        Rank("swell_oboe_8", "oboe", 8)]),
    (id = "pedal", keys = PEDAL_KEYS, pressure = 700.0, ranks = [
        Rank("pedal_subbass_16", "gedackt", 16), Rank("pedal_octave_8", "principal", 8),
        Rank("pedal_posaune_16", "trumpet", 16)]),
]

key_hz(key) = 440.0 * 2.0^((key - 69) / 12)

"Sounding frequency of a rank's pipe: mutations are pure (2⅔′ is exactly three times 8′)."
function pipe_hz(rank::Rank, key)
    octave = clamp((key - 36) ÷ 12 + 1, 1, length(rank.footage))
    return key_hz(key) * Float64(8 // rank.footage[octave]) * 2.0^(rank.cents / 1200)
end

"Pole `a` of a unity-gain one-pole low-pass with |H|² ≈ 1 − q ω² at low frequencies."
pole_for(q) = ((2q + 1) - sqrt(4q + 1)) / (2q)
onepole(a, w) = (1 - a) / (1 - a * cis(-w))

"Töpfer's normal scale relative to the diameter at C2."
normal_scale(f) = 2.0^(-log2(f / 65.406) * 12 / 16)

pan_of(key) = (iseven(key) ? -1 : 1) * (0.55 - 0.0075 * (key - 36))   # C and C♯ sides, bass outside

"Voicing: bass pipes are blown to speak in fewer periods, or they would come too late."
bass_boost(f) = clamp((262 / f)^0.7, 1.0, 4.0)

function design(v::FlueVoice, f, key, rate, pressure)
    speed = sqrt(2pressure / RHO)
    D = v.diameter * normal_scale(f)
    a = D / 2
    S = pi * a^2
    H = v.mouth * pi * D
    h = clamp(0.006D + 2e-4, 2e-4, 1.2e-3)             # estimate: flue width 0.2–1.2 mm
    W = v.phase * CONVECTION * speed / f               # cut-up from the jet's travel
    L = C / f / (v.stopped ? 4 : 2)
    # published: wall loss 3e-5 √f / a Np/m; radiation |R| ≈ 1 − (ka)²/2 per open end
    wall = exp(-2L * 3e-5 * sqrt(2f) / a)
    pole = pole_for((v.stopped ? 1 : 2) * (a * rate / C)^2 / 2)
    half = 0.4h                                        # published: b = 2h/5
    w = 2pi * f / rate
    ec = 1 - exp(-w * v.rolloff)
    ed = 1 - exp(-w * v.edge)
    response = onepole(1 - ec, w)^2 * onepole(1 - ed, w)
    # The filters are part of the travel: their phase at the fundamental is taken off the delay.
    travel = max(W / CONVECTION * rate - (-angle(response)) / w * speed, 1.0 * speed)
    adm = S / (H * W) / (RHO * C)                      # mouth velocity per pressure wave
    drive = RHO * (4 / pi) * sqrt(2h * W) / (W * H) * rate    # published: Verge et al. 1997
    flow = half * H
    loss = 1 - wall * abs(onepole(pole, w))
    slope = drive * 2sin(w / 2) * flow * speed * sech(v.offset)^2 / half * abs(response) * 2adm
    p = zeros(length(FLUE_FIELDS))
    p[F["bore"]] = rate / f / (v.stopped ? 2 : 1) - pole / (1 - pole)
    p[F["loop_pole"]] = pole
    p[F["reflection"]] = (v.stopped ? 1 : -1) * wall
    p[F["jet_travel"]] = travel
    p[F["jet_coef"]] = ec / speed
    p[F["edge_coef"]] = ed / speed
    p[F["jet_gain"]] = (loss + v.growth * bass_boost(f)) / slope
    p[F["jet_half"]] = half
    p[F["offset"]] = v.offset
    p[F["jet_flow"]] = flow
    p[F["drive"]] = drive
    p[F["admittance"]] = adm
    p[F["vortex"]] = RHO / 2 / VORTEX^2
    p[F["top_gain"]] = v.stopped ? 0.0 : 0.5 * 2adm    # estimate: share of the top at the listener
    p[F["radiation"]] = 1.0
    p[F["noise"]] = v.noise * half
    p[F["foot_coef"]] = 1 - exp(-1 / (rate * clamp(0.004 * sqrt(262 / f), 0.0015, 0.015)))
    p[F["wind_flow"]] = h * H * speed
    p[F["frequency"]] = f
    p[F["pressure"]] = pressure
    p[F["pan"]] = pan_of(key)
    set_reach!(p)
    return p
end
"The top sounds half a bore after the mouth; a quarter bore more is its extra path (estimate)."
set_reach!(p) = (p[F["top_reach"]] = max(1.0, 0.75 * p[1]); p)

function design(v::ReedVoice, f, key, rate, pressure)
    fs = REED_OVERSAMPLING * rate
    s = sqrt(65.406 / f)                               # estimate: tongues shrink with √f, bores less
    r0, rt = v.throat * s^0.3, v.bell * s^0.8
    L = 0.95 * C / 2f                                  # full length, less the end corrections
    Z = RHO * C / (pi * r0^2)
    wall = exp(-2L * 3e-5 * sqrt(2f) / sqrt(r0 * rt))
    pole = pole_for((rt * fs / C)^2 / 2)
    apex = L * r0 / (rt - r0)                          # distance from the shallot to the cone's apex
    rest = 1.0e-3 * s                                  # estimate: tongue's opening at the tip
    width = 7e-3 * s                                   # estimate
    stiff = (2pi * f * v.tongue)^2
    p = zeros(length(REED_FIELDS))
    p[R["bore"]] = 2L / C * fs - pole / (1 - pole)
    p[R["loop_pole"]] = pole
    p[R["reflection"]] = -wall
    p[R["cone"]] = C / (2apex * fs)
    p[R["slit"]] = Z * width * sqrt(2 / RHO)
    p[R["stiffness"]] = stiff
    p[R["rest"]] = rest
    p[R["damping"]] = 0.07 * sqrt(stiff)               # estimate
    p[R["inverse_mass"]] = v.closure * 0.4 * stiff * rest / pressure
    p[R["contact"]] = 10.0                             # estimate: shallot stiffer than the tongue
    p[R["smoothing"]] = 0.02rest                       # estimate: the tongue rolls onto the shallot
    p[R["radiation"]] = 1.0
    p[R["foot_coef"]] = 1 - exp(-1 / (fs * clamp(0.004 * sqrt(262 / f), 0.0015, 0.015)))
    p[R["wind_flow"]] = 0.5 * rest * width * sqrt(2pressure / RHO)
    p[R["frequency"]] = f
    p[R["pressure"]] = pressure
    p[R["pan"]] = pan_of(key)
    return p
end

# ---------------------------------------------------------------------------------------------
# Measuring and calibrating one pipe.

"Hann-windowed amplitude of `x` at `f`, over the samples `range`."
function phasor(x, f, rate, range)
    n = length(range)
    s = 0.0im
    rot = cis(-2pi * f / rate)
    z = cis(-2pi * f * first(range) / rate)
    for (i, j) in enumerate(range)
        s += (1 - cos(2pi * i / n)) * x[j] * z
        z *= rot
    end
    return 2s / n
end

"The frequency of the component near `f0` in the last part of `x`, by phase advance."
function pitch(x, rate, f0)
    n = length(x)
    len = n ÷ 3
    best = maximum((abs(phasor(x, f0 * 2.0^(c / 1200), rate, n-len+1:n)), c) for c in -240:20:240)
    f = f0 * 2.0^(best[2] / 1200)
    for _ in 1:3
        d = len ÷ 6
        a = phasor(x, f, rate, n-len+1-d:n-d)
        b = phasor(x, f, rate, n-len+1:n)
        f += angle(b / a) * rate / (2pi * d)
    end
    return f
end

harmonics(x, rate, f, count) =
    [abs(phasor(x, k * f, rate, length(x)-2length(x)÷5:length(x))) for k in 1:count]
cents(a, b) = 1200log2(a / b)
rms(x) = sqrt(sum(abs2, x) / length(x))

isflue(v) = v isa FlueVoice
render(v::FlueVoice, p, s, rate; kw...) = (r = flue(p, s, rate; kw...); (r.out, r.wave, rate))
render(v::ReedVoice, p, s, rate; kw...) =
    (r = reed(p, s, rate; kw...); (r.out, r.opening, REED_OVERSAMPLING * rate))
settle_seconds(f) = clamp(90 / f, 0.12, 2.2)

target_level(v, f) = v.level - 1.5 * log2(f / 261.63)      # voicing: treble slightly softer

"""
    calibrate(voice, f, key, rate, pressure) -> (; p, cents, purity)

Tune the bore until the pipe sounds `f` at its nominal wind, then set its level. `purity` is the
fundamental's share of the harmonic with the largest amplitude inside the pipe (dB); a pipe that
has overblown shows a strongly negative value.
"""
function calibrate(v, f, key, rate, pressure)
    p = design(v, f, key, rate, pressure)
    seconds = settle_seconds(f)
    kw = isflue(v) ? (; noise = false) : (;)
    err = Inf
    for step in 1:9
        _, inner, fs = render(v, p, seconds, rate; kw...)
        err = cents(pitch(inner, fs, f), f)
        abs(err) < 0.2 && break
        step == 9 && break
        ratio = 2.0^(clamp(err, -200, 200) / 1200)
        lag = p[2] / (1 - p[2])
        p[1] = (p[1] + lag) * ratio - lag
        if isflue(v)
            set_reach!(p)
        else                                           # the tuning wire moves with the resonator
            scale = ratio^-2
            for name in ("stiffness", "inverse_mass")
                p[R[name]] *= scale
            end
            p[R["damping"]] /= ratio
        end
    end
    out, inner, fs = render(v, p, seconds, rate; kw...)
    h = harmonics(inner, fs, f, max(1, min(8, floor(Int, rate / 2 / f))))
    level = 20log10(rms(@view out[end-length(out)÷3:end]) / 20e-6)
    p[(isflue(v) ? F : R)["radiation"]] *= 10^((target_level(v, f) - level) / 20)
    return (; p, cents = err, purity = 20log10(h[1] / maximum(h)))
end

"Every pipe of the organ at one rate, in division, rank, key order. `only` restricts the keys."
function build(rate; divisions = DIVISIONS, only = 0:127)
    jobs = [(; d, rank, key) for d in divisions for rank in d.ranks for key in d.keys if key in only]
    results = Vector{Any}(undef, length(jobs))
    Threads.@threads for i in eachindex(jobs)
        (; d, rank, key) = jobs[i]
        results[i] = calibrate(VOICES[rank.voice], pipe_hz(rank, key), key, rate, d.pressure)
    end
    return jobs, results
end

# ---------------------------------------------------------------------------------------------
# Export.

const SOURCES = [
    ("Fletcher & Rossing, The Physics of Musical Instruments (2nd ed., 1998)", "wall and radiation losses, flue and reed pipes"),
    ("Verge, Hirschberg & Caussé, JASA 101 (1997)", "jet drive and vortex loss"),
    ("Levine & Schwinger, Phys. Rev. 73 (1948)", "radiation from an open pipe"),
    ("Töpfer, Lehrbuch der Orgelbaukunst (1855)", "normal scale"),
    ("J. O. Smith, Physical Audio Signal Processing (CCRMA)", "waveguides, conical bores, reed junction"),
]

"Golden test pipes: (rank index within its division, key)."
const GOLDEN_SAMPLES = Dict("flue" => 1536, "reed" => 6144)    # the longest reed answers after 2900
golden_pipes(jobs) = [i for (i, j) in enumerate(jobs) if j.key in (36, 60, 65, 91)]

function export_model(dir; version, commit = "unknown")
    flues, reeds, golden = Matrix{Float64}[], Matrix{Float64}[], Dict{String,AbstractArray}()
    ranks = Dict{String,Any}[]
    worst = (0.0, "")
    for (r, rate) in enumerate(RATES)
        jobs, results = build(rate)
        for (job, res) in zip(jobs, results)
            name = "$(job.rank.stop) key $(job.key) at $rate Hz"
            abs(res.cents) < 1 || error("$name is out of tune by $(res.cents) cents")
            res.purity > -14 || error("$name overblows ($(res.purity) dB)")
            abs(res.cents) > abs(worst[1]) && (worst = (res.cents, name))
        end
        is = [isflue(VOICES[j.rank.voice]) for j in jobs]
        push!(flues, reduce(vcat, permutedims(x.p) for x in results[is]))
        push!(reeds, reduce(vcat, permutedims(x.p) for x in results[.!is]))
        if r == 1
            first_pipe = Dict(true => 0, false => 0)
            for d in DIVISIONS, rank in d.ranks
                kind = isflue(VOICES[rank.voice])
                push!(ranks, Dict{String,Any}("division" => d.id, "stop" => rank.stop,
                    "voice" => rank.voice, "kind" => kind ? "flue" : "reed",
                    "first_key" => first(d.keys), "pipes" => length(d.keys),
                    "first_pipe" => first_pipe[kind]))
                first_pipe[kind] += length(d.keys)
            end
        end
        for flag in (true, false)
            chosen = [i for i in golden_pipes(jobs) if is[i] == flag]
            place = cumsum(is .== flag)
            kind = flag ? "flue" : "reed"
            golden["$kind.$rate.pipe"] = Int64[place[i] - 1 for i in chosen]
            n = GOLDEN_SAMPLES[kind]
            waves = zeros(length(chosen), n)
            for (row, i) in enumerate(chosen)
                fs = flag ? rate : REED_OVERSAMPLING * rate
                r = flag ? flue(results[i].p, (n + 0.1) / fs, rate) : reed(results[i].p, (n + 0.1) / fs, rate)
                waves[row, :] = r.out[1:n]
            end
            golden["$kind.$rate.wave"] = waves
        end
    end
    stack(m) = permutedims(cat(m...; dims = 3), (3, 1, 2))
    tensors = Dict{String,AbstractArray}("flue" => stack(flues), "reed" => stack(reeds))
    manifest = Dict{String,Any}(
        "format" => "pipe-organ", "format_version" => 1, "model" => "physical",
        "name" => "small-organ", "model_version" => version, "units" => "SI",
        "rates_hz" => collect(RATES), "reed_oversampling" => REED_OVERSAMPLING,
        "flue_fields" => FLUE_FIELDS, "reed_fields" => REED_FIELDS, "ranks" => ranks,
        "license" => "MIT",
        "sources" => [Dict{String,Any}("name" => n, "license" => "published law or value, cited",
            "attribution" => "Used for: $u.") for (n, u) in SOURCES],
        "fit" => Dict{String,Any}("tasks" => ["O-002", "O-003"], "commit" => commit,
            "recordings" => false, "worst_tuning_cents" => worst[1]),
        "golden" => Dict{String,Any}("foot_ramp_s" => FOOT_RAMP_S, "max_abs_error_rel_peak" => 2e-3,
            "max_pitch_error_cents" => 0.05))
    write_model(dir; tensors, manifest, golden)
    return (; worst, pipes = size(flues[1], 1) + size(reeds[1], 1))
end

end # module
