# julia --project=training -t 4 training/scripts/t058_physical.jl fit|eval|render|export
module T058

using InstrumentsTraining: read_model
using InstrumentsTraining.Piano.PianoModelFile: write_piano_model, validate_piano_model, PULSE_VELOCITIES
using InstrumentsTraining.Piano.PhysicalPiano
using InstrumentsTraining.Piano.BoardResponse: force_model, apply_board
import InstrumentsTraining.Piano.PhysicalPiano as PP
import InstrumentsTraining.Piano.ReferencePiano as RP
import InstrumentsTraining.Piano.Soundboard as SB
import InstrumentsTraining.Piano.Attack as Attack
using InstrumentsTraining.Piano.ReleaseFit: DamperLaw, damper_rate, interp
using InstrumentsTraining.NoteAnalysis: find_onset, partial_envelopes, median
using InstrumentsTraining.Wav: read_wav, write_wav
using FFTW: rfft
using LinearAlgebra: BLAS
using TOML, Printf, SHA

const ROOT = dirname(dirname(@__DIR__))
const RESULTS = joinpath(ROOT,"training/results/salamander")
const FS = 48000
const LAYERS = [1,2,4,8,12,16]
const VELOCITIES = [13.5,30.5,40.0,60.5,92.5,124.0]
const MEASURED = collect(21:3:108)
const NOTE = ["C","C#","D","D#","E","F","F#","G","G#","A","A#","B"]
note(k) = NOTE[mod(k,12)+1]*string(k÷12-1)
file(name) = joinpath(RESULTS,name)
out(name) = file("t058_"*name)
function rows(name)
    lines = readlines(file(name))
    names = Symbol.(split(lines[1],','))
    [NamedTuple{Tuple(names)}(Tuple(split(l,','))) for l in lines[2:end] if !isempty(l)]
end
number(x) = isempty(x) ? NaN : parse(Float64,x)
ints(x) = parse(Int,x)
pack(x) = join(x,' ')
unpack(x) = parse.(Float64,split(x))
mean(x) = sum(x)/length(x)
db(x) = 20log10(max(abs(x),1e-16))
gain(x) = exp10(x/20)
function csvwrite(path,header,rows)
    open(path,"w") do io
        println(io,join(header,','))
        for row in rows
            println(io,join(row,','))
        end
    end
end

function measured_levels(; t_ref = 0.05)
    # [key, layer, partial, mic]: coherent 3-component amplitude from t038_partials.csv and
    # t051_partials.csv evaluated over an early window around t_ref (matching partial_envelopes'
    # onset peak and avoiding the +6..+17 dB incoherent-sum bias of near-cancelling prompt/slow pairs).
    levels = fill(NaN, length(MEASURED), 6, 128, 2)
    ts = (0.025, 0.05, 0.075, 0.10)
    for name in ("t038_partials.csv", "t051_partials.csv"), r in rows(name)
        k = findfirst(i -> note(i) == r.note, MEASURED)
        v = findfirst(==(ints(r.velocity)), LAYERS)
        (isnothing(k) || isnothing(v)) && continue
        ap, sp, pp = number(r.a_p_db), number(r.sigma_p), number(r.phi_p)
        as, ss, ps = number(r.a_s_db), number(r.sigma_s), number(r.phi_s)
        ab, fb, pb = number(r.a_b_db), number(r.beat_hz), number(r.phi_b)
        isfinite(sp) || (sp = 0.0)
        isfinite(ss) || (ss = 0.0)
        isfinite(fb) || (fb = 0.0)
        zp = isfinite(ap) ? gain(ap) * cis(isfinite(pp) ? pp : 0.0) : 0.0im
        zs = isfinite(as) ? gain(as) * cis(isfinite(ps) ? ps : 0.0) : 0.0im
        zb = isfinite(ab) ? gain(ab) * cis(isfinite(pb) ? pb : 0.0) : 0.0im
        # Peak coherent envelope over 0.025..0.10 s (matches eval's partial_envelopes onset peak)
        peak = maximum(abs(zp * exp(-sp * t) + (zs + zb * cis(2π * fb * t)) * exp(-ss * t)) for t in ts)
        peak > 0 && (levels[k, v, ints(r.n), ints(r.channel)] = db(peak))
    end
    levels
end

function fit_velocity(levels)
    # First six partials anchor the loudness law. Removing each key's v8 level
    # eliminates the static mic/bridge response. Anchor the common speed scale at
    # the geometric mean of 0.3 and 5 m/s (overall speed and mic gain trade off).
    rel = fill(NaN,6)
    for v in 1:6
        diffs = Float64[]
        for k in axes(levels,1), c in 1:2
            a = levels[k,v,1:6,c]; b = levels[k,4,1:6,c]
            ok = isfinite.(a) .& isfinite.(b)
            any(ok) && push!(diffs,10log10(sum(exp10.(a[ok]/10))/sum(exp10.(b[ok]/10))))
        end
        rel[v] = median(diffs)
    end
    best, law = Inf,VelocityLaw(0.3,5,1)
    for γ in 0.25:0.01:2.5
        x = (VELOCITIES./127).^γ
        x .-= x[4]
        span = clamp(sum(x.*rel)/sum(abs2,x),6,48)
        err = sum(abs2,span.*x.-rel)
        if err<best
            best = err
            centre = sqrt(0.3*5)
            law = VelocityLaw(centre/gain(span/2),centre*gain(span/2),γ)
        end
    end
    law
end

function initial_board()
    # The first eleven modes (through 396.5 Hz) are T-012's measured low resonances.
    # Later statistical radiation modes start at 404.8 Hz.
    raw = soundboard_from_t012(file("t012_modal.csv"); coupled_below_hz = 400.0, mu_scale = 0.05)
    μ = copy(raw.bridge_mu)
    p007 = rows("t012_p007.csv")
    sb = SoundboardModal(raw.y0, raw.n_coupled, raw.freq_hz, raw.sigma, μ,
        copy(raw.out_re), copy(raw.out_im), [0.0, 0.0])
    # Tune coupled board mobility near C3 (130.5 Hz) and D#1 (38.7 Hz) so Re(Y) produces P-007.
    for r in filter(r -> r.note in ("C3", "D#1"), p007)
        f = number(r.f1_hz)
        band = findall(m -> abs(sb.freq_hz[m] - f) < 10, 1:sb.n_coupled)
        isempty(band) && continue
        sb.bridge_mu[band] .= 0.0
        base = real(board_admittance(sb, f))
        sb.bridge_mu[band] .= 1.0
        slope = real(board_admittance(sb, f)) - base
        desired = sb.y0 * (number(r.measured_sigma_early) - number(r.sigma_s)) /
            max(number(r.sigma_p) - number(r.sigma_s), 0.1)
        # Allow strong reactive+resistive drainage near the resonance without over-splitting.
        μ[band] .= clamp(sqrt(max(0.0, (desired - base) / max(slope, 1e-12))), 0.05, 1.5)
        sb.bridge_mu[band] .= μ[band]
    end
    scale = [(raw.bridge_mu[i] > 0 ? raw.bridge_mu[i] : 1.0) / (μ[i] > 0 ? μ[i] : 1.0) for i in eachindex(μ)]
    SoundboardModal(sb.y0, sb.n_coupled, sb.freq_hz, sb.sigma, μ,
        raw.out_re .* scale', raw.out_im .* scale', [0.0, 0.0])
