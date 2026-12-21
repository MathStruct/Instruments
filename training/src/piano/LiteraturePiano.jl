"""Parametric piano scales, ribbed soundboards and hammers from published piano acoustics."""
module LiteraturePiano

using Printf, TOML
using LinearAlgebra: eigen
using Random: Xoshiro, rand
using ..PhysicalPiano
using ..VelocityFit: Note
using ..PhysicalExport: physical_from_f32_tensors, physical_tensors
using ...InstrumentsTraining: read_safetensors

const MIDI = 21:108
const RATE = 48000
const T60 = log(1000)
# Chosen output level for a C4 velocity-80 strike, measured over 250 ms.
const MIT_OUTPUT_PEAK = 0.28
const MIT_VERSION = "2026-12-21-r2"
const HYBRID_VERSION = "2026-12-21"
const ROOT = normpath(joinpath(@__DIR__, "../../.."))
const SALAMANDER = joinpath(ROOT, "models/piano/salamander-c5-physical/2026-12-10")

# IEC 61260 / ISO 266 base-2 third-octave band centres from 31.25 Hz to 16 kHz (28 bands).
const SYNTH_BANDS = Float64[1000.0 * 2.0^(n / 3.0) for n in -15:12]
const SYNTH_KEYS = collect(21:3:108) # 30 sampled MIDI keys spanning A0–C8
const SYNTH_VELOCITIES = Float64[16.0, 40.0, 64.0, 88.0, 112.0, 127.0]
const ATTACK_STEP_S = 0.005 # 5 ms grid for crisp hammer knock onset
const ATTACK_POINTS = 41    # 0.000..0.200 s (last point at silence floor)
const NOISE_STEP_S = 0.01   # 10 ms grid for key-release and pedal thumps
const RELEASE_POINTS = 26   # 0.00..0.25 s
const PEDAL_POINTS = 36     # 0.00..0.35 s
const SILENCE_DB = -200.0
const SYNTH_MAX_DB = 20.0

# Typical music-wire and winding material properties per Conklin (1996, JASA III)
# and Fletcher & Rossing (1998, The Physics of Musical Instruments).
const STEEL_E = 200e9
const STEEL_DENSITY = 7850.0
const COPPER_DENSITY = 8960.0
const STEEL_TENSILE = 2.3e9
# Standard room-temperature air properties, Fletcher & Rossing (1998, textbook).
const AIR_DENSITY = 1.20
const AIR_VISCOSITY = 1.81e-5
const SOUND_SPEED = 343.0

Base.@kwdef struct PianoDesign
    name::String
    display_name::String
    case_m::Float64
    bass_length::Float64
    plain_lengths::NTuple{2,Float64} # C4, C8 speaking lengths
    wound_cores_mm::NTuple{2,Float64} # A0, last wound string
    tension::NTuple{3,Float64}
    last_wound::Int
    last_single::Int
    last_double::Int
    last_damped::Int
    board_size::NTuple{2,Float64}
    board_thickness::Float64
    board_loss::Float64
    crown_hz::Float64 = 62.0
    bridge_mass_scale::Float64 = 1.0
    bridge_position::NTuple{2,Float64} = (0.37, 0.29) # fractions of the plate sides
    felt_scale::Float64
    hammer_mass::NTuple{2,Float64} = (0.012, 0.0045)
    strike_scale::Float64 = 1.0
    unison_scale::Float64 = 1.0
    hybrid::Bool = false
end

# Representative scale lengths, gauges, string breaks and tensions within the ranges
# in Conklin (1996, JASA III) and Fletcher & Rossing (1998, textbook). The particular
# combinations describe generic designs. Plate dimensions, crowning and loss follow typical
# ranges per Conklin (1996, JASA II), Giordano (1998, JASA) and Ege, Boutillon & Rébillat
# (2013, JSV). Relative felt and strike choices use ranges per Askenfelt & Jansson (1991,
# JASA), Chaigne & Askenfelt (1994, JASA II), Stulov (1995, JASA) and Russell & Rossing
# (1998, Acta Acustica). Damper compass follows Conklin (1996, JASA I).
const DESIGNS = (
    PianoDesign(; name="german-classical-piano-1", display_name="German Classical Piano I",
        case_m=2.74, bass_length=1.96, plain_lengths=(0.650, 0.053),
        wound_cores_mm=(2.19, 1.04), tension=(1500, 700, 700), last_wound=47,
        last_single=28, last_double=42, last_damped=89, board_size=(1.58, 1.39),
        board_thickness=0.010, board_loss=0.032, crown_hz=62.0, bridge_mass_scale=1.0,
        felt_scale=0.92),
    PianoDesign(; name="japanese-jazz-piano-1", display_name="Japanese Jazz Piano I",
        case_m=2.75, bass_length=1.93, plain_lengths=(0.645, 0.0525),
        wound_cores_mm=(2.19, 1.06), tension=(1550, 710, 710), last_wound=46,
        last_single=28, last_double=41, last_damped=89, board_size=(1.61, 1.38),
        board_thickness=0.010, board_loss=0.026, crown_hz=64.0, bridge_mass_scale=0.85,
        felt_scale=1.35, strike_scale=0.985, unison_scale=0.88),
    PianoDesign(; name="parlour-grand-piano-1", display_name="Parlour Grand Piano I",
        case_m=1.85, bass_length=1.41, plain_lengths=(0.595, 0.052),
        wound_cores_mm=(1.86, 1.00), tension=(1350, 515, 660), last_wound=49,
        last_single=29, last_double=44, last_damped=89, board_size=(1.27, 1.22),
        board_thickness=0.009, board_loss=0.036, crown_hz=72.0, bridge_mass_scale=1.0,
        felt_scale=1.05, hammer_mass=(0.011, 0.0043)),
    PianoDesign(; name="studio-upright-piano-1", display_name="Studio Upright Piano I",
        case_m=1.30, bass_length=1.17, plain_lengths=(0.545, 0.0515),
        wound_cores_mm=(1.82, 0.99), tension=(1150, 550, 645), last_wound=52,
        last_single=30, last_double=47, last_damped=93, board_size=(1.24, 1.02),
        board_thickness=0.0085, board_loss=0.040, crown_hz=82.0, bridge_mass_scale=1.0,
        felt_scale=1.18, hammer_mass=(0.0105, 0.0042), unison_scale=1.12),
    PianoDesign(; name="salamander-c5-literature", display_name="Salamander C5 Literature",
        case_m=2.00, bass_length=1.58, plain_lengths=(0.610, 0.052),
        wound_cores_mm=(1.87, 0.99), tension=(1250, 600, 680), last_wound=48,
        last_single=28, last_double=40, last_damped=89, board_size=(1.33, 1.26),
        board_thickness=0.0095, board_loss=0.032, crown_hz=68.0, bridge_mass_scale=1.0,
        felt_scale=1.03, hammer_mass=(0.0092, 0.0040), hybrid=true),
)
function design(name)
    i = findfirst(d -> d.name == name, DESIGNS)
    isnothing(i) && throw(ArgumentError("unknown piano design: $name"))
    DESIGNS[i]
end

model_version(d::PianoDesign) = d.hybrid ? HYBRID_VERSION : MIT_VERSION

et(k) = 440 * exp2((k - 69) / 12)
area(d) = π * d^2 / 4
mix(lo, hi, u) = (1-u)*lo + u*hi

