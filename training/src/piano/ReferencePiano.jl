"""
    ReferencePiano

T-007: the modal reference piano. The fitted curves and per-sample parameters of Piano 12
step 3 expanded to an instrument with 88 keys, rendered offline from an event list; the
target the Rust engine (T-008) must reproduce (decisions H1–H7 on the T-007 page).

**Modes.** Every key has `npart[k]` partials, each with three components on the model file's
"string" axis (H2): `1` prompt (at ``f_n``, rate ``σ_p``), `2` slow (at ``f_n``, ``σ_s``),
`3` the slow partner (at ``f_n + f_b``, ``σ_s``); one polarisation. Each mode is a complex
one-pole in delta form (as `NoteFit.resonate!`, Piano 13) with one state shared by both
output channels.

**Excitation and output.** A note-on adds the real excitation ``E(v)`` of each mode to its
state (nothing else of the key changes, so a struck key that still rings keeps ringing
underneath); channel `c` hears ``\\operatorname{Re}(G_c z)``. ``E`` depends on the
velocity, ``G_c`` (a complex gain per mic, `out_gain`) does not: with one state per mode, the
mic ratio cannot depend on how the mode was struck. The fitted per-mic amplitudes
``A_{L,c}`` of velocity layer ``L`` are factored as ``E_L |G_c|`` in dB (least squares, ``\\sum_c
\\log|G_c| = 0``); the phase of ``G_c`` is the one of the reference layer (v8).

**Hammer contact** (T-042): the strike is spread over the contact time ``T_c`` (`contact`,
per layer and key, linear in velocity between the layers, held outside). The excitation goes
into a **pending** state ``u`` that rings with the mode's own coefficient; at each sample of
contact the mode takes a share of it, so that a single strike's state is
``a\\,p^n\\,C(n/L)`` with ``L = T_c f_s`` and ``C(x) = x - \\sin(2\\pi x)/(2\\pi)``, the running
integral of a Hann pulse: each mode rises to exactly the amplitude and phase an impulse gives,
and after contact the output is the impulse's (T-042 D1, D2). See [`contact_share`](@ref).
``T_c = 0`` is the impulse of format v1.

**Velocity** (H3): ``E`` in dB linear in the MIDI velocity between the layers (`layer_vel`),
held above the loudest, and the quietest layer times ``(v/v_1)^2`` in amplitude below it.

**Dampers**: a released key with a damper, with the pedal up, switches its modes to `damped`:
the fitted damper law of T-039 at the partial's frequency (`expand(...; damped_rate)`), or
the free rate if that is faster; without a law, T-007's placeholder (T60 `DAMPED_T60` s).

Build the tables with [`expand`](@ref), render with [`render_events`](@ref).
"""
module ReferencePiano

using ..KeyboardFit: KeyboardFit, JointConfig, nglobal, nper, joint_index
using ..Attack: BandFilter, xorshift32, noise_value, noise_seed, band_filter, band_active, filter_step!

export SampleFit, PianoTables, Event, expand, render_events, excitation_db, onset_s, joint_theta,
       sample_amplitudes, mode_freq, FreqDeviation, dev_cents, partial_freq, ON, OFF, PEDAL_DOWN, PEDAL_UP, piano_tensors, golden_events,
       DAMPED_T60, FIRST_KEY, NKEYS, piano_manifest, golden_tensors, contact_s, contact_share,
       hann_rise, with_contact, AttackTable, with_attack, attack_db, NoisesTable, with_noises, release_db

const FIRST_KEY = 21
const NKEYS = 88
const NCOMP = 3                              # components of a T-037 joint θ (prompt, slow, partner)
const FAST = 4                               # T-062: the fourth component, "fast", …
const FAST_PARTIALS = 2                      # … on partials 1–2 only
const DAMPED_T60 = 0.3                       # T-007 H5 placeholder (s), without a fitted law
const BELOW_FIRST_DB_PER_VELOCITY = 0.36     # T-050 D1: E(first) + 0.36 (vel − first) below the first layer; the fit on Salamander v1–v3 gives 0.3598 (t050_below_first.toml), rounded; was H3's guessed 40 dB/decade
# T-035 D1 (b), D3: below the first layer also a tilt of s(key) (vel − first) dB per octave of partial
# number about partial 2^c; s linear in the key between the knots, held outside. Fitted on Salamander
# v1–v3 (component fits and audio, t035_tilt.toml), rounded.
const BELOW_FIRST_TILT_KNOTS = [36.0, 48.0, 66.0, 78.0, 90.0]
const BELOW_FIRST_TILT_DB_PER_OCTAVE_PER_VELOCITY = [0.115, 0.323, 0.298, 0.117, 0.0]
const BELOW_FIRST_TILT_PIVOT_OCTAVES = 0.244
const COMPONENTS = ["prompt", "slow", "slow_partner", "fast"]
const FIRST_UNDAMPED = 90                    # F#6: Yamaha C5, no dampers from here up
const DB_FLOOR = -200.0
const REF_ORDER = (8, 12, 16, 4)             # reference layer for phases and beat rates
const NDEV = 8

"""
    SampleFit(key, layer, A, fb)
    SampleFit(key, layer, θ)

One fitted sample: MIDI key, Salamander velocity layer, the complex amplitudes `A[c, s, n]`
of its components at its onset and its beat rates `fb[n]` ([`sample_amplitudes`](@ref) of a
T-037 joint θ with 2 channels).
"""
struct SampleFit
    key::Int
    layer::Int
    A::Array{ComplexF64,3}
    fb::Vector{Float64}
end
SampleFit(key, layer, θ::AbstractVector{<:Real}) = SampleFit(key, layer, sample_amplitudes(θ)...)

npartials(θ, nch = 2) = (length(θ) - nglobal(nch)) ÷ nper(nch)

"Onset of a fitted sample: the earlier channel's `t0` (s from the window start)."
onset_s(θ; nch = 2) = minimum(θ[6+2(c-1)+1] for c in 1:nch) / 1000

"""
    sample_amplitudes(θ; nch = 2, t = onset_s(θ)) -> (A, fb)

Complex amplitudes `A[c, s, n]` of component `s` of partial `n` in channel `c` at time `t` of
the fit's window (the state a note-on at `t` must produce), and the beat rates `fb[n]`.
"""
function sample_amplitudes(θ; nch = 2, t = onset_s(θ))
    m = npartials(θ, nch)
    A = zeros(ComplexF64, nch, NCOMP, m)
    fb = zeros(m)
    for n in 1:m, c in 1:nch
        fn, σp, σs, ap, as, ab, φp, φs, φb, b = KeyboardFit.joint_partial(θ, nch, n, n, c)
        A[c, 1, n] = ap * cis(φp) * exp((-σp + 2π * im * fn) * t)
        A[c, 2, n] = as * cis(φs) * exp((-σs + 2π * im * fn) * t)
        A[c, 3, n] = ab * cis(φb) * exp((-σs + 2π * im * (fn + b)) * t)
        fb[n] = b
    end
    return A, fb
end

# ---------------------------------------------------------------------------------------
# Curves (TOML tables of `curves.toml` and `t038_curves.toml`)

evalseg(segs, k) = (s = only(filter(s -> s["lo"] <= k < s["hi"], segs)); x = (k - 60) / 12;
                    sum(c * x^(p - 1) for (p, c) in enumerate(s["coeffs"])))