end

function key_specs(sb)
    C = RP.Curves(TOML.parsefile(file("curves.toml")), TOML.parsefile(file("t038_curves.toml")))
    D = DamperLaw(TOML.parsefile(file("t039_damper.toml")))
    measured = rows("keys.csv")
    beat = number.(getproperty.(measured, :beat_hz_median))
    good = isfinite.(beat)
    priors = Dict(ints(r.key) => r for r in rows("t035_hammer.csv"))
    map(21:108) do k
        f0, B = RP.f0_of(C, k), RP.B_of(C, k)
        s = yamaha_c5_string_count(k)
        n = count(j -> RP.mode_freq(f0, B, j) < 18000, 1:60)
        beat_hz = interp(MEASURED[good], beat[good], k)
        # Keep unison detuning in the realistic Weinreich coupled regime: concert-grand unison
        # tuning is ~0.3–1.2 cents and stays below the prompt-minus-slow coupling rate so treble
        # unisons do not decouple into slow single-string decays.
        sp1, si1 = RP.rates(C, k, 1)
        max_coupled_hz = max(0.25, 0.25 * max(sp1 - si1, 0.2) / (2π))
        eff_beat_hz = min(beat_hz, max_coupled_hz)
        cents = clamp(1200log2(1 + eff_beat_hz / f0), 0.15, 1.2)
        detune = s == 3 ? [-0.55, 0.0, 0.45] .* cents : s == 2 ? [-0.5, 0.5] .* cents : [0.0]
        si, sd, g = zeros(n), zeros(n), zeros(n)
        for j in 1:n
            f = RP.mode_freq(f0, B, j)
            sp, si[j] = RP.rates(C, k, j)
            sd[j] = max(si[j], damper_rate(D, k, f))
            # Smooth physical string-to-bridge coupling over resistive base admittance y0:
            # coupled low board modes (< 400 Hz) then add resonant drainage (P-007) naturally.
            g[j] = sqrt(2max(sp - si[j], 0.0) / (s * sb.y0))
        end
        u = (k - 21) / 87
        r = get(priors, k, nothing)
        β = isnothing(r) ? NaN : number(r.strike_beta)
        p = isnothing(r) || r.at_grid_edge == "true" ? NaN : number(r.felt_p)
        p = isfinite(p) ? clamp(0.6 * 2.7 + 0.4 * p, 2.2, 3.6) : 2.7
        # Realistic Chaigne-Askenfelt felt stiffness: contact ~4.5 ms at A0 down to ~0.5 ms at C8.
        log10_f1mm = 1.7 + 2.2 * u
        felt_k = exp10(log10_f1mm + 3 * p)
        width_ratio = 0.008 + 0.028 * u^1.5
        pol_angle = s == 1 ? 0.25 : 0.08
        H = HammerParams(mass_kg = yamaha_c5_hammer_mass(k), felt_k = felt_k, felt_p = p,
            felt_alpha = 0.03, strike_pos = isfinite(β) ? clamp(β, 0.08, 0.16) : (0.12 - 0.025 * u),
            width_ratio = width_ratio, pol_angle = pol_angle, uc_felt_scale = 0.75)
        (; midi = k, n_strings = s, modal_mass_kg = yamaha_c5_modal_mass(k), f0_hz = f0, B, n_partials = n,
            detune_cents = detune, pol_detune_cents = 0.35, sigma_int = si, sigma_damped = sd, gamma_v = g,
            gamma_h_ratio = 0.15, hammer = H)
    end
end

function fit_hammers(specs, sb, law, levels; flat_board = true)
    # Fit hammers on a flat unit-gain bridge-force board (decoupled from uncalibrated soundboard
    # gains) so the hammer fits velocity brightness tilt & strike-position comb without fighting
    # initial modal radiation levels.
    M = length(sb.freq_hz)
    eval_sb = flat_board ?
        SoundboardModal(sb.y0, sb.n_coupled, sb.freq_hz, sb.sigma, sb.bridge_mu,
            zeros(2, M), zeros(2, M), [1.0, 1.0]) : sb
    fits = Vector{HammerParams}(undef, length(MEASURED))
    Threads.@threads for i in eachindex(MEASURED)
        k = build_key_physical(; specs[MEASURED[i]-20]...)
        n = min(k.n_partials, count(<(10000), k.freq_hz[1, 1, :]))
        target = fill(NaN, 6, n)
        for j in 1:n, v in 1:6
            a = filter(isfinite, levels[i, v, j, :])
            isempty(a) || (target[v, j] = 10log10(mean(exp10.(a ./ 10))))
        end
        if count(isfinite, target) > 6
            # Fit on velocity-normalized targets when flat_board=true so unknown H_rad(f) cancels
            # out across partials while preserving velocity-dependent tilt and comb notches.
            res = fit_hammer_params(k, eval_sb, law, VELOCITIES, target, 24000;
                n_samples = 2048, max_evals = 120, fit_alpha = true, windowed = true)
            h = res.hammer
            # Keep physical parameter bounds so sparse treble keys stay well-behaved.
            p = clamp(h.felt_p, 1.8, 4.2)
            f1mm = clamp(log10(h.felt_k) - 3 * h.felt_p, 0.8, 5.2)
            fits[i] = HammerParams(h.mass_kg, exp10(f1mm + 3 * p), p, clamp(h.felt_alpha, 0.0, 0.5),
                clamp(h.strike_pos, 0.06, 0.22), clamp(h.width_ratio, 0.002, 0.08),
                h.pol_angle, h.uc_felt_scale)
        else
            fits[i] = k.hammer
        end
    end
    knots = collect(21:6:105)
    push!(knots, 108)
    curves = Dict{String,Vector{Float64}}()
    # Smooth log10_f1mm = log10(K) - 3*p (decorrelated from p!) instead of raw log10(K).
    f1mm_vals = [log10(h.felt_k) - 3 * h.felt_p for h in fits]
    sm_f1mm, _ = SB.smooth_with_offsets(MEASURED, f1mm_vals, ones(Int, length(f1mm_vals)), knots; λ = 2.0)
    f1mm_88 = [clamp(interp(knots, sm_f1mm, k), 0.8, 5.2) for k in 21:108]
    for (field, lo, hi, λ) in ((:felt_p, 1.8, 4.2, 2.0), (:strike_pos, 0.06, 0.22, 2.0),
            (:width_ratio, 0.002, 0.08, 2.0), (:felt_alpha, 0.0, 0.5, 2.0))
        vals = getproperty.(fits, field)
        sm, _ = SB.smooth_with_offsets(MEASURED, vals, ones(Int, length(vals)), knots; λ = λ)
        curves[string(field)] = [clamp(interp(knots, sm, k), lo, hi) for k in 21:108]
    end
    curves["log10_felt_k"] = [f1mm_88[i] + 3 * curves["felt_p"][i] for i in 1:88]
    for i in eachindex(specs)
        h = specs[i].hammer
        H = HammerParams(h.mass_kg, exp10(curves["log10_felt_k"][i]), curves["felt_p"][i],
            curves["felt_alpha"][i], curves["strike_pos"][i], curves["width_ratio"][i],
            h.pol_angle, h.uc_felt_scale)
        specs[i] = merge(specs[i], (; hammer = H))
    end
    curves