function scale_geometry(d::PianoDesign, k, f1)
    # The log-linear plain scale gives a speaking-length ratio near 1.87
    # per octave. Roll it off smoothly into the case-limited bass scale.
    c4, c8 = d.plain_lengths
    ideal_length = c4 * (c8/c4)^((k-60)/48)
    length_m = (ideal_length^-12 + d.bass_length^-12)^(-1/12)
    bass, tenor, treble = d.tension
    tension = k <= 60 ? mix(tenor, bass, ((60-k)/39)^2) :
        mix(tenor, treble, (k-60)/48)
    wound = k <= d.last_wound
    # Stiff-string dispersion per Fletcher (1964, JASA). T sets the flexible frequency. Solve the small stiffness correction because
    # f1 here is the stretched, observable first partial, including at A4.
    density = tension / (2length_m*f1)^2
    core = 0.0
    B = 0.0
    for _ in 1:8
        # Winding supplies most of the lowest notes' linear mass. Taper
        # the load-bearing core faster in the single-string bass.
        u = (k-21)/(d.last_wound-21)
        core = wound ? 1e-3 * mix(d.wound_cores_mm..., u*(2-u)) :
            sqrt(4density / (π * STEEL_DENSITY))
        B = π^3 * STEEL_E * core^4 / (64tension * length_m^2)
        density = tension * (1+B) / (2length_m*f1)^2
    end
    # Close-wound round copper wire. π/4 packs a circular winding cross-section
    # into its annulus (thin-helix approximation, Conklin 1996, JASA III).
    copper_mass = wound ? max(0.0, density - STEEL_DENSITY*area(core)) : 0.0
    copper_area = copper_mass / COPPER_DENSITY
    outer = sqrt(core^2 + 16copper_area/π^2)
    (; midi=k, length_m, tension, density, core, outer, B, f1, f0=f1/sqrt(1+B), wound,
       copper_frac=copper_mass/density, winding_diameter=(outer-core)/2, stress=tension/area(core))
end

# Aural octave widths follow coincident partials by register. See Mario
# Igrec, Pianos Inside Out (2013), “Tuning” and its discussion of octave types.
const OCTAVE_PARTIALS = (3, 3, 2, 2, 2, 1, 1, 1)

function octave_stretch(lower_B, upper_B, n)
    dispersion(B, p) = (1 + p^2*B)/(1+B)
    600log2(dispersion(lower_B, 2n)/dispersion(upper_B, n))
end

"""Match partials at the A octave anchors, with A4 fixed at exactly 440 Hz.
Use a monotone cubic in cents between the anchors."""
function string_scale(d::PianoDesign)
    knots = 21:12:117
    stretch = zeros(length(knots))
    for _ in 1:8
        B = [scale_geometry(d, k, et(k)*exp2(stretch[i]/1200)).B
            for (i,k) in enumerate(knots[1:end-1])]
        # The last interval uses the upper fundamental, so no geometry
        # beyond the keyboard enters the match.
        push!(B, 0.0)
        increments = [octave_stretch(B[i], B[i+1], n)
            for (i,n) in enumerate(OCTAVE_PARTIALS)]
        for i in 4:-1:1
            stretch[i] = stretch[i+1] - increments[i]
        end
        for i in 5:length(increments)
            stretch[i+1] = stretch[i] + increments[i]
        end
    end
    steps = diff(stretch)
    slopes = [first(steps); 2 .* steps[1:end-1] .* steps[2:end] ./
        (steps[1:end-1] .+ steps[2:end]); last(steps)]
    map(MIDI) do k
        i = searchsortedlast(knots, k)
        u = (k-knots[i])/12
        cents = mix(stretch[i], stretch[i+1], u^2*(3-2u)) +
            u*(1-u)*((1-u)*slopes[i] - u*slopes[i+1])
        scale_geometry(d, k, et(k)*exp2(cents/1200))
    end
end

# Valette & Cuesta (1993, Mécanique de la corde vibrante), Chaigne & Askenfelt
# (1994, JASA I) and Bensa et al. (2003, JASA, Table I). Baseline support/internal
# loss b1 + oscillatory Stokes boundary-layer drag + bending viscoelastic loss +
# continuous copper-fraction winding friction.
function intrinsic_rate(g, n, f)
    ω = 2π*f
    u = (g.midi - 21)/87
    b1 = mix(0.32, 0.72, u)
    drag = π*g.outer*sqrt(2AIR_DENSITY*AIR_VISCOSITY*ω) + 2π*AIR_VISCOSITY
    bending = g.B*n^2 / (1 + g.B*n^2)
    winding = 0.0007 * g.copper_frac
    b1 + drag/(2g.density) + (0.003 * bending + winding)*ω/2
end

# Weinreich (1977, JASA) and Gough (1981, Acustica). The engine's energy loss is
# y0*(γ*p)^2; <p²> = E for a mass-normalised mode, so amplitude decays at y0*γ²/2.
bridge_gamma(tension, length_m) = sqrt(2tension/length_m)

# Typical hammer impact velocities per Askenfelt & Jansson (1991, JASA).
const VELOCITY = VelocityLaw(0.50, 6.0, 0.75)

function hammer(d, k)
    u = (k - 21)/87
    # Measured hammer stiffness and exponent ranges per Chaigne & Askenfelt (1994,
    # JASA II), Stulov (1995, JASA, Table I), Conklin (1996, JASA I) and Russell &
    # Rossing (1998, Acta Acustica). Parameterise K by force at 1 mm (~40 N at A0,
    # ~160 N at C4, ~1100 N at C8 before felt_scale).
    p = mix(2.35, 2.95, u)
    force_at_mm = d.felt_scale * exp10(mix(1.60, 3.04, u))
    # Chaigne & Askenfelt (1994, JASA II) and Conklin (1996, JASA III):
    # near one eighth through the middle, moving toward the bridge in the treble.
    strike = k <= 36 ? mix(0.129, 0.123, (k-21)/15) :
        k <= 84 ? 0.123 : k <= 96 ? mix(0.123, 0.082, (k-84)/12) :
        mix(0.082, 0.064, (k-96)/12)
    HammerParams(; mass_kg=d.hammer_mass[1]*(d.hammer_mass[2]/d.hammer_mass[1])^u,
        felt_k=force_at_mm*1000^p, felt_p=p, felt_alpha=0.035,
        strike_pos=d.strike_scale*strike,
        width_ratio=mix(0.008, 0.035, u^1.5), pol_angle=mix(0.19, 0.08, u),
        uc_felt_scale=0.76)
end

function make_key(d, g; f0_hz=g.f0)
    k = g.midi
    ns = k <= d.last_single ? 1 : k <= d.last_double ? 2 : 3
    # Representative unison beating per Weinreich (1977, JASA); fixed key seed.
    spread = clamp(d.unison_scale*mix(0.2, 1.2, rand(Xoshiro(k))), 0.2, 1.2)
    detune = ns == 1 ? [0.0] : collect(range(-spread/2, spread/2; length=ns))
    pol_detune = 0.30 # Reduced polarisation splitting, typical per Gough (1981, Acustica).
    frequency(n) = n*f0_hz*sqrt(1 + g.B*n^2)
    n = count(j -> frequency(j)*exp2((maximum(detune)+pol_detune)/1200) < 18000, 1:60)
    rates = [intrinsic_rate(g, j, frequency(j)) for j in 1:n]
    damper = k <= d.last_damped
    # Effective felt damping surrogate, register trend per Conklin (1996, JASA I).
    felt_rate = 7.0 + 0.21*(k - 21)
    build_key_physical(; midi=k, n_strings=ns, has_damper=damper,
        modal_mass_kg=g.density*g.length_m/2, n_partials=n, f0_hz=f0_hz, B=g.B,
        detune_cents=detune, pol_detune_cents=pol_detune, sigma_int=rates,
        sigma_damped=rates .+ (damper ? felt_rate : 0.0),
        gamma_v=bridge_gamma(g.tension, g.length_m), gamma_h_ratio=0.15, hammer=hammer(d, k))
