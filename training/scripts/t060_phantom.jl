# julia --project=training -t 4 training/scripts/t060_phantom.jl fit|eval|render
module T060

using InstrumentsTraining.Piano.PhysicalPiano
import InstrumentsTraining.Piano.PhysicalPiano as PP
using InstrumentsTraining.NoteAnalysis: find_onset, median
using InstrumentsTraining.Wav: read_wav, write_wav
using FFTW: rfft, rfftfreq
using LinearAlgebra: BLAS
using TOML, Printf

include(joinpath(@__DIR__, "t058_physical.jl"))
import .T058

const ROOT = dirname(dirname(@__DIR__))
const RESULTS = joinpath(ROOT, "training/results/salamander")
const FS = 48000.0
const BASS_MEASURED = collect(21:3:42)     # A0, C1, D#1, F#1, A1, C2, D#2, F#2 (wound bass)
const BASS_ALL = collect(21:44)            # A0..G#2 (Yamaha C5 overstrung copper-wound bass)
const EVAL_LAYERS = [4, 8, 12, 16]
const EVAL_VELS = [40.0, 60.5, 92.5, 124.0]
const MAX_MODES = 4
const PARITIES = [PHANTOM_ODD, PHANTOM_EVEN, PHANTOM_ODD, PHANTOM_EVEN]
const MAX_PARTIAL_HZ = 5000.0
const DC_BLOCK_HZ = 15.0
const WIN_START_S = 0.03
const WIN_LEN = 48000                      # 1.0 s -> 1.0 Hz FFT bin spacing
const SIM_LEN = round(Int, WIN_START_S * FS) + WIN_LEN

out(name) = joinpath(RESULTS, "t060_" * name)
avg(v) = isempty(v) ? NaN : sum(v) / length(v)

"""Feed-forward soundboard transfer H_ff[c](f) (direct_gain + modes nc+1:end) at freqs `fs`."""
function ff_board_transfer(sb::SoundboardModal, freqs::AbstractVector{<:Real})
    nf = length(freqs)
    H = Matrix{ComplexF64}(undef, 2, nf)
    for (fi, f) in enumerate(freqs)
        s = 2pi * f * im
        h1 = ComplexF64(sb.direct_gain[1])
        h2 = ComplexF64(sb.direct_gain[2])
        @inbounds for m in (sb.n_coupled + 1):length(sb.freq_hz)
            ω = 2pi * sb.freq_hz[m]
            den = s * s + 2 * sb.sigma[m] * s + ω * ω
            h1 += (sb.out_re[1, m] * s + sb.out_im[1, m] * ω) / den
            h2 += (sb.out_re[2, m] * s + sb.out_im[2, m] * ω) / den
        end
        H[1, fi] = h1
        H[2, fi] = h2
    end
    H
end

"""Analytical transfer of one longitudinal mode r (displacement u_mid) at frequency f."""
@inline function long_transfer(f::Float64, fl::Float64, σl::Float64)
    ω = 2pi * f
    ωl = 2pi * fl
    return ωl / (ωl * ωl - ω * ω + 2im * σl * ω)
end

"""Run linear physical model for one key & velocity, returning stereo output and exact (e_ac, o) drives."""
function simulate_drives(model::PhysicalPianoModel, midi::Int, vel::Float64)
    st = PhysicalState(model, FS)
    k = st.key_index[midi]
    b = st.banks[k]
    kp = b.key
    f_nl = min(MAX_PARTIAL_HZ, 0.24 * FS)
    ci = CartesianIndices(kp.freq_hz)
    slope_idx = Int[]
    slope_slot = Int[]
    slope_w = Float64[]
    for (j, i) in enumerate(b.ind)
        s, q, n = Tuple(ci[i])
        fj = kp.freq_hz[i]
        fj < f_nl || continue
        f1 = kp.freq_hz[s, q, 1]
        push!(slope_idx, j)
        push!(slope_slot, (s - 1) * 4 + (q - 1) * 2 + (n & 1) + 1)
        push!(slope_w, n * f1 / fj)
    end
    alpha_dc = 1.0 - exp(-2pi * DC_BLOCK_HZ / FS)
    dc_mean = 0.0
    sums = zeros(12)
    e_ac = zeros(SIM_LEN)
    o_drv = zeros(SIM_LEN)
    y_lin = zeros(SIM_LEN, 2)
    apply_event!(st, PhysicalEvent(1, PHYS_ON, midi, vel))
    @inbounds for t in 1:SIM_LEN
        l, r = step_sample!(st)
        y_lin[t, 1] = l
        y_lin[t, 2] = r
        fill!(sums, 0.0)
        if b.live
            for j in eachindex(slope_idx)
                sums[slope_slot[j]] += slope_w[j] * b.m.u[slope_idx[j]]
            end
        end
        e = o = 0.0
        for sq in 1:6
            se, so = sums[2sq - 1], sums[2sq]
            e += se * se + so * so
            o += se * so
        end
        o *= 2.0
        dc_mean += alpha_dc * (e - dc_mean)
        e_ac[t] = e - dc_mean
        o_drv[t] = o
    end
    return y_lin, e_ac, o_drv