"""
    FreqDeviation(keys, cents)

T-109: what one ``B`` per key leaves of the partials' frequencies. `cents[j][n]` is partial `n`'s
distance (cents, + = sharper) from the curves' stiff-string frequency at MIDI key `keys[j]`
(increasing); partials beyond the vector hold its last value. Linear in cents between the keys,
the first key's values below it, 0 above the last one.
"""
struct FreqDeviation
    keys::Vector{Int}
    cents::Vector{Vector{Float64}}
    function FreqDeviation(keys, cents)
        length(keys) == length(cents) && !isempty(keys) && issorted(keys; lt = <=) && !any(isempty, cents) ||
            throw(ArgumentError("a deviation needs increasing keys with one non-empty vector each"))
        return new(keys, cents)
    end
end

"Partial `n`'s deviation (cents) at key `k`; 0 without one."
dev_cents(::Nothing, k, n) = 0.0
function dev_cents(D::FreqDeviation, k, n)
    at(j) = D.cents[j][min(n, end)]
    k > D.keys[end] && return 0.0
    k <= D.keys[1] && return at(1)
    j = findlast(<=(k), D.keys)
    j == length(D.keys) && return at(j)
    w = (k - D.keys[j]) / (D.keys[j+1] - D.keys[j])
    return (1 - w) * at(j) + w * at(j + 1)
end

"""
    Curves(tuning, laws, dev = nothing)

`tuning`: T-006's `curves.toml` (`cents_et`, `log10_B`); `laws`: T-038's `t038_curves.toml`
(`log_alpha_s` … `log_beta_d`, `dev_slow`, `dev_prompt`); `dev`: T-109's frequencies
([`FreqDeviation`](@ref)). Evaluated from the segments (full
precision), not from the rounded `values`.
"""
struct Curves
    tuning::Dict{String,Any}
    laws::Dict{String,Any}
    dev::Union{Nothing,FreqDeviation}
end
Curves(tuning, laws) = Curves(tuning, laws, nothing)

f0_of(C::Curves, k) = 440 * exp2((k - 69) / 12 + evalseg(C.tuning["cents_et"]["segments"], k) / 1200)
B_of(C::Curves, k) = exp10(evalseg(C.tuning["log10_B"]["segments"], k))
"log α_s, log β_s, log α_d, log β_d at key `k`."
loglaws(C::Curves, k) = [evalseg(C.laws[n]["segments"], k) for n in ("log_alpha_s", "log_beta_s", "log_alpha_d", "log_beta_d")]
"Log deviations (slow, prompt) of partial `n` at key `k` (0 above `NDEV`)."
function logdevs(C::Curves, k, n)
    n <= NDEV || return (0.0, 0.0)
    return (evalseg(C.laws["dev_slow"]["segments"][n], k), evalseg(C.laws["dev_prompt"]["segments"][n], k))
end

mode_freq(f0, B, n) = n * f0 * sqrt(1 + B * n * n)
"Frequency of partial `n` at key `k`: the stiff string of the curves, with T-109's deviation if they have one."
function partial_freq(C::Curves, k, n)
    f = mode_freq(f0_of(C, k), B_of(C, k), n)
    d = dev_cents(C.dev, k, n)
    return d == 0 ? f : f * exp2(d / 1200)
end

"Prompt and slow rate of partial `n` at key `k` (1/s)."
function rates(C::Curves, k, n)
    la = loglaws(C, k)
    f = partial_freq(C, k, n)
    ds, dp = logdevs(C, k, n)
    σs = (exp(la[1]) + exp(la[2]) * f^2) * exp(ds)
    return σs + (exp(la[3]) + exp(la[4]) * f^2) * exp(dp), σs
end

# ---------------------------------------------------------------------------------------
# Tables

"""
    AttackTable(keys, bands, step, power_db)

T-063's parametric attack: per velocity layer, sampled key (`keys`, MIDI, increasing), channel,
band (`bands`, centres in Hz, the `Attack` module's filters) and time point (`0, step, 2step,
…` s after the strike) the band noise's power in dB (re unit power): `power_db` [V, K', C, B, T].
Linear in power between the time points, silent from the last one on.
"""
struct AttackTable
    keys::Vector{Int}
    bands::Vector{Float64}
    step::Float64
    power_db::Array{Float64,5}
end

"""
    NoisesTable(bands, release_keys, step, release_power_db, pedal_down_power_db, pedal_up_power_db,
                pedal_breath_excite_db, release_vel_track, release_hold_decay_db_per_s,
                release_max_hold_decay_db, pedal_breath_rise_s)

T-057's mechanical noises: key-release, pedal-down thump, pedal-up thump (band powers in dB re
unit-power noise on the shared filterbank `bands`) plus physical pedal-down string breath
`pedal_breath_excite_db` [K, S, Q, P].
"""
struct NoisesTable
    bands::Vector{Float64}
    release_keys::Vector{Int}
    step::Float64
    release_power_db::Array{Float64,4}        # [Kr, C, B, Tr]
    pedal_down_power_db::Array{Float64,3}     # [C, B, Tpd]
    pedal_up_power_db::Array{Float64,3}       # [C, B, Tpu]
    pedal_breath_excite_db::Array{Float64,4}  # [K, S, Q, P]
    release_vel_track::Float64
    release_hold_decay_db_per_s::Float64
    release_max_hold_decay_db::Float64
    pedal_breath_rise_s::Float64
end

"""
The expanded instrument. Arrays over keys `k = 1 … 88` (MIDI `20 + k`), components
`s = 1 … 3`, partials `n = 1 … pmax`, velocity layers `v`, channels `c`; entries beyond
`npart[k]` are zero.
"""
struct PianoTables
    fs_ref::Float64
    layer_vel::Vector{Float64}          # [V] MIDI velocity of each layer
    layers::Vector{Int}                 # [V] Salamander layer numbers
    npart::Vector{Int}                  # [K]
    has_damper::Vector{Bool}            # [K]
    freq::Array{Float64,3}              # [K, S, P] Hz
    decay::Array{Float64,3}             # [K, S, P] free rate σ (1/s)
    damped::Array{Float64,3}            # [K, S, P] rate with the damper down
    excite_db::Array{Float64,4}         # [V, K, S, P] excitation E in dB
    out_gain::Array{ComplexF64,4}       # [C, K, S, P] G_c
    contact::Matrix{Float64}            # [V, K] hammer contact time T_c (s); 0 = impulse
    attack::Union{Nothing,AttackTable}  # T-063: the knock and ring as band noise; nothing = none
    noises::Union{Nothing,NoisesTable}  # T-057: release & pedal noises; nothing = none
end

PianoTables(fs_ref, layer_vel, layers, npart, has_damper, freq, decay, damped, excite_db, out_gain, contact) =
    PianoTables(fs_ref, layer_vel, layers, npart, has_damper, freq, decay, damped, excite_db, out_gain, contact, nothing, nothing)
PianoTables(fs_ref, layer_vel, layers, npart, has_damper, freq, decay, damped, excite_db, out_gain, contact, attack) =
    PianoTables(fs_ref, layer_vel, layers, npart, has_damper, freq, decay, damped, excite_db, out_gain, contact, attack, nothing)