end

function phantom_mode(g)
    f = sqrt(STEEL_E*area(g.core)/g.density)/(2g.length_m)
    modes = [m*f for m in 1:4 if m*f < 5000]
    isempty(modes) && return nothing
    # Bank & Sujbert (2005, JASA): axial force from EA times quadratic strain.
    # Engine slope sums use mass-normalised angular displacements, and its phantom output
    # is integrated drive / ω at DC. Convert the drive to physical slope
    # using the first transverse mode and express the result as axial force.
    mass = g.density*g.length_m/2
    strain_per_state2 = (π/(g.length_m*2π*g.f1))^2/(2mass)
    force = STEEL_E*area(g.core)*strain_per_state2
    # Reduced modal projection of the distributed longitudinal forcing. The
    # 0.02 projection and 0.015 damping loss are representative assumptions.
    gain = [0.02force*2π*fm/(m^2) for (m,fm) in enumerate(modes)]
    KeyPhantom(modes, π .* modes .* 0.015, gain,
        [iseven(m) ? PHANTOM_EVEN : PHANTOM_ODD for m in eachindex(modes)])
end

# Couple the lowest, well-separated modes below the plate’s mean-value regime.
# Above this cutoff, y0 represents their conductance.
const COUPLED_BELOW_HZ = 200.0

# Equivalent scale-design voicing: move a coupled pole out of the region
# occupied by the string fundamentals, including their unison and polarisation spread.
# At f Hz the half-width of that region is 2.55σ/(2π) = 2.55*f*loss/2.
function clear_fundamentals(f, bands, loss, used)
    width = 2.55loss/2
    clear(x) = Float32(x) ∉ used &&
        all(((lo, hi),) -> x*(1+width) <= lo || x*(1-width) >= hi, bands)
    clear(f) && return f
    # Move to the nearest available edge, keeping separate poles after export.
    # Leave a small roundoff margin so the selected edge qualifies as clear.
    edges = [edge for (lo, hi) in bands
        for edge in (lo/(1+width+1e-8), hi/(1-width-1e-8)) if edge < COUPLED_BELOW_HZ && clear(edge)]
    edges[argmin(abs.(edges .- f))]
end