end

"""Hann-windowed rfft scaled to sinusoidal peak amplitude."""
function hann_rfft(x::AbstractVector{Float64})
    n = length(x)
    w = [0.5 - 0.5 * cos(2pi * (i - 1) / (n - 1)) for i in 1:n]
    return rfft(x .* w) .* (2.0 / sum(w))
end

"""Find clean non-transverse even and odd phantom frequencies for a bass key."""
function clean_phantom_targets(kp::KeyPhysical)
    f_trans = sort(unique(round.(vec(kp.freq_hz[1, 1, :]); digits = 3)))
    f0 = f_trans[1]
    sep = max(4.0, 0.12 * f0)
    max_p = min(35, length(f_trans))
    even_f = Float64[]
    odd_f = Float64[]
    for m in 1:max_p, n in m:max_p
        fp = f_trans[m] + f_trans[n]
        (180.0 <= fp <= 4800.0) || continue
        minimum(abs.(f_trans .- fp)) > sep || continue
        list = iseven(m + n) ? even_f : odd_f
        if isempty(list) || minimum(abs.(list .- fp)) > 3.5
            push!(list, fp)
        end
    end
    sort!(even_f)
    sort!(odd_f)
    return even_f, odd_f, f_trans
end

"""Measure stereo-averaged RMS spectral peak around target frequencies in a 1 Hz bin spectrum."""
function peak_in_band(spec1, spec2, freqs, f_target; half_bw = 2.5)
    i1 = max(1, searchsortedfirst(freqs, f_target - half_bw))
    i2 = min(length(freqs), searchsortedlast(freqs, f_target + half_bw))
    i1 > i2 && return 1e-16
    p = 0.0
    @inbounds for i in i1:i2
        v = 0.5 * (abs2(spec1[i]) + abs2(spec2[i]))
        v > p && (p = v)
    end
    return sqrt(max(p, 1e-32))
end

"""Measure background floor between transverse partials (for SNR gating during fit)."""
function noise_floor_db(spec1, spec2, freqs, f_trans, even_f, odd_f)
    vals = Float64[]
    for n in 5:min(28, length(f_trans) - 1)
        fm = 0.5 * (f_trans[n] + f_trans[n + 1])
        fm > 4800.0 && break
        minimum(abs.(f_trans .- fm)) > 4.0 || continue
        (!isempty(even_f) && minimum(abs.(even_f .- fm)) <= 3.5) && continue
        (!isempty(odd_f) && minimum(abs.(odd_f .- fm)) <= 3.5) && continue
        push!(vals, 20 * log10(peak_in_band(spec1, spec2, freqs, fm; half_bw = 2.0)))
    end
    isempty(vals) ? -120.0 : median(vals)
end

"""Nominal physical longitudinal fundamental f_L1(midi) on a Yamaha C5 bass string."""
nominal_fl1(midi::Real) = 620.0 * 2.0^((midi - 21) / 14.0)