"The tables `T` with the attack `A` (T-063; `nothing` for none)."
with_attack(T, A::Union{Nothing,AttackTable}) =
    PianoTables(T.fs_ref, T.layer_vel, T.layers, T.npart, T.has_damper, T.freq, T.decay, T.damped,
                T.excite_db, T.out_gain, T.contact, A, T.noises)

"The tables `T` with mechanical noises `N` (T-057; `nothing` for none)."
with_noises(T, N::Union{Nothing,NoisesTable}) =
    PianoTables(T.fs_ref, T.layer_vel, T.layers, T.npart, T.has_damper, T.freq, T.decay, T.damped,
                T.excite_db, T.out_gain, T.contact, T.attack, N)

"The tables `T` with the contact times `contact` [V, K] (s)."
with_contact(T::PianoTables, contact::AbstractMatrix) =
    PianoTables(T.fs_ref, T.layer_vel, T.layers, T.npart, T.has_damper, T.freq, T.decay, T.damped,
                T.excite_db, T.out_gain, Matrix{Float64}(contact), T.attack, T.noises)

nchannels(T::PianoTables) = size(T.out_gain, 1)
"Number of components (strings S of the model file): 3, or 4 with T-062's fast one."
ncomp(T::PianoTables) = size(T.freq, 2)
"Partials of component `s` at key index `i`: `npart`, at most `FAST_PARTIALS` for the fast one."
npart_of(T::PianoTables, i, s) = s == FAST ? min(T.npart[i], FAST_PARTIALS) : T.npart[i]
pmax(T::PianoTables) = size(T.freq, 3)

# per sampled key: layer → (Edb[s, n], fb[n], A[c, s, n])
struct KeyFit
    key::Int
    Edb::Dict{Int,Matrix{Float64}}      # layer → [S, m_L]
    Gdb::Array{Float64,3}               # [C, S, m]
    Gph::Array{Float64,3}               # [C, S, m]
    fb::Vector{Float64}                 # [m]
    m::Int
    resid::Vector{NTuple{2,Float64}}    # factorisation residual (dB) and level below the sample's peak (dB), components above DB_FLOOR + 100
end

db(x) = max(20log10(abs(x)), DB_FLOOR)

function keyfit(samples::Vector{SampleFit}; nch = 2, factor = :partial)
    key = samples[1].key
    amps = Dict(s.layer => (s.A, s.fb) for s in samples)
    m = maximum(size(a[1], 3) for a in values(amps))
    S = size(samples[1].A, 2)
    factor === :partial && return keyfit_partial(key, amps, m, nch, S)
    Edb = Dict(L => [sum(db(A[c, s, n]) for c in 1:nch) / nch for s in 1:S, n in 1:size(A, 3)]
               for (L, (A, _)) in amps)
    Gdb = zeros(nch, S, m); Gph = zeros(nch, S, m); fb = zeros(m)
    resid = NTuple{2,Float64}[]
    peak = Dict(L => maximum(db, A) for (L, (A, _)) in amps)
    for n in 1:m
        Ls = [L for L in keys(amps) if size(amps[L][1], 3) >= n]
        ref = first(L for L in (REF_ORDER..., sort(Ls)...) if L in Ls)
        fb[n] = amps[ref][2][n]
        for s in 1:S, c in 1:nch
            Gdb[c, s, n] = sum(db(amps[L][1][c, s, n]) - Edb[L][s, n] for L in Ls) / length(Ls)
            Gph[c, s, n] = angle(amps[ref][1][c, s, n])
        end
        for L in Ls, s in 1:S, c in 1:nch
            d = db(amps[L][1][c, s, n])
            d > DB_FLOOR + 100 && push!(resid, (d - Edb[L][s, n] - Gdb[c, s, n], d - peak[L]))
        end
    end
    return KeyFit(key, Edb, Gdb, Gph, fb, m, resid)
end

# `factor = :partial`: one excitation per partial and layer, E = the norm of the partial's
# amplitudes over mics and components; G[c, s] = the reference layer's amplitudes / their norm.
# Keeps each layer's balance of components (and their cancellations) as the reference layer has it.
partial_norm(A, n) = sqrt(sum(abs2, view(A, :, :, n)))
partial_excitation(A, S) = [db(partial_norm(A, n)) for s in 1:S, n in 1:size(A, 3)]

function keyfit_partial(key, amps, m, nch, S)
    Edb = Dict(L => partial_excitation(A, S) for (L, (A, _)) in amps)
    Gdb = zeros(nch, S, m); Gph = zeros(nch, S, m); fb = zeros(m)
    resid = NTuple{2,Float64}[]
    peak = Dict(L => maximum(db, A) for (L, (A, _)) in amps)
    for n in 1:m
        Ls = [L for L in keys(amps) if size(amps[L][1], 3) >= n]
        ref = first(L for L in (REF_ORDER..., sort(Ls)...) if L in Ls)
        fb[n] = amps[ref][2][n]
        Ar = amps[ref][1]
        for s in 1:S, c in 1:nch
            g = Ar[c, s, n] / partial_norm(Ar, n)
            Gdb[c, s, n] = db(g); Gph[c, s, n] = angle(g)
        end
        for L in Ls, s in 1:S, c in 1:nch
            d = db(amps[L][1][c, s, n])
            d > DB_FLOOR + 100 && push!(resid, (d - Edb[L][s, n] - Gdb[c, s, n], d - peak[L]))
        end
    end
    return KeyFit(key, Edb, Gdb, Gph, fb, m, resid)
end

"Layer `L`'s excitation at a key, length `m`: partials the layer lacks follow the nearest louder layer, shifted by the mean difference on the top common partials."
function fill_partials(Edb::Dict{Int,Matrix{Float64}}, L, m, layers)
    E = Edb[L]
    size(E, 2) >= m && return E[:, 1:m]
    out = zeros(size(E, 1), m)
    out[:, 1:size(E, 2)] .= E
    louder = [L2 for L2 in sort(collect(keys(Edb))) if L2 > L && size(Edb[L2], 2) > size(E, 2)]
    src = isempty(louder) ? argmax(L2 -> size(Edb[L2], 2), collect(keys(Edb))) : first(louder)
    full = fill_partials(Edb, src, m, layers)
    mc = size(E, 2)
    top = max(1, mc - 4):mc
    for s in axes(E, 1)
        shift = sum(E[s, top] .- full[s, top]) / length(top)
        out[s, mc+1:m] .= full[s, mc+1:m] .+ shift
    end
    return out
end

