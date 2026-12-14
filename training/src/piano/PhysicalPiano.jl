"""Coupled modal strings, midpoint hammer contact and passive bridge (T-058)."""
module PhysicalPiano

using FFTW: rfft
using LinearAlgebra: I
using ..PianoModelFile: MAX_PHANTOM_MODES, MAX_PHANTOM_DC_BLOCK_HZ

export FIRST_KEY, NKEYS, MAX_STRINGS, NPOL, DEFAULT_BRIDGE_Y0,
    PHYS_ON, PHYS_OFF, PHYS_SUSTAIN, PHYS_SOFT, PHYS_SOSTENUTO,
    PHANTOM_EVEN, PHANTOM_ODD,
    PhysicalEvent, HammerParams, KeyPhysical, SoundboardModal, VelocityLaw, PhysicalPianoModel,
    KeyPhantom, PhantomConfig,
    yamaha_c5_string_count, yamaha_c5_modal_mass, yamaha_c5_hammer_mass, build_key_physical,
    hammer_speed, soundboard_from_t012, board_admittance, board_transfer, PhysicalState,
    apply_event!, step_sample!, mechanical_energy, string_energies, hammer_state, set_mode_state!,
    set_phantom_amount!, set_sympathetic_amount!, SYMPATHETIC_PARTIALS, SYMPATHETIC_FMAX_HZ,
    una_corda_weights, solve_hammer_force, simulate_physical, render_physical, fit_hammer_params, hammer_pulses

const FIRST_KEY, NKEYS, MAX_STRINGS, NPOL = 21, 88, 3, 2
const DEFAULT_BRIDGE_Y0 = 0.002
"""Highest partial number that couples to the sympathetic bridge of an uncoupled piano (T-092)."""
const SYMPATHETIC_PARTIALS = 16
"""Frequency (Hz) below which a mode couples to the sympathetic bridge (T-092)."""
const SYMPATHETIC_FMAX_HZ = 4000.0
const PHYS_ON, PHYS_OFF, PHYS_SUSTAIN, PHYS_SOFT, PHYS_SOSTENUTO = 1, 2, 3, 4, 5
"""Parity of a longitudinal phantom mode driven by the even (sum of squares) part of the
transverse slope, i.e. the frequencies `2f`, `f + f'` of the string's motion."""
const PHANTOM_EVEN = 0
"""Parity of a longitudinal phantom mode driven by the odd (cross product) part of the
transverse slope, i.e. the frequencies `f + f'`, `f - f'`."""
const PHANTOM_ODD = 1

require(ok, msg) = ok || throw(ArgumentError(msg))
valid_midi(k) = require(k isa Integer && 21 <= k <= 108, "MIDI key outside 21..108")
positive(x) = isfinite(x) && x > 0
nonnegative(x) = isfinite(x) && x >= 0
travel(x) = isnan(x) ? 0.0 : clamp(Float64(x), 0, 1)

struct PhysicalEvent
    sample::Int
    kind::Int
    key::Int
    value::Float64
end

Base.@kwdef struct HammerParams
    mass_kg::Float64 = 0.008
    felt_k::Float64 = 1e9
    felt_p::Float64 = 3.0
    felt_alpha::Float64 = 0.0
    strike_pos::Float64 = 0.12
    width_ratio::Float64 = 0.01
    pol_angle::Float64 = 0.15
    uc_felt_scale::Float64 = 0.75
    function HammerParams(m,k,p,a,b,w,θ,uc)
        require(positive(m) && positive(k) && isfinite(p) && p > 1 && nonnegative(a) &&
            0 < b < 0.5 && nonnegative(w) && 0 <= θ <= π/2 && 0 < uc <= 1, "invalid hammer parameters")
        new(m,k,p,a,b,w,θ,uc)
    end
end

struct KeyPhysical
    midi::Int
    n_strings::Int
    has_damper::Bool
    modal_mass_kg::Float64
    n_partials::Int
    freq_hz::Array{Float64,3}
    sigma_int::Array{Float64,3}
    sigma_damped::Array{Float64,3}
    bridge_gamma::Array{Float64,3}
    hammer::HammerParams
    function KeyPhysical(k,s,damper,m,n,f,si,sd,g,h)
        valid_midi(k)
        require(s isa Integer && 1 <= s <= 3 && n isa Integer && n >= 1 && positive(m), "invalid string geometry")
        require(all(a -> size(a) == (s,2,n), (f,si,sd,g)), "incorrect modal dimensions")
        require(all(positive,f) && all(nonnegative,si) && all(isfinite,sd) &&
            all(sd .>= si) && all(nonnegative,g), "invalid modal parameters")
        new(k,s,damper,m,n,f,si,sd,g,h)
    end
end

function yamaha_c5_string_count(k)
    valid_midi(k)
    k <= 28 ? 1 : k <= 40 ? 2 : 3
end
mass_curve(k,lo,hi) = (valid_midi(k); lo*(hi/lo)^((k-21)/87))
yamaha_c5_modal_mass(k) = mass_curve(k,0.060,0.00012)
yamaha_c5_hammer_mass(k) = mass_curve(k,0.011,0.0045)

function build_key_physical(; midi, n_strings=yamaha_c5_string_count(midi), has_damper=midi<90,
        modal_mass_kg=yamaha_c5_modal_mass(midi), f0_hz, B, n_partials, detune_cents=nothing,
        pol_detune_cents=0.0, sigma_int, sigma_damped, gamma_v, gamma_h_ratio=0.15, hammer=HammerParams())
    valid_midi(midi)
    require(n_strings isa Integer && 1 <= n_strings <= 3 && n_partials isa Integer && n_partials >= 1 &&
        positive(f0_hz) && nonnegative(B) && nonnegative(gamma_h_ratio), "invalid string specification")
    detune = isnothing(detune_cents) ? zeros(n_strings) : detune_cents
    require(length(detune)==n_strings && all(isfinite,detune) && isfinite(pol_detune_cents), "invalid detune")
    for x in (sigma_int,sigma_damped,gamma_v)
        require(x isa Real || (x isa AbstractVector{<:Real} && length(x)==n_partials), "expected one value per partial")
    end
    at(x,n) = x isa Real ? x : x[n]
    dims = (n_strings,2,n_partials)
    f,si,sd,g = ntuple(_ -> zeros(dims),4)
    for n in 1:n_partials, q in 1:2, s in 1:n_strings
        f[s,q,n] = n*f0_hz*sqrt(1+B*n^2)*exp2((detune[s]+(q==2 ? pol_detune_cents : 0))/1200)
        si[s,q,n],sd[s,q,n] = at(sigma_int,n),at(sigma_damped,n)
        g[s,q,n] = at(gamma_v,n)*(q==1 ? 1 : gamma_h_ratio)
    end
    KeyPhysical(midi,n_strings,has_damper,modal_mass_kg,n_partials,f,si,sd,g,hammer)
