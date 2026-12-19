"""Parametric piano scales, ribbed soundboards and hammers from published piano acoustics."""
module LiteraturePiano

using Printf, TOML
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
const ROOT = normpath(joinpath(@__DIR__, "../../.."))
const SALAMANDER = joinpath(ROOT, "models/piano/salamander-c5-physical/2026-12-10")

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
    bridge_position::NTuple{2,Float64} = (0.37, 0.29) # fractions of the plate sides
    felt_scale::Float64
    bass_felt_scale::Float64 = 1.0
    hammer_mass::NTuple{2,Float64} = (0.012, 0.0045)
    strike_scale::Float64 = 1.0
    unison_scale::Float64 = 1.0
    hybrid::Bool = false
end

# Representative scale lengths, gauges, string breaks and tensions within the ranges
# in Conklin (1996, JASA III) and Fletcher & Rossing (1998, textbook). The particular
# combinations describe generic designs. Plate dimensions and loss follow typical
# ranges per Conklin (1996, JASA II) and Ege, Boutillon & Rébillat (2013, JSV).
# Relative felt and strike choices use ranges per Askenfelt & Jansson (1991, JASA)
# and Russell & Rossing (1998, Acta Acustica). Damper compass follows Conklin (1996, JASA I).
const DESIGNS = (
    PianoDesign(; name="german-classical-piano-1", display_name="German Classical Piano I",
        case_m=2.74, bass_length=1.96, plain_lengths=(0.650, 0.053),
        wound_cores_mm=(2.19, 1.04), tension=(1500, 700, 700), last_wound=47,
        last_single=28, last_double=42, last_damped=89, board_size=(1.58, 1.39),
        board_thickness=0.010, board_loss=0.022, felt_scale=0.90),
    PianoDesign(; name="japanese-jazz-piano-1", display_name="Japanese Jazz Piano I",
        case_m=2.75, bass_length=1.93, plain_lengths=(0.645, 0.0525),
        wound_cores_mm=(2.19, 1.06), tension=(1550, 710, 710), last_wound=46,
        last_single=28, last_double=41, last_damped=89, board_size=(1.61, 1.38),
        board_thickness=0.010, board_loss=0.017, felt_scale=1.22, strike_scale=0.985,
        unison_scale=0.88),
    PianoDesign(; name="parlour-grand-piano-1", display_name="Parlour Grand Piano I",
        case_m=1.85, bass_length=1.41, plain_lengths=(0.595, 0.052),
        wound_cores_mm=(1.86, 1.00), tension=(1350, 515, 660), last_wound=49,
        last_single=29, last_double=44, last_damped=89, board_size=(1.27, 1.22),
        board_thickness=0.009, board_loss=0.027, felt_scale=1.05, hammer_mass=(0.011, 0.0043)),
    PianoDesign(; name="studio-upright-piano-1", display_name="Studio Upright Piano I",
        case_m=1.30, bass_length=1.17, plain_lengths=(0.545, 0.0515),
        wound_cores_mm=(1.82, 0.99), tension=(1150, 550, 645), last_wound=52,
        last_single=30, last_double=47, last_damped=93, board_size=(1.24, 1.02),
        board_thickness=0.0085, board_loss=0.030, felt_scale=1.12, bass_felt_scale=1.65,
        hammer_mass=(0.0105, 0.0042), unison_scale=1.12),
    PianoDesign(; name="salamander-c5-literature", display_name="Salamander C5 Literature",
        case_m=2.00, bass_length=1.58, plain_lengths=(0.610, 0.052),
        wound_cores_mm=(1.87, 0.99), tension=(1250, 600, 680), last_wound=48,
        last_single=28, last_double=40, last_damped=89, board_size=(1.33, 1.26),
        board_thickness=0.0095, board_loss=0.024, felt_scale=1.03, hammer_mass=(0.0092, 0.0040), hybrid=true),
)
function design(name)
    i = findfirst(d -> d.name == name, DESIGNS)
    isnothing(i) && throw(ArgumentError("unknown piano design: $name"))
    DESIGNS[i]