"""Equivalent clamped, crowned ribbed plate (Conklin 1996 II, Giordano 1998,
Ege & Boutillon 2010/2013, Chabassier et al. 2013)."""
function plate(d, geometry=string_scale(d), keys=make_key.(Ref(d), geometry); max_modes=400, grid=(96, 88))
    a, b = d.board_size
    h = d.board_thickness
    # Ege & Boutillon (2010, ISMA): below inter-rib localisation, measured
    # modal density follows an equivalent isotropic, clamped plate.
    E, ρ, ν = 1.65 * 11.5e9, 430.0, 0.30
    D = E*h^3/(12*(1-ν^2))
    surface_mass = 1.18ρ*h
    # Characteristic plate mobility (Giordano 1998, JASA; Ege & Boutillon
    # 2013, arXiv). One unified physical bridge mass sets y0, modal mass
    # (M_plate/4 + M_bridge*<phi^2>), and the series bridge-inertia radiation rolloff.
    free_y = inv(8sqrt(D*surface_mass))
    bridge_mass, mobility_reference = d.bridge_mass_scale * 0.45 * (a*b / 2.2), 400.0
    y0 = free_y/(1+(2π*mobility_reference*bridge_mass*free_y)^2)
    mode_mass = 0.25*(surface_mass*a*b + bridge_mass)
    fmax = 15000.0
    # Clamped rim wavenumber correction (Ege & Boutillon 2010, ISMA) plus shallow-shell
    # crown cutoff frequency in quadrature (Conklin 1996, JASA II).
    edge_restraint = 0.45
    bound(length) = ceil(Int, length/π*sqrt(2π*fmax*sqrt(surface_mass/D)))
    # Leave a small margin (±0.2%, ~3.5 cents) around each key's fundamental band so post-tuning
    # compensation keeps coupled modes >= 2.5 modal widths clear of every string.
    bands = [(lo * 0.998, hi * 1.002) for (lo, hi) in (extrema(@view k.freq_hz[:,:,1]) for k in keys)]
    coupled_loss = 0.02
    modes = Tuple{Float64,Int,Int}[]
    for m in 1:bound(a), n in 1:bound(b)
        kx, ky = (m+edge_restraint)*π/a, (n+edge_restraint)*π/b
        f_bend = sqrt(D/surface_mass)*(kx^2 + ky^2)/(2π)
        f = hypot(f_bend, d.crown_hz)
        f < fmax && push!(modes, (f,m,n))
    end
    sort!(modes)
    nc = count(mode -> mode[1] < COUPLED_BELOW_HZ, modes)
    used = Set{Float32}()
    for i in 1:nc
        f, m, n = modes[i]
        f = clear_fundamentals(f, bands, coupled_loss, used)
        push!(used, Float32(f))
        modes[i] = (f,m,n)
    end
    sort!(@view modes[1:nc])

    # Sub-critical coupling bound across all keys that have partials near the coupled modes.
    low_keys = [k for k in keys if k.freq_hz[1, 1, 1] < 260.0]
    geff_low_max = maximum(sqrt(k.n_strings) * k.bridge_gamma[1, 1, 1] for k in low_keys)
    sig_low_min = minimum(k.sigma_int[1, 1, 1] for k in low_keys)

    # Distributed bridge line across the board eliminates single-point rectangular nodal zeros.
    bridge_pts = [(mix(0.22, 0.62, t)*a, mix(0.20, 0.58, t)*b) for t in range(0, 1; length=6)]
    # Near-coincident stereo pair above the soundboard (Chabassier et al. 2013 Rayleigh model).
    mics = ((0.44a, 0.46b, 1.00), (0.56a, 0.52b, 1.04))
    xb0, yb0 = 0.44a, 0.42b
    r0s = [sqrt((xb0-mx)^2 + (yb0-my)^2 + mz^2) for (mx,my,mz) in mics]
    nx, ny = grid
    xs = [(i-0.5)*a/nx for i in 1:nx]
    ys = [(j-0.5)*b/ny for j in 1:ny]
    # Tapered soundboard aperture (curved bentside & cut-off bar; Conklin 1996 II)
    # breaks exact rectangular even-mode dipole cancellation naturally.
    aperture = [clamp(1.35 - 0.55*(x/a) - 0.35*(y/b), 0.15, 1.0) for x in xs, y in ys]
    distances = [[sqrt((x-mx)^2+(y-my)^2+mz^2) for x in xs, y in ys]
                 for (mx,my,mz) in mics]
    inv_r = [aperture ./ rs for rs in distances]
    dr_c = [(rs .- r0) ./ SOUND_SPEED for (rs, r0) in zip(distances, r0s)]
    μ = zeros(length(modes))
    gains = zeros(ComplexF64, 2, length(modes))
    for (i,(f,m,n)) in enumerate(modes)
        rms_shape = sqrt(sum((sinpi(m*px/a)*sinpi(n*py/b))^2 for (px,py) in bridge_pts) / length(bridge_pts))
        drive_mag = rms_shape / sqrt(mode_mass)
        # Strictly sub-critical coupled participation prevents wolf-tone splitting on fundamentals
        # and low bass overtones alike; coupled output is scaled inversely below so H(f) stays continuous.
        if i <= nc
            sig_b = π * f * coupled_loss
            mu_sub = 0.65 * max(abs(sig_b - sig_low_min), 0.35 * sig_b) / geff_low_max
            μ[i] = min(0.45 * drive_mag, mu_sub)
        end
        shape_x = sinpi.(m .* xs ./ a)
        shape_y = sinpi.(n .* ys ./ b)
        ω = 2π*f
        # Series bridge inertia low-pass (Giordano 1998, JASA) on radiated velocity.
        t_bridge = inv(1 + im*ω*bridge_mass*free_y)
        raw_c = ntuple(2) do c
            w = inv_r[c]
            dr = dr_c[c]
            integral = 0.0 + 0.0im
            @inbounds for j in 1:ny
                sy = shape_y[j]
                for k in 1:nx
                    integral += shape_x[k]*sy*w[k,j]*cis(-ω*dr[k,j])
                end
            end
            im*AIR_DENSITY*ω*a*b/(2π*nx*ny*sqrt(mode_mass))*integral*t_bridge
        end
        # Consistent modal phase orientation & open-lid stereo cross-mixing prevent
        # artificial free-field antiresonance nulls and extreme single-ear L/R swings.
        mid = 0.5*(raw_c[1] + raw_c[2])
        side = 0.5*(raw_c[1] - raw_c[2])
        if imag(mid) < 0
            mid = -mid
            side = -side
        end
        if abs(side) > 0.25abs(mid)
            side *= 0.25abs(mid)/abs(side)
        end
        # Compensate coupled output by drive_mag / μ[i] so board_transfer H(f) is continuous at 200 Hz.
        scale_drive = (i <= nc && μ[i] > 0) ? (drive_mag / μ[i]) : drive_mag
        gains[1,i] = (mid + side) * scale_drive
        gains[2,i] = (mid - side) * scale_drive
    end
    f = first.(modes)
    sigma = [π * hz * (i <= nc ? coupled_loss : d.board_loss) for (i,hz) in enumerate(f)]
    if length(modes) > max_modes
        radiation_octaves = (400, 800, 1600, 3200, 6400, 12800)
        n_low = min(count(<(first(radiation_octaves)), f), max_modes)
        n_rem = max_modes - n_low
        if n_rem == 0
            keep = collect(1:max_modes)
        elseif n_rem == 1
            keep = vcat(1:n_low, length(f))
        else
            # Keep every mode where uniform plate density sits below the log-spaced target density,
            # then thin smoothly toward 15 kHz with strictly increasing distinct indices.
            log_targets = [f[n_low+1] * (f[end]/f[n_low+1])^((j-1)/(n_rem-1)) for j in 1:n_rem]
            selected = Vector{Int}(undef, n_rem)
            prev = n_low
            for j in 1:n_rem
                raw_idx = argmin(abs.(@view(f[n_low+1:end]) .- log_targets[j])) + n_low
                hi_idx = length(f) - (n_rem - j)
                idx = clamp(max(raw_idx, prev + 1), prev + 1, hi_idx)
                selected[j] = idx
                prev = idx
            end
            keep = vcat(1:n_low, selected)
        end
        f_kept = f[keep]
        sig_kept = copy(sigma[keep])
        mu_kept = μ[keep]
        g_kept = copy(gains[:,keep])
        # Broaden thinned surrogate modes to maintain smooth modal overlap (M >= 1.5)
        # while scaling gain by sqrt(sig_new/sig_old) to preserve integrated power.
        for idx_k in (n_low+1):length(f_kept)
            idx_k == 1 && continue
            df = idx_k == length(f_kept) ? (f_kept[idx_k] - f_kept[idx_k-1]) :
                 0.5*(f_kept[idx_k+1] - f_kept[idx_k-1])
            min_sig = 1.5π * df
            if sig_kept[idx_k] < min_sig
                ratio = sig_kept[idx_k] / min_sig
                sig_kept[idx_k] = min_sig
                g_kept[:,idx_k] .*= sqrt(inv(ratio))
            end
        end
        for lo in radiation_octaves
            full_band = findall(hz -> lo <= hz < 2lo, f)
            kept_band = findall(hz -> lo <= hz < 2lo, f_kept)
            (isempty(full_band) || isempty(kept_band)) && continue
            for c in axes(gains, 1)
                full_power = sum(abs2(gains[c,i])/sigma[i] for i in full_band)
                kept_power = sum(abs2(g_kept[c,i])/sig_kept[i] for i in kept_band)
                kept_power > 0 && (g_kept[c,kept_band] .*= sqrt(full_power/kept_power))
            end
        end
        f, sigma, μ, gains = f_kept, sig_kept, mu_kept, g_kept
    end
    # Small local bridge piston contribution (kept >20 dB below modal radiation at low frequencies).
    piston_area = 0.002
    direct = [AIR_DENSITY*mobility_reference*piston_area*y0 / r0 for r0 in r0s]
    # At resonance the transfer numerator, divided by s, is re - i*im.
    SoundboardModal(y0, nc, f, sigma, μ, real.(gains), -imag.(gains), direct)
end

salamander_board() = (tensors=read_safetensors(joinpath(SALAMANDER, "model.safetensors")),
    manifest=TOML.parsefile(joinpath(SALAMANDER, "manifest.toml")))

"""Rescale Salamander's coupled bridge_mu per mode into the strictly sub-critical physical regime
for SI bridge_gamma while scaling coupled out_re/out_im inversely so board_transfer H(f) is preserved."""
function salamander_hybrid_board(source, keys)
    sb = physical_from_f32_tensors(source.tensors, source.manifest).soundboard
    μ = copy(sb.bridge_mu)
    re = copy(sb.out_re)
    im_ = copy(sb.out_im)
    low_keys = [k for k in keys if k.freq_hz[1, 1, 1] < 260.0]
    geff_low_max = maximum(sqrt(k.n_strings) * k.bridge_gamma[1, 1, 1] for k in low_keys)
    sig_low_min = minimum(k.sigma_int[1, 1, 1] for k in low_keys)
    for m in 1:sb.n_coupled
        mu_sub = 0.65 * max(abs(sb.sigma[m] - sig_low_min), 0.35 * sb.sigma[m]) / geff_low_max
        cap = min(0.055, mu_sub)
        if μ[m] > cap
            s = cap / μ[m]
            μ[m] *= s
            re[:, m] ./= s
            im_[:, m] ./= s
        end
    end
    SoundboardModal(sb.y0, sb.n_coupled, sb.freq_hz, sb.sigma, μ, re, im_, sb.direct_gain)
end