end

struct SoundboardModal
    y0::Float64
    n_coupled::Int
    freq_hz::Vector{Float64}
    sigma::Vector{Float64}
    bridge_mu::Vector{Float64}
    out_re::Matrix{Float64}
    out_im::Matrix{Float64}
    direct_gain::Vector{Float64}
    function SoundboardModal(y,n,f,σ,μ,re,im,d)
        m = length(f)
        require(nonnegative(y) && n isa Integer && 0<=n<=m && length(σ)==length(μ)==m &&
            size(re)==size(im)==(2,m) && length(d)==2, "invalid soundboard dimensions or admittance")
        require(all(positive,f) && all(nonnegative,σ) && all(nonnegative,μ) && all(iszero,@view μ[n+1:end]) &&
            all(isfinite,re) && all(isfinite,im) && all(isfinite,d), "invalid board mode")
        new(y,n,f,σ,μ,re,im,d)
    end
end

function soundboard_from_t012(path; y0=DEFAULT_BRIDGE_Y0, coupled_below_hz=500.0, mu_scale=0.25,
        gain_scale=1.0, direct_gain=[0.0,0.0])
    rows = sort([parse.(Float64,split(line,',')) for line in readlines(path)[2:end]]; by=first)
    f,σ = first.(rows),getindex.(rows,2)
    μ = [v < coupled_below_hz ? Float64(mu_scale) : 0.0 for v in f]
    re = zeros(2,length(f)); im = similar(re)
    for (m,r) in enumerate(rows), c in 1:2
        g = gain_scale*r[2c+1]/(μ[m]>0 ? μ[m] : 1)
        re[c,m],im[c,m] = g*cos(r[2c+2]),-g*sin(r[2c+2])
    end
    nc = mu_scale > 0 ? count(<(coupled_below_hz), f) : 0
    SoundboardModal(y0, nc, f, σ, μ, re, im, direct_gain)
end

function board_admittance(sb::SoundboardModal, f::Real)
    s = 2π*f*im
    y = complex(sb.y0)
    for m in 1:sb.n_coupled
        μ = sb.bridge_mu[m]
        μ == 0 && continue
        y += s*μ^2/(s^2+2sb.sigma[m]*s+(2π*sb.freq_hz[m])^2)
    end
    y
end

function board_transfer(sb::SoundboardModal, f::Real)
    s = 2π*f*im
    ntuple(2) do c
        H = complex(sb.direct_gain[c])
        for m in eachindex(sb.freq_hz)
            ω = 2π*sb.freq_hz[m]
            drive = sb.bridge_mu[m] > 0 ? sb.bridge_mu[m] : 1.0
            H += drive*(sb.out_re[c,m]*s + sb.out_im[c,m]*ω)/(s^2+2sb.sigma[m]*s+ω^2)
        end
        H
    end
end

struct VelocityLaw
    v_min::Float64
    v_max::Float64
    gamma::Float64
    function VelocityLaw(lo,hi,g)
        require(positive(lo) && isfinite(hi) && hi>lo && positive(g), "invalid hammer speed law")
        new(lo,hi,g)
    end
end
hammer_speed(law::VelocityLaw,v::Real) = !positive(v) ? 0.0 :
    law.v_min*(law.v_max/law.v_min)^((min(v,127)/127)^law.gamma)

"""The longitudinal (phantom) modes of one key (T-060): resonators at `freq_hz` with decay
`sigma`, output gain `gain` and parity `parity` (`PHANTOM_EVEN` or `PHANTOM_ODD`), driven
quadratically by the key's transverse string motion. At most `MAX_PHANTOM_MODES` modes."""
struct KeyPhantom
    freq_hz::Vector{Float64}
    sigma::Vector{Float64}
    gain::Vector{Float64}
    parity::Vector{Int}
    function KeyPhantom(f, σ, g, par)
        require(length(f) == length(σ) == length(g) == length(par),
            "phantom mode tables must have equal lengths")
        require(length(f) <= MAX_PHANTOM_MODES,
            "at most $MAX_PHANTOM_MODES phantom modes per key, got $(length(f))")
        require(all(positive, f), "phantom freq_hz must be finite and > 0")
        require(all(positive, σ), "phantom sigma must be finite and > 0")
        require(all(nonnegative, g), "phantom gain must be finite and >= 0")
        require(all(p -> p == PHANTOM_EVEN || p == PHANTOM_ODD, par),
            "phantom parity must be PHANTOM_EVEN or PHANTOM_ODD")
        new(collect(Float64, f), collect(Float64, σ), collect(Float64, g), collect(Int, par))
    end
end

"""A piano's phantom configuration (T-060): the transverse partials below `max_partial_hz`
feed the longitudinal resonators; the even-parity drive is DC-blocked at `dc_block_hz`.
`keys` maps MIDI note to its [`KeyPhantom`](@ref)."""
struct PhantomConfig
    max_partial_hz::Float64
    dc_block_hz::Float64
    keys::Dict{Int,KeyPhantom}
    function PhantomConfig(maxp, dcb, dict)
        require(positive(maxp), "phantom max_partial_hz must be finite and > 0")
        require(isfinite(dcb) && 0 < dcb <= MAX_PHANTOM_DC_BLOCK_HZ,
            "phantom dc_block_hz must be finite and in (0, $MAX_PHANTOM_DC_BLOCK_HZ]")
        require(all(k -> k isa Integer && 21 <= k <= 108, keys(dict)),
            "phantom keys must be MIDI notes 21..108")
        new(maxp, dcb, dict)
    end
end