"""
    expand(samples, curves; layers = [4, 8, 12, 16], layer_vel = [40, 60.5, 92.5, 124], fs_ref = 48000)

The 88-key tables from the fitted samples (H3/H4). At sampled keys: `E` per layer and `G` per
mic by the factorisation above; a missing layer is the reference layer plus the difference
between the two at the nearest key that has both. Between sampled keys: `E` and `|G|` in dB
linear over the key per partial number and component, phases and beat rates from the nearer
key, partial count of the nearer key (partials only the nearer key has keep its values).
Frequencies from the tuning and ``B`` curves, rates from the laws and deviations; partials at
or above `fs_ref/2` are dropped, a partner at or above it is silenced. `damped_rate(key, f_hz)`
gives a partial's rate with the damper down (T-039; all three components of the partial get it,
or their free rate if that is faster); without it, the placeholder `DAMPED_T60`. Also returns
the per-key factorisation residuals (dB).

Use `basis_layers` to keep the modal basis and excitation of existing layers when adding
new ones. The added layers supply excitation on that basis only.
"""
function expand(samples::Vector{SampleFit}, C::Curves; layers = [4, 8, 12, 16],
                layer_vel = [40.0, 60.5, 92.5, 124.0], fs_ref = 48000.0, nch = 2, factor = :partial,
                damped_rate = nothing, fast_rate = nothing, basis_layers = layers)
    added_layers = setdiff(layers, basis_layers)
    isempty(added_layers) || factor === :partial || throw(ArgumentError("added layers need partial factorisation"))
    basis = isempty(added_layers) ? samples : filter(s -> s.layer in basis_layers, samples)
    skeys = sort(unique(s.key for s in basis))
    S = size(samples[1].A, 2)
    S == NCOMP || (S == FAST && fast_rate !== nothing) || throw(ArgumentError("$S components need fast_rate (T-062)"))
    kf = Dict(k => keyfit(filter(s -> s.key == k, basis); nch, factor) for k in skeys)
    available = Dict(L => Set(s.key for s in samples if s.layer == L) for L in layers)
    # per sampled key, full excitation tables for every layer: [V][S, m]
    Efull = Dict{Int,Vector{Matrix{Float64}}}()
    for k in skeys
        f = kf[k]
        Efull[k] = Vector{Matrix{Float64}}(undef, length(layers))
        E = f.Edb
        if !isempty(added_layers)
            E = copy(E)
            for sample in samples
                sample.key == k && sample.layer in added_layers || continue
                E[sample.layer] = partial_excitation(sample.A, S)
            end
        end
        for (v, L) in enumerate(layers)
            source = L in added_layers ? E : f.Edb
            haskey(source, L) && (Efull[k][v] = fill_partials(source, L, f.m, layers))
        end
    end
    for k in skeys, (v, L) in enumerate(layers)
        isassigned(Efull[k], v) && continue
        f = kf[k]
        ref = first(L2 for L2 in (REF_ORDER..., layers...) if haskey(f.Edb, L2))
        vr = findfirst(==(ref), layers)
        near = argmin(k2 -> (abs(k2 - k), k2),
                      [k2 for k2 in skeys if k2 in available[L] && haskey(kf[k2].Edb, ref)])
        base = Efull[k][vr]
        out = copy(base)
        d = Efull[near][v] .- Efull[near][vr]
        for n in axes(out, 2)
            out[:, n] .+= n <= size(d, 2) ? d[:, n] : vec(sum(d; dims = 2)) ./ size(d, 2)
        end
        Efull[k][v] = out
    end

    K, V = NKEYS, length(layers)
    P = maximum(kf[k].m for k in skeys)
    npart = zeros(Int, K)
    freq = zeros(K, S, P); decay = zeros(K, S, P); damped = zeros(K, S, P)
    excite = fill(DB_FLOOR, V, K, S, P)
    gain = zeros(ComplexF64, nch, K, S, P)
    has_damper = [FIRST_KEY + i - 1 < FIRST_UNDAMPED for i in 1:K]
    σd = log(1000) / DAMPED_T60
    for i in 1:K
        k = FIRST_KEY + i - 1
        lo = something(findlast(<=(k), skeys), 1)
        hi = something(findfirst(>=(k), skeys), length(skeys))
        k1, k2 = skeys[lo], skeys[hi]
        w = k1 == k2 ? 0.0 : (k - k1) / (k2 - k1)
        near = w <= 0.5 ? k1 : k2
        far = near == k1 ? k2 : k1
        m = kf[near].m
        for n in 1:m
            fn = partial_freq(C, k, n)
            fn < fs_ref / 2 || break
            npart[i] = n
            σp, σs = rates(C, k, n)
            fb = kf[near].fb[n]
            both = n <= kf[far].m
            lerp(a1, a2) = both ? (k == k1 ? a1 : k == k2 ? a2 : (1 - w) * a1 + w * a2) : (near == k1 ? a1 : a2)
            for s in 1:S
                s == FAST && n > FAST_PARTIALS && continue     # fast: partials 1–2 only, the rest zero
                f = s == 3 ? fn + fb : fn
                σ = s == 1 ? σp : s == FAST ? fast_rate(k, n) : σs
                freq[i, s, n] = f
                decay[i, s, n] = σ
                σdn = damped_rate === nothing ? σd : damped_rate(k, fn)    # one rate per partial (T-039 H4)
                damped[i, s, n] = has_damper[i] ? max(σ, σdn) : σ
                for v in 1:V
                    e1 = n <= kf[k1].m ? Efull[k1][v][s, n] : NaN
                    e2 = n <= kf[k2].m ? Efull[k2][v][s, n] : NaN
                    excite[v, i, s, n] = lerp(e1, e2)
                end
                for c in 1:nch
                    gd = factor === :partial ? kf[near].Gdb[c, s, n] :
                         lerp(n <= kf[k1].m ? kf[k1].Gdb[c, s, n] : NaN, n <= kf[k2].m ? kf[k2].Gdb[c, s, n] : NaN)
                    gain[c, i, s, n] = s == 3 && f >= fs_ref / 2 ? 0.0im : exp10(gd / 20) * cis(kf[near].Gph[c, s, n])
                end
            end
        end
    end
    T = PianoTables(fs_ref, collect(Float64, layer_vel), collect(Int, layers), npart, has_damper, freq, decay, damped,
                    excite, gain, zeros(V, K))
    return T, Dict(k => kf[k].resid for k in skeys)
end

"""
    excitation_db(T, key, vel) -> [S, P]

`E` in dB of every mode of MIDI `key` struck at MIDI velocity `vel` (H3): linear in dB between
the layers, held above the loudest, ``+ 0.36 (v - v_1)`` below the quietest (T-050 D1), and
there also ``+ s(k) (v - v_1)(\\log_2 p - c)`` for partial ``p`` (T-035: darker when softer).
"""
function excitation_db(T::PianoTables, key, vel)
    i = key - FIRST_KEY + 1
    E = T.excite_db
    lv = T.layer_vel
    if vel <= lv[1]
        d = max(vel, 0.0) - lv[1]
        oct = log2.(1:size(E, 4))' .- BELOW_FIRST_TILT_PIVOT_OCTAVES
        return E[1, i, :, :] .+ BELOW_FIRST_DB_PER_VELOCITY * d .+ (below_first_tilt(key) * d) .* oct
    elseif vel >= lv[end]
        return E[end, i, :, :]
    end
    j = findlast(<=(vel), lv)
    w = (vel - lv[j]) / (lv[j+1] - lv[j])
    return (1 - w) .* E[j, i, :, :] .+ w .* E[j+1, i, :, :]
end

"""
    below_first_tilt(key) -> s

T-035: the tilt's slope below the first layer (dB per octave of partial number per velocity step)
at MIDI `key`: linear between `BELOW_FIRST_TILT_KNOTS`, held outside (the model file's curve rule).
"""
function below_first_tilt(key)
    kn, v = BELOW_FIRST_TILT_KNOTS, BELOW_FIRST_TILT_DB_PER_OCTAVE_PER_VELOCITY
    key <= kn[1] && return v[1]
    key >= kn[end] && return v[end]
    j = findlast(<=(key), kn)
    w = (key - kn[j]) / (kn[j+1] - kn[j])
    return (1 - w) * v[j] + w * v[j+1]
end