end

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
    copper_area = wound ? (density - STEEL_DENSITY*area(core)) / COPPER_DENSITY : 0.0
    outer = sqrt(core^2 + 16copper_area/π^2)
    (; midi=k, length_m, tension, density, core, outer, B, f1, f0=f1/sqrt(1+B), wound,
       winding_diameter=(outer-core)/2, stress=tension/area(core))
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

# Valette & Cuesta (1993, Mécanique de la corde vibrante) and Bensa et al.
# (2003, JASA). Oscillatory Stokes boundary-layer drag plus a curvature term,
# and material loss weighted by the fraction of modal energy in bending.
function intrinsic_rate(g, n, f)
    ω = 2π*f
    drag = π*g.outer*sqrt(2AIR_DENSITY*AIR_VISCOSITY*ω) + 2π*AIR_VISCOSITY
    bending = g.B*n^2 / (1 + g.B*n^2)
    # Representative effective steel loss and extra winding friction in this
    # reduced model, per loss mechanisms in Valette & Cuesta (1993, book).
    drag/(2g.density) + (0.003 * bending + (g.wound ? 0.0007 : 0.0))*ω/2
end

# Weinreich (1977, JASA) and Gough (1981, Acustica). The engine's energy loss is
# y0*(γ*p)^2; <p²> = E for a mass-normalised mode, so amplitude decays at y0*γ²/2.
bridge_gamma(tension, length_m) = sqrt(2tension/length_m)

# Typical hammer impact velocities per Askenfelt & Jansson (1991, JASA).
const VELOCITY = VelocityLaw(0.50, 6.0, 0.75)

function hammer(d, k)
    u = (k - 21)/87
    # Typical ranges per Chaigne & Askenfelt (1994, JASA), Stulov (1995,
    # JASA), Conklin (1996, JASA I) and Russell & Rossing (1998, Acta Acustica).
    # Parameterise K by force at 1 mm so p and stiffness can vary separately.
    p = mix(2.45, 2.85, u)
    # Bass voicing fades into the common felt curve by C2. The upright's
    # short, heavy A0 string otherwise throws off the hammer on the first pulse.
    bass_felt = mix(d.bass_felt_scale, 1.0, min((k-21)/15, 1.0))
    force_at_mm = d.felt_scale * bass_felt * exp10(mix(2.42, 3.65, u))
    # Chaigne & Askenfelt (1994, JASA II) and Conklin (1996, JASA III):
    # near one eighth through the middle, moving toward the bridge in the treble.
    strike = k <= 36 ? mix(0.129, 0.123, (k-21)/15) :
        k <= 84 ? 0.123 : k <= 96 ? mix(0.123, 0.082, (k-84)/12) :
        mix(0.082, 0.064, (k-96)/12)
    HammerParams(; mass_kg=d.hammer_mass[1]*(d.hammer_mass[2]/d.hammer_mass[1])^u,
        felt_k=force_at_mm*1000^p, felt_p=p, felt_alpha=0.035,
        strike_pos=d.strike_scale*strike,
        width_ratio=mix(0.007, 0.035, u^1.5), pol_angle=mix(0.19, 0.08, u),
        uc_felt_scale=0.76)
end