struct PhysicalPianoModel
    keys::Vector{KeyPhysical}
    soundboard::SoundboardModal
    velocity_law::VelocityLaw
    half_pedal_start::Float64
    half_pedal_end::Float64
    phantom::Union{Nothing,PhantomConfig}
    strings::Symbol
    function PhysicalPianoModel(keys,sb,law,lo,hi,phantom,strings::Symbol=:coupled)
        require(allunique(k.midi for k in keys) && 0<=lo<=1 && 0<=hi<=1, "duplicate key or invalid pedal limits")
        require(strings === :coupled || strings === :uncoupled, "strings must be :coupled or :uncoupled")
        require(strings === :coupled || (sb.n_coupled == 0 && all(iszero, sb.bridge_mu)),
            "uncoupled strings need a board with no bridge-coupled mode")
        new(keys,sb,law,lo,hi,phantom,strings)
    end
end
PhysicalPianoModel(keys,sb,law,lo,hi) = PhysicalPianoModel(keys,sb,law,lo,hi,nothing)
PhysicalPianoModel(keys,sb,law;half_pedal_start=0.35,half_pedal_end=0.65,phantom=nothing,strings=:coupled) =
    PhysicalPianoModel(keys,sb,law,half_pedal_start,half_pedal_end,phantom,strings)

function una_corda_weights(n::Int,soft::Real)
    require(1<=n<=3,"invalid string count")
    w = ones(n)
    n>1 && (w[end] -= travel(soft))
    w
end

"""Monotone residual F - K(δ-AF)^p(1+α(v-BF)), restricted to compressive contact."""
function solve_hammer_force(δ::Real,v::Real,A::Real,B::Real,K::Real,p::Real,α::Real;tol=1e-12,max_iter=30)
    require(nonnegative(A) && nonnegative(B) && positive(K) && isfinite(p) && p>1 &&
        nonnegative(α) && isfinite(δ) && isfinite(v), "invalid hammer force inputs")
    r = 1+α*v
    (δ<=0 || (α>0 && r<=0)) && return (0.0,0,true)
    lo = 0.0
    hi = min(A>0 ? δ/A : Inf, (α>0 && B>0) ? r/(α*B) : Inf)
    F = isfinite(hi) ? min(K*δ^p*r, hi/2) : K*δ^p*r
    for i in 1:max_iter
        x = max(0.0,δ-A*F)
        y = max(0.0,r-α*B*F)
        elastic = K*x^p
        residual = F-elastic*y
        (abs(residual)<=tol*max(1.0,F) || (isfinite(hi) && (hi-lo)<=tol*max(1.0,F))) && return (F,i,true)
        residual>0 ? (hi=F) : (lo=F)
        slope = 1+elastic*(α*B+(x>0 ? p*A*y/x : 0))
        candidate = F-residual/slope
        F = lo<candidate<hi ? candidate : lo+(hi-lo)/2
    end
    (F,max_iter,false)
end

# Structure of arrays, contiguous within a key. Above-band modes are absent even
# from the coefficient arrays. ind maps original linear modal indices to the bank.
struct Modes
    θ::Vector{Float64}
    a::Vector{Float64}      # coefficient of old velocity in the free delta
    b::Vector{Float64}      # coefficient of old displacement
    c::Vector{Float64}      # midpoint response to unit force
    u::Vector{Float64}
    p::Vector{Float64}
    delta::Vector{Float64}
end
function Modes(f,fs)
    θ = tanpi.(f./fs)
    Modes(θ,ntuple(_ -> zeros(length(θ)),6)...)
end
@inline function coeff!(m,j,h,σ)
    θ = m.θ[j]
    d = (1+θ^2)*tanh(h*σ)
    invden = inv(1+θ^2+d)
    m.a[j] = -(d+θ^2)*invden
    m.b[j] = -θ*invden
    m.c[j] = h/2*invden
end

mutable struct StringBank
    key::KeyPhysical
    m::Modes
    ind::Vector{Int}
    γ::Vector{Float64}
    base_g::Vector{Float64}
    g::Vector{Float64}
    gdisp::Vector{Float64}
    held::Bool
    caught::Bool
    live::Bool
    contact::Bool
    count::Int
    pos::Float64
    vel::Float64
    force::Float64
    stiffness::Float64
    Gs::Float64
    cross::Float64
    compliance::Float64
    # T-092 (uncoupled strings): the damper weight, the modes of the sympathetic bridge (indices
    # into the bank), the coefficients that bridge advances them with (the plain ones for every
    # other mode) and the passivity-capped coupling of its modes (zero elsewhere).
    w::Float64
    sidx::Vector{Int}
    ea::Vector{Float64}
    eb::Vector{Float64}
    ec::Vector{Float64}
    alpha::Vector{Float64}
    qfree::Vector{Float64}
end
function StringBank(k,fs)
    ind = findall(<(0.49fs),vec(k.freq_hz))
    m = Modes(k.freq_hz[ind],fs)
    γ = k.bridge_gamma[ind].*sqrt.(1 .+ m.θ.^2)
    H = k.hammer
    g = map(ind) do i
        s,q,n = Tuple(CartesianIndices(k.freq_hz)[i])
        sinpi(n*H.strike_pos)*sinc(n*H.width_ratio)*(q==1 ? cos(H.pol_angle) : sin(H.pol_angle))/sqrt(k.modal_mass_kg)
    end
    sidx = findall(eachindex(ind)) do j
        s,q,n = Tuple(CartesianIndices(k.freq_hz)[ind[j]])
        s == 1 && q == 1 && n <= SYMPATHETIC_PARTIALS && k.freq_hz[ind[j]] < SYMPATHETIC_FMAX_HZ &&
            k.bridge_gamma[ind[j]] > 0
    end
    StringBank(k,m,ind,γ,g,zero(g),zero(g),false,false,false,false,0,0,0,0,H.felt_k,0,0,0,
        1.0,sidx,zero(g),zero(g),zero(g),zero(g),zero(g))
end

struct BoardBank
    m::Modes
    feedback::Vector{Float64}
    drive::Vector{Float64}  # c * compensated drive
    re1::Vector{Float64}
    re2::Vector{Float64}
    im1::Vector{Float64}
    im2::Vector{Float64}
    Y::Float64
    nc::Int