"""
    contact_s(T, key, vel) -> T_c (s)

The hammer contact time of MIDI `key` struck at MIDI velocity `vel`: linear in velocity
between the layers, held below the first and above the last (T-042 D3).
"""
function contact_s(T::PianoTables, key, vel)
    i = key - FIRST_KEY + 1
    lv = T.layer_vel
    vel <= lv[1] && return T.contact[1, i]
    vel >= lv[end] && return T.contact[end, i]
    j = findlast(<=(vel), lv)
    w = (vel - lv[j]) / (lv[j+1] - lv[j])
    return (1 - w) * T.contact[j, i] + w * T.contact[j+1, i]
end

"""
    attack_db(T, key, vel) -> [C, B, T] dB

The attack's band powers (T-063) of MIDI `key` at MIDI velocity `vel`: linear in dB over the
keys between the table's keys (held outside), then over the velocity as the excitation (between
the layers; held above the loudest; ``+ 0.36 (v - v_1)`` below the quietest, without the tilt).
"""
function attack_db(T::PianoTables, key, vel)
    A = T.attack
    kn = A.keys
    function at_key(v)
        P = A.power_db
        key <= kn[1] && return P[v, 1, :, :, :]
        key >= kn[end] && return P[v, end, :, :, :]
        jk = findlast(<=(key), kn)
        wk = (key - kn[jk]) / (kn[jk+1] - kn[jk])
        return (1 - wk) .* P[v, jk, :, :, :] .+ wk .* P[v, jk+1, :, :, :]
    end
    lv = T.layer_vel
    vel <= lv[1] && return at_key(1) .+ BELOW_FIRST_DB_PER_VELOCITY * (max(vel, 0.0) - lv[1])
    vel >= lv[end] && return at_key(length(lv))
    j = findlast(<=(vel), lv)
    w = (vel - lv[j]) / (lv[j+1] - lv[j])
    return (1 - w) .* at_key(j) .+ w .* at_key(j + 1)
end

"Key-release band powers [C, B, Tr] (dB) at MIDI `key`, strike velocity `vel` (0..127), and hold time `hold_s` (s)."
function release_db(T::PianoTables, key, vel, hold_s)
    N = T.noises
    N === nothing && throw(ArgumentError("the tables have no mechanical noises"))
    kn = N.release_keys
    P = N.release_power_db
    base = if key <= kn[1]
        P[1, :, :, :]
    elseif key >= kn[end]
        P[end, :, :, :]
    else
        jk = findlast(<=(key), kn)
        wk = (key - kn[jk]) / (kn[jk+1] - kn[jk])
        (1 - wk) .* P[jk, :, :, :] .+ wk .* P[jk+1, :, :, :]
    end
    vn = clamp(vel / 127.0, 0.0, 1.0)
    vt = N.release_vel_track
    amp_vel = (1.0 - vt) + vt * vn * vn
    hold_atten = min(N.release_hold_decay_db_per_s * max(hold_s, 0.0), N.release_max_hold_decay_db)
    dyn_db = 20.0 * log10(max(amp_vel, 1e-12)) - hold_atten
    return base .+ dyn_db
end

"The running integral of a Hann pulse on [0, 1]: ``C(x) = x - \\sin(2\\pi x)/(2\\pi)``, clamped."
hann_rise(x) = x <= 0 ? 0.0 : x >= 1 ? 1.0 : x - sinpi(2x) / (2π)

"""
    contact_share(k, L) -> r

The share of the pending state a mode takes at contact step `k` (0-based: the update after
the note-on's own sample) of a contact `L = T_c f_s` samples long:
``r_k = 1 - C(1 - (k+1)/L) / C(1 - k/L)``, using ``1 - C(x) = C(1 - x)`` (no cancellation
near the end). With ``z \\mathrel{+}= r_k u,\\ u \\mathrel{-}= r_k u`` after each sample's
update, a strike's mode state is ``a\\,p^n\\,C(n/L)``. `r = 1` at the last step
(`k + 1 ≥ L`), 0 after; `L ≤ 0` is the impulse (`r = 1` at once).
"""
function contact_share(k, L)
    L <= 0 && return k == 0 ? 1.0 : 0.0
    k >= L && return 0.0
    k + 1 >= L && return 1.0
    return 1 - hann_rise(1 - (k + 1) / L) / hann_rise(1 - k / L)
end

"Number of contact steps of a contact `L` samples long (the steps with `r > 0`)."
contact_steps(L) = L <= 0 ? 1 : ceil(Int, L)

# ---------------------------------------------------------------------------------------
# Rendering

const ON, OFF, PEDAL_DOWN, PEDAL_UP = 1, 2, 3, 4

"An event at sample `t` (0-based): `kind` ∈ `ON, OFF, PEDAL_DOWN, PEDAL_UP`; `key` MIDI; `vel` MIDI velocity."
struct Event
    t::Int
    kind::Int
    key::Int
    vel::Float64
end
Event(t, kind, key = 0) = Event(t, kind, key, 0.0)

mutable struct KeyState
    zr::Matrix{Float64}      # [S, P]
    zi::Matrix{Float64}
    ur::Matrix{Float64}      # [S, P] pending state (T-042)
    ui::Matrix{Float64}
    k::Int                   # contact step (0 at the note-on)
    L::Float64               # contact length in samples
    struck::Bool
    held::Bool
    damped::Bool
    strike_vel::Float64      # MIDI velocity of last NoteOn (T-057)
    hold_samples::Int        # samples held since last NoteOn (T-057)
end

# delta-form coefficient c = e^{(−σ + iω)/fs} − 1, without cancellation (as NoteFit.resonate!)
@inline function coeff(σ, f, fs)
    ω = 2π * f / fs
    e1 = expm1(-σ / fs)
    return e1 * cos(ω) - 2 * sin(ω / 2)^2, (1 + e1) * sin(ω)
end

function advance!(y, ks::KeyState, T::PianoTables, i, a, b, fs)
    nch = nchannels(T)
    rate = ks.damped ? T.damped : T.decay
    nsteps = contact_steps(ks.L)
    incontact = ks.k < nsteps
    r = incontact ? [contact_share(ks.k + (t - a), ks.L) for t in a:b] : Float64[]
    @inbounds for s in 1:ncomp(T), n in 1:npart_of(T, i, s)
        f = T.freq[i, s, n]
        f < fs / 2 || continue
        cr, ci = coeff(rate[i, s, n], f, fs)
        zr = ks.zr[s, n]; zi = ks.zi[s, n]
        ur = ks.ur[s, n]; ui = ks.ui[s, n]
        g = ntuple(c -> T.out_gain[min(c, nch), i, s, n], 2)
        for t in a:b
            for c in 1:nch
                y[t, c] += real(g[c]) * zr - imag(g[c]) * zi
            end
            dr = cr * zr - ci * zi
            di = cr * zi + ci * zr
            zr += dr; zi += di
            if incontact
                vr = cr * ur - ci * ui
                vi = cr * ui + ci * ur
                ur += vr; ui += vi
                q = r[t-a+1]
                zr += q * ur; zi += q * ui
                ur -= q * ur; ui -= q * ui
            end
        end
        ks.zr[s, n] = zr; ks.zi[s, n] = zi
        ks.ur[s, n] = ur; ks.ui[s, n] = ui
    end
    ks.k += b - a + 1
    if incontact && ks.k >= nsteps          # contact over: nothing is pending
        ks.ur .= 0; ks.ui .= 0
    end
    return nothing
