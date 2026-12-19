"""Shared tensor packing and reference rendering for physical piano model exports."""
module PhysicalExport

using FFTW: rfft
using ..PhysicalPiano
using ..PianoModelFile: PULSE_VELOCITIES
using ..BoardResponse: force_model, apply_board
import ..ReferencePiano as RP
import ..PhysicalPiano as PP

function physical_from_f32_tensors(t, manifest)
    nstr = t["key.n_strings"]
    hd = t["key.has_damper"]
    mm = t["key.modal_mass_kg"]
    hm = t["key.hammer_mass_kg"]
    fk = t["key.felt_k"]
    fp = t["key.felt_p"]
    fa = t["key.felt_alpha"]
    sp = t["key.strike_pos"]
    wr = t["key.width_ratio"]
    pa = t["key.pol_angle"]
    uc = t["key.uc_felt_scale"]
    np = t["string.n_partials"]
    fr = t["partial.freq_hz"]
    si = t["partial.sigma_int"]
    sd = t["partial.sigma_damped"]
    bg = t["partial.bridge_gamma"]
    keys = map(1:88) do k
        ns = Int(nstr[k])
        npart = Int(np[k, 1])
        all(==(npart), view(np, k, 1:ns)) || error("physical_from_f32_tensors requires uniform n_partials across strings of key $(20 + k)")
        H = HammerParams(Float64(hm[k]), Float64(fk[k]), Float64(fp[k]), Float64(fa[k]),
            Float64(sp[k]), Float64(wr[k]), Float64(pa[k]), Float64(uc[k]))
        KeyPhysical(20 + k, ns, hd[k] == 1, Float64(mm[k]), npart,
            Float64.(fr[k, 1:ns, :, 1:npart]),
            Float64.(si[k, 1:ns, :, 1:npart]),
            Float64.(sd[k, 1:ns, :, 1:npart]),
            Float64.(bg[k, 1:ns, :, 1:npart]),
            H)
    end
    og = t["soundboard.out_gain"]
    sb = SoundboardModal(
        Float64(manifest["bridge"]["y0"]),
        Int(manifest["coupled_soundboard_modes"]),
        Float64.(t["soundboard.freq_hz"]),
        Float64.(t["soundboard.sigma"]),
        Float64.(t["soundboard.bridge_mu"]),
        Float64.(og[:, :, 1]),
        Float64.(og[:, :, 2]),
        Float64.(manifest["bridge"]["direct_gain"]),
    )
    vel = manifest["velocity"]
    law = VelocityLaw(Float64(vel["v_min"]), Float64(vel["v_max"]), Float64(vel["gamma"]))
    ph = nothing
    if haskey(manifest, "phantom")
        pm = manifest["phantom"]
        nm = t["phantom.n_modes"]
        pf = t["phantom.freq_hz"]
        ps = t["phantom.sigma"]
        pg = t["phantom.gain"]
        pp = t["phantom.parity"]
        kt = Dict{Int, KeyPhantom}()
        for k in 1:88
            n = Int(nm[k])
            n == 0 && continue
            kt[20 + k] = KeyPhantom(
                Float64.(pf[k, 1:n]),
                Float64.(ps[k, 1:n]),
                Float64.(pg[k, 1:n]),
                Int.(pp[k, 1:n]),
            )
        end
        ph = PhantomConfig(Float64(pm["max_partial_hz"]), Float64(pm["dc_block_hz"]), kt)
    end
    strings = Symbol(get(manifest, "strings", "coupled"))
    PhysicalPianoModel(keys, sb, law; phantom = ph, strings = strings)
end

function interp_attack_db(velocities, keys_u8, power_db, slope_below, key, vel)
    function at_key(v)
        key <= keys_u8[1] && return power_db[v, 1, :, :, :]
        key >= keys_u8[end] && return power_db[v, end, :, :, :]
        jk = findlast(<=(key), keys_u8)
        wk = (key - keys_u8[jk]) / (keys_u8[jk+1] - keys_u8[jk])
        return (1 - wk) .* power_db[v, jk, :, :, :] .+ wk .* power_db[v, jk+1, :, :, :]
    end
    vel <= velocities[1] && return at_key(1) .+ slope_below * (max(vel, 0.0) - velocities[1])
    vel >= velocities[end] && return at_key(length(velocities))
    j = findlast(<=(vel), velocities)
    w = (vel - velocities[j]) / (velocities[j+1] - velocities[j])
    return (1 - w) .* at_key(j) .+ w .* at_key(j+1)