end
function BoardBank(sb,fs)
    i = findall(<(0.49fs),sb.freq_hz)
    m = Modes(sb.freq_hz[i],fs)
    nc = count(<=(sb.n_coupled),i)
    μ = sb.bridge_mu[i].*sqrt.(1 .+ m.θ.^2)
    drive = similar(μ)
    re1,re2,im1,im2 = sb.out_re[1,i],sb.out_re[2,i],sb.out_im[1,i],sb.out_im[2,i]
    for j in eachindex(i)
        coeff!(m,j,1/fs,sb.sigma[i[j]])
        if μ[j]>0
            drive[j] = m.c[j]*μ[j]
            # Compensate output radiation for coupled modes' passive sqrt(1+θ²) drive without altering passivity.
            s_out = sqrt(1+m.θ[j]^2)
            re1[j] *= s_out; re2[j] *= s_out; im1[j] *= s_out; im2[j] *= s_out
        else
            drive[j] = m.c[j]*(1+m.θ[j]^2)
        end
    end
    BoardBank(m,μ,drive,re1,re2,im1,im2,sb.y0+sum(drive.*μ),nc)
end

# The per-key longitudinal phantom bank (T-060): the kept resonators' coefficients, the
# compact slope table into the key's string bank (mode index, 12-slot, weight) and a
# preallocated 12-slot accumulator plus the DC blocker's mean, so step_sample! never allocates.
mutable struct PhantomBank
    n_modes::Int
    theta::Vector{Float64}
    a::Vector{Float64}
    b::Vector{Float64}
    drive::Vector{Float64}
    gain::Vector{Float64}
    parity::Vector{Int}
    u::Vector{Float64}
    p::Vector{Float64}
    slope_idx::Vector{Int}
    slope_slot::Vector{Int}
    slope_w::Vector{Float64}
    sums::Vector{Float64}
    dc_mean::Float64
    alpha_dc::Float64
end
PhantomBank() = PhantomBank(0, Float64[], Float64[], Float64[], Float64[], Float64[], Int[],
    Float64[], Float64[], Int[], Int[], Float64[], zeros(12), 0.0, 0.0)

function PhantomBank(kp::KeyPhantom, key::KeyPhysical, bank::StringBank, fs::Real,
        alpha_dc::Real, f_nl::Real)
    h = 1/fs
    keep = findall(<(0.49fs), kp.freq_hz)
    n = length(keep)
    theta = tanpi.(kp.freq_hz[keep] ./ fs)
    a = Vector{Float64}(undef, n)
    b = Vector{Float64}(undef, n)
    drive = Vector{Float64}(undef, n)
    for j in 1:n
        d = (1+theta[j]^2)*tanh(h*kp.sigma[keep[j]])
        invden = inv(1+theta[j]^2+d)
        a[j] = -(d+theta[j]^2)*invden
        b[j] = -theta[j]*invden
        drive[j] = h/2*invden*(1+theta[j]^2)
    end
    slope_idx = Int[]
    slope_slot = Int[]
    slope_w = Float64[]
    for j in eachindex(bank.ind)
        i = bank.ind[j]
        f = key.freq_hz[i]
        f < f_nl || continue
        s, q, p = Tuple(CartesianIndices(key.freq_hz)[i])
        push!(slope_idx, j)
        push!(slope_slot, (s-1)*4 + (q-1)*2 + (p & 1) + 1)
        push!(slope_w, p*key.freq_hz[s,q,1]/f)
    end
    PhantomBank(n, theta, a, b, drive, collect(Float64, kp.gain[keep]), collect(Int, kp.parity[keep]),
        zeros(n), zeros(n), slope_idx, slope_slot, slope_w, zeros(12), 0.0, alpha_dc)
end

mutable struct PhysicalState
    model::PhysicalPianoModel
    h::Float64
    max_contact_samples::Int
    banks::Vector{StringBank}
    key_index::Dict{Int,Int}
    active::Vector{Int}
    contacts::Vector{Int}
    board::BoardBank
    sustain::Float64
    soft::Float64
    sostenuto::Bool
    bridge_force::Float64
    phantom_amount::Float64
    phantoms::Vector{PhantomBank}
    phantom_keys::Vector{Int}
    sympathetic_amount::Float64
    n_undamped::Int
end

function refresh!(st)
    empty!(st.active)
    lo,hi = minmax(st.model.half_pedal_start,st.model.half_pedal_end)
    rest = hi==lo ? Float64(st.sustain<hi) : clamp((hi-st.sustain)/(hi-lo),0,1)
    uncoupled = st.model.strings === :uncoupled
    y0 = st.model.soundboard.y0
    st.n_undamped = 0
    for (k,b) in enumerate(st.banks)
        w = b.held || b.caught || !b.key.has_damper ? 0.0 : rest
        b.w = w
        w<1 && (st.n_undamped += 1)
        if b.live || w<1
            push!(st.active,k)
            for (j,i) in enumerate(b.ind)
                σ = b.key.sigma_int[i]+w*(b.key.sigma_damped[i]-b.key.sigma_int[i])
                coeff!(b.m,j,st.h,σ)
            end
            b.Gs = sum(b.m.c .* b.γ.^2)
            b.cross = sum(b.m.c .* b.γ .* b.g)
            b.compliance = sum(b.m.c .* b.g.^2)
            uncoupled && sympathetic_coefficients!(b,st.h,y0,st.sympathetic_amount)
        end
    end
end

# The self-term-subtracted coefficients of key `b`'s sympathetic modes (T-092). The coupling is
# capped so that 0.9 of the mode's own damping covers the bridge's self term, which the damping
# then gives back (d_eff = d - h/2 Y0 α̃² >= 0.1 d); that keeps the discrete update passive.
function sympathetic_coefficients!(b,h,y0,amount)
    m = b.m
    @inbounds for j in eachindex(m.a)
        b.ea[j],b.eb[j],b.ec[j],b.alpha[j] = m.a[j],m.b[j],m.c[j],0.0
    end
    hy = h * y0
    (amount > 0 && hy > 0) || return
    @inbounds for j in b.sidx
        i = b.ind[j]
        σ = b.key.sigma_int[i]+b.w*(b.key.sigma_damped[i]-b.key.sigma_int[i])
        σ > 0 || continue
        z = tanh(h*σ)
        θ = m.θ[j]
        cap = sqrt(0.9*2z/hy)
        α = min(b.key.bridge_gamma[i]*sqrt(amount), cap)
        αt = α*sqrt(1+θ^2)
        deff = max(0.0, (1+θ^2)*z-hy/2*αt^2)
        (isfinite(αt) && isfinite(deff)) || continue
        invden = inv(1+θ^2+deff)
        b.ea[j],b.eb[j],b.ec[j] = -(deff+θ^2)*invden,-θ*invden,h/2*invden
        b.alpha[j] = αt
    end