end

function bridge_force_onset(k::KeyPhysical, sb::SoundboardModal, law::VelocityLaw, vel::Real; n_samples = 16800)
    m = PhysicalPianoModel([k], sb, law)
    sim = simulate_physical(m, [PhysicalEvent(1, PHYS_ON, k.midi, vel)], n_samples, FS; record_bridge = true)
    freq = k.freq_hz[1, 1, :]
    part = partial_envelopes(sim.bridge_force, FS, 1, freq, first(freq); hop = 0.025, periods = 4)
    # Peak amplitude over 0..0.3 s: exact same onset definition as measured_levels() and eval!
    early = findall(t -> t < 0.3, part.t)
    [db(maximum(view(part.amp, early, j))) for j in eachindex(freq)]
end

function radiation_fit(sb, specs, law, levels)
    hr = rows("t012_hrad.csv")
    hr_bands = number.(getproperty.(hr, :band_hz))
    bands = SB.third_octaves(25.0, 16000.0)
    re, im = copy(sb.out_re), copy(sb.out_im)
    direct = copy(sb.direct_gain)
    # Collect exact transfer observations |H_rad_c(f)| = target_t0 - bridge_force_t0 across
    # all 30 sampled keys and representative layers (v4, v8, v12) on 4 threads.
    obs_per_key = Vector{Vector{Tuple{Float64,Float64,Float64}}}(undef, length(MEASURED))
    Threads.@threads for i in eachindex(MEASURED)
        key = MEASURED[i]
        k = build_key_physical(; specs[key-20]...)
        local_obs = Tuple{Float64,Float64,Float64}[]
        for v in (3, 4, 5)  # v4, v8, v12
            force_db = bridge_force_onset(k, sb, law, VELOCITIES[v])
            for j in eachindex(force_db)
                isfinite(force_db[j]) || continue
                t1, t2 = levels[i, v, j, 1], levels[i, v, j, 2]
                if isfinite(t1) && t1 > -95 && isfinite(t2) && t2 > -95
                    push!(local_obs, (k.freq_hz[1, 1, j], t1 - force_db[j], t2 - force_db[j]))
                end
            end
        end
        obs_per_key[i] = local_obs
    end
    all_obs = reduce(vcat, obs_per_key)
    # T-012 L/R target (reliable across the whole band, independent of hammer spectrum!)
    lr_prior = map(bands) do b
        idx = argmin(abs.(log2.(hr_bands ./ b)))
        r = hr[idx]
        vals = filter(isfinite, number.((r.a_lr_db, r.b_lr_db)))
        isempty(vals) ? 0.0 : mean(vals)
    end
    for c in 1:2
        measured = [Float64[] for _ in bands]
        for (f, h1, h2) in all_obs
            val = c == 1 ? h1 : h2
            isfinite(val) || continue
            b_idx = argmin(abs.(log2.(bands ./ f)))
            abs(log2(f / bands[b_idx])) <= 1 / 6 && push!(measured[b_idx], val)
        end
        has = .!isempty.(measured)
        known_x = log2.(bands[has])
        known_y = [median(measured[i]) for i in findall(has)]
        target = [interp(known_x, known_y, log2(b)) for b in bands]
        # Gently regularize smooth band target
        target, _ = SB.smooth_with_offsets(log2.(bands), target, ones(Int, length(bands)), log2.(bands); λ = 0.5)
        # Initialize overall scale of re/im on iteration 0 so modes start in the right ballpark
        frequencies = [b .* exp2.((-3:3) ./ 21) for b in bands]
        current0 = SoundboardModal(sb.y0, sb.n_coupled, sb.freq_hz, sb.sigma, sb.bridge_mu, re, im, zeros(2))
        resp0 = [median([db(board_transfer(current0, f)[c]) for f in fs]) for fs in frequencies]
        mid_bands = findall(b -> 200 <= b <= 4000, bands)
        init_shift = gain(median(target[mid_bands] .- resp0[mid_bands]))
        re[c, :] .*= init_shift
        im[c, :] .*= init_shift
        # Fit broadband continuum direct_gain[c] (fills 126–292 Hz gap and > 10 kHz cleanly)
        # and smooth per-band modal gain scaling over 20 damped iterations.
        hi_bands = findall(b -> b >= 8000, bands)
        direct_base = isempty(hi_bands) ? gain(median(target) - 12) : gain(median(target[hi_bands]))
        for iter in 1:20
            current = SoundboardModal(sb.y0, sb.n_coupled, sb.freq_hz, sb.sigma, sb.bridge_mu, re, im, direct)
            modal_resp = [[board_transfer(current, f)[c] - direct[c] for f in fs] for fs in frequencies]
            # Search direct_gain across a wide log-spaced grid around the high-frequency continuum
            cands = vcat([0.0], direct_base .* exp10.(-2.0:0.25:1.5))
            errs(d) = [target[i] - median(db.(modal_resp[i] .+ d)) for i in eachindex(target)]
            direct[c] = cands[argmin([sum(abs2, errs(d)) for d in cands])]
            residual = errs(direct[c])
            # Only steer modes within their frequency coverage (20 Hz – 10.5 kHz)
            corr, _ = SB.smooth_with_offsets(log2.(bands), residual, ones(Int, length(bands)), log2.(bands); λ = 0.8)
            step = iter <= 8 ? 0.65 : 0.45
            for (j, f) in enumerate(sb.freq_hz)
                sc = gain(clamp(step * interp(log2.(bands), corr, log2(f)), -20, 20))
                re[c, j] *= sc
                im[c, j] *= sc
            end
        end
    end
    SoundboardModal(sb.y0, sb.n_coupled, sb.freq_hz, sb.sigma, sb.bridge_mu, re, im, direct)
end