end

function interp_release_db(N::RP.NoisesTable, key, vel, hold_s)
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

function render_physical_golden(model::PhysicalPianoModel, t, manifest, ev_sample, ev_kind, ev_key, ev_vel, nsamples, fs; board_ir = nothing)
    st = PhysicalState(board_ir === nothing ? model : force_model(model), fs)
    pulses = get(t, "hammer.pulse", nothing)
    prescribed = pulses === nothing ? nothing : zeros(88, size(pulses, 3))
    A = haskey(manifest, "attack") ? RP.AttackTable(Int.(t["attack.keys"]), Float64.(t["attack.band_hz"]),
        Float64(manifest["attack"]["step_s"]), Float64.(t["attack.power_db"])) : nothing
    nspec = get(manifest, "noises", nothing)
    N = nspec === nothing ? nothing : RP.NoisesTable(Float64.(t["noise.band_hz"]), Int.(t["noise.release_keys"]),
        Float64(nspec["step_s"]), Float64.(t["noise.release_power_db"]),
        Float64.(t["noise.pedal_down_power_db"]), Float64.(t["noise.pedal_up_power_db"]),
        Float64.(t["noise.pedal_breath_excite_db"]),
        Float64(nspec["release_vel_track"]), Float64(nspec["release_hold_decay_db_per_s"]),
        Float64(nspec["release_max_hold_decay_db"]), Float64(nspec["pedal_breath_rise_s"]))
    att = A === nothing && N === nothing ? nothing : RP.AttackState(A, N, 2, fs)
    if A !== nothing
        av = Float64.(t["attack.velocities"])
        ak = Int.(t["attack.keys"])
        ap = Float64.(t["attack.power_db"])
        aslope = Float64(manifest["attack"]["below_first_db_per_velocity"])
    end

    y = zeros(Float64, nsamples, 2)
    force = zeros(board_ir === nothing ? 0 : nsamples)
    held = falses(88)
    strike_vel = zeros(Float64, 88)
    hold_samples = zeros(Int, 88)
    lo = min(model.half_pedal_start, model.half_pedal_end)
    up_th = clamp(lo - 0.05, 0.02, 0.90)
    down_th = clamp(lo + 0.05, up_th + 0.04, 0.98)
    min_retrigger = round(Int, 0.040 * fs)
    engaged = false
    last_travel = 0.0
    since_move = 0
    since_down = typemax(Int) ÷ 2
    since_up = typemax(Int) ÷ 2

    j = 1
    E = length(ev_sample)
    for n in 0:(nsamples - 1)
        while j <= E && Int(ev_sample[j]) == n
            kd = Int(ev_kind[j])
            ky = Int(ev_key[j])
            vl = Float64(ev_vel[j])
            if kd == 1 # NoteOn
                i = ky - 20
                apply_event!(st, PhysicalEvent(n + 1, PHYS_ON, ky, vl))
                held[i] = true
                strike_vel[i] = vl
                if pulses !== nothing
                    knots = PULSE_VELOCITIES
                    v = clamp(vl, 1.0, 127.0)
                    hi = max(2, searchsortedfirst(knots, v))
                    w = (v - knots[hi-1]) / (knots[hi] - knots[hi-1])
                    @views prescribed[i,:] .= (1-w) .* pulses[i,hi-1,:] .+ w .* pulses[i,hi,:]
                end
                hold_samples[i] = 0
                if A !== nothing
                    att.p[i, :, :, :] .= exp10.(interp_attack_db(av, ak, ap, aslope, ky, vl) ./ 10)
                    att.n[i] = 0
                    att.L[i] = 0.0
                end
            elseif kd == 2 # NoteOff
                i = ky - 20
                apply_event!(st, PhysicalEvent(n + 1, PHYS_OFF, ky, 0.0))
                if held[i] && N !== nothing
                    att.rel_p[i, :, :, :] .= exp10.(interp_release_db(N, ky, strike_vel[i], hold_samples[i] / fs) ./ 10)
                    att.rel_n[i] = 0
                end
                held[i] = false
            elseif kd in (3, 4, 5) # Sustain
                tr = kd == 3 ? 1.0 : kd == 4 ? 0.0 : clamp(vl, 0.0, 1.0)
                if N !== nothing
                    delta = abs(tr - last_travel)
                    speed_gain = delta >= 0.5 ? 1.0 : clamp(sqrt(delta / max(since_move / fs, 0.001) / 5.0), 0.35, 1.15)
                    if delta > 0
                        last_travel = tr
                        since_move = 0
                    end
                    if !engaged && tr >= down_th
                        engaged = true
                        if since_down >= min_retrigger
                            since_down = 0
                            att.pd_p .= exp10.(N.pedal_down_power_db ./ 10) .* (speed_gain^2)
                            att.pd_n = 0
                        end
                    elseif engaged && tr <= up_th
                        engaged = false
                        att.pd_n = -1
                        if since_up >= min_retrigger
                            since_up = 0
                            att.pu_p .= exp10.(N.pedal_up_power_db ./ 10) .* (speed_gain^2)
                            att.pu_n = 0
                        end
                    end
                end
                apply_event!(st, PhysicalEvent(n + 1, PHYS_SUSTAIN, 0, tr))
            elseif kd == 6 # SoftTravel
                apply_event!(st, PhysicalEvent(n + 1, PHYS_SOFT, 0, clamp(vl, 0.0, 1.0)))
            elseif kd == 7 # Sostenuto
                apply_event!(st, PhysicalEvent(n + 1, PHYS_SOSTENUTO, 0, vl >= 0.5 ? 1.0 : 0.0))
            end
            j += 1
        end
        l, r = prescribed === nothing ? step_sample!(st) : PP.step_coupled!(st, prescribed)
        if board_ir === nothing
            y[n + 1, 1] = l
            y[n + 1, 2] = r
        else
            force[n + 1] = l
        end
        att === nothing || RP.attack_span!(y, att, n + 1, n + 1)
        for i in 1:88
            held[i] && (hold_samples[i] += 1)
        end
        since_move += 1
        since_down += 1
        since_up += 1
    end
    if board_ir !== nothing
        nfft = nextpow(2, nsamples + size(board_ir, 1) - 1)
        f_ir = rfft(vcat(board_ir, zeros(nfft - size(board_ir, 1), 2)), 1)
        y .+= apply_board(force, f_ir, nfft)
    end
    Float32.(y)