"""Fit 4 longitudinal modes (odd, even, odd, even) for one sampled bass key in the frequency domain."""
function fit_one_key(model::PhysicalPianoModel, dir::String, midi::Int, Hff::Matrix{ComplexF64}, freqs::Vector{Float64})
    kp = model.keys[midi - 20]
    even_f, odd_f, f_trans = clean_phantom_targets(kp)
    i0_win = round(Int, WIN_START_S * FS) + 1
    win_range = i0_win:(i0_win + WIN_LEN - 1)

    # Precompute recording spectra & model drive spectra across EVAL_LAYERS
    nv = length(EVAL_LAYERS)
    rec_even = zeros(nv, length(even_f))
    rec_odd = zeros(nv, length(odd_f))
    lin_even = zeros(nv, length(even_f))
    lin_odd = zeros(nv, length(odd_f))
    floor_db = zeros(nv)

    # For each target frequency f_p, pre-extract the bin indices in [f_p - 2.5, f_p + 2.5]
    # and the complex drive * H_ff at the peak drive bin inside that window!
    ev_bins = [max(1, searchsortedfirst(freqs, f - 2.5)):min(length(freqs), searchsortedlast(freqs, f + 2.5)) for f in even_f]
    od_bins = [max(1, searchsortedfirst(freqs, f - 2.5)):min(length(freqs), searchsortedlast(freqs, f + 2.5)) for f in odd_f]
    ev_drive_amp = zeros(nv, length(even_f))
    od_drive_amp = zeros(nv, length(odd_f))

    for (vi, (layer, vel)) in enumerate(zip(EVAL_LAYERS, EVAL_VELS))
        x, fs = read_wav(joinpath(dir, "$(T058.note(midi))v$(layer).wav"))
        fs == FS || error("expected 48 kHz recording")
        onset = minimum(find_onset(view(x, :, c), fs) for c in 1:2)
        s1 = min(size(x, 1) - WIN_LEN + 1, onset + round(Int, WIN_START_S * FS))
        s1 = max(1, s1)
        R1 = hann_rfft(vec(x[s1:(s1 + WIN_LEN - 1), 1]))
        R2 = hann_rfft(vec(x[s1:(s1 + WIN_LEN - 1), 2]))
        floor_db[vi] = noise_floor_db(R1, R2, freqs, f_trans, even_f, odd_f)

        y_lin, e_ac, o_drv = simulate_drives(model, midi, vel)
        L1 = hann_rfft(vec(y_lin[win_range, 1]))
        L2 = hann_rfft(vec(y_lin[win_range, 2]))
        E_spec = hann_rfft(view(e_ac, win_range))
        O_spec = hann_rfft(view(o_drv, win_range))

        for (pi, fp) in enumerate(even_f)
            rec_even[vi, pi] = peak_in_band(R1, R2, freqs, fp)
            lin_even[vi, pi] = peak_in_band(L1, L2, freqs, fp)
            # Peak of |H_ff| * |E_spec| in the bin window (unit longitudinal transfer)
            best = 1e-32
            for b in ev_bins[pi]
                v = 0.5 * (abs2(Hff[1, b]) + abs2(Hff[2, b])) * abs2(E_spec[b])
                v > best && (best = v)
            end
            ev_drive_amp[vi, pi] = sqrt(best)
        end
        for (pi, fp) in enumerate(odd_f)
            rec_odd[vi, pi] = peak_in_band(R1, R2, freqs, fp)
            lin_odd[vi, pi] = peak_in_band(L1, L2, freqs, fp)
            best = 1e-32
            for b in od_bins[pi]
                v = 0.5 * (abs2(Hff[1, b]) + abs2(Hff[2, b])) * abs2(O_spec[b])
                v > best && (best = v)
            end
            od_drive_amp[vi, pi] = sqrt(best)
        end
    end

    # Fit parity channel (2 modes each: even modes r=2,4; odd modes r=1,3) by coarse grid + coordinate search.
    # Objective: weighted Huber dB loss across v8, v12, v16 (and overshoot penalty on v4) on targets >= floor + 6 dB.
    function fit_parity(target_f, rec_a, lin_a, drv_a, f_nom1, f_nom2)
        isempty(target_f) && return (f_nom1, 35.0, 0.0, f_nom2, 50.0, 0.0)
        # Weight targets that sit clearly above recording noise floor
        w_mat = zeros(nv, length(target_f))
        rec_db = 20 .* log10.(max.(rec_a, 1e-16))
        for vi in 1:nv, pi in eachindex(target_f)
            snr = rec_db[vi, pi] - floor_db[vi]
            if snr >= 6.0 && drv_a[vi, pi] > 1e-14
                # Emphasize stronger phantoms and loud layers (v12, v16)
                vw = (0.3, 0.7, 1.0, 1.5)[vi]
                sw = clamp((snr - 4.0) / 15.0, 0.2, 2.0)
                w_mat[vi, pi] = vw * sw
            end
        end
        # If very few clean SNR targets exist, fall back to top-8 loudest targets on v16
        if sum(w_mat .> 0) < 4
            order = sortperm(rec_db[nv, :]; rev = true)
            for pi in order[1:min(8, end)]
                drv_a[nv, pi] > 1e-14 && (w_mat[nv, pi] = 1.0)
            end
        end

        function eval_loss(f1, s1, lg1, f2, s2, lg2)
            g1 = exp10(lg1)
            g2 = exp10(lg2)
            loss = 0.0
            wsum = 0.0
            @inbounds for pi in eachindex(target_f)
                fp = target_f[pi]
                H = abs(g1 * long_transfer(fp, f1, s1) + g2 * long_transfer(fp, f2, s2))
                for vi in 1:nv
                    w = w_mat[vi, pi]
                    pred = hypot(lin_a[vi, pi], H * drv_a[vi, pi])
                    pred_db = 20 * log10(max(pred, 1e-16))
                    if w > 0
                        err = pred_db - rec_db[vi, pi]
                        # Asymmetric Huber: penalize overshooting the recording slightly harder than undershooting
                        ae = abs(err)
                        h = ae <= 6.0 ? 0.5 * err * err : 6.0 * (ae - 3.0)
                        loss += w * (err > 0 ? 1.4 * h : h)
                        wsum += w
                    else
                        # Never overshoot below-floor targets by more than 4 dB above floor
                        over = pred_db - (floor_db[vi] + 4.0)
                        if over > 0
                            loss += 0.5 * over * over
                            wsum += 0.5
                        end
                    end
                end
            end
            # Mild regularization toward nominal mode frequencies & physical damping
            reg = 0.3 * ((log2(f1 / f_nom1))^2 + (log2(f2 / f_nom2))^2) +
                  0.05 * ((log(s1 / 35.0))^2 + (log(s2 / 55.0))^2)
            return (wsum > 0 ? loss / wsum : 0.0) + reg
        end

        # Initial gain estimate from median dB offset at nominal frequencies
        f1, s1 = f_nom1, 35.0
        f2, s2 = f_nom2, 55.0
        ratios = Float64[]
        for vi in 3:nv, pi in eachindex(target_f)
            w_mat[vi, pi] > 0 || continue
            h0 = abs(long_transfer(target_f[pi], f1, s1) + 0.5 * long_transfer(target_f[pi], f2, s2))
            if h0 * drv_a[vi, pi] > 1e-16
                push!(ratios, log10(rec_a[vi, pi] / (h0 * drv_a[vi, pi])))
            end
        end
        lg0 = isempty(ratios) ? 0.0 : clamp(median(ratios), -4.0, 8.0)
        best_p = [f1, s1, lg0, f2, s2, lg0 - 0.3]
        best_l = eval_loss(best_p...)

        # Coarse grid over (f1, f2, lg)
        for m1 in (0.75, 0.90, 1.0, 1.15, 1.30), m2 in (0.75, 0.90, 1.0, 1.15, 1.30)
            cf1 = clamp(f_nom1 * m1, 350.0, 4500.0)
            cf2 = clamp(max(f_nom2 * m2, 1.35 * cf1), 700.0, 8000.0)
            for dlg in (-1.0, -0.5, 0.0, 0.5, 1.0)
                l = eval_loss(cf1, 35.0, lg0 + dlg, cf2, 55.0, lg0 + dlg - 0.3)
                if l < best_l
                    best_l = l
                    best_p = [cf1, 35.0, lg0 + dlg, cf2, 55.0, lg0 + dlg - 0.3]
                end
            end
        end

        # Coordinate refinement (4 rounds, shrinking steps)
        lo = [max(350.0, 0.65 * f_nom1), 12.0, -4.0, max(700.0, 0.65 * f_nom2), 15.0, -4.0]
        hi = [min(4500.0, 1.45 * f_nom1), 120.0, 9.0, min(8500.0, 1.45 * f_nom2), 180.0, 9.0]
        steps = [0.12 * f_nom1, 15.0, 0.4, 0.12 * f_nom2, 20.0, 0.4]
        for _ in 1:6
            for idx in 1:6
                for dir_s in (-1.0, 1.0)
                    cand = copy(best_p)
                    cand[idx] = clamp(cand[idx] + dir_s * steps[idx], lo[idx], hi[idx])
                    cand[4] = max(cand[4], 1.25 * cand[1])
                    l = eval_loss(cand...)
                    if l < best_l
                        best_l = l
                        best_p = cand
                    end
                end
            end
            steps .*= 0.5
        end
        return (best_p[1], best_p[2], exp10(best_p[3]), best_p[4], best_p[5], exp10(best_p[6]))
    end

    fn1 = nominal_fl1(midi)
    # Odd modes: r = 1 (~fn1), r = 3 (~2.7 * fn1)
    fo1, so1, go1, fo2, so2, go2 = fit_parity(odd_f, rec_odd, lin_odd, od_drive_amp, fn1, min(6500.0, 2.7 * fn1))
    # Even modes: r = 2 (~1.75 * fn1), r = 4 (~3.4 * fn1)
    fe1, se1, ge1, fe2, se2, ge2 = fit_parity(even_f, rec_even, lin_even, ev_drive_amp, min(4200.0, 1.75 * fn1), min(7500.0, 3.4 * fn1))

    return (;
        midi,
        freq = [fo1, fe1, fo2, fe2],
        sigma = [so1, se1, so2, se2],
        gain = [go1, ge1, go2, ge2],
    )