function calibrate_modal_mass!(specs, sb, law, levels)
    # After fitting the frequency-dependent soundboard, any remaining smooth bass-to-treble
    # level bias across keys reflects the true Yamaha C5 string mass/tension scaling curve
    # (relative to the simple exponential prior). Fit a smooth 6-knot correction to modal_mass_kg
    # (since bridge force amplitude scales ~ 1 / sqrt(M_s), a +d dB level excess means M_s should
    # be scaled by 10^(d / 10) within physical string-mass bounds).
    key_bias = fill(NaN, length(MEASURED))
    Threads.@threads for i in eachindex(MEASURED)
        key = MEASURED[i]
        k = build_key_physical(; specs[key-20]...)
        m = PhysicalPianoModel([k], sb, law)
        diffs = Float64[]
        for v in (3, 4, 5)
            y = render_physical(m, [PhysicalEvent(1, PHYS_ON, key, VELOCITIES[v])], 16800, FS)
            freq = k.freq_hz[1, 1, :]
            for c in 1:2
                part = partial_envelopes(y[:, c], FS, 1, freq, first(freq); hop = 0.025, periods = 4)
                early = findall(t -> t < 0.3, part.t)
                for j in 1:min(6, length(freq))
                    t_db = levels[i, v, j, c]
                    isfinite(t_db) && t_db > -95 || continue
                    vals = view(part.amp, early, j)
                    p_db = db(maximum(vals))
                    push!(diffs, p_db - t_db)
                end
            end
        end
        isempty(diffs) || (key_bias[i] = median(diffs))
    end
    ok = isfinite.(key_bias)
    count(ok) < 6 && return
    knots = [21.0, 36.0, 52.0, 68.0, 84.0, 96.0, 108.0]
    sm, _ = SB.smooth_with_offsets(Float64.(MEASURED[ok]), key_bias[ok], ones(Int, count(ok)), knots; λ = 2.0)
    for i in eachindex(specs)
        midi = specs[i].midi
        bias_db = clamp(interp(knots, sm, Float64(midi)), -18.0, 18.0)
        # Scale modal mass smoothly (damped 0.8x to stay well-conditioned with hammer contact)
        new_m = clamp(specs[i].modal_mass_kg * exp10(0.8 * bias_db / 10.0), 4e-5, 0.25)
        specs[i] = merge(specs[i], (; modal_mass_kg = new_m))
    end
end

function save_params(specs,sb,law,curves)
    provenance = TOML.parsefile(joinpath(ROOT,"models/piano/salamander-c5/2026-12-18/manifest.toml"))["sources"]
    params = Dict("license"=>"CC-BY-4.0","sources"=>provenance,"y0"=>sb.y0,"n_coupled"=>sb.n_coupled,
        "direct_gain"=>sb.direct_gain,"velocity_law"=>Dict("v_min"=>law.v_min,"v_max"=>law.v_max,"gamma"=>law.gamma),
        "curves"=>curves,"curve_midi"=>collect(21:108),"half_pedal_start"=>0.35,"half_pedal_end"=>0.65)
    open(io->TOML.print(io,params;sorted=true),out("params.toml"),"w")
    header = (:midi,:n_strings,:has_damper,:modal_mass_kg,:f0_hz,:B,:n_partials,:detune_cents,:pol_detune_cents,
        :sigma_int,:sigma_damped,:gamma_v,:gamma_h_ratio,fieldnames(HammerParams)...)
    csvwrite(out("keys.csv"),header,[(k.midi,k.n_strings,k.midi<90,k.modal_mass_kg,k.f0_hz,k.B,k.n_partials,
        pack(k.detune_cents),k.pol_detune_cents,pack(k.sigma_int),pack(k.sigma_damped),pack(k.gamma_v),k.gamma_h_ratio,
        (getfield(k.hammer,n) for n in fieldnames(HammerParams))...) for k in specs])
    csvwrite(out("soundboard.csv"),(:f_hz,:sigma,:bridge_mu,:out_re1,:out_im1,:out_re2,:out_im2),
        [(f,sb.sigma[m],sb.bridge_mu[m],sb.out_re[1,m],sb.out_im[1,m],sb.out_re[2,m],sb.out_im[2,m]) for (m,f) in enumerate(sb.freq_hz)])
end
function load_phantom_toml(path = file("t060_phantom.toml"))
    isfile(path) || return nothing
    d = TOML.parsefile(path)
    kt = Dict{Int, KeyPhantom}()
    for entry in d["keys"]
        kt[Int(entry["midi"])] = KeyPhantom(
            Float64.(entry["freq_hz"]),
            Float64.(entry["sigma"]),
            Float64.(entry["gain"]),
            Int.(entry["parity"]),
        )
    end
    PhantomConfig(Float64(d["max_partial_hz"]), Float64(d["dc_block_hz"]), kt)
end
function load_physical(; with_phantom::Bool = false)
    p = TOML.parsefile(out("params.toml"))
    v = p["velocity_law"]; law = VelocityLaw(v["v_min"],v["v_max"],v["gamma"])
    br = rows("t058_soundboard.csv")
    col(s) = number.(getproperty.(br,s))
    sb = SoundboardModal(p["y0"],p["n_coupled"],col(:f_hz),col(:sigma),col(:bridge_mu),
        permutedims(hcat(col(:out_re1),col(:out_re2))),permutedims(hcat(col(:out_im1),col(:out_im2))),p["direct_gain"])
    keys = map(rows("t058_keys.csv")) do r
        H = HammerParams((number(r[n]) for n in fieldnames(HammerParams))...)
        build_key_physical(midi=ints(r.midi),n_strings=ints(r.n_strings),has_damper=parse(Bool,r.has_damper),
            modal_mass_kg=number(r.modal_mass_kg),f0_hz=number(r.f0_hz),B=number(r.B),n_partials=ints(r.n_partials),
            detune_cents=unpack(r.detune_cents),pol_detune_cents=number(r.pol_detune_cents),sigma_int=unpack(r.sigma_int),
            sigma_damped=unpack(r.sigma_damped),gamma_v=unpack(r.gamma_v),gamma_h_ratio=number(r.gamma_h_ratio),hammer=H)
    end
    ph = with_phantom ? load_phantom_toml() : nothing
    PhysicalPianoModel(keys,sb,law;half_pedal_start=p["half_pedal_start"],half_pedal_end=p["half_pedal_end"],phantom=ph)
end

function fit()
    levels = measured_levels()
    law = fit_velocity(levels)
    sb = initial_board()
    specs = key_specs(sb)
    println("Stage 1: Fitting hammer contact across 30 keys and six layers (decoupled flat bridge)")
    curves = fit_hammers(specs, sb, law, levels; flat_board = true)
    println("Stage 2: Fitting stereo modal soundboard radiation")
    sb = radiation_fit(sb, specs, law, levels)
    println("Stage 3: Calibrating smooth string modal-mass curve & polishing radiation")
    calibrate_modal_mass!(specs, sb, law, levels)
    sb = radiation_fit(sb, specs, law, levels)
    println("Stage 4: Refining hammer contact with calibrated soundboard & final polish")
    curves = fit_hammers(specs, sb, law, levels; flat_board = false)
    sb = radiation_fit(sb, specs, law, levels)
    save_params(specs, sb, law, curves)
    m = load_physical()
    println("Reloaded ", length(m.keys), " keys and ", length(m.soundboard.freq_hz), " board modes")
end