end

# T-063 + T-057: shared noise filterbank for attack, key-release, pedal-down, and pedal-up voices
mutable struct AttackState
    has_attack::Bool
    n::Vector{Int}                  # [K] attack samples since strike, −1 = silent
    p::Array{Float64,4}             # [K, C, B, Ta] attack power (linear)
    L::Vector{Float64}              # [K] hammer contact length (samples; ≤ 0 = none), T-065
    att_nend::Float64
    att_step_n::Float64
    has_noises::Bool
    rel_n::Vector{Int}              # [K] release samples since note-off, −1 = silent
    rel_p::Array{Float64,4}         # [K, C, B, Tr] release power (linear)
    rel_nend::Float64
    pd_n::Int                       # pedal-down voice sample counter, −1 = silent
    pd_p::Array{Float64,3}          # [C, B, Tpd]
    pd_nend::Float64
    pu_n::Int                       # pedal-up voice sample counter, −1 = silent
    pu_p::Array{Float64,3}          # [C, B, Tpu]
    pu_nend::Float64
    noise_step_n::Float64
    bands::Vector{Int}              # the bands played at this rate
    filters::Vector{BandFilter}     # [B]
    st::Array{Float64,3}            # [4, C, B] filter states
    rng::Matrix{UInt32}             # [C, B] generator states
end

function AttackState(A::Union{Nothing,AttackTable}, N::Union{Nothing,NoisesTable}, nch, fs)
    band_hz = A !== nothing ? A.bands : N.bands
    B = length(band_hz)
    Ta = A === nothing ? 0 : size(A.power_db, 5)
    att_step_n = A === nothing ? 1.0 : A.step * fs
    att_nend = A === nothing ? 0.0 : (Ta - 1) * att_step_n
    Tr = N === nothing ? 0 : size(N.release_power_db, 4)
    Tpd = N === nothing ? 0 : size(N.pedal_down_power_db, 3)
    Tpu = N === nothing ? 0 : size(N.pedal_up_power_db, 3)
    noise_step_n = N === nothing ? 1.0 : N.step * fs
    return AttackState(
        A !== nothing,
        fill(-1, NKEYS), zeros(NKEYS, nch, B, max(Ta, 0)), zeros(NKEYS), att_nend, att_step_n,
        N !== nothing,
        fill(-1, NKEYS), zeros(NKEYS, nch, B, max(Tr, 0)), N === nothing ? 0.0 : (Tr - 1) * noise_step_n,
        -1, N === nothing ? zeros(nch, B, 0) : exp10.(N.pedal_down_power_db ./ 10), N === nothing ? 0.0 : (Tpd - 1) * noise_step_n,
        -1, N === nothing ? zeros(nch, B, 0) : exp10.(N.pedal_up_power_db ./ 10), N === nothing ? 0.0 : (Tpu - 1) * noise_step_n,
        noise_step_n,
        [b for b in 1:B if band_active(band_hz[b], fs)],
        [band_filter(fc, fs) for fc in band_hz],
        zeros(4, nch, B),
        [noise_seed(c, b) for c in 1:nch, b in 1:B],
    )
end

# T-065: a voice's power factor at `n` samples since its strike, over a contact `L` samples long
attack_gate(n, L) = L > 0 && n < L ? hann_rise(n / L)^2 : 1.0

# the shared noise filterbank over samples a:b (1-based); a sample with no voice sounding advances nothing
function attack_span!(y, S::AttackState, a, b)
    nch = size(S.rng, 1)
    live_att = Int[]
    live_rel = Int[]
    @inbounds for t in a:b
        empty!(live_att); empty!(live_rel)
        if S.has_attack
            for i in 1:NKEYS
                S.n[i] >= 0 && push!(live_att, i)
            end
        end
        if S.has_noises
            for i in 1:NKEYS
                S.rel_n[i] >= 0 && push!(live_rel, i)
            end
        end
        pd_on = S.has_noises && S.pd_n >= 0
        pu_on = S.has_noises && S.pu_n >= 0
        if isempty(live_att) && isempty(live_rel) && !pd_on && !pu_on
            continue
        end
        for c in 1:nch, bi in S.bands
            fl = S.filters[bi]
            S.rng[c, bi] = xorshift32(S.rng[c, bi])
            z = filter_step!(view(S.st, :, c, bi), fl, noise_value(S.rng[c, bi]))
            pw = 0.0
            for i in live_att
                u = S.n[i] / S.att_step_n
                m = floor(Int, u); r = u - m
                pw += attack_gate(S.n[i], S.L[i]) * ((1 - r) * S.p[i, c, bi, m+1] + r * S.p[i, c, bi, m+2])
            end
            for i in live_rel
                u = S.rel_n[i] / S.noise_step_n
                m = floor(Int, u); r = u - m
                pw += (1 - r) * S.rel_p[i, c, bi, m+1] + r * S.rel_p[i, c, bi, m+2]
            end
            if pd_on
                u = S.pd_n / S.noise_step_n
                m = floor(Int, u); r = u - m
                pw += (1 - r) * S.pd_p[c, bi, m+1] + r * S.pd_p[c, bi, m+2]
            end
            if pu_on
                u = S.pu_n / S.noise_step_n
                m = floor(Int, u); r = u - m
                pw += (1 - r) * S.pu_p[c, bi, m+1] + r * S.pu_p[c, bi, m+2]
            end
            y[t, c] += sqrt(pw) * fl.scale * z
        end
        for i in live_att
            S.n[i] += 1
            S.n[i] < S.att_nend || (S.n[i] = -1)
        end
        for i in live_rel
            S.rel_n[i] += 1
            S.rel_n[i] < S.rel_nend || (S.rel_n[i] = -1)
        end
        if pd_on
            S.pd_n += 1
            S.pd_n < S.pd_nend || (S.pd_n = -1)
        end
        if pu_on
            S.pu_n += 1
            S.pu_n < S.pu_nend || (S.pu_n = -1)
        end
    end
    return nothing
end