end

"""Linearly interpolate a vector of values defined on `xs` at `x` (clamped outside)."""
function linterp(xs, ys, x)
    x <= xs[1] && return ys[1]
    x >= xs[end] && return ys[end]
    i = searchsortedlast(xs, x)
    i == length(xs) && return ys[end]
    t = (x - xs[i]) / (xs[i + 1] - xs[i])
    return (1 - t) * ys[i] + t * ys[i + 1]
end

"""3-point smooth with endpoints preserved, applied in log space."""
function smooth_log(vals::Vector{Float64})
    n = length(vals)
    lv = log.(max.(vals, 1e-12))
    out_lv = copy(lv)
    for i in 2:(n - 1)
        out_lv[i] = 0.25 * lv[i - 1] + 0.5 * lv[i] + 0.25 * lv[i + 1]
    end
    return exp.(out_lv)
end

function save_phantom_toml(path::String, key_table::Dict{Int, KeyPhantom}; provenance=Dict())
    d = Dict{String, Any}(
        "kind" => "longitudinal_modes",
        "max_modes" => MAX_MODES,
        "max_partial_hz" => MAX_PARTIAL_HZ,
        "dc_block_hz" => DC_BLOCK_HZ,
        "keys" => [
            Dict(
                "midi" => midi,
                "freq_hz" => key_table[midi].freq_hz,
                "sigma" => key_table[midi].sigma,
                "gain" => key_table[midi].gain,
                "parity" => key_table[midi].parity,
            )
            for midi in sort(collect(keys(key_table)))
        ],
    )
    merge!(d,provenance)
    open(io -> TOML.print(io, d; sorted = true), path, "w")