end

function physical_tensors(model)
    S, Q, P = maximum(k.n_strings for k in model.keys), 2, maximum(k.n_partials for k in model.keys)
    M, C = length(model.soundboard.freq_hz), 2
    n_strings = UInt8[k.n_strings for k in model.keys]
    has_damper = UInt8[k.has_damper for k in model.keys]
    n_partials = zeros(UInt16, 88, S)
    freq_hz = zeros(Float32, 88, S, Q, P)
    sigma_int = zeros(Float32, 88, S, Q, P)
    sigma_damped = zeros(Float32, 88, S, Q, P)
    bridge_gamma = zeros(Float32, 88, S, Q, P)
    for (k, kp) in enumerate(model.keys)
        for s in 1:kp.n_strings
            n_partials[k, s] = UInt16(kp.n_partials)
            for q in 1:Q, p in 1:kp.n_partials
                freq_hz[k, s, q, p] = Float32(kp.freq_hz[s, q, p])
                si_v = Float32(kp.sigma_int[s, q, p])
                sd_v = max(si_v, Float32(kp.sigma_damped[s, q, p]))
                sigma_int[k, s, q, p] = si_v
                sigma_damped[k, s, q, p] = sd_v
                bridge_gamma[k, s, q, p] = Float32(kp.bridge_gamma[s, q, p])
            end
        end
    end
    sb = model.soundboard
    sb_gain = zeros(Float32, C, M, 2)
    sb_gain[:, :, 1] .= Float32.(sb.out_re)
    sb_gain[:, :, 2] .= Float32.(sb.out_im)

    tensors = Dict{String,Array}(
        "key.n_strings" => n_strings,
        "key.has_damper" => has_damper,
        "key.modal_mass_kg" => Float32[k.modal_mass_kg for k in model.keys],
        "key.hammer_mass_kg" => Float32[k.hammer.mass_kg for k in model.keys],
        "key.felt_k" => Float32[k.hammer.felt_k for k in model.keys],
        "key.felt_p" => Float32[k.hammer.felt_p for k in model.keys],
        "key.felt_alpha" => Float32[k.hammer.felt_alpha for k in model.keys],
        "key.strike_pos" => Float32[k.hammer.strike_pos for k in model.keys],
        "key.width_ratio" => Float32[k.hammer.width_ratio for k in model.keys],
        "key.pol_angle" => Float32[k.hammer.pol_angle for k in model.keys],
        "key.uc_felt_scale" => Float32[k.hammer.uc_felt_scale for k in model.keys],
        "string.n_partials" => n_partials,
        "partial.freq_hz" => freq_hz,
        "partial.sigma_int" => sigma_int,
        "partial.sigma_damped" => sigma_damped,
        "partial.bridge_gamma" => bridge_gamma,
        "soundboard.freq_hz" => Float32.(sb.freq_hz),
        "soundboard.sigma" => Float32.(sb.sigma),
        "soundboard.bridge_mu" => Float32.(sb.bridge_mu),
        "soundboard.out_gain" => sb_gain,
    )
    if model.phantom !== nothing
        ph = model.phantom
        R = maximum(isempty(kp.freq_hz) ? 0 : length(kp.freq_hz) for kp in values(ph.keys); init = 0)
        R > 0 || error("phantom config has no modes")
        ph_n = zeros(UInt8, 88)
        ph_f = zeros(Float32, 88, R)
        ph_s = zeros(Float32, 88, R)
        ph_g = zeros(Float32, 88, R)
        ph_p = zeros(UInt8, 88, R)
        for (midi, kp) in ph.keys
            k = midi - 20
            n = length(kp.freq_hz)
            ph_n[k] = UInt8(n)
            for r in 1:n
                ph_f[k, r] = Float32(kp.freq_hz[r])
                ph_s[k, r] = Float32(kp.sigma[r])
                ph_g[k, r] = Float32(kp.gain[r])
                ph_p[k, r] = UInt8(kp.parity[r])
            end
        end
        tensors["phantom.n_modes"] = ph_n
        tensors["phantom.freq_hz"] = ph_f
        tensors["phantom.sigma"] = ph_s
        tensors["phantom.gain"] = ph_g
        tensors["phantom.parity"] = ph_p
    end
    tensors