function make_key(d, g)
    k = g.midi
    ns = k <= d.last_single ? 1 : k <= d.last_double ? 2 : 3
    # Representative unison beating per Weinreich (1977, JASA); fixed key seed.
    spread = clamp(d.unison_scale*mix(0.2, 1.2, rand(Xoshiro(k))), 0.2, 1.2)
    detune = ns == 1 ? [0.0] : collect(range(-spread/2, spread/2; length=ns))
    pol_detune = 0.30 # Reduced polarisation splitting, typical per Gough (1981, Acustica).
    frequency(n) = n*g.f0*sqrt(1 + g.B*n^2)
    n = count(j -> frequency(j)*exp2((maximum(detune)+pol_detune)/1200) < 18000, 1:60)
    rates = [intrinsic_rate(g, j, frequency(j)) for j in 1:n]
    damper = k <= d.last_damped
    # Effective felt damping surrogate, register trend per Conklin (1996, JASA I).
    felt_rate = 7.0 + 0.21*(k - 21)
    build_key_physical(; midi=k, n_strings=ns, has_damper=damper,
        modal_mass_kg=g.density*g.length_m/2, n_partials=n, f0_hz=g.f0, B=g.B,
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

"""Equivalent ribbed plate with clamped-edge frequency corrections."""
function plate(d, geometry=string_scale(d), keys=make_key.(Ref(d), geometry); max_modes=400)
    a, b = d.board_size
    h = d.board_thickness
    # Ege & Boutillon (2010, ISMA): below inter-rib localisation, measured
    # modal density follows an equivalent isotropic, clamped plate. Use an
    # effective rigidity above spruce's longitudinal value to represent the
    # added bending section of the ribs. This reduced model extrapolates the
    # homogenised plate into the feed-forward band.
    E, ρ, ν = 1.65 * 11.5e9, 430.0, 0.30
    D = E*h^3/(12*(1-ν^2))
    surface_mass = 1.18ρ*h
    mode_mass = surface_mass*a*b/4
    fmax = 10000.0
    # Approximate partial rim restraint by a wavenumber correction between
    # simple support (m) and the clamped-beam approximation (m+0.5). The
    # radiation integral retains the simply supported mode shapes.
    edge_restraint = 0.2
    bound(length) = ceil(Int, length/π*sqrt(2π*fmax*sqrt(surface_mass/D)))
    bands = [extrema(@view k.freq_hz[:,:,1]) for k in keys]
    # Use the representative 2% loss measured by Ege & Boutillon (2010,
    # ISMA), within the 1–3% range for most modes below 1.2 kHz in Ege,
    # Boutillon & Rébillat (2013, JSV, §5.1).
    coupled_loss = 0.02
    modes = Tuple{Float64,Int,Int}[]
    for m in 1:bound(a), n in 1:bound(b)
        kx, ky = (m+edge_restraint)*π/a, (n+edge_restraint)*π/b
        f = sqrt(D/surface_mass)*(kx^2 + ky^2)/(2π)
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
    # Characteristic plate mobility (Giordano 1998, JASA; Ege & Boutillon
    # 2013, arXiv). Reduce its real part by a lumped series bridge inertia at
    # a reference frequency inside the modal region. Bridge mass is an
    # effective local mass scaled with plate area.
    free_y = inv(8sqrt(D*surface_mass))
    bridge_mass, mobility_reference = 0.45 * (a*b / 2.2), 400.0
    y0 = free_y/(1+(2π*mobility_reference*bridge_mass*free_y)^2)

    # The board has one mechanical input. Evaluate every mode shape at the
    # design's equivalent point on the bridge line in the reduced rectangle.
    # The Rayleigh radiation model follows Chabassier, Chaigne & Joly (2013, JASA).
    xb, yb = d.bridge_position .* d.board_size
    mics = ((0.32a, 0.56b, 0.48), (0.72a, 0.62b, 0.57))
    # Midpoint quadrature. Sample at about 5 points per shortest acoustic wavelength.
    nx, ny = ceil.(Int, (a,b) .* (5fmax/SOUND_SPEED))
    xs = [(i-0.5)*a/nx for i in 1:nx]
    ys = [(j-0.5)*b/ny for j in 1:ny]
    distances = [[sqrt((x-mx)^2+(y-my)^2+mz^2) for x in xs, y in ys]
                 for (mx,my,mz) in mics]
    μ = zeros(length(modes))
    gains = zeros(ComplexF64, 2, length(modes))
    for (i,(f,m,n)) in enumerate(modes)
        bridge_shape = sinpi(m*xb/a)*sinpi(n*yb/b)
        signed_drive = bridge_shape/sqrt(mode_mass)
        i <= nc && (μ[i] = abs(signed_drive))
        # Rayleigh integral: pressure per mass-normalised modal velocity,
        # exp(iωt), with phase reference at the bridge-to-mic flight time.
        shape_x = sinpi.(m .* xs ./ a)
        shape_y = sinpi.(n .* ys ./ b)
        ω = 2π*f
        for (c, rs) in enumerate(distances)
            mx, my, mz = mics[c]
            r0 = sqrt((xb-mx)^2+(yb-my)^2+mz^2)
            integral = 0.0 + 0.0im
            @inbounds for j in eachindex(ys), k in eachindex(xs)
                r = rs[k,j]
                integral += shape_x[k]*shape_y[j]*cis(-ω*(r-r0)/SOUND_SPEED)/r
            end
            radiation = im*AIR_DENSITY*ω*a*b/(2π*nx*ny*sqrt(mode_mass))*integral
            # Feedback modes use a nonnegative coordinate convention. Feed-forward
            # modes carry their signed bridge drive in the output coefficient.
            gains[c,i] = radiation*(i <= nc ? sign(signed_drive) : signed_drive)
        end
    end
    f = first.(modes)
    sigma = [π * hz * (i <= nc ? coupled_loss : d.board_loss) for (i,hz) in enumerate(f)]
    if length(modes) > max_modes
        # Keep the low radiation modes beneath the first octave we thin.
        radiation_octaves = (400, 800, 1600, 3200, 6400)
        n_low = count(<(first(radiation_octaves)), f)
        selected = round.(Int, range(n_low+1, length(modes); length=max_modes-n_low))
        # The Rayleigh gains vary within an octave. Scale each microphone by
        # its measured full-to-kept power ratio to preserve incoherent power.
        for lo in radiation_octaves
            full_band = findall(hz -> lo <= hz < 2lo, f)
            isempty(full_band) && continue
            kept_band = intersect(selected, full_band)
            for c in axes(gains, 1)
                full_power = sum(abs2, @view gains[c,full_band])
                kept_power = sum(abs2, @view gains[c,kept_band])
                gains[c,kept_band] .*= sqrt(full_power/kept_power)
            end
        end
        keep = vcat(1:n_low, selected)
        f, sigma, μ, gains = f[keep], sigma[keep], μ[keep], gains[:,keep]
    end
    # Approximate the unresolved local acoustic contribution by the magnitude
    # of a compact baffled piston driven at the mobility reference frequency.
    piston_area = 0.002
    direct = [AIR_DENSITY*mobility_reference*piston_area*y0 /
        sqrt((xb-mx)^2+(yb-my)^2+mz^2) for (mx,my,mz) in mics]
    # At resonance the transfer numerator, divided by s, is re - i*im.
    SoundboardModal(y0, nc, f, sigma, μ, real.(gains), -imag.(gains), direct)
end

salamander_board() = (tensors=read_safetensors(joinpath(SALAMANDER, "model.safetensors")),
    manifest=TOML.parsefile(joinpath(SALAMANDER, "manifest.toml")))

function build_model(d::PianoDesign)
    source = d.hybrid ? salamander_board() : nothing
    geometry = string_scale(d)
    ks = [make_key(d, g) for g in geometry]
    ph = Dict{Int,KeyPhantom}()
    for g in geometry
        mode = phantom_mode(g)
        mode === nothing || (ph[g.midi] = mode)
    end
    phantom = PhantomConfig(5000, 15, ph)
    sb = source === nothing ? plate(d, geometry, ks) : physical_from_f32_tensors(source.tensors, source.manifest).soundboard
    model = PhysicalPianoModel(ks, sb, VELOCITY; phantom)
    if source === nothing
        y = render_physical(model, [PhysicalEvent(1, PHYS_ON, 60, 80.0)], RATE ÷ 4, RATE)
        scale = MIT_OUTPUT_PEAK / maximum(abs, y)
        sb = SoundboardModal(sb.y0, sb.n_coupled, sb.freq_hz, sb.sigma, sb.bridge_mu,
            scale .* sb.out_re, scale .* sb.out_im, scale .* sb.direct_gain)
        model = PhysicalPianoModel(ks, sb, VELOCITY; phantom)
    end
    (; model, geometry, source)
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
spec: A0 and every C at velocity 80, then the dead-spot keys of a designed (non-hybrid) piano.
Each sounds 4 s and rings out for 1.5 s; the ids sort in playing order.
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