end

function load_phantom_config(path::String = out("phantom.toml"))
    isfile(path) || return nothing
    d = TOML.parsefile(path)
    kt = Dict{Int, KeyPhantom}()
    for entry in d["keys"]
        midi = Int(entry["midi"])
        kt[midi] = KeyPhantom(
            Float64.(entry["freq_hz"]),
            Float64.(entry["sigma"]),
            Float64.(entry["gain"]),
            Int.(entry["parity"]),
        )
    end
    return PhantomConfig(Float64(d["max_partial_hz"]), Float64(d["dc_block_hz"]), kt)
end

function fit_modes(model,dir,bass_keys)
    freqs = collect(rfftfreq(WIN_LEN, FS))
    Hff = ff_board_transfer(model.soundboard, freqs)

    println("Fitting longitudinal phantom modes across $(length(bass_keys)) Salamander bass keys × $(length(EVAL_LAYERS)) layers...")
    raw = Vector{NamedTuple}(undef, length(bass_keys))
    Threads.@threads for idx in eachindex(bass_keys)
        midi = bass_keys[idx]
        raw[idx] = fit_one_key(model, dir, midi, Hff, freqs)
        @printf("  %-3s (MIDI %2d): f=[%.0f, %.0f, %.0f, %.0f] Hz | σ=[%.1f, %.1f, %.1f, %.1f] | g=[%.2e, %.2e, %.2e, %.2e]\n",
                T058.note(midi), midi,
                raw[idx].freq..., raw[idx].sigma..., raw[idx].gain...)
    end

    # Smooth curves across the sampled keys and interpolate across MIDI 21..44 (with taper on 43..44)
    xs = Float64.(bass_keys)
    sm_f = [smooth_log([r.freq[m] for r in raw]) for m in 1:MAX_MODES]
    sm_s = [smooth_log([r.sigma[m] for r in raw]) for m in 1:MAX_MODES]
    sm_g = [smooth_log([max(r.gain[m], 1e-6) for r in raw]) for m in 1:MAX_MODES]

    key_table = Dict{Int, KeyPhantom}()
    for midi in BASS_ALL
        taper = midi <= 42 ? 1.0 : (midi == 43 ? 0.65 : 0.35)
        f = [exp(linterp(xs, log.(sm_f[m]), Float64(midi))) for m in 1:MAX_MODES]
        s = [exp(linterp(xs, log.(sm_s[m]), Float64(midi))) for m in 1:MAX_MODES]
        g = [taper * exp(linterp(xs, log.(sm_g[m]), Float64(midi))) for m in 1:MAX_MODES]
        # Scale smoothly above MIDI 42 for frequency (2^(dk/14))
        if midi > 42
            f .*= 2.0^((midi - 42) / 14.0)
        end
        key_table[midi] = KeyPhantom(f, s, g, copy(PARITIES))
    end

    key_table