"""
    render_events(T, events, nsamples; fs = T.fs_ref) -> y [nsamples, C]

The reference piano: 88 key states, events applied at their sample (before its output), the
states advanced in delta form between events. A note-on adds the excitation to the pending
state and (re)starts the hammer contact (a contact of 0 adds it at once); a key is damped
while it has a damper, is not held and the pedal is up.
"""
function render_events(T::PianoTables, events::AbstractVector{Event}, nsamples::Integer; fs = T.fs_ref)
    nch = nchannels(T)
    y = zeros(nsamples, nch)
    P = pmax(T)
    S = ncomp(T)
    st = [KeyState(zeros(S, P), zeros(S, P), zeros(S, P), zeros(S, P), 0, 0.0, false, false, false, 0.0, 0)
          for _ in 1:NKEYS]
    pedal = false
    att = (T.attack === nothing && T.noises === nothing) ? nothing : AttackState(T.attack, T.noises, nch, fs)
    ev = sort(collect(events); by = e -> e.t, alg = Base.Sort.DEFAULT_STABLE)
    t = 0
    j = 1
    while t < nsamples
        while j <= length(ev) && ev[j].t <= t
            e = ev[j]
            if e.kind == ON
                i = e.key - FIRST_KEY + 1
                E = excitation_db(T, e.key, e.vel)
                ks = st[i]
                ks.L = contact_s(T, e.key, e.vel) * fs
                if ks.L <= 0                                   # impulse (format v1)
                    for s in 1:S, n in 1:npart_of(T, i, s)
                        ks.zr[s, n] += exp10(E[s, n] / 20)
                    end
                    ks.k = typemax(Int) ÷ 2
                else                                           # a re-strike takes what is still pending along
                    for s in 1:S, n in 1:npart_of(T, i, s)
                        ks.ur[s, n] += exp10(E[s, n] / 20)
                    end
                    ks.k = 0
                end
                ks.struck = true; ks.held = true
                ks.strike_vel = e.vel; ks.hold_samples = 0
                if att !== nothing && att.has_attack           # T-063: the attack's voice (re)starts,
                    att.p[i, :, :, :] .= exp10.(attack_db(T, e.key, e.vel) ./ 10)
                    att.n[i] = 0
                    att.L[i] = ks.L                            # rising with the contact (T-065)
                end
            elseif e.kind == OFF
                i = e.key - FIRST_KEY + 1
                ks = st[i]
                if ks.held
                    ks.held = false
                    if att !== nothing && att.has_noises
                        att.rel_p[i, :, :, :] .= exp10.(release_db(T, e.key, ks.strike_vel, ks.hold_samples / fs) ./ 10)
                        att.rel_n[i] = 0
                    end
                end
            elseif e.kind == PEDAL_DOWN
                if !pedal
                    pedal = true
                    if att !== nothing && att.has_noises
                        att.pd_n = 0
                        N = T.noises
                        Lb = N.pedal_breath_rise_s * fs
                        Eb = N.pedal_breath_excite_db
                        for i in 1:NKEYS
                            (T.has_damper[i] && !st[i].held && !(st[i].struck && st[i].k < contact_steps(st[i].L))) || continue
                            any_b = false
                            ks = st[i]
                            for s in 1:S, n in 1:npart_of(T, i, s)
                                edb = Eb[i, s, 1, n]
                                edb > -199.0 || continue
                                amp = exp10(edb / 20)
                                if Lb <= 0
                                    ks.zr[s, n] += amp
                                else
                                    ks.ur[s, n] += amp
                                end
                                any_b = true
                            end
                            if any_b
                                ks.struck = true
                                if Lb > 0
                                    ks.L = Lb; ks.k = 0
                                else
                                    ks.L = 0.0; ks.k = typemax(Int) ÷ 2
                                end
                            end
                        end
                    end
                end
            elseif e.kind == PEDAL_UP
                if pedal
                    pedal = false
                    if att !== nothing && att.has_noises
                        att.pd_n = -1
                        att.pu_n = 0
                    end
                end
            end
            j += 1
        end
        for (i, ks) in enumerate(st)
            ks.damped = T.has_damper[i] && !ks.held && !pedal
        end
        stop = j <= length(ev) ? min(nsamples, ev[j].t) : nsamples
        span_len = stop - t
        for (i, ks) in enumerate(st)
            ks.struck && advance!(y, ks, T, i, t + 1, stop, fs)
            ks.held && (ks.hold_samples += span_len)
        end
        att === nothing || attack_span!(y, att, t + 1, stop)
        t = stop
    end
    return y
end

"""
    joint_theta(T, C, key, vel, t_on; fs, m = npart) -> (θ, cfg)

One note of the reference as a T-037 joint θ (2 channels, partials `1:m`; those beyond `npart` silent): the same
modes struck at `t_on` (s) of the window, the onset gate a step there. With
`KeyboardFit.render_joint_closed!` it is the test oracle of [`render_events`](@ref), and with
`TailFit`/`KeyboardFit` problems it scores the reference against a recording. Needs the
curves, since θ carries the laws rather than the rates.
"""
function joint_theta(T::PianoTables, C::Curves, key, vel, t_on; fs = T.fs_ref, m = T.npart[key-FIRST_KEY+1])
    C.dev === nothing || throw(ArgumentError("a joint θ has one B; the curves have a frequency deviation (T-109)"))
    ncomp(T) == NCOMP || throw(ArgumentError("a joint θ has three components; the tables have $(ncomp(T))"))
    i = key - FIRST_KEY + 1
    nch = nchannels(T)
    cfg = JointConfig(fs, collect(1:m), nch)
    θ = zeros(nglobal(nch) + nper(nch) * m)
    f0 = f0_of(C, key); B = B_of(C, key)
    θ[1] = 12log2(f0); θ[2] = log(B); θ[3:6] .= loglaws(C, key)
    for c in 1:nch
        θ[6+2(c-1)+1] = 1000 * t_on - 1e-6
        θ[6+2(c-1)+2] = log(1e-9)
    end
    E = excitation_db(T, key, vel)
    for n in 1:m
        ds, dp = logdevs(C, key, n)
        θ[joint_index(cfg, n, :ds)] = ds; θ[joint_index(cfg, n, :dp)] = dp
        if n > T.npart[i]                       # partials the tables do not have: silent
            θ[joint_index(cfg, n, :fb)] = 0.0
            for c in 1:nch, a in (:ap, :as, :ab)
                θ[joint_index(cfg, n, a; ch = c)] = -700.0
            end
            continue
        end
        fb = T.freq[i, 3, n] - T.freq[i, 1, n]
        θ[joint_index(cfg, n, :fb)] = log(fb)
        for c in 1:nch, (s, a, φ) in ((1, :ap, :phip), (2, :as, :phis), (3, :ab, :phib))
            g = T.out_gain[c, i, s, n]
            z = exp10(E[s, n] / 20) * g * exp((T.decay[i, s, n] - 2π * im * T.freq[i, s, n]) * t_on)
            θ[joint_index(cfg, n, a; ch = c)] = abs(z) > 0 ? log(abs(z)) : -700.0
            θ[joint_index(cfg, n, φ; ch = c)] = angle(z)
        end
    end
    return θ, cfg
end

# ---------------------------------------------------------------------------------------
# Export (H6): tensors of the model directory, format_version 3 (T-042, T-050)