end
function PhysicalState(model::PhysicalPianoModel,fs::Real)
    require(positive(fs),"invalid sample rate")
    banks = [StringBank(k,fs) for k in model.keys]
    key_index = Dict(k.midi=>i for (i,k) in enumerate(model.keys))
    phantoms = [PhantomBank() for _ in banks]
    phantom_keys = Int[]
    if model.phantom !== nothing
        ph = model.phantom
        alpha_dc = 1 - exp(-2pi*ph.dc_block_hz/fs)
        f_nl = min(ph.max_partial_hz, 0.24fs)
        for (i,k) in enumerate(model.keys)
            kp = get(ph.keys, k.midi, nothing)
            kp === nothing && continue
            pb = PhantomBank(kp, k, banks[i], fs, alpha_dc, f_nl)
            phantoms[i] = pb
            pb.n_modes > 0 && push!(phantom_keys, i)
        end
    end
    st = PhysicalState(model,1/fs,ceil(Int,0.025fs),banks,key_index,
        Int[],Int[],BoardBank(model.soundboard,fs),0,0,false,0,1.0,phantoms,phantom_keys,1.0,0)
    refresh!(st)
    st
end

"""Steps key `k`'s longitudinal phantom resonators one sample on the freshly advanced string
state, returning their radiated force (before the phantom amount's scaling)."""
@inline function step_phantom!(st::PhysicalState, k::Int)
    b = st.banks[k]
    pb = st.phantoms[k]
    sums = pb.sums
    fill!(sums, 0.0)
    @inbounds if b.live
        for j in eachindex(pb.slope_idx)
            sums[pb.slope_slot[j]] += pb.slope_w[j]*b.m.u[pb.slope_idx[j]]
        end
    end
    e = o = 0.0
    @inbounds for sq in 1:6
        se, so = sums[2sq-1], sums[2sq]
        e += se*se + so*so
        o += se*so
    end
    o *= 2
    @inbounds begin
        pb.dc_mean += pb.alpha_dc*(e - pb.dc_mean)
        e -= pb.dc_mean
    end
    F = 0.0
    @inbounds for r in 1:pb.n_modes
        drv = pb.parity[r] == PHANTOM_EVEN ? e : o
        dw = pb.a[r]*pb.p[r] + pb.b[r]*pb.u[r] + pb.drive[r]*drv
        w = pb.p[r] + dw
        du = pb.theta[r]*w
        F += pb.gain[r]*(pb.u[r] + du)
        pb.p[r] += 2dw
        pb.u[r] += 2du
    end
    F
end

"""Sets the phantom (longitudinal mode) amount, `NaN` as 0 clamped to `0..2`. At 0 the phantom
resonator states and DC means are zeroed, so toggling 1 → 0 → 1 never emits stale state."""
function set_phantom_amount!(st::PhysicalState, amount::Real)
    st.phantom_amount = isnan(amount) ? 0.0 : clamp(Float64(amount), 0.0, 2.0)
    if st.phantom_amount == 0.0
        for pb in st.phantoms
            fill!(pb.u, 0.0)
            fill!(pb.p, 0.0)
            pb.dc_mean = 0.0
        end
    end
    st
end

"""Sets the sympathetic amount of an uncoupled piano (T-092), `NaN` as 0 clamped to `0..2`: the
strength of the bridge through which undamped keys excite each other."""
function set_sympathetic_amount!(st::PhysicalState, amount::Real)
    st.sympathetic_amount = isnan(amount) ? 0.0 : clamp(Float64(amount), 0.0, 2.0)
    refresh!(st)
    st
end

function apply_event!(st::PhysicalState,e::PhysicalEvent)
    if e.kind in (PHYS_ON,PHYS_OFF)
        k = get(st.key_index,e.key,0)
        k==0 && return
        b = st.banks[k]
        if e.kind==PHYS_ON
            v = hammer_speed(st.model.velocity_law,e.value)
            v==0 && return
            w = una_corda_weights(b.key.n_strings,st.soft)
            total = sum(w)
            b.pos = 0.0
            for (j,i) in enumerate(b.ind)
                s = mod1(i,b.key.n_strings)
                b.g[j] = b.base_g[j]*w[s]/total
                b.gdisp[j] = b.g[j]*st.h/(2b.m.θ[j])
                b.pos += b.gdisp[j]*b.m.u[j]
            end
            H = b.key.hammer
            b.stiffness = H.felt_k*total/b.key.n_strings*(1-st.soft*(1-H.uc_felt_scale))
            b.contact || push!(st.contacts,k)
            b.live = b.held = b.contact = true
            b.vel,b.force,b.count = v,0,0
        else
            b.held = false
        end
    elseif e.kind==PHYS_SOFT
        st.soft = travel(e.value)
        return
    elseif e.kind==PHYS_SUSTAIN
        st.sustain = travel(e.value)
    elseif e.kind==PHYS_SOSTENUTO
        down = isfinite(e.value) && e.value>=0.5
        down==st.sostenuto && return
        for b in st.banks
            b.caught = down && b.held
        end
        st.sostenuto = down
    end
    refresh!(st)
    nothing
end

@inline function free_force!(b)
    m = b.m
    F = 0.0
    @inbounds @simd for j in eachindex(m.p)
        dp = m.a[j]*m.p[j]+m.b[j]*m.u[j]
        m.delta[j] = dp
        F += b.γ[j]*(m.p[j]+dp)
    end
    F