end

function fit()
    dir = T058.sample_directory()
    model = T058.load_physical()
    key_table = fit_modes(model,dir,BASS_MEASURED)
    save_phantom_toml(out("phantom.toml"), key_table)
    open(out("keys.csv"), "w") do io
        println(io, "midi,note,n_modes,f1_hz,f2_hz,f3_hz,f4_hz,s1,s2,s3,s4,g1,g2,g3,g4")
        for midi in BASS_ALL
            kp = key_table[midi]
            @printf(io, "%d,%s,%d,%.2f,%.2f,%.2f,%.2f,%.2f,%.2f,%.2f,%.2f,%.6e,%.6e,%.6e,%.6e\n",
                    midi, T058.note(midi), MAX_MODES, kp.freq_hz..., kp.sigma..., kp.gain...)
        end
    end
    println("Saved $(out("phantom.toml")) and $(out("keys.csv"))")
end

"""Evaluate fitted time-domain physical+phantom model vs linear physical vs Salamander recordings."""
function evaluate()
    dir = T058.sample_directory()
    lin_model = T058.load_physical()
    ph = load_phantom_config()
    ph === nothing && error("run fit first")
    ph_model = PhysicalPianoModel(lin_model.keys, lin_model.soundboard, lin_model.velocity_law;
        half_pedal_start = lin_model.half_pedal_start, half_pedal_end = lin_model.half_pedal_end,
        phantom = ph)

    freqs = collect(rfftfreq(WIN_LEN, FS))
    i0_win = round(Int, WIN_START_S * FS) + 1
    win_range = i0_win:(i0_win + WIN_LEN - 1)

    eval_rows = String[]
    push!(eval_rows, "midi,note,layer,even_lin_mae_db,even_ph_mae_db,odd_lin_mae_db,odd_ph_mae_db,trans_lin_mae_db,trans_ph_mae_db,rec_ev_top_db,ph_ev_top_db,rec_od_top_db,ph_od_top_db")

    all_ev_lin = Float64[]; all_ev_ph = Float64[]
    all_od_lin = Float64[]; all_od_ph = Float64[]
    all_tr_lin = Float64[]; all_tr_ph = Float64[]
    per_key_summary = String[]

    for midi in BASS_MEASURED
        kp = lin_model.keys[midi - 20]
        even_f, odd_f, f_trans = clean_phantom_targets(kp)
        k_ev_lin = Float64[]; k_ev_ph = Float64[]
        k_od_lin = Float64[]; k_od_ph = Float64[]
        k_tr_lin = Float64[]; k_tr_ph = Float64[]
        v4_rec_top = NaN; v16_rec_top = NaN
        v4_ph_top = NaN; v16_ph_top = NaN
        v4_tr = NaN; v16_tr = NaN

        for (layer, vel) in zip(EVAL_LAYERS, EVAL_VELS)
            x, fs = read_wav(joinpath(dir, "$(T058.note(midi))v$(layer).wav"))
            onset = minimum(find_onset(view(x, :, c), fs) for c in 1:2)
            s1 = clamp(onset + round(Int, WIN_START_S * FS), 1, size(x, 1) - WIN_LEN + 1)
            R1 = hann_rfft(vec(x[s1:(s1 + WIN_LEN - 1), 1]))
            R2 = hann_rfft(vec(x[s1:(s1 + WIN_LEN - 1), 2]))
            fl_db = noise_floor_db(R1, R2, freqs, f_trans, even_f, odd_f)

            y_lin = render_physical(lin_model, [PhysicalEvent(1, PHYS_ON, midi, vel)], SIM_LEN, FS)
            y_ph = render_physical(ph_model, [PhysicalEvent(1, PHYS_ON, midi, vel)], SIM_LEN, FS)
            L1, L2 = hann_rfft(vec(y_lin[win_range, 1])), hann_rfft(vec(y_lin[win_range, 2]))
            P1, P2 = hann_rfft(vec(y_ph[win_range, 1])), hann_rfft(vec(y_ph[win_range, 2]))

            function measure_set(fset; require_snr = true)
                el = Float64[]; ep = Float64[]
                rec_top = -200.0; ph_top = -200.0
                for fp in fset
                    rd = 20 * log10(peak_in_band(R1, R2, freqs, fp))
                    ld = 20 * log10(peak_in_band(L1, L2, freqs, fp))
                    pd = 20 * log10(peak_in_band(P1, P2, freqs, fp))
                    rec_top = max(rec_top, rd)
                    ph_top = max(ph_top, pd)
                    if !require_snr || (rd >= fl_db + 8.0)
                        push!(el, abs(ld - rd))
                        push!(ep, abs(pd - rd))
                    end
                end
                return el, ep, rec_top, ph_top
            end

            el_ev, ep_ev, r_ev_top, p_ev_top = measure_set(even_f)
            el_od, ep_od, r_od_top, p_od_top = measure_set(odd_f)
            tr_f = [f for f in f_trans[1:min(25, end)] if f <= 4800.0]
            el_tr, ep_tr, _, _ = measure_set(tr_f; require_snr = false)

            append!(k_ev_lin, el_ev); append!(k_ev_ph, ep_ev)
            append!(k_od_lin, el_od); append!(k_od_ph, ep_od)
            append!(k_tr_lin, el_tr); append!(k_tr_ph, ep_tr)
            append!(all_ev_lin, el_ev); append!(all_ev_ph, ep_ev)
            append!(all_od_lin, el_od); append!(all_od_ph, ep_od)
            append!(all_tr_lin, el_tr); append!(all_tr_ph, ep_tr)

            if layer == 4
                v4_rec_top = max(r_ev_top, r_od_top)
                v4_ph_top = max(p_ev_top, p_od_top)
                v4_tr = median([20 * log10(peak_in_band(P1, P2, freqs, f)) for f in tr_f[1:min(12, end)]])
            elseif layer == 16
                v16_rec_top = max(r_ev_top, r_od_top)
                v16_ph_top = max(p_ev_top, p_od_top)
                v16_tr = median([20 * log10(peak_in_band(P1, P2, freqs, f)) for f in tr_f[1:min(12, end)]])
            end

            push!(eval_rows, @sprintf("%d,%s,%d,%.3f,%.3f,%.3f,%.3f,%.3f,%.3f,%.2f,%.2f,%.2f,%.2f",
                midi, T058.note(midi), layer, avg(el_ev), avg(ep_ev), avg(el_od), avg(ep_od),
                avg(el_tr), avg(ep_tr), r_ev_top, p_ev_top, r_od_top, p_od_top))
        end
        dtr = v16_tr - v4_tr
        growth_ph = dtr > 0 ? (v16_ph_top - v4_ph_top) / dtr : NaN
        line = @sprintf("| %-3s (%2d) | %5.1f → **%4.1f** | %5.1f → **%4.1f** | %4.2f → %4.2f | %5.1f vs %5.1f | %.2f× |",
            T058.note(midi), midi, avg(k_ev_lin), avg(k_ev_ph), avg(k_od_lin), avg(k_od_ph),
            avg(k_tr_lin), avg(k_tr_ph), v16_rec_top, v16_ph_top, growth_ph)
        push!(per_key_summary, line)
        println(line)
    end

    write(out("eval.csv"), join(eval_rows, "\n") * "\n")
    md = IOBuffer()
    println(md, "# T-060 Salamander bass phantom evaluation (8 keys × 4 layers `v4, v8, v12, v16`, SNR ≥ 8 dB)\n")
    println(md, "| Key (MIDI) | Even phantom MAE (dB) lin → ph | Odd phantom MAE (dB) lin → ph | Trans MAE (dB) lin → ph | `v16` top phantom rec vs ph (dB) | `v16−v4` growth ratio |")
    println(md, "| --- | ---: | ---: | ---: | ---: | ---: |")
    for l in per_key_summary
        println(md, l)
    end
    @printf(md, "| **Overall** | **%.2f → %.2f** | **%.2f → %.2f** | **%.2f → %.2f** | — | — |\n",
            avg(all_ev_lin), avg(all_ev_ph), avg(all_od_lin), avg(all_od_ph), avg(all_tr_lin), avg(all_tr_ph))
    summary_str = String(take!(md))
    write(out("summary.md"), summary_str)
    println("\n" * summary_str)