"""Exact coupled fundamental frequency (Hz) of one key's in-phase vertical string mode
coupled to the soundboard's active modes."""
function coupled_fundamental(sb::SoundboardModal, f_str::Float64, ns::Int, sig_int::Float64, gamma_v::Float64)
    nc = sb.n_coupled
    nc == 0 && return f_str
    geff = sqrt(ns) * gamma_v
    N = 1 + nc
    M = zeros(2N, 2N)
    sw = 2π * f_str
    M[1, 1] = -2sig_int - sb.y0 * geff^2
    M[1, N+1] = -sw
    M[N+1, 1] = sw
    for bm in 1:nc
        mu = sb.bridge_mu[bm]
        bw = 2π * sb.freq_hz[bm]
        idx = 1 + bm
        M[1, idx] -= geff * mu
        M[idx, 1] += mu * geff
        M[idx, idx] = -2sb.sigma[bm]
        M[idx, N+idx] = -bw
        M[N+idx, idx] = bw
    end
    F = eigen(M)
    x0 = zeros(2N); x0[1] = 1.0
    coeffs = F.vectors \ x0
    best_w, best_f = -1.0, f_str
    for idx in eachindex(F.values)
        imag(F.values[idx]) > 0 || continue
        w = abs(coeffs[idx]) * abs(F.vectors[1, idx])
        if w > best_w
            best_w = w
            best_f = imag(F.values[idx]) / (2π)
        end
    end
    best_f
end

function build_model(d::PianoDesign)
    source = d.hybrid ? salamander_board() : nothing
    geometry = string_scale(d)
    ks0 = [make_key(d, g) for g in geometry]
    sb = source === nothing ? plate(d, geometry, ks0) : salamander_hybrid_board(source, ks0)
    # Tune ONLY partial 1 on the coupled soundboard so each key's sounding fundamental
    # matches g.f1 without shifting higher partials (p >= 2) or curve.cents_et.
    ks = map(geometry, ks0) do g, k0
        freq = copy(k0.freq_hz)
        for q in 1:2
            f_tune = g.f1
            gq = k0.bridge_gamma[1, q, 1]
            si = k0.sigma_int[1, q, 1]
            converged = false
            for _ in 1:10
                f_eig = coupled_fundamental(sb, f_tune, k0.n_strings, si, gq)
                if abs(1200log2(f_eig / g.f1)) < 0.005
                    converged = true
                    break
                end
                f_tune *= g.f1 / f_eig
            end
            f_final = coupled_fundamental(sb, f_tune, k0.n_strings, si, gq)
            (converged || abs(1200log2(f_final / g.f1)) <= 0.5) ||
                error("coupled_fundamental failed to converge for $(d.name) MIDI $(g.midi) pol $q")
            freq[:, q, 1] .*= f_tune / g.f1
        end
        KeyPhysical(k0.midi, k0.n_strings, k0.has_damper, k0.modal_mass_kg, k0.n_partials,
            freq, k0.sigma_int, k0.sigma_damped, k0.bridge_gamma, k0.hammer)
    end
    ph = Dict{Int,KeyPhantom}()
    for g in geometry
        mode = phantom_mode(g)
        mode === nothing || (ph[g.midi] = mode)
    end
    phantom = PhantomConfig(5000, 15, ph)
    model = PhysicalPianoModel(ks, sb, VELOCITY; phantom)
    if source === nothing
        y = render_physical(model, [PhysicalEvent(1, PHYS_ON, 60, 80.0)], RATE ÷ 4, RATE)
        scale = MIT_OUTPUT_PEAK / maximum(abs, y)
    else
        # Match the Salamander physical model's C4 v80 peak so SI bridge_gamma
        # stays level-matched to the fitted attack knock and mechanical noises.
        src_model = physical_from_f32_tensors(source.tensors, source.manifest)
        y_src = render_physical(src_model, [PhysicalEvent(1, PHYS_ON, 60, 80.0)], RATE ÷ 4, RATE)
        y_hyb = render_physical(model, [PhysicalEvent(1, PHYS_ON, 60, 80.0)], RATE ÷ 4, RATE)
        scale = maximum(abs, y_src) / maximum(abs, y_hyb)
    end
    sb = SoundboardModal(sb.y0, sb.n_coupled, sb.freq_hz, sb.sigma, sb.bridge_mu,
        scale .* sb.out_re, scale .* sb.out_im, scale .* sb.direct_gain)
    model = PhysicalPianoModel(ks, sb, VELOCITY; phantom)
    (; model, geometry, source)
end

"Simulate one Hunt–Crossley hammer strike on a resistive bridge `y0`, returning force samples (N)."
function hammer_force_pulse(key::KeyPhysical, law::VelocityLaw, velocity::Real, y0::Real)
    bridge = SoundboardModal(Float64(y0), 0, Float64[], Float64[], Float64[],
        zeros(2, 0), zeros(2, 0), zeros(2))
    state = PhysicalState(PhysicalPianoModel([key], bridge, law), RATE)
    apply_event!(state, PhysicalEvent(1, PHYS_ON, key.midi, Float64(velocity)))
    nmax = ceil(Int, 0.015 * RATE)
    pulse = Float64[]
    sizehint!(pulse, 256)
    ended = false
    for _ in 1:nmax
        step_sample!(state)
        h = hammer_state(state, key.midi)
        push!(pulse, h.last_force)
        if !h.in_contact
            ended = true
            break
        end
    end
    # Guard against silently truncating an active hammer force pulse on future slower designs.
    (ended || isempty(pulse) || pulse[end] == 0.0) ||
        error("hammer force pulse still active at 15 ms cap for MIDI $(key.midi) vel $velocity")
    pulse
end

"Mild keyboard stereo power weights (bass slightly left, treble slightly right, within ±1.5 dB)."
function key_pan_power(midi::Real)
    u = clamp((midi - 21) / 87, 0.0, 1.0)
    half_db = 0.75 * (2u - 1)
    (exp10(-half_db / 10), exp10(half_db / 10))
end

"Smooth temporal power envelope normalized to unit integral over `[0, (npts-2)*step_s]`, tapered to 0 at `npts`."
function normalized_envelope(npts::Int, step_s::Float64, shape::Function)
    npts >= 2 || throw(ArgumentError("normalized_envelope requires npts >= 2, got $npts"))
    env = zeros(Float64, npts)
    for j in 1:(npts - 1)
        t = (j - 1) * step_s
        env[j] = max(0.0, Float64(shape(t)))
    end
    # Gentle cosine taper over up to the last 3 active points before the silent endpoint.
    if npts >= 5
        taper = (0.75, 0.35, 0.08)
        for (k, w) in enumerate(taper)
            env[npts - 4 + k] *= w
        end
    end
    # Trapezoidal integral of the piecewise-linear envelope (with env[npts] == 0).
    area = (0.5 * env[1] + sum(@view env[2:(npts - 1)])) * step_s
    area > 0 && (env ./= area)
    env
end

"Asymmetric impact power envelope `(1 - exp(-t/tau_rise))^2 * exp(-2*sigma*t)`, peaking at
`tau_rise * log(1 + 1/(sigma*tau_rise))`, normalized to unit integral and tapered to 0 at `npts`."
function impact_envelope(npts::Int, step_s::Float64, tau_rise::Float64, sigma::Float64)
    normalized_envelope(npts, step_s, t -> (1.0 - exp(-t / tau_rise))^2 * exp(-2.0 * sigma * t))