"""
    piano_tensors(T, C) -> Dict of tensors

The tables in the model file's layout (Piano model file page; K = 88, S = 3 components, Q = 1,
P = `pmax`, C = channels, V = layers): `string.n_partials` [K, S] `u16`, `key.has_damper` [K]
`u8`, `partial.freq_hz`, `partial.decay` [K, S, Q, P], `partial.damped_decay` [K, S, P],
`partial.excite_db` [V, K, S, Q, P], `partial.out_gain` [C, K, S, Q, P, 2] (re, im),
`velocity.layers` [V], `key.contact_s` [V, K] (T-042), the curves at the 88 keys (`curve.<name>.knots`, `.values`),
and with an attack (T-063, format v5) `attack.keys` [K'] (U8), `attack.band_hz` [B], `attack.power_db` [V, K', C, B, T].
"""
function piano_tensors(T::PianoTables, C::Curves; extra_curves = Dict{String,Any}())
    K, S, P = size(T.freq)
    q(A) = Float32.(reshape(A, size(A)[1:end-1]..., 1, size(A)[end]))
    G = zeros(Float32, nchannels(T), K, S, 1, P, 2)
    G[:, :, :, 1, :, 1] .= real.(T.out_gain); G[:, :, :, 1, :, 2] .= imag.(T.out_gain)
    E = q(T.excite_db)
    for i in 1:K, s in 1:S
        E[:, i, s, :, npart_of(T, i, s)+1:end] .= 0      # invalid partials are zero in every table (v1)
    end
    keys_ = collect(FIRST_KEY:FIRST_KEY+NKEYS-1)
    d = Dict{String,Array}(
        "string.n_partials" => UInt16[npart_of(T, i, s) for i in 1:K, s in 1:S],
        "key.has_damper" => UInt8.(T.has_damper),
        "partial.freq_hz" => q(T.freq),
        "partial.decay" => q(T.decay),
        "partial.damped_decay" => Float32.(T.damped),
        "partial.excite_db" => E,
        "partial.out_gain" => G,
        "velocity.layers" => Float32.(T.layer_vel),
        "key.contact_s" => Float32.(T.contact),
    )
    if T.attack !== nothing
        d["attack.keys"] = UInt8.(T.attack.keys)
        d["attack.band_hz"] = Float32.(T.attack.bands)
        d["attack.power_db"] = Float32.(T.attack.power_db)
    end
    if T.noises !== nothing
        N = T.noises
        d["noise.band_hz"] = Float32.(N.bands)
        d["noise.release_keys"] = UInt8.(N.release_keys)
        d["noise.release_power_db"] = Float32.(N.release_power_db)
        d["noise.pedal_down_power_db"] = Float32.(N.pedal_down_power_db)
        d["noise.pedal_up_power_db"] = Float32.(N.pedal_up_power_db)
        pb = Float32.(N.pedal_breath_excite_db)
        for i in 1:K, s in 1:S
            pb[i, s, :, npart_of(T, i, s)+1:end] .= 0
        end
        d["noise.pedal_breath_excite_db"] = pb
    end
    curves = Dict("cents_et" => k -> evalseg(C.tuning["cents_et"]["segments"], k),
                  "log10_B" => k -> evalseg(C.tuning["log10_B"]["segments"], k))
    for (j, n) in enumerate(("log_alpha_s", "log_beta_s", "log_alpha_d", "log_beta_d"))
        curves[n] = k -> loglaws(C, k)[j]
    end
    merge!(curves, extra_curves)
    for (name, f) in curves
        d["curve.$name.knots"] = Float32.(keys_)
        d["curve.$name.values"] = Float32.(f.(keys_))
    end
    return d
end

"""
    piano_manifest(T; name, model_version, channel_names, license, sources, fit, golden = nothing)

The manifest of a v5 piano model file (T-015, `InstrumentsTraining.Piano.PianoModelFile`) for the
tables `T` (with `[attack]` when `T` has one, T-063); `golden` is the `[golden]` table when a
golden file is written.
"""
function piano_manifest(T::PianoTables; name, model_version, channel_names, license, sources, fit,
        golden = nothing, damper = Dict("placeholder" => true, "damped_t60_s" => DAMPED_T60))
    m = Dict{String,Any}(
        "format" => "piano-modal", "format_version" => 8, "model" => "measured-modal",
        "name" => name, "model_version" => model_version, "units" => "SI",
        "reference_rate_hz" => round(Int, T.fs_ref),
        "keys" => Dict("first_midi" => FIRST_KEY, "count" => NKEYS),
        "max_strings" => ncomp(T), "polarisations" => 1, "max_partials" => pmax(T),
        "velocity_layers" => length(T.layer_vel),
        "channels" => nchannels(T), "channel_names" => channel_names, "components" => COMPONENTS[1:ncomp(T)],
        "excitation" => Dict("kind" => "hann_contact", "below_first_layer_db_per_velocity" => BELOW_FIRST_DB_PER_VELOCITY,
                             "below_first_layer_tilt_knots" => copy(BELOW_FIRST_TILT_KNOTS),
                             "below_first_layer_tilt_db_per_octave_per_velocity" => copy(BELOW_FIRST_TILT_DB_PER_OCTAVE_PER_VELOCITY),
                             "below_first_layer_tilt_pivot_octaves" => BELOW_FIRST_TILT_PIVOT_OCTAVES),
        "output" => Dict("kind" => "re_complex_gain"),
        "damper" => damper,
        "license" => license, "sources" => sources, "fit" => fit)
    golden === nothing || (m["golden"] = golden)
    T.attack === nothing || (m["attack"] = Dict("kind" => "noise_bands", "step_s" => T.attack.step))
    if T.noises !== nothing
        N = T.noises
        m["noises"] = Dict(
            "kind" => "noise_bands",
            "step_s" => N.step,
            "release_vel_track" => N.release_vel_track,
            "release_hold_decay_db_per_s" => N.release_hold_decay_db_per_s,
            "release_max_hold_decay_db" => N.release_max_hold_decay_db,
            "pedal_breath_rise_s" => N.pedal_breath_rise_s,
        )
    end
    return m
end

"The golden tensors of a piano model file: the events in columns and the output [N, C]."
golden_tensors(events::AbstractVector{Event}, y::AbstractMatrix) = Dict{String,Array}(
    "events.sample" => UInt32[e.t for e in events], "events.kind" => UInt8[e.kind for e in events],
    "events.key" => UInt8[e.key for e in events], "events.velocity" => Float32[e.vel for e in events],
    "output" => Float32.(y))

"The golden event list of H7 (48 kHz, 2 s)."
function golden_events(fs = 48000)
    s(t) = round(Int, t * fs)
    return [
        Event(s(0.0), ON, 21, 60.0),            # A0 v8
        Event(s(0.0), PEDAL_DOWN),
        Event(s(0.05), ON, 60, 40.0),           # C4 at v4 …
        Event(s(0.10), ON, 72, 124.0),          # … and C5 at v16
        Event(s(0.20), ON, 48, 80.0),           # C-major chord, between layers
        Event(s(0.20), ON, 52, 80.0),
        Event(s(0.20), ON, 55, 80.0),
        Event(s(0.30), OFF, 48),                # released under the pedal: rings on
        Event(s(0.50), ON, 60, 100.0),          # C4 struck again while ringing
        Event(s(0.60), OFF, 21),                # A0 released under the pedal
        Event(s(0.70), PEDAL_UP),               # C3 and A0 damp
        Event(s(0.80), ON, 96, 20.0),           # C7 very soft, below the quietest layer
        Event(s(0.90), ON, 100, 90.0),          # E7: no damper
        Event(s(1.00), OFF, 60),                # release with the pedal up
        Event(s(1.10), OFF, 100),               # no damper: rings on
        Event(s(1.20), ON, 33, 64.0),           # A1
        # T-042: within the hammer contact (1–5 ms, 48–240 samples at 48 kHz)
        Event(s(1.30), ON, 72, 70.0),           # C5 …
        Event(s(1.30) + 40, ON, 72, 110.0),     # … struck again 40 samples later, still in contact
        Event(s(1.40), ON, 50, 90.0),           # D3 …
        Event(s(1.40) + 30, OFF, 50),           # … released in contact, pedal up: damps at once
        Event(s(1.50), PEDAL_DOWN),
        Event(s(1.60), OFF, 33),                # held by the pedal
        Event(s(1.70), ON, 57, 15.0),           # T-035: A3 very soft, darker below the quietest layer
        Event(s(1.75), ON, 28, 8.0),            # T-035: E1 very soft, below the tilt curve's first knot
        Event(s(1.80), PEDAL_UP),               # A1 damps
    ]
end

end # module