end
function contact_force(b,h,vbridge,YoverD)
    v = y = 0.0
    m = b.m
    @inbounds @simd for j in eachindex(m.p)
        v += b.g[j]*(m.p[j]+m.delta[j])
        y += b.gdisp[j]*m.u[j]
    end
    v -= b.cross*vbridge
    dv = b.vel-v
    δ = b.pos-y+h/2*dv
    B = h/(2b.key.hammer.mass_kg)+max(0.0,b.compliance-YoverD*b.cross^2)
    first(solve_hammer_force(δ,dv,h/2*B,B,b.stiffness,b.key.hammer.felt_p,b.key.hammer.felt_alpha))
end
@inline function advance_strings!(b,vbridge)
    m = b.m
    @inbounds @simd for j in eachindex(m.p)
        dp = m.delta[j]+m.c[j]*(b.g[j]*b.force-b.γ[j]*vbridge)
        m.u[j] += 2m.θ[j]*(m.p[j]+dp)
        m.p[j] += 2dp
    end
    # A formerly silent undamped key now carries state even if the pedal lifts.
    b.live |= vbridge!=0 && b.Gs>0
end
@inline function advance_board!(b,F,direct)
    m = b.m
    l,r = direct[1]*F,direct[2]*F
    @inbounds @simd for j in eachindex(m.p)
        dw = m.a[j]*m.p[j]+m.b[j]*m.u[j]+b.drive[j]*F
        w = m.p[j]+dw
        du = m.θ[j]*w
        u = m.u[j]+du
        l += b.re1[j]*w+b.im1[j]*u
        r += b.re2[j]*w+b.im2[j]*u
        m.p[j] += 2dw
        m.u[j] += 2du
    end
    l,r
end
# T-060: the coupled modes (1:nc) still receive the transverse force only, so the passive
# mechanical energy is unchanged; the feed-forward modes and the direct gain radiate the
# transverse plus the longitudinal (phantom) force. F_long == 0 keeps the original path.
@inline function advance_board!(b,F_trans,F_long,direct)
    F_long == 0.0 && return advance_board!(b,F_trans,direct)
    m = b.m
    Frad = F_trans + F_long
    l,r = direct[1]*Frad,direct[2]*Frad
    @inbounds @simd for j in 1:b.nc
        dw = m.a[j]*m.p[j]+m.b[j]*m.u[j]+b.drive[j]*F_trans
        w = m.p[j]+dw
        du = m.θ[j]*w
        u = m.u[j]+du
        l += b.re1[j]*w+b.im1[j]*u
        r += b.re2[j]*w+b.im2[j]*u
        m.p[j] += 2dw
        m.u[j] += 2du
    end
    @inbounds @simd for j in (b.nc+1):length(m.p)
        dw = m.a[j]*m.p[j]+m.b[j]*m.u[j]+b.drive[j]*Frad
        w = m.p[j]+dw
        du = m.θ[j]*w
        u = m.u[j]+du
        l += b.re1[j]*w+b.im1[j]*u
        r += b.re2[j]*w+b.im2[j]*u
        m.p[j] += 2dw
        m.u[j] += 2du
    end
    l,r
end
step_sample!(st::PhysicalState) =
    st.model.strings === :uncoupled ? step_uncoupled!(st) : step_coupled!(st)

# For v11 golden vectors, prescribed[k, count+1] replaces the nonlinear contact.
function step_coupled!(st::PhysicalState, prescribed=nothing)
    board = st.board
    m = board.m
    vfree = Ffree = G = 0.0
    @inbounds @simd for j in 1:board.nc
        vfree += board.feedback[j]*(m.p[j]+(m.a[j]*m.p[j]+m.b[j]*m.u[j]))
    end
    @inbounds for k in st.active
        b = st.banks[k]
        Ffree += free_force!(b)
        G += b.Gs
    end
    D = 1+G*board.Y
    extra = 0.0
    @inbounds for k in st.contacts
        b = st.banks[k]
        prescribed === nothing || (b.force = prescribed[k,b.count+1])
        extra += b.cross*b.force
    end
    @inbounds for sweep in 1:(prescribed !== nothing ? 0 : length(st.contacts)<=1 ? 1 : 3)
        change = 0.0
        for k in st.contacts
            b = st.banks[k]
            extra -= b.cross*b.force
            v = (vfree+board.Y*(Ffree+extra))/D
            F = contact_force(b,st.h,v,board.Y/D)
            change = max(change,abs(F-b.force))
            b.force = F
            extra += b.cross*F
        end
        change<1e-12 && break
    end
    F = (Ffree-G*vfree+extra)/D
    st.bridge_force = F
    v = vfree+board.Y*F
    @inbounds for k in st.active
        advance_strings!(st.banks[k],v)
    end
    finish_sample!(st,F,prescribed)
end

# The end of every sample: the hammers' motion, the phantoms, and the feed-forward board.
function finish_sample!(st::PhysicalState,F,prescribed=nothing)
    board = st.board
    @inbounds for i in length(st.contacts):-1:1
        b = st.banks[st.contacts[i]]
        dv = -st.h*b.force/b.key.hammer.mass_kg
        b.pos += st.h*(b.vel+dv/2)
        b.vel += dv
        b.count += 1
        finished = prescribed === nothing ?
            ((b.force==0 && b.vel<0 && b.pos < -0.002) || b.count>=st.max_contact_samples) :
            b.count >= size(prescribed,2)
        if finished
            b.contact = false
            b.force = 0.0
            deleteat!(st.contacts,i)
        end
    end
    F_long = 0.0
    if st.phantom_amount > 0 && !isempty(st.phantom_keys)
        @inbounds for k in st.phantom_keys
            F_long += step_phantom!(st,k)
        end
        F_long *= st.phantom_amount
    end
    advance_board!(board,F,F_long,st.model.soundboard.direct_gain)
end