end

"Convert linear power to clamped Float32 dB (exact `SILENCE_DB` when zero or below floor)."
@inline function power_to_db_f32(p::Float64)
    p <= 0.0 && return Float32(SILENCE_DB)
    Float32(clamp(10.0 * log10(p), SILENCE_DB, SYNTH_MAX_DB))
end

"""
    synthetic_attack_and_noises(d, model, geometry)

First-principles MIT-licensed synthetic `[attack]` (hammer knock + key-bottom thump) and
`[noises]` (key-release action return + sustain pedal down/up thumps, silent `pedal_breath`)
for a non-hybrid `PianoDesign` (T-096 D3 / T-117). Reads zero recordings and zero fitted tables.

Physical laws vs engineering estimates:
- **Published physics & design derivations:** Hunt–Crossley hammer force pulse `F_H(t)`
  (Chaigne & Askenfelt 1994 I–II; Conklin 1996 I–II), exact Parseval sub-band integration through
  the design's stereo `board_transfer` `H_c(f)` decaying at `π f board_loss` (Giordano 1998;
  Ege et al. 2013; Chabassier et al. 2013), key-bottom impact energy scaling as `(m_H v_H)^2`
  peaking 5–10 ms after impact (Askenfelt & Jansson 1991), and damper compass `last_damped`
  (Conklin 1996 I).
- **Engineering estimates** (not fitted to recordings; chosen for plausible unrecorded mechanical
  levels relative to `MIT_OUTPUT_PEAK = 0.28`): structural frame coupling share `eps_frame = 0.045`
  above `120 Hz`, direct hammer–capo acoustic click transfer `c_click = 4.2e-4 * MIT_OUTPUT_PEAK`
  with `(L_C4/L_k)^0.35` proximity weighting, keybed/release/pedal centre frequencies, decay rates,
  relative energy scales, undamped release weight (`0.62`), escapement click share (`0.04`), and
  `release_vel_track = 0.75`.
"""
function synthetic_attack_and_noises(d::PianoDesign, model::PhysicalPianoModel, geometry)
    sb = model.soundboard
    bands = SYNTH_BANDS
    nb = length(bands)
    keys_midi = SYNTH_KEYS
    nk = length(keys_midi)
    vels = SYNTH_VELOCITIES
    nv = length(vels)
    nsub = 9

    # Precompute exact third-octave sub-band quadrature nodes, widths, and stereo board transfer.
    sub_f = Matrix{Float64}(undef, nb, nsub)
    sub_df = Matrix{Float64}(undef, nb, nsub)
    sub_h2 = Array{Float64,3}(undef, 2, nb, nsub)
    band_df = Vector{Float64}(undef, nb)
    band_h2_mean = zeros(Float64, nb)
    board_lr = ones(Float64, 2, nb)
    for b in 1:nb
        f_lo = bands[b] * 2.0^(-1 / 6)
        f_hi = bands[b] * 2.0^(1 / 6)
        band_df[b] = f_hi - f_lo
        lr_sum = [0.0, 0.0]
        for q in 1:nsub
            e0 = f_lo * (f_hi / f_lo)^((q - 1) / nsub)
            e1 = f_lo * (f_hi / f_lo)^(q / nsub)
            fm = sqrt(e0 * e1)
            df = e1 - e0
            sub_f[b, q] = fm
            sub_df[b, q] = df
            hl, hr = board_transfer(sb, fm)
            sub_h2[1, b, q] = abs2(hl)
            sub_h2[2, b, q] = abs2(hr)
            lr_sum[1] += abs2(hl) * df
            lr_sum[2] += abs2(hr) * df
        end
        mean_lr = 0.5 * (lr_sum[1] + lr_sum[2])
        band_h2_mean[b] = mean_lr / band_df[b]
        if mean_lr > 0
            # Clamp stereo board colour within ±1.5 dB for mechanical thumps so centre stays solid.
            r1 = clamp(lr_sum[1] / mean_lr, exp10(-0.15), exp10(0.15))
            r2 = clamp(lr_sum[2] / mean_lr, exp10(-0.15), exp10(0.15))
            norm_lr = 0.5 * (r1 + r2)
            board_lr[1, b] = r1 / norm_lr
            board_lr[2, b] = r2 / norm_lr
        end
    end

    # Normalize a low-frequency spectral weight vector by the design's actual board response |H(f)|^2
    # (clamped within ±6 dB of the weighted mean so board resonances colour pedal thumps without
    # overwhelming overall mechanical level).
    function shape_by_board(w::Vector{Float64})
        ref = sum(w[b] * band_h2_mean[b] for b in 1:nb)
        ref > 0 || return copy(w)
        shaped = [w[b] * clamp(band_h2_mean[b] / ref, 0.25, 4.0) for b in 1:nb]
        s = sum(shaped)
        s > 0 ? (shaped ./ s) : copy(w)
    end

    # Precompute per-band hammer-knock and key-bottom time envelopes (unit integral, tapered to 0).
    env_frame = [normalized_envelope(ATTACK_POINTS, ATTACK_STEP_S,
        t -> exp(-2 * max(π * bands[b] * d.board_loss, 24.0) * t)) for b in 1:nb]
    env_click = [normalized_envelope(ATTACK_POINTS, ATTACK_STEP_S,
        t -> exp(-2 * (48.0 + 0.018 * bands[b]) * t)) for b in 1:nb]
    sigma_bed = 26.0 * (2.74 / d.case_m)^0.20
    # tau_rise = 3.0 ms gives an exact peak at 7.5–7.9 ms (within 5–10 ms after impact).
    env_bed = impact_envelope(ATTACK_POINTS, ATTACK_STEP_S, 0.0030, sigma_bed)

    # Key-bottom thump normalized spectral weights across the 28 third-octave bands.
    f_bed = 95.0 * (2.74 / d.case_m)^0.35
    w_bed = [((f / f_bed)^2 / ((1 + (f / f_bed)^2)^2 * (1 + (f / 450.0)^2))) * band_df[b]
             for (b, f) in enumerate(bands)]
    w_bed ./= sum(w_bed)

    # Structural frame coupling & direct hammer-capo acoustic click transfer weights (estimates).
    eps_frame = 0.045
    f_frame = 120.0
    frame_hp2 = [(sub_f[b, q]^2 / (sub_f[b, q]^2 + f_frame^2))^2 for b in 1:nb, q in 1:nsub]
    click_rad = [((f / 1400.0)^2 / (1 + (f / 1400.0)^2) / (1 + (f / 6500.0)^2)) for f in sub_f]
    c_click = 4.2e-4 * MIT_OUTPUT_PEAK

    l_c4 = geometry[60 - 20].length_m
    m_c4 = model.keys[60 - 20].hammer.mass_kg
    v_ref = hammer_speed(model.velocity_law, 80.0)
    case_bed_scale = (2.74 / d.case_m)^0.25

    "Compute attack power array [C, B, T] (linear power) for one (key, velocity)."
    function attack_power_for(midi::Int, vel::Float64)
        idx = midi - 20
        key = model.keys[idx]
        g = geometry[idx]
        pulse = hammer_force_pulse(key, model.velocity_law, vel, sb.y0)
        npulse = length(pulse)
        pan = key_pan_power(midi)
        reg_scale2 = (l_c4 / g.length_m)^0.70 # (L_C4 / L_k)^0.35 in amplitude, squared for power
        v_h = hammer_speed(model.velocity_law, vel)
        m_ratio = key.hammer.mass_kg / m_c4
        # Key-bottom impact energy scales with squared hammer/key momentum (m_H v_H)^2 (D3).
        e_bed_tot = (0.011 * MIT_OUTPUT_PEAK)^2 * 0.040 * case_bed_scale *
            (m_ratio * v_h / v_ref)^2

        pw = zeros(Float64, 2, nb, ATTACK_POINTS)
        for b in 1:nb
            e_fr = [0.0, 0.0]
            e_cl = 0.0
            for q in 1:nsub
                ω_dt = 2π * sub_f[b, q] / RATE
                acc = 0.0 + 0.0im
                @inbounds for n in 1:npulse
                    acc += pulse[n] * cis(-ω_dt * (n - 1))
                end
                f2 = abs2(acc / RATE) * sub_df[b, q]
                fr_w = 2.0 * (eps_frame^2) * frame_hp2[b, q] * f2
                e_fr[1] += fr_w * sub_h2[1, b, q]
                e_fr[2] += fr_w * sub_h2[2, b, q]
                e_cl += 2.0 * (c_click^2) * reg_scale2 * click_rad[b, q] * f2
            end
            ef = env_frame[b]
            ec = env_click[b]
            for c in 1:2
                bed_e = e_bed_tot * w_bed[b] * board_lr[c, b] * (0.5 + 0.5 * pan[c])
                cl_e = e_cl * pan[c]
                @inbounds for j in 1:(ATTACK_POINTS - 1)
                    pw[c, b, j] = e_fr[c] * ef[j] + cl_e * ec[j] + bed_e * env_bed[j]
                end
            end
        end
        pw
    end

    attack_db = fill(Float32(SILENCE_DB), nv, nk, 2, nb, ATTACK_POINTS)
    for (vi, vel) in enumerate(vels), (ki, midi) in enumerate(keys_midi)
        pw = attack_power_for(midi, vel)
        @inbounds for c in 1:2, b in 1:nb, j in 1:(ATTACK_POINTS - 1)
            attack_db[vi, ki, c, b, j] = power_to_db_f32(pw[c, b, j])
        end
    end

    # Derive below_first_db_per_velocity directly from the hammer velocity law between MIDI 1 and 16.
    slopes = Float64[]
    for midi in (36, 60, 84)
        e16 = sum(attack_power_for(midi, vels[1]))
        e1 = sum(attack_power_for(midi, 1.0))
        if e16 > 0 && e1 > 0
            push!(slopes, 10.0 * log10(e16 / e1) / (vels[1] - 1.0))
        end
    end
    below_first_db = clamp(sum(slopes) / length(slopes), 0.20, 0.55)

    # Key-release action return & damper-landing noise (stored at MIDI velocity 127, hold 0 s).
    # Envelopes peak at ~12 ms (action thud) and ~6 ms (escapement reset click).
    env_rel_thud = impact_envelope(RELEASE_POINTS, NOISE_STEP_S, 0.0045, 18.0)
    env_rel_esc = impact_envelope(RELEASE_POINTS, NOISE_STEP_S, 0.0025, 42.0)
    w_esc = [((f / 1600.0)^2 / (1 + (f / 1600.0)^2)^2) * band_df[b] for (b, f) in enumerate(bands)]
    w_esc ./= sum(w_esc)

    release_db = fill(Float32(SILENCE_DB), nk, 2, nb, RELEASE_POINTS)
    for (ki, midi) in enumerate(keys_midi)
        u = (midi - 21) / 87
        f_rel = (130.0 + 60.0 * u) * (2.74 / d.case_m)^0.25
        w_thud = [((f / f_rel)^2 / ((1 + (f / f_rel)^2)^2 * (1 + (f / 550.0)^2))) * band_df[b]
                  for (b, f) in enumerate(bands)]
        w_thud ./= sum(w_thud)
        damper_w = midi <= d.last_damped ? 1.0 : 0.62
        m_w = (model.keys[midi - 20].hammer.mass_kg / m_c4)^0.45
        e_thud = (0.022 * MIT_OUTPUT_PEAK)^2 * 0.045 * damper_w * m_w
        e_esc = 0.04 * e_thud / damper_w # Escapement jack reset occurs even without dampers.
        pan = key_pan_power(midi)
        @inbounds for c in 1:2, b in 1:nb, j in 1:(RELEASE_POINTS - 1)
            stereo_w = 0.5 * (board_lr[c, b] + pan[c])
            p = (e_thud * w_thud[b] * env_rel_thud[j] + e_esc * w_esc[b] * env_rel_esc[j]) * stereo_w
            release_db[ki, c, b, j] = power_to_db_f32(p)
        end
    end

    # Sustain pedal-down (damper-rail lift) and pedal-up (rail drop + ~70 dampers landing),
    # spectrally shaped by each design's actual low-frequency board response |H(f)|^2 and case size.
    f_pd = 75.0 * (2.74 / d.case_m)^0.35
    w_pd_raw = [((f / f_pd)^2 / ((1 + (f / f_pd)^2)^2 * (1 + (f / 260.0)^2))) * band_df[b]
                for (b, f) in enumerate(bands)]
    w_pd_raw ./= sum(w_pd_raw)
    w_pd = shape_by_board(w_pd_raw)
    # Peak at ~16 ms (knot 10–20 ms; ~14 ms low-band filterbank group delay adds natural thump rise).
    env_pd = impact_envelope(PEDAL_POINTS, NOISE_STEP_S, 0.0060, 13.0)

    f_pu = 105.0 * (2.74 / d.case_m)^0.35
    w_pu_lo = [((f / f_pu)^2 / ((1 + (f / f_pu)^2)^2 * (1 + (f / 380.0)^2))) * band_df[b]
               for (b, f) in enumerate(bands)]
    w_pu_lo ./= sum(w_pu_lo)
    w_pu_mid = [((f / 420.0)^2 / ((1 + (f / 420.0)^2)^2 * (1 + (f / 1200.0)^2))) * band_df[b]
                for (b, f) in enumerate(bands)]
    w_pu_mid ./= sum(w_pu_mid)
    w_pu = shape_by_board(0.78 .* w_pu_lo .+ 0.22 .* w_pu_mid)
    # Peak at ~12 ms (knot 10 ms), crisper damper landing than pedal-down lift.
    env_pu = impact_envelope(PEDAL_POINTS, NOISE_STEP_S, 0.0045, 17.0)

    case_ped_scale = (d.case_m / 2.74)^0.20
    e_pd = (0.032 * MIT_OUTPUT_PEAK)^2 * 0.080 * case_ped_scale
    e_pu = (0.035 * MIT_OUTPUT_PEAK)^2 * 0.070 * case_ped_scale
    pedal_down_db = fill(Float32(SILENCE_DB), 2, nb, PEDAL_POINTS)
    pedal_up_db = fill(Float32(SILENCE_DB), 2, nb, PEDAL_POINTS)
    @inbounds for c in 1:2, b in 1:nb, j in 1:(PEDAL_POINTS - 1)
        pedal_down_db[c, b, j] = power_to_db_f32(e_pd * w_pd[b] * board_lr[c, b] * env_pd[j])
        pedal_up_db[c, b, j] = power_to_db_f32(e_pu * w_pu[b] * board_lr[c, b] * env_pu[j])
    end

    # Format v8 requires silent pedal_breath_excite_db on physical models (exact 0.0 beyond n_partials).
    S = maximum(k.n_strings for k in model.keys)
    P = maximum(k.n_partials for k in model.keys)
    breath = zeros(Float32, 88, S, 2, P)
    for (k, kp) in enumerate(model.keys), s in 1:kp.n_strings
        breath[k, s, :, 1:kp.n_partials] .= Float32(SILENCE_DB)
    end

    bands_f32 = Float32.(bands)
    keys_u8 = UInt8.(keys_midi)
    tensors = Dict{String,Array}(
        "attack.velocities" => Float32.(vels),
        "attack.keys" => keys_u8,
        "attack.band_hz" => bands_f32,
        "attack.power_db" => attack_db,
        "noise.band_hz" => copy(bands_f32),
        "noise.release_keys" => copy(keys_u8),
        "noise.release_power_db" => release_db,
        "noise.pedal_down_power_db" => pedal_down_db,
        "noise.pedal_up_power_db" => pedal_up_db,
        "noise.pedal_breath_excite_db" => breath,
    )
    attack_manifest = Dict{String,Any}(
        "kind" => "noise_bands",
        "step_s" => ATTACK_STEP_S,
        "below_first_db_per_velocity" => below_first_db,
    )
    noises_manifest = Dict{String,Any}(
        "kind" => "noise_bands",
        "step_s" => NOISE_STEP_S,
        "release_vel_track" => 0.75,
        "release_hold_decay_db_per_s" => 2.0,
        "release_max_hold_decay_db" => 12.0,
        "pedal_breath_rise_s" => 0.0,
    )
    (; tensors, attack_manifest, noises_manifest)