function load_reference()
    m = read_model(joinpath(ROOT,"models/piano/salamander-c5/2026-12-18"))
    t = m.tensors
    G = dropdims(t["partial.out_gain"];dims=4)
    A = RP.AttackTable(Int.(t["attack.keys"]),t["attack.band_hz"],m.manifest["attack"]["step_s"],t["attack.power_db"])
    RP.PianoTables(m.manifest["reference_rate_hz"],t["velocity.layers"],LAYERS,Int.(t["string.n_partials"][:,1]),
        Bool.(t["key.has_damper"]),dropdims(t["partial.freq_hz"];dims=3),dropdims(t["partial.decay"];dims=3),
        t["partial.damped_decay"],dropdims(t["partial.excite_db"];dims=4),complex.(G[:,:,:,:,1],G[:,:,:,:,2]),t["key.contact_s"],A)
end

function sample_directory(marker="C4v8.wav")
    for root in (ROOT,joinpath(dirname(ROOT),"Instruments"))
        path = joinpath(root,"data/salamander")
        isdir(path) || continue
        for (dir,_,files) in walkdir(path)
            marker in files && return dir
        end
    end
    error("Salamander WAVs missing from data/salamander and ../Instruments/data/salamander")
end

function comparison(model,reference,dir,k,v;duration)
    x,fs = read_wav(joinpath(dir,"$(note(k))v$(LAYERS[v]).wav"))
    fs==FS || error("expected 48 kHz Salamander recordings")
    start = minimum(find_onset(view(x,:,c),fs) for c in 1:2)
    n = min(round(Int,duration*fs),size(x,1)-start+1)
    vel = VELOCITIES[v]
    physical = render_physical(model,[PhysicalEvent(1,PHYS_ON,k,vel)],n,fs)
    v6 = RP.render_events(reference,[RP.Event(0,RP.ON,k,vel)],n;fs)
    (;recording=x[start:start+n-1,:],physical,v6)
end

function knock_analysis(bands)
    filters = Attack.band_filter.(bands,FS)
    Q = Attack.band_kernel(filters,bands,2048,FS)
    W = Attack.frame_weights(51,480,2048,0.01,51,FS)
    # A common unit-power noise realization makes the D5 comparison repeatable.
    noise = zeros(FS÷2,length(bands),2)
    for (b,f) in enumerate(filters),c in 1:2
        seed = Attack.noise_seed(c,b)
        state = zeros(4)
        for i in axes(noise,1)
            seed = Attack.xorshift32(seed)
            noise[i,b,c] = f.scale*Attack.filter_step!(state,f,Attack.noise_value(seed))
        end
    end
    (;Q,W,noise,bands)
end
function knock_power(x,y,freq,K)
    residual = x .- y
    masked(z) = SB.masked_band_envelopes(z, FS, 1, 51, K.bands, freq; hop=480, win=2048, halfwidth=2FS/2048)
    # Limit the waveform residual to missing power so dephased partials do not become noise.
    missing = min.(masked(residual), max.(masked(x) .- masked(y), 0.0))
    Attack.fit_band_power([(missing,K.Q,K.W)]; iters=60)
end

function add_fitted_knock(y,power,K,c)
    z = copy(y)
    for b in axes(power,1), i in 1:min(length(z),size(K.noise,1))
        j,r = divrem(i-1,480)
        a = power[b,j+1]+r/480*(power[b,j+2]-power[b,j+1])
        z[i] += K.noise[i,b,c]*sqrt(max(a,0))
    end
    z
end

add_knock(x,y,freq,K,c) = add_fitted_knock(y,knock_power(x,y,freq,K),K,c)

function features(y,freq,bands)
    n = min(length(y),2FS)
    band = SB.band_envelopes(y,FS,1,cld(n,960),bands;hop=960,win=4096)
    part = partial_envelopes(y,FS,1,freq,first(freq);hop=0.025,periods=4)
    early = findall(t->0.05<=t<=0.50,part.t)
    t = part.t[early]; a = log.(max.(part.amp[early,1],1e-16))
    rate = length(t)>1 ? -sum((t.-mean(t)).*(a.-mean(a)))/sum(abs2,t.-mean(t)) : NaN
    onset = vec(maximum(part.amp[part.t.<0.3,:];dims=1))
    first6 = onset[1:min(6,end)]
    (;band,part,rate,onset,level=db(sqrt(sum(abs2,first6))))