end

"""Render A/B listening clips (recording -> linear physical -> physical + phantom) into data/t060/."""
function render()
    dir = T058.sample_directory()
    lin_model = T058.load_physical()
    ph = load_phantom_config()
    ph === nothing && error("run fit first")
    ph_model = PhysicalPianoModel(lin_model.keys, lin_model.soundboard, lin_model.velocity_law;
        half_pedal_start = lin_model.half_pedal_start, half_pedal_end = lin_model.half_pedal_end,
        phantom = ph)

    clip_dir = joinpath(ROOT, "data", "t060")
    mkpath(clip_dir)
    gap = zeros(round(Int, 0.35 * FS), 2)
    dur_n = round(Int, 3.0 * FS)

    for midi in (21, 24, 30, 36, 42)
        for (layer, vel) in ((4, 40.0), (12, 92.5), (16, 124.0))
            x, fs = read_wav(joinpath(dir, "$(T058.note(midi))v$(layer).wav"))
            onset = minimum(find_onset(view(x, :, c), fs) for c in 1:2)
            n = min(dur_n, size(x, 1) - onset + 1)
            rec = x[onset:(onset + n - 1), :]
            y_lin = render_physical(lin_model, [PhysicalEvent(1, PHYS_ON, midi, vel)], n, FS)
            y_ph = render_physical(ph_model, [PhysicalEvent(1, PHYS_ON, midi, vel)], n, FS)
            # Peak-normalize only if > 0.95 to prevent clipping
            cat_ab = vcat(rec, gap, y_lin, gap, y_ph)
            pk = maximum(abs, cat_ab)
            pk > 0.95 && (cat_ab .*= 0.95 / pk)
            write_wav(joinpath(clip_dir, "$(T058.note(midi))v$(layer)_rec_lin_phantom.wav"), cat_ab, FS)
        end
    end

    # Velocity sweep on A0 and C2 (linear vs phantom)
    for midi in (21, 36)
        segs_lin = Matrix{Float64}[]
        segs_ph = Matrix{Float64}[]
        for vel in (20.0, 40.0, 65.0, 92.5, 110.0, 124.0)
            n = round(Int, 1.5 * FS)
            push!(segs_lin, render_physical(lin_model, [PhysicalEvent(1, PHYS_ON, midi, vel)], n, FS))
            push!(segs_ph, render_physical(ph_model, [PhysicalEvent(1, PHYS_ON, midi, vel)], n, FS))
        end
        write_wav(joinpath(clip_dir, "$(T058.note(midi))_sweep_linear.wav"), reduce(vcat, segs_lin), FS)
        write_wav(joinpath(clip_dir, "$(T058.note(midi))_sweep_phantom.wav"), reduce(vcat, segs_ph), FS)
    end

    # Loud bass octave/fifth chord (A0 + E1 + A1 + E2, sustain down)
    evs = [
        PhysicalEvent(1, PHYS_SUSTAIN, 0, 1.0),
        PhysicalEvent(1, PHYS_ON, 21, 124.0),
        PhysicalEvent(round(Int, 0.04 * FS), PHYS_ON, 28, 120.0),
        PhysicalEvent(round(Int, 0.08 * FS), PHYS_ON, 33, 120.0),
        PhysicalEvent(round(Int, 0.12 * FS), PHYS_ON, 40, 118.0),
    ]
    n_chord = round(Int, 4.0 * FS)
    c_lin = render_physical(lin_model, evs, n_chord, FS)
    c_ph = render_physical(ph_model, evs, n_chord, FS)
    chord_ab = vcat(c_lin, gap, c_ph)
    pk = maximum(abs, chord_ab)
    pk > 0.95 && (chord_ab .*= 0.95 / pk)
    write_wav(joinpath(clip_dir, "bass_chord_lin_then_phantom.wav"), chord_ab, FS)
    println("Wrote listening clips to $clip_dir")
end

end # module

if abspath(PROGRAM_FILE) == @__FILE__
    T060.BLAS.set_num_threads(1)
    length(ARGS) == 1 && only(ARGS) in ("fit", "eval", "render") || error("usage: t060_phantom.jl fit|eval|render")
    cmd = only(ARGS)
    fn = cmd == "eval" ? :evaluate : Symbol(cmd)
    @time getproperty(T060, fn)()
end