end

function contact_time(key, law; velocity=80)
    flat = SoundboardModal(0.0, 0, Float64[], Float64[], Float64[], zeros(2,0), zeros(2,0), zeros(2))
    state = PhysicalState(PhysicalPianoModel([key], flat, law), RATE)
    apply_event!(state, PhysicalEvent(1, PHYS_ON, key.midi, velocity))
    first_force = last_force = 0
    for i in 1:ceil(Int, 0.010*RATE)
        step_sample!(state)
        h = hammer_state(state, key.midi)
        if h.last_force > 0
            iszero(first_force) && (first_force = i)
            last_force = i
        end
        h.in_contact || break
    end
    (last_force-first_force+1)/RATE
end

function unison_bridge_rate(sb, k, g, f)
    g.tension/g.length_m*k.n_strings*real(board_admittance(sb, f))
end

function decay_times(k, g, sb; partial=1)
    # In-phase unison estimate at the nominal frequency of the selected partial.
    f = partial*g.f0*sqrt(1 + g.B*partial^2)
    bridge = unison_bridge_rate(sb, k, g, f)
    (T60/(k.sigma_int[1,1,partial] + bridge), T60/(k.sigma_damped[1,1,partial] + bridge))
end

const NOTE_NAMES = ("C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B")
note_name(k) = NOTE_NAMES[mod(k, 12)+1] * string(k ÷ 12 - 1)