# Uncoupled strings (T-092): every key advances on its own with no bridge velocity, and each
# hammer contact is a scalar solve with the compliance h/(2 m_H) + Σ c g². Only the sympathetic
# bridge couples the strings, and only the q = 1 modes of undamped keys (`sympathetic_coefficients!`).
function step_uncoupled!(st::PhysicalState)
    h = st.h
    y0 = st.model.soundboard.y0
    on = false
    if st.sympathetic_amount > 0 && y0 > 0 && st.n_undamped >= 2
        @inbounds for k in st.active
            b = st.banks[k]
            b.w < 1 && b.live && (on = true; break)
        end
    end
    num = den = 0.0
    @inbounds for k in st.active
        b = st.banks[k]
        m = b.m
        eff = on && b.w < 1
        ca,cb,cc = eff ? (b.ea,b.eb,b.ec) : (m.a,m.b,m.c)
        @simd for j in eachindex(m.p)
            m.delta[j] = ca[j]*m.p[j]+cb[j]*m.u[j]
        end
        if b.contact
            H = b.key.hammer
            v = y = comp = 0.0
            @simd for j in eachindex(m.p)
                v += b.g[j]*(m.p[j]+m.delta[j])
                y += b.gdisp[j]*m.u[j]
                comp += cc[j]*b.g[j]^2
            end
            dv = b.vel-v
            δ = b.pos-y+h/2*dv
            B = h/(2H.mass_kg)+comp
            b.force = first(solve_hammer_force(δ,dv,h/2*B,B,b.stiffness,H.felt_p,H.felt_alpha))
        end
        if b.force != 0
            @simd for j in eachindex(m.p)
                m.delta[j] += cc[j]*b.g[j]*b.force
            end
        end
        if eff
            for j in b.sidx
                num += b.alpha[j]*(m.p[j]+m.delta[j])
                den += cc[j]*b.alpha[j]^2
            end
        end
    end
    vb = on ? y0/(1+y0*den)*num : 0.0
    F = 0.0
    @inbounds for k in st.active
        b = st.banks[k]
        m = b.m
        if on && b.w < 1 && vb != 0 && !isempty(b.sidx)
            for j in b.sidx
                m.delta[j] -= b.ec[j]*b.alpha[j]*vb
            end
            b.live = true
        end
        @simd for j in eachindex(m.p)
            w = m.p[j]+m.delta[j]
            F += b.γ[j]*w
            m.u[j] += 2m.θ[j]*w
            m.p[j] += 2m.delta[j]
        end
    end
    st.bridge_force = F
    finish_sample!(st,F)
end

energy(m,j) = (m.u[j]^2+m.p[j]^2)/2
function mechanical_energy(st::PhysicalState)
    E = 0.0
    for b in st.banks, j in eachindex(b.m.p)
        E += energy(b.m,j)
    end
    for j in 1:st.board.nc
        st.board.feedback[j] > 0 && (E += energy(st.board.m, j))
    end
    E
end
function string_energies(st::PhysicalState,midi::Int)
    b = st.banks[st.key_index[midi]]
    E = zeros(b.key.n_strings)
    for (j,i) in enumerate(b.ind)
        E[mod1(i,length(E))] += energy(b.m,j)
    end
    E
end
function hammer_state(st::PhysicalState,midi::Int)
    b = st.banks[st.key_index[midi]]
    (; in_contact=b.contact,pos=b.pos,vel=b.vel,last_force=b.force,contact_samples=b.count)
end
function set_mode_state!(st::PhysicalState,midi::Int,s::Int,q::Int,p::Int,u::Real,pvel::Real)
    b = st.banks[st.key_index[midi]]
    idx = LinearIndices(b.key.freq_hz)[s,q,p]
    j = searchsortedfirst(b.ind,idx)
    if j<=length(b.ind) && b.ind[j]==idx
        b.m.u[j],b.m.p[j] = u,pvel
        b.live = true
        refresh!(st)
    end
    nothing
end
function simulate_physical(model::PhysicalPianoModel,events::AbstractVector{PhysicalEvent},nsamples::Int,fs::Real;
        record_energy=false,record_bridge=false,record_hammer=false)
    require(all(e -> e.sample >= 1, events), "event sample indices must be >= 1 (1-based)")
    st = PhysicalState(model,fs)
    schedule = sort(events;by=e->e.sample)
    audio = zeros(nsamples,2)
    energy = zeros(record_energy ? nsamples : 0)
    bridge_force = zeros(record_bridge ? nsamples : 0)
    hammer_force = Dict{Int,Vector{Float64}}()
    record_hammer && foreach(k->hammer_force[k.midi]=zeros(nsamples),model.keys)
    i = 1
    for t in 1:nsamples
        while i<=length(schedule) && schedule[i].sample<=t
            schedule[i].sample==t && apply_event!(st,schedule[i])
            i+=1
        end
        audio[t,1],audio[t,2] = step_sample!(st)
        record_energy && (energy[t]=mechanical_energy(st))
        record_bridge && (bridge_force[t]=st.bridge_force)
        if record_hammer
            for b in st.banks
                hammer_force[b.key.midi][t]=b.force
            end
        end
    end
    (;audio,energy,bridge_force,hammer_force)
end
render_physical(m,e,n,fs) = simulate_physical(m,e,n,fs).audio

"""
    hammer_pulses(model, velocities, samples, fs) -> Array{Float32,3}

Hammer force (N) of each key of `model` for the first `samples` samples of a lone note-on at
sample 1 from rest, one per MIDI velocity; shape `(length(model.keys), length(velocities), samples)`
(T-091). Each key is simulated alone: the other strings are at rest and do not act on the hammer.
"""
function hammer_pulses(model::PhysicalPianoModel,velocities::AbstractVector{<:Real},samples::Integer,fs::Real)
    out = zeros(Float32,length(model.keys),length(velocities),samples)
    for (i,k) in enumerate(model.keys), (j,v) in enumerate(velocities)
        m = PhysicalPianoModel([k],model.soundboard,model.velocity_law,model.half_pedal_start,
            model.half_pedal_end,model.phantom,model.strings)
        f = simulate_physical(m,[PhysicalEvent(1,PHYS_ON,k.midi,Float64(v))],samples,fs;
            record_hammer=true).hammer_force[k.midi]
        out[i,j,:] .= Float32.(f)
    end
    out
end

with_hammer(k,h) = KeyPhysical(k.midi,k.n_strings,k.has_damper,k.modal_mass_kg,k.n_partials,
    k.freq_hz,k.sigma_int,k.sigma_damped,k.bridge_gamma,h)