end

function physical_golden(tensors, manifest)
    fs = manifest["golden"]["rate_hz"]
    f32_model = physical_from_f32_tensors(tensors, manifest)
    raw_ev = [
        (0,     1, 21, 124.0),
        (2400,  1, 36, 120.0),
        (4800,  1, 48, 105.0),
        (4800,  1, 55,  80.0),
        (9600,  2, 21,   0.0),
        (12000, 2, 36,   0.0),
        (14400, 1, 60, 110.0),
        (14460, 1, 60,  70.0),
        (19200, 5,  0,   0.5),
        (24000, 2, 48,   0.0),
        (24000, 2, 55,   0.0),
        (24000, 2, 60,   0.0),
        (28800, 6,  0,   1.0),
        (31200, 1, 69,  85.0),
        (36000, 6,  0,   0.0),
        (38400, 5,  0,   0.0),
        (43200, 7,  0,   1.0),
        (48000, 2, 69,   0.0),
        (52800, 1, 84, 115.0),
        (57600, 1, 91,  90.0),
        (62400, 2, 84,   0.0),
        (62400, 2, 91,   0.0),
        (67200, 7,  0,   0.0),
        (72000, 1, 28,  10.0),
        (76800, 3,  0,   0.0),
        (81600, 2, 28,   0.0),
        (86400, 4,  0,   0.0),
    ]
    ev_sample = UInt32[e[1] for e in raw_ev]
    ev_kind = UInt8[e[2] for e in raw_ev]
    ev_key = UInt8[e[3] for e in raw_ev]
    ev_vel = Float32[e[4] for e in raw_ev]
    golden_out = render_physical_golden(f32_model, tensors, manifest, ev_sample, ev_kind, ev_key, ev_vel, 2 * fs, fs)
    Dict{String,Array}(
        "events.sample" => ev_sample,
        "events.kind" => ev_kind,
        "events.key" => ev_key,
        "events.velocity" => ev_vel,
        "output" => golden_out,
    )
end

end # module