"""
    dead_spots(d; below=2.0, through=72)

Keys up to `through` whose fundamental's prompt T60 (the free column of [`decay_times`](@ref))
is below `below` seconds, as `(; midi, t60)`: the evaluation page's dead-spot table.
"""
function dead_spots(d::PianoDesign; below=2.0, through=72)
    (; model, geometry) = build_model(d)
    spots = NamedTuple{(:midi,:t60),Tuple{Int,Float64}}[]
    for (g, key) in zip(geometry, model.keys)
        g.midi <= through || continue
        t60 = first(decay_times(key, g, model.soundboard))
        t60 < below && push!(spots, (; midi=g.midi, t60))
    end
    spots
end

"""
    listening_notes(d)

The single notes of T-115's listening clips, as rows of an `instruments-demos eval-notes`
spec: A0 and every C at velocity 80, then any keys below 2 s through C5 on a designed (non-hybrid)
piano. Each sounds 4 s and rings out for 1.5 s; the ids sort in playing order.
"""
function listening_notes(d::PianoDesign)
    keys = [21; 24:12:108]
    d.hybrid || append!(keys, (s.midi for s in dead_spots(d)))
    [(; id=string(lpad(i, 2, '0'), '-', i > 9 ? "dead-" : "", note_name(k)), key=k,
        velocity=80, duration_s=5.5, release_s=4.0) for (i, k) in enumerate(keys)]
end

"""The chord clip: C major spread over C3–E4 at velocity 80, held 3 s, no pedal."""
listening_chord() =
    (; notes=[Note(0.0, 3.0, k, 80) for k in (48, 52, 55, 60, 64)], pedal=Tuple{Float64,Bool}[])

"""
The pedalled phrase: C – Am – F – G, a bass note and a three-note arpeggio per bar of 2 s, the
notes released early under a legato pedal (lifted 50 ms after each new bass, pressed again
100 ms later), and the last chord let ring under the pedal until 9 s.
"""
function listening_phrase()
    bars = ((48, (55, 60, 64)), (45, (52, 57, 60)), (41, (53, 57, 60)), (43, (50, 55, 59)))
    notes = Note[]
    pedal = Tuple{Float64,Bool}[(0.1, true)]
    for (i, (bass, upper)) in enumerate(bars)
        t = 2.0 * (i - 1)
        push!(notes, Note(t, t + 1.5, bass, 72))
        for (j, k) in enumerate(upper)
            push!(notes, Note(t + 0.25j, t + 0.25j + 0.9, k, 64))
        end
        i > 1 && push!(pedal, (t + 0.05, false), (t + 0.15, true))
    end
    push!(pedal, (9.0, false))
    (; notes, pedal)
end

"""Dry sustain pedal press and release followed by isolated A1, C4 and C7 strikes and releases
to audition hammer knock, key-release action return and pedal thumps."""
function listening_noises()
    pedal = Tuple{Float64,Bool}[(0.2, true), (2.2, false)]
    notes = [
        Note(4.0, 4.6, 33, 96),
        Note(6.0, 6.6, 60, 96),
        Note(8.0, 8.6, 96, 96),
    ]
    (; notes, pedal)
end

function report(io::IO, d::PianoDesign)
    (; model, geometry) = build_model(d)
    println(io, d.display_name, " (", d.case_m, " m)")
    println(io, "Key  MIDI    L (m)    T (N)  core (mm)  μ (kg/m)  stress/UTS       B   f1 cents  T60 full free/damped (s)  contact (ms)  strings")
    for k in (21, 24:12:108...)
        i = k-20
        g, key = geometry[i], model.keys[i]
        free, damped = decay_times(key,g,model.soundboard)
        label = k == 21 ? "A0" : "C$(k÷12-1)"
        @printf(io, "%-3s  %3d   %6.3f  %7.1f     %5.3f   %8.5f     %6.1f%%  %8.2e  %+7.2f      %6.2f / %5.2f          %5.2f         %d\n",
            label,k,g.length_m,g.tension,1e3g.core,g.density,100g.stress/STEEL_TENSILE,
            g.B,1200log2(g.f1/et(k)),free,damped,1000contact_time(key,model.velocity_law),key.n_strings)
    end
end

end # module