"""Peak Hann-windowed stereo onset amplitude in each partial's local FFT bins."""
function onset_levels(audio,fs,freq)
    N = size(audio,1)
    w = 0.5 .- 0.5cospi.(2 .* (0:N-1)./max(1,N-1))
    spectrum = sum(abs2,rfft(audio.*w,1);dims=2)
    width = max(1,min(3,floor(Int,first(freq)*N/fs/3)))
    map(freq) do f
        bin = round(Int,f*N/fs)+1
        bin>length(spectrum) && return NaN
        10log10(max(maximum(@view spectrum[max(1,bin-width):min(end,bin+width)]),1e-40)) -
            20log10(sum(w)/sqrt(2))
    end
end

function fit_hammer_params(k::KeyPhysical,sb::SoundboardModal,law::VelocityLaw,vels::AbstractVector{<:Real},
        target::AbstractMatrix{<:Real},fs::Real;n_samples=round(Int,0.12fs),max_evals=200,fit_alpha=false,windowed=false)
    H = k.hammer
    V,P = size(target)
    require(V==length(vels) && 0<P<=k.n_partials && n_samples>=3 && max_evals>0 && any(isfinite,target),
        "invalid onset target")
    # Parameterize stiffness as force at 1 mm, reducing its correlation with exponent.
    x0 = [log10(H.felt_k)-3H.felt_p,H.felt_p,H.strike_pos,(H.width_ratio/0.02)^2]
    steps = [0.35,0.25,0.005,0.6]
    if fit_alpha
        push!(x0,H.felt_alpha); push!(steps,0.05)
    end
    # Keep the residual vector. Interpolating it from one-sided trial renders
    # gives a much better conditioned local step than fitting the scalar RMS.
    # For exact-frequency tone measurements the DFT basis is shared by all trials.
    freq = k.freq_hz[1,1,1:P]
    basis = windowed ? nothing : [cispi(-2f*t/fs)/n_samples for f in freq, t in 0:n_samples-1]
    used = [findall(j->isfinite(target[i,j]) && freq[j]<0.49fs,1:P) for i in 1:V]
    partials = reduce(vcat,used)
    require(!isempty(partials),"no audible measured partials")
    function parameters(x)
        force,p,β,width = x
        α = fit_alpha ? x[5] : H.felt_alpha
        (1<p<12 && 0<β<0.5 && 0<=width<2500 && -16<force<16 && 0<=α<50) || return nothing
        HammerParams(H.mass_kg,10^(force+3p),p,α,β,0.02sqrt(width),H.pol_angle,H.uc_felt_scale)
    end
    calls = 0
    function residual(x)
        calls += 1
        h = parameters(x)
        isnothing(h) && return fill(Inf,length(partials))
        model = PhysicalPianoModel([with_hammer(k,h)],sb,law)
        r = Float64[]
        for (i,v) in enumerate(vels)
            isempty(used[i]) && continue
            y = render_physical(model,[PhysicalEvent(1,PHYS_ON,k.midi,v)],n_samples,fs)
            levels = if windowed
                onset_levels(y,fs,freq)
            else
                coeff = basis*y
                [10log10(max(2*(abs2(coeff[j,1])+abs2(coeff[j,2])),1e-60)) for j in 1:P]
            end
            diff = levels[used[i]] .- target[i,used[i]]
            append!(r,diff)
        end
        r
    end
    function centered(raw,limit)
        r = Float64[]
        at = 1
        for js in used
            n = searchsortedlast(js,limit)
            if n>0
                values = view(raw,at:at+n-1)
                append!(r,values .- sum(values)/n)
            end
            at += length(js)
        end
        r
    end
    x = copy(x0)
    raw = residual(x)
    best_x = copy(x)
    best = sum(abs2,centered(raw,P))
    # Probe both sides of the nearest comb null before local refinement.
    # Moving beta through a null can temporarily increase the dB objective.
    seeds = [(best,copy(x),raw)]
    for shift in (0.0,0.06,-0.06,0.18,-0.18,0.4,-0.3), hardness in (0.0,-0.5,0.5,-1.0,1.0)
        calls >= max_evals÷5 && break
        trial = copy(x0)
        trial[1] += hardness
        trial[3] *= 1+shift
        proposal = residual(trial)
        push!(seeds,(sum(abs2,centered(proposal,P)),trial,proposal))
    end
    sort!(seeds;by=first)
    best,best_x,_ = first(seeds)
    for (restart,budget) in enumerate((max_evals÷2,max_evals))
        _,x,raw = seeds[1]
        if restart==2
            # Cross the strongest nearby notch from the first optimum. Use the
            # alternative coarse seed if the reflected position is inadmissible.
            x = copy(best_x)
            n = max(2,round(Int,1/x[3]))
            x[3] = P>=n ? 2/n-x[3] : x[3]
            x[4] = max(x[4],0.5)
            if calls<budget
                raw = residual(x)
                if !all(isfinite,raw) && length(seeds)>1
                    _,x,raw = seeds[2]
                end
            end
        end
        limit = P
        r = centered(raw,limit)
        λ = 0.001
        while calls+length(x)<budget
            J = Matrix{Float64}(undef,length(r),length(x))
            for j in eachindex(x)
                probe = copy(x)
                probe[j] += 0.002steps[j]
                J[:,j] .= (centered(residual(probe),limit).-r)./0.002
            end
            normal = J'*J
            descent = J'*r
            scale = max(maximum(abs,normal),1e-12)
            accepted = false
            while calls<budget && λ<1e10
                d = -(normal+λ*scale*I) \ descent
                d ./= max(1,maximum(abs,d)/2)
                trial = x.+steps.*d
                # One-sided physical bounds. This also allows zero felt width.
                trial[4] = max(0,trial[4])
                fit_alpha && (trial[5]=max(0,trial[5]))
                proposal = residual(trial)
                if all(isfinite,proposal)
                    full = sum(abs2,centered(proposal,P))
                    if full<best
                        best,best_x = full,trial
                    end
                    newr = centered(proposal,limit)
                    if sum(abs2,newr)<sum(abs2,r)
                        x,raw,r = trial,proposal,newr
                        λ = max(1e-12,λ/4)
                        accepted = true
                        break
                    end
                end
                λ *= 8
            end
            (!accepted || sum(abs2,r)<1e-18) && break
        end
    end
    (;hammer=parameters(best_x),rms_db=sqrt(best/length(partials)))
end

end # module