end
function partial_error(a,b,lo,hi)
    i = findall(t->lo<=t<hi,a.t)
    isempty(i) && return NaN
    # Average dB error only on measured, audible cells. Each partial uses its
    # own estimated sideband floor and a shared 50 dB dynamic range.
    ref = a.amp[i,:]; pred = b.amp[i,:]
    fl = max.(a.floor',maximum(ref)*gain(-50),1e-16)
    keep = ref .> fl
    any(keep) || return NaN
    mean(abs.(db.(max.(pred,fl)[keep]).-db.(ref[keep])))
end
function tilt(onset,ref)
    n = min(12,length(onset),length(ref))
    n<2 && return NaN
    x = log2.(1:n); x .-= mean(x)
    sum(x.*(db.(onset[1:n]).-db.(ref[1:n])))/sum(abs2,x)
end
function compare_key(model,ref,dir,key,K)
    freq = model.keys[key-20].freq_hz[1,1,:]
    output = NamedTuple[]
    # Evaluate v4 first to anchor the measured and rendered velocity tilts.
    anchor = Dict{Tuple{Symbol,Int},Vector{Float64}}()
    for v in (3,1,2,4,5,6)
        pair = comparison(model,ref,dir,key,v;duration=6)
        for c in 1:2
            x = pair.recording[:,c]; y = pair.physical[:,c]
            truth = features(x,freq,K.bands)
            v==3 && (anchor[(:recording,c)]=truth.onset)
            rec_tilt = tilt(truth.onset,anchor[(:recording,c)])
            for (name,z) in ((:v6,pair.v6[:,c]),(:physical,y),(:physical_knock,add_knock(x,y,freq,K,c)))
                pred = features(z,freq,K.bands)
                v==3 && (anchor[(name,c)]=pred.onset)
                error_band(r,w) = SB.envelope_error(truth.band[:,r],pred.band[:,r];weighted=w)
                a = 1:15
                b = 16:size(truth.band,2)
                push!(output,(;note=note(key),key,layer=LAYERS[v],velocity=VELOCITIES[v],mic=c,model=name,
                    attack_w=error_band(a,true),attack_u=error_band(a,false),tail_w=error_band(b,true),tail_u=error_band(b,false),
                    partial_attack=partial_error(truth.part,pred.part,0,0.3),partial_tail=partial_error(truth.part,pred.part,0.3,2),
                    partial_late=partial_error(truth.part,pred.part,2,6),level_db=pred.level,rec_level_db=truth.level,
                    tilt_db_oct=tilt(pred.onset,anchor[(name,c)]),rec_tilt_db_oct=rec_tilt,
                    sigma_early=pred.rate,rec_sigma_early=truth.rate))
            end
        end
    end
    output
end

function summary(result,sb)
    io = IOBuffer()
    println(io,"# T-058 Salamander evaluation\n")
    println(io,"30 keys × six velocity layers × two microphones. Values are means across available observations. The knock is fitted and scored on the same recordings.\n")
    println(io,"| Measure | v6 | Physical | Physical + knock |\n|---|---:|---:|---:|")
    avg(v) = mean(filter(isfinite,v))
    groups = [filter(r->r.model==name,result) for name in (:v6,:physical,:physical_knock)]
    function line(label,fn)
        values = [avg(fn(g)) for g in groups]
        println(io,"| ",label," | ",join([@sprintf("%.3f",v) for v in values]," | ")," |")
    end
    for (field,label) in ((:attack_w,"Attack, weighted (dB)"),(:attack_u,"Attack, unweighted (dB)"),
        (:tail_w,"Tail, weighted (dB)"),(:tail_u,"Tail, unweighted (dB)"),(:partial_attack,"Partials, 0–0.3 s (dB)"),
        (:partial_tail,"Partials, 0.3–2 s (dB)"),(:partial_late,"Partials, 2–6 s (dB)"))
        line(label,g->getproperty.(g,field))
    end
    line("Level MAE (dB)",g->[abs(r.level_db-r.rec_level_db) for r in g])
    line("Tilt MAE vs v4 (dB/octave)",g->[abs(r.tilt_db_oct-r.rec_tilt_db_oct) for r in g])
    for key in (27,48)
        recorded=avg([r.rec_sigma_early for r in groups[1] if r.key==key])
        line(@sprintf("%s early fundamental decay (1/s), recording %.3f",note(key),recorded),
            g->[r.sigma_early for r in g if r.key==key])
    end
    println(io, "\n## By register (Attack weighted / Partials 0.3–2 s / Level MAE, dB)\n")
    println(io, "| Register | v6 | Physical | Physical + knock |\n|---|---:|---:|---:|")
    for (rname, k1, k2) in (("A0–B1", 21, 35), ("C2–F#3", 36, 54), ("A3–F#5", 57, 78), ("G5–C8", 79, 108))
        vals = map(groups) do g
            sub = filter(r -> k1 <= r.key <= k2, g)
            @sprintf("%.2f / %.2f / %.2f",
                avg(getproperty.(sub, :attack_w)),
                avg(getproperty.(sub, :partial_tail)),
                avg([abs(r.level_db - r.rec_level_db) for r in sub]))
        end
        println(io, "| ", rname, " | ", join(vals, " | "), " |")
    end
    println(io, "\n## Soundboard radiation vs T-012 targets (a)/(b)\n")
    println(io, "T-012 estimates are response × hammer spectrum (identifiable in shape to ~1 kHz and in L/R across all bands). Errors are RMS dB.\n")
    hr = rows("t012_hrad.csv")
    f = number.(getproperty.(hr, :band_hz))
    resp = [median([db(board_transfer(sb, b * exp2(j / 21))[c]) for j in -3:3]) for b in f, c in 1:2]
    # Also compute H_rad * C4 v8 hammer force spectrum for full-band apples-to-apples comparison
    model_c4 = load_physical()
    c4_key = model_c4.keys[60-20]
    sim_c4 = simulate_physical(PhysicalPianoModel([c4_key], sb, model_c4.velocity_law),
        [PhysicalEvent(1, PHYS_ON, 60, 60.5)], 4096, FS; record_hammer = true)
    H_f = rfft(sim_c4.hammer_force[60])
    hf_freqs = (0:length(H_f)-1) .* (FS / 4096)
    hammer_band = [median([db(H_f[argmin(abs.(hf_freqs .- b * exp2(j / 21)))]) for j in -3:3]) for b in f]
    resp_x_h = resp .+ hammer_band
    norm_low = resp .- sum(resp[100 .<= f .<= 1000, :]; dims = 1) / count(x -> 100 <= x <= 1000, f)
    norm_full = resp_x_h .- sum(resp_x_h[100 .<= f .<= 1000, :]; dims = 1) / count(x -> 100 <= x <= 1000, f)
    println(io, "| Target | 100 Hz–1 kHz Mic 1 | 100 Hz–1 kHz Mic 2 | Full-band H×F_H Mic 1 | Full-band H×F_H Mic 2 | Full-band L/R |")
    println(io, "|---|---:|---:|---:|---:|---:|")
    for source in ("a", "b")
        ok_all = ints.(getproperty.(hr, Symbol(source, "_points"))) .> 0
        ok_low = ok_all .& (100 .<= f .<= 1000)
        t1 = number.(getproperty.(hr, Symbol(source, "_mic1_db")))
        t2 = number.(getproperty.(hr, Symbol(source, "_mic2_db")))
        tlr = number.(getproperty.(hr, Symbol(source, "_lr_db")))
        rms(x, y, m) = (sel = m .& isfinite.(x) .& isfinite.(y); any(sel) ? sqrt(mean(abs2.(x[sel] .- y[sel]))) : NaN)
        # Remove mean offset on the compared band so shape is compared cleanly
        shape_rms(x, y, m) = begin
            sel = m .& isfinite.(x) .& isfinite.(y)
            any(sel) || return NaN
            d = x[sel] .- y[sel]
            sqrt(mean(abs2.(d .- mean(d))))
        end
        vals = [shape_rms(norm_low[:, 1], t1, ok_low), shape_rms(norm_low[:, 2], t2, ok_low),
                shape_rms(norm_full[:, 1], t1, ok_all), shape_rms(norm_full[:, 2], t2, ok_all),
                rms(resp[:, 2] .- resp[:, 1], tlr, ok_all)]
        println(io, "| ", source, " | ", join([@sprintf("%.2f", x) for x in vals], " | "), " |")
    end
    data = String(take!(io))
    print(data)
    write(out("summary.md"),data)
end
function evaluate()
    dir = sample_directory()
    model,reference = load_physical(),load_reference()
    K = knock_analysis(reference.attack.bands)
    groups = Vector{Vector{NamedTuple}}(undef,length(MEASURED))
    Threads.@threads for i in eachindex(MEASURED)
        groups[i] = compare_key(model,reference,dir,MEASURED[i],K)
    end
    result = sort!(reduce(vcat,groups);by=r->(r.key,r.layer,r.mic,r.model))
    csvwrite(out("eval.csv"),keys(first(result)),result)
    summary(result,model.soundboard)
end

function render()
    dir = sample_directory()
    model,ref = load_physical(),load_reference()
    dest = joinpath(ROOT,"data/t058")
    mkpath(dest)
    gap = zeros(round(Int,FS*0.25),2)
    sequence(xs) = reduce(vcat,(vcat(x,gap) for x in xs))
    # Float WAV keeps the level relationships (also across separate files).
    save(name,x) = write_wav(joinpath(dest,name*".wav"),x,FS;float=true,bits=32)
    for k in (21,36,48,60,84), v in (2,4,6)
        pair = comparison(model,ref,dir,k,v;duration=3)
        stem = "$(note(k))_v$(LAYERS[v])"
        save(stem*"_rec_v6_physical",sequence((pair.recording,pair.v6,pair.physical)))
        save(stem*"_physical",pair.physical)
    end
    for k in (60,84)
        pairs = [comparison(model,ref,dir,k,v;duration=1.5) for v in 1:6]
        for name in (:recording,:v6,:physical)
            save("$(note(k))_sweep_$name",sequence(getproperty.(pairs,name)))
        end
    end
    for k in (60,69)
        y = [render_physical(model,[PhysicalEvent(1,PHYS_SOFT,0,s),PhysicalEvent(1,PHYS_ON,k,75)],3FS,FS) for s in (0,1)]
        save("$(note(k))_una_corda_off_on",sequence(y))
    end
    events = [PhysicalEvent(1,PHYS_SUSTAIN,0,1)]
    for (t,k,v) in ((0,48,70),(0,55,62),(0,64,76),(0.5,67,85),(0.85,72,65),(1.2,76,80))
        on = 1+round(Int,t*FS)
        push!(events,PhysicalEvent(on,PHYS_ON,k,v),PhysicalEvent(on+FS÷3,PHYS_OFF,k,0))
    end
    push!(events,PhysicalEvent(3FS,PHYS_SUSTAIN,0,0))
    save("pedalled_phrase",render_physical(model,events,4FS,FS))
    println("Wrote listening renders to ",dest)
end

function git_commit()
    try
        strip(read(Cmd(`git -C $ROOT rev-parse HEAD`), String))
    catch
        "unknown"
    end
end

file_sha(path) = bytes2hex(sha256(read(path)))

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
    A = RP.AttackTable(Int.(t["attack.keys"]), Float64.(t["attack.band_hz"]),
        Float64(manifest["attack"]["step_s"]), Float64.(t["attack.power_db"]))
    nspec = manifest["noises"]
    N = RP.NoisesTable(Float64.(t["noise.band_hz"]), Int.(t["noise.release_keys"]),
        Float64(nspec["step_s"]), Float64.(t["noise.release_power_db"]),
        Float64.(t["noise.pedal_down_power_db"]), Float64.(t["noise.pedal_up_power_db"]),
        Float64.(t["noise.pedal_breath_excite_db"]),
        Float64(nspec["release_vel_track"]), Float64(nspec["release_hold_decay_db_per_s"]),
        Float64(nspec["release_max_hold_decay_db"]), Float64(nspec["pedal_breath_rise_s"]))
    att = RP.AttackState(A, N, 2, fs)
    av = Float64.(t["attack.velocities"])
    ak = Int.(t["attack.keys"])
    ap = Float64.(t["attack.power_db"])
    aslope = Float64(manifest["attack"]["below_first_db_per_velocity"])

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
                att.p[i, :, :, :] .= exp10.(interp_attack_db(av, ak, ap, aslope, ky, vl) ./ 10)
                att.n[i] = 0
                att.L[i] = 0.0
            elseif kd == 2 # NoteOff
                i = ky - 20
                apply_event!(st, PhysicalEvent(n + 1, PHYS_OFF, ky, 0.0))
                if held[i]
                    held[i] = false
                    att.rel_p[i, :, :, :] .= exp10.(interp_release_db(N, ky, strike_vel[i], hold_samples[i] / fs) ./ 10)
                    att.rel_n[i] = 0
                end
            elseif kd in (3, 4, 5) # Sustain
                tr = kd == 3 ? 1.0 : kd == 4 ? 0.0 : clamp(vl, 0.0, 1.0)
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
        RP.attack_span!(y, att, n + 1, n + 1)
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

function fit_residual_knock(model, dir, attack_keys, bands;
        render_note=render_physical, score=false)
    K_an = knock_analysis(bands)
    scores = fill(NaN, length(attack_keys), length(LAYERS), 2, 2, 2)
    println("Fitting D5 residual knock across $(length(attack_keys)) keys × $(length(LAYERS)) layers...")
    power_db = fill(-200.0f0, length(VELOCITIES), length(MEASURED), 2, length(bands), 51)
    Threads.@threads for key_index in eachindex(attack_keys)
        key = attack_keys[key_index]
        ki = searchsortedfirst(MEASURED,key)
        freq = model.keys[key - 20].freq_hz[1, 1, :]
        for v in eachindex(VELOCITIES)
            x, fs = read_wav(joinpath(dir, "$(note(key))v$(LAYERS[v]).wav"))
            fs == FS || error("expected 48 kHz Salamander recordings")
            start = minimum(find_onset(view(x, :, c), fs) for c in 1:2)
            n = min(round(Int, 0.6 * fs), size(x, 1) - start + 1)
            y = render_note(model, [PhysicalEvent(1, PHYS_ON, key, VELOCITIES[v])], n, fs)
            for c in 1:2
                xc = x[start:start+n-1, c]
                yc = y[:, c]
                pw = knock_power(xc, yc, freq, K_an)
                for b in axes(pw, 1), t_idx in 1:50
                    power_db[v, ki, c, b, t_idx] = Float32(clamp(10 * log10(max(pw[b, t_idx], 1e-20)), -200.0, 60.0))
                end
                power_db[v, ki, c, :, 51] .= -200.0f0
                if score
                    fitted = add_fitted_knock(yc, exp10.(Float64.(power_db[v, ki, c, :, :]) ./ 10), K_an, c)
                    envelope(z) = SB.band_envelopes(z, FS, 1, 15, bands; hop=960, win=4096)
                    truth = envelope(xc)
                    for (i, z) in enumerate((yc, fitted)), (w, weighted) in enumerate((true, false))
                        scores[key_index, v, c, i, w] = SB.envelope_error(truth, envelope(z); weighted)
                    end
                end
            end
        end
    end

    # All unmeasured keys use interpolation in dB, with constant extension at C8.
    for key in setdiff(MEASURED,attack_keys)
        lo = attack_keys[clamp(searchsortedlast(attack_keys,key),1,length(attack_keys))]
        hi = attack_keys[clamp(searchsortedfirst(attack_keys,key),1,length(attack_keys))]
        w = hi==lo ? 0.0 : (key-lo)/(hi-lo)
        i,l,r = searchsortedfirst.(Ref(MEASURED),(key,lo,hi))
        @views power_db[:,i,:,:,:] .= (1-w).*power_db[:,l,:,:,:] .+ w.*power_db[:,r,:,:,:]
    end

    (; power_db, scores)
end

function export_model(; dir=sample_directory(), model=load_physical(;with_phantom=true),
        key_rows=rows("t058_keys.csv"), attack_keys=MEASURED, version="2026-12-09",
        model_name="salamander-c5-physical", extra_tasks=String[],
        out_dir=joinpath(ROOT,"models/piano",model_name,version))
    issorted(attack_keys) && allunique(attack_keys) && !isempty(attack_keys) &&
        issubset(attack_keys,MEASURED) || throw(ArgumentError("invalid attack fit grid"))
    noises_dir = joinpath(RESULTS, "t057_noises")
    noises_raw = read_model(noises_dir)
    bands = Float64.(noises_raw.tensors["noise.band_hz"])

    (; power_db) = fit_residual_knock(model, dir, attack_keys, bands)

    S, Q, P = maximum(k.n_strings for k in model.keys), 2, maximum(k.n_partials for k in model.keys)
    M, Mc, C = length(model.soundboard.freq_hz), model.soundboard.n_coupled, 2
    n_strings = UInt8[k.n_strings for k in model.keys]
    has_damper = UInt8[k.has_damper for k in model.keys]
    n_partials = zeros(UInt16, 88, S)
    freq_hz = zeros(Float32, 88, S, Q, P)
    sigma_int = zeros(Float32, 88, S, Q, P)
    sigma_damped = zeros(Float32, 88, S, Q, P)
    bridge_gamma = zeros(Float32, 88, S, Q, P)
    breath = zeros(Float32, 88, S, Q, P)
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
                breath[k, s, q, p] = -200.0f0
            end
        end
    end
    sb = model.soundboard
    sb_gain = zeros(Float32, C, M, 2)
    sb_gain[:, :, 1] .= Float32.(sb.out_re)
    sb_gain[:, :, 2] .= Float32.(sb.out_im)

    midi_knots = Float32.(21:108)
    log10_b = Float32[log10(max(parse(Float64, r.B), 1e-12)) for r in key_rows]
    cents_et = Float32[1200 * log2(parse(Float64, r.f0_hz) / (440.0 * 2^((parse(Int, r.midi) - 69) / 12))) for r in key_rows]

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
        "attack.velocities" => Float32.(VELOCITIES),
        "attack.keys" => UInt8.(MEASURED),
        "attack.band_hz" => Float32.(bands),
        "attack.power_db" => power_db,
        "noise.band_hz" => Float32.(noises_raw.tensors["noise.band_hz"]),
        "noise.release_keys" => UInt8.(noises_raw.tensors["noise.release_keys"]),
        "noise.release_power_db" => Float32.(noises_raw.tensors["noise.release_power_db"]),
        "noise.pedal_down_power_db" => Float32.(noises_raw.tensors["noise.pedal_down_power_db"]),
        "noise.pedal_up_power_db" => Float32.(noises_raw.tensors["noise.pedal_up_power_db"]),
        "noise.pedal_breath_excite_db" => breath,
        "curve.log10_B.knots" => midi_knots,
        "curve.log10_B.values" => log10_b,
        "curve.cents_et.knots" => midi_knots,
        "curve.cents_et.values" => cents_et,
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
    nm = noises_raw.manifest
    uncoupled = model.strings === :uncoupled
    manifest = Dict{String,Any}(
        "format" => "piano-modal",
        "format_version" => uncoupled ? 10 : 8,
        "model" => "physical",
        "name" => model_name,
        "model_version" => version,
        "units" => "SI",
        "reference_rate_hz" => FS,
        "keys" => Dict("first_midi" => 21, "count" => 88),
        "max_strings" => S,
        "polarisations" => Q,
        "max_partials" => P,
        "channels" => C,
        "channel_names" => ["Salamander mic 1", "Salamander mic 2"],
        "soundboard_modes" => M,
        "coupled_soundboard_modes" => Mc,
        "velocity" => Dict(
            "v_min" => model.velocity_law.v_min,
            "v_max" => model.velocity_law.v_max,
            "gamma" => model.velocity_law.gamma,
        ),
        "bridge" => Dict(
            "y0" => sb.y0,
            "direct_gain" => copy(sb.direct_gain),
        ),
        "damper" => Dict("placeholder" => false),
        "license" => "CC-BY-4.0",
        "sources" => [Dict(
            "name" => "Salamander Grand Piano V3",
            "author" => "Alexander Holm",
            "license" => "CC-BY-3.0",
            "url" => "https://sfzinstruments.github.io/pianos/salamander",
            "sha256" => "ae30854d2cb686f81dbfae3c0475173838b0053454feb28df0ec425fdc64ad1e",
            "attribution" => "Salamander Grand Piano V3 by Alexander Holm (CC BY 3.0)",
        )],
        "fit" => Dict(
            "commit" => git_commit(),
            "julia_manifest_sha256" => file_sha(joinpath(ROOT, "training", "Manifest.toml")),
            "tasks" => ["T-006", "T-012", "T-035", "T-037", "T-038", "T-039", "T-057", "T-058", "T-060", "T-067", extra_tasks...],
        ),
        "golden" => Dict(
            "rate_hz" => FS,
            "seconds" => 2.0,
            "max_abs_error_rel_peak" => 1e-4,
            "block_sizes" => [1, 64, 513],
        ),
        "attack" => Dict(
            "kind" => "noise_bands",
            "step_s" => 0.01,
            "below_first_db_per_velocity" => 0.36,
        ),
        "noises" => Dict(
            "kind" => "noise_bands",
            "step_s" => Float64(nm["step_s"]),
            "release_vel_track" => Float64(nm["release_vel_track"]),
            "release_hold_decay_db_per_s" => Float64(nm["release_hold_decay_db_per_s"]),
            "release_max_hold_decay_db" => Float64(nm["release_max_hold_decay_db"]),
            "pedal_breath_rise_s" => Float64(nm["pedal_breath_rise_s"]),
        ),
    )
    if uncoupled
        manifest["strings"] = "uncoupled"
    end
    if model.phantom !== nothing
        ph = model.phantom
        R = maximum(length(kp.freq_hz) for kp in values(ph.keys))
        manifest["phantom"] = Dict(
            "kind" => "longitudinal_modes",
            "max_modes" => R,
            "max_partial_hz" => ph.max_partial_hz,
            "dc_block_hz" => ph.dc_block_hz,
        )
    end

    println("Rendering 2.0 s physical golden vectors (27 events, incl. bass ff phantom)...")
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
    golden_out = render_physical_golden(f32_model, tensors, manifest, ev_sample, ev_kind, ev_key, ev_vel, 2 * FS, FS)
    golden = Dict{String,Array}(
        "events.sample" => ev_sample,
        "events.kind" => ev_kind,
        "events.key" => ev_key,
        "events.velocity" => ev_vel,
        "output" => golden_out,
    )
    mkpath(out_dir)
    write_piano_model(out_dir; tensors, manifest, golden)
    validate_piano_model(out_dir)
    pk = maximum(abs, golden_out)
    @printf("Exported & validated %s (golden peak = %.4f, %d events)\n", out_dir, pk, length(ev_sample))
end

end # module

if abspath(PROGRAM_FILE)==@__FILE__
    T058.BLAS.set_num_threads(1)
    length(ARGS)==1 && only(ARGS) in ("fit","eval","render","export") || error("usage: t058_physical.jl fit|eval|render|export")
    cmd = only(ARGS)
    fn = cmd == "eval" ? :evaluate : cmd == "export" ? :export_model : Symbol(cmd)
    @time getproperty(T058, fn)()
end
