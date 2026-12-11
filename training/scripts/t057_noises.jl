# T-057: mechanical noises — parametric key-release, pedal-up, pedal-down thump, and physical
# pedal-down string breath fitted to Salamander Grand Piano V3 (CC BY 3.0);
# docs/backlog/piano/t-057-mechanical-noises.md.
#
#   julia --project=training -t 4 training/scripts/t057_noises.jl fit
#   julia --project=training -t 4 training/scripts/t057_noises.jl check
#
# Needs Salamander samples (`rel1–88.wav`, `pedalD1–2.wav`, `pedalU1–2.wav`) and the committed
# model results for `build_tables6()`.
# Output: training/results/salamander/t057_noises/ (CC BY 4.0); listening renders in data/t057/.

include(joinpath(@__DIR__, "t007_reference_piano.jl"))

using FFTW: rfft
using InstrumentsTraining.Piano.Attack
using InstrumentsTraining.Piano.ReferencePiano: npart_of, nchannels
using InstrumentsTraining.Piano.Soundboard: third_octaves, band_envelopes, envelope_error
using InstrumentsTraining.Wav: read_wav, write_wav
using InstrumentsTraining: write_model, read_model

const NOISE_CENTRES = third_octaves(25.0, 16000.0)
const NOISE_STEP = 0.01
const REL_POINTS = 26                 # 0–0.25 s; last point silent
const PEDAL_POINTS = 51               # 0–0.50 s; last point silent
const NOISE_LONG = (hop = 480, win = 2048)
const NOISE_SHORT = (hop = 480, win = 512)
const NOISE_SHORT_FROM_HZ = 1000.0

# SalamanderGrandPianoV3.sfz reference levels (lines 589, 682, 687)
const SFZ_REL_DB = -37.0
const SFZ_PEDAL_DOWN_DB = -20.0
const SFZ_PEDAL_UP_DB = -19.0
const SFZ_REL_VEL_TRACK = 0.82
const SFZ_REL_HOLD_DECAY_DB_PER_S = 2.0
const SFZ_REL_MAX_HOLD_DECAY_DB = 12.0
const PEDAL_BREATH_RISE_S = 0.030

const NOISE_FLOOR_DB = -200.0
const NOISE_DIR = joinpath(T006, "t057_noises")
const OUT57 = joinpath(ROOT, "data", "t057")

# 30 sampled keys (same minor-third grid as Salamander notes: A0, C1, D#1, ..., C8 = MIDI 21:3:108)
const REL_GRID_KEYS = collect(21:3:108)

function noise_kernels(npoints, fs)
    F = [band_filter(fc, fs) for fc in NOISE_CENTRES]
    return [(band_kernel(F, NOISE_CENTRES, fr.win, fs),
             frame_weights(npoints, fr.hop, fr.win, NOISE_STEP, npoints, fs))
            for fr in (NOISE_LONG, NOISE_SHORT)]
end

"Onset index (1-based) where either channel first reaches -20 dB below peak, backed up by `lead_s`."
function noise_onset(x::AbstractMatrix, fs; thresh_db = -20.0, lead_s = 0.005)
    pk = maximum(abs, x)
    pk == 0 && return 1
    thr = pk * exp10(thresh_db / 20)
    idx = findfirst(i -> max(abs(x[i, 1]), abs(x[i, 2])) >= thr, 1:size(x, 1))
    on = idx === nothing ? 1 : idx
    return max(1, on - round(Int, lead_s * fs))
end

"Fit [C, B, T] linear band powers of stereo signal `x` starting at `on`."
function fit_noise_bands(x::AbstractMatrix, fs, on::Integer, npoints::Integer, K;
                         gain_db::Float64 = 0.0, subtract_energy = nothing, taper_from::Int = 0)
    g2 = exp10(gain_db / 10)
    P = zeros(Float64, 2, length(NOISE_CENTRES), npoints)
    for c in 1:2
        sig = Float64.(view(x, :, c))
        targets = map(enumerate(zip((NOISE_LONG, NOISE_SHORT), K))) do (fi, (fr, (Q, W)))
            E = band_envelopes(sig, fs, on, npoints, NOISE_CENTRES; hop = fr.hop, win = fr.win) .* g2
            if subtract_energy !== nothing
                sub = subtract_energy[c][fi]
                for idx in eachindex(E)
                    isnan(E[idx]) && continue
                    E[idx] = max(E[idx] - sub[idx], 0.0)
                end
            end
            if taper_from > 0
                for j in taper_from:npoints
                    u = (j - taper_from) / max(1, npoints - taper_from)
                    w = cospi(0.5 * u)^2
                    E[:, j] .*= w
                end
            end
            fr === NOISE_SHORT && (E[NOISE_CENTRES .< NOISE_SHORT_FROM_HZ, :] .= NaN)
            (E, Q, W)
        end
        a = fit_band_power(targets; iters = 400)
        a[:, end] .= 0.0                                   # silent endpoint
        P[c, :, :] .= a
    end
    return P
end

"Linear band powers [C, B, T] -> clamped dB."
pow_to_db(P) = max.(10 .* log10.(max.(P, 1e-20)), NOISE_FLOOR_DB)

"""
Fit physical pedal-down string breath excitation `E_breath[K, S, 1, P]` (dB) from `pedalD1.wav`
and `pedalD2.wav`'s tonal tail (0.5–3.0 s) against the piano's actual damped keys and low partials.

Each damped key's low partials (`p <= 4`, `f < 500 Hz`) are measured by a Hann-windowed narrowband
projection on `0.5..3.0 s` after onset, excess power above the local median floor is converted back
to `t = 0` via the slow decay rate and the partial's channel gains `out_gain`, then applied equally
to the non-fast components (`s = 1..3`) so the breath rings with the piano's natural two-stage
decay and stereo radiation.
"""
function fit_pedal_breath(T::PianoTables, pedal_files, fs)
    K, S, P = size(T.freq)
    E = fill(NOISE_FLOOR_DB, K, S, 1, P)
    for k in 1:K, s in 1:S
        E[k, s, 1, npart_of(T, k, s)+1:end] .= 0.0         # invalid partials must be exact 0.0
    end

    t_lo, t_hi = 0.5, 3.0
    n_win = round(Int, (t_hi - t_lo) * fs)
    win = [0.5 - 0.5 * cospi(2 * (i - 1) / n_win) for i in 1:n_win]
    w_sum = sum(win)
    w_norm2 = sum(abs2, win)
    df = fs / n_win
    freqs_fft = (0:n_win÷2) .* df

    # Average power spectrum across takes and channels (with SFZ -20 dB applied)
    g2 = exp10(SFZ_PEDAL_DOWN_DB / 10)
    specs = Vector{Matrix{Float64}}()
    for (x, on) in pedal_files
        i0 = on + round(Int, t_lo * fs)
        i1 = min(size(x, 1), i0 + n_win - 1)
        seg = zeros(n_win, 2)
        len = max(0, i1 - i0 + 1)
        len > 0 && (seg[1:len, :] .= Float64.(view(x, i0:i1, :)))
        Sp = zeros(length(freqs_fft), 2)
        for c in 1:2
            X = rfft(view(seg, :, c) .* win)
            # One-sided power spectrum normalized so a sinusoid A cos(wt) has bin power ~ (A/2)^2 * w_sum^2
            Sp[:, c] .= abs2.(X) .* g2
        end
        push!(specs, Sp)
    end
    # Mean across the takes, sum across the 2 channels: [nfreq]
    S_mean = sum(s[:, 1] .+ s[:, 2] for s in specs) ./ length(specs)

    # Local broadband noise floor (median in ±15 Hz window around each frequency)
    half_bg = round(Int, 15.0 / df)
    function local_floor(bin)
        lo = max(2, bin - half_bg)
        hi = min(length(S_mean), bin + half_bg)
        return quantile(view(S_mean, lo:hi), 0.35)
    end

    # Measure excess tonal amplitude for each damped key's low partials (p <= 4, f < 500 Hz)
    raw_excite = fill(NOISE_FLOOR_DB, K, 4)
    n_active = 0
    for k in 1:K
        T.has_damper[k] || continue
        for p in 1:min(4, T.npart[k])
            f = T.freq[k, 1, p]
            (25.0 <= f < 500.0) || continue
            bin = clamp(round(Int, f / df) + 1, 2, length(S_mean) - 1)
            # Integrate ±1.5 Hz around the partial (covers small tuning differences between takes & model)
            hw = max(1, round(Int, 1.5 / df))
            b0, b1 = max(2, bin - hw), min(length(S_mean), bin + hw)
            fl = local_floor(bin)
            peak_p = maximum(view(S_mean, b0:b1))
            # Only accept genuinely tonal peaks (> 6 dB above local floor)
            peak_p > 4.0 * fl || continue
            excess_bins = sum(max(S_mean[b] - fl, 0.0) for b in b0:b1)
            # For a single-channel real sinusoid a*cos(wt), sum_bins |X|^2 = (a^2 / 2) * (n_win * w_norm2 / 2)?
            # Parseval: sum_{k=0..N-1} |X[k]|^2 = N * sum |w[n] x[n]|^2, so one-sided sum_{k>0} |X[k]|^2 = (N/2) * sum |w[n] x[n]|^2.
            # Thus mean-square of the partial (summed across both channels) over the Hann window is:
            ms_both = (2.0 / (n_win * w_norm2)) * excess_bins
            # Model's mean-square of unit excitation on s=1..3 (prompt, slow, partner) over t_lo..t_hi:
            # Each channel produces Re(sum_{s=1..3} G[c, k, s, p] * exp((-σ[s] + i 2π f[s]) t)).
            # Approximate mean-square over [t_lo, t_hi] using exact time average of non-cross + slow/prompt decay:
            mod_ms = 0.0
            for c in 1:2
                # Evaluate exact deterministic unit-excitation waveform on a 400-point grid over [t_lo, t_hi]
                # weighted by w(t)^2 (fast & exact including beat cancellation between slow & partner!)
                ns = 400
                acc = 0.0; wtot = 0.0
                for j in 1:ns
                    u = (j - 0.5) / ns
                    t = t_lo + u * (t_hi - t_lo)
                    wv = (0.5 - 0.5 * cospi(2u))^2
                    val = 0.0
                    for s in 1:min(3, S)
                        p <= npart_of(T, k, s) || continue
                        z = T.out_gain[c, k, s, p] * exp((-T.decay[k, s, p] + 2π * im * T.freq[k, s, p]) * t)
                        val += real(z)
                    end
                    acc += wv * val * val
                    wtot += wv
                end
                mod_ms += acc / wtot
            end
            mod_ms > 1e-30 || continue
            amp = sqrt(ms_both / mod_ms)
            edb = 20 * log10(max(amp, 1e-12))
            if edb > -120.0
                raw_excite[k, p] = edb
                n_active += 1
            end
        end
    end

    # Gentle register smoothing (keep active keys only, prevent single-string spikes)
    for k in 1:K, p in 1:4
        edb = raw_excite[k, p]
        edb > NOISE_FLOOR_DB + 1.0 || continue
        for s in 1:min(3, S)
            p <= npart_of(T, k, s) || continue
            E[k, s, 1, p] = edb
        end
    end
    @printf("pedal breath: %d damped key-partials excited (f < 500 Hz)\n", n_active)
    return E
end

"Render the physical pedal-down string breath alone for `nsamples` at `fs` (exact same recurrence as engine)."
function render_breath(T::PianoTables, E_breath::Array{Float64,4}, nsamples::Integer;
                       fs = T.fs_ref, rise_s = PEDAL_BREATH_RISE_S)
    K, S, _, P = size(E_breath)
    nch = nchannels(T)
    y = zeros(Float64, nsamples, nch)
    L = rise_s * fs
    for k in 1:K
        T.has_damper[k] || continue
        any_on = false
        for s in 1:S, p in 1:npart_of(T, k, s)
            E_breath[k, s, 1, p] > -199.0 && (any_on = true; break)
        end
        any_on || continue
        for s in 1:S, p in 1:npart_of(T, k, s)
            edb = E_breath[k, s, 1, p]
            edb > -199.0 || continue
            amp = exp10(edb / 20)
            c_step = exp((-T.decay[k, s, p] + 2π * im * T.freq[k, s, p]) / fs) - 1
            zr, zi = 0.0, 0.0
            ur, ui = amp, 0.0
            if L <= 0
                zr = amp; ur = 0.0
            end
            cr, ci = real(c_step), imag(c_step)
            g1r, g1i = real(T.out_gain[1, k, s, p]), imag(T.out_gain[1, k, s, p])
            g2r, g2i = real(T.out_gain[2, k, s, p]), imag(T.out_gain[2, k, s, p])
            for n in 0:nsamples-1
                y[n+1, 1] += g1r * zr - g1i * zi
                y[n+1, 2] += g2r * zr - g2i * zi
                zr, zi = zr + cr * zr - ci * zi, zi + cr * zi + ci * zr
                if L > 0 && n < ceil(Int, L)
                    ur, ui = ur + cr * ur - ci * ui, ui + cr * ui + ci * ur
                    r = contact_share(n, L)
                    zr += r * ur; zi += r * ui
                    ur -= r * ur; ui -= r * ui
                end
            end
        end
    end
    return y
end

function fit_noises()
    T, _ = build_tables6(; attack = false, noises = false)
    fs = Float64(FS)

    # 1. Key release (rel1..rel88)
    Krel = noise_kernels(REL_POINTS, fs)
    rel_all = zeros(Float64, 88, 2, length(NOISE_CENTRES), REL_POINTS)
    t_rel = @elapsed Threads.@threads :greedy for k in 1:88
        x, fs_w = read_wav(joinpath(SAMPLES, "rel$(k).wav"))
        @assert fs_w == FS
        on = noise_onset(x, fs)
        rel_all[k, :, :, :] .= fit_noise_bands(x, fs, on, REL_POINTS, Krel; gain_db = SFZ_REL_DB)
    end
    @printf("fit rel1–88: %.1f s\n", t_rel)

    # Smooth locally over ±1 key onto the 30-key minor-third grid (reduces single-take mic variance)
    Kr = length(REL_GRID_KEYS)
    rel_grid = zeros(Float64, Kr, 2, length(NOISE_CENTRES), REL_POINTS)
    for (j, midi) in enumerate(REL_GRID_KEYS)
        k = midi - FIRST_KEY + 1
        nb = max(1, k - 1):min(88, k + 1)
        rel_grid[j, :, :, :] .= dropdims(sum(view(rel_all, nb, :, :, :); dims = 1); dims = 1) ./ length(nb)
        rel_grid[j, :, :, end] .= 0.0
    end

    # 2. Pedal up (pedalU1, pedalU2)
    Kped = noise_kernels(PEDAL_POINTS, fs)
    pu_list = map(("pedalU1.wav", "pedalU2.wav")) do fn
        x, fs_w = read_wav(joinpath(SAMPLES, fn))
        @assert fs_w == FS
        on = noise_onset(x, fs)
        fit_noise_bands(x, fs, on, PEDAL_POINTS, Kped; gain_db = SFZ_PEDAL_UP_DB)
    end
    pu_pow = (pu_list[1] .+ pu_list[2]) ./ 2
    pu_pow[:, :, end] .= 0.0

    # 3. Pedal down physical string breath (from 0.5–3.0 s tonal tail of pedalD1, pedalD2)
    pd_raw = map(("pedalD1.wav", "pedalD2.wav")) do fn
        x, fs_w = read_wav(joinpath(SAMPLES, fn))
        @assert fs_w == FS
        (x, noise_onset(x, fs))
    end
    E_breath = fit_pedal_breath(T, pd_raw, fs)

    # Calibrate overall breath level so rendered 0.5–3.0 s RMS matches pedalD1/2 (at -20 dB)
    y_breath = render_breath(T, E_breath, round(Int, 3.2 * fs); fs)
    i0, i1 = round(Int, 0.5 * fs), round(Int, 3.0 * fs)
    rms_mod = sqrt(sum(abs2, view(y_breath, i0:i1, :)) / ((i1 - i0 + 1) * 2))
    g_amp = exp10(SFZ_PEDAL_DOWN_DB / 20)
    rms_rec = sqrt(sum(sum(abs2, view(x, on + i0 - 1 : min(size(x, 1), on + i1 - 1), :)) /
                       (max(1, min(size(x, 1), on + i1 - 1) - (on + i0 - 1) + 1) * 2)
                       for (x, on) in pd_raw) / length(pd_raw)) * g_amp
    corr_db = 20 * log10(rms_rec / max(rms_mod, 1e-12))
    @printf("pedal breath 0.5–3.0 s RMS: rec=%.1f dB, raw_model=%.1f dB, calibration=%.2f dB\n",
            20 * log10(rms_rec), 20 * log10(max(rms_mod, 1e-12)), corr_db)
    for idx in eachindex(E_breath)
        if E_breath[idx] > -199.0 && E_breath[idx] != 0.0
            E_breath[idx] = min(E_breath[idx] + corr_db, 60.0)
        end
    end
    y_breath = render_breath(T, E_breath, round(Int, 0.6 * fs); fs)

    # Compute breath's band energies on 0–0.5 s so pedal-down mechanical thump doesn't double-count it
    sub_e = [[band_envelopes(view(y_breath, :, c), fs, 1, PEDAL_POINTS, NOISE_CENTRES; hop = fr.hop, win = fr.win)
              for fr in (NOISE_LONG, NOISE_SHORT)] for c in 1:2]
    pd_list = map(pd_raw) do (x, on)
        fit_noise_bands(x, fs, on, PEDAL_POINTS, Kped;
                        gain_db = SFZ_PEDAL_DOWN_DB, subtract_energy = sub_e, taper_from = 36)
    end
    pd_pow = (pd_list[1] .+ pd_list[2]) ./ 2
    pd_pow[:, :, end] .= 0.0

    # Report levels
    rel_db = pow_to_db(rel_grid)
    pd_db = pow_to_db(pd_pow)
    pu_db = pow_to_db(pu_pow)
    @printf("rel peak band power: %.1f dB; pedalD thump peak: %.1f dB; pedalU peak: %.1f dB\n",
            maximum(rel_db), maximum(pd_db), maximum(pu_db))

    rm(NOISE_DIR; recursive = true, force = true)
    write_model(NOISE_DIR;
        tensors = Dict(
            "noise.band_hz" => Float32.(NOISE_CENTRES),
            "noise.release_keys" => UInt8.(REL_GRID_KEYS),
            "noise.release_power_db" => Float32.(rel_db),
            "noise.pedal_down_power_db" => Float32.(pd_db),
            "noise.pedal_up_power_db" => Float32.(pu_db),
            "noise.pedal_breath_excite_db" => Float32.(E_breath),
        ),
        manifest = Dict(
            "architecture" => "t057-noises",
            "step_s" => NOISE_STEP,
            "release_vel_track" => SFZ_REL_VEL_TRACK,
            "release_hold_decay_db_per_s" => SFZ_REL_HOLD_DECAY_DB_PER_S,
            "release_max_hold_decay_db" => SFZ_REL_MAX_HOLD_DECAY_DB,
            "pedal_breath_rise_s" => PEDAL_BREATH_RISE_S,
            "license" => "CC-BY-4.0",
            "sources" => [Dict("name" => "Salamander Grand Piano V3", "author" => "Alexander Holm",
                               "license" => "CC-BY-3.0", "url" => "https://sfzinstruments.github.io/pianos/salamander")],
            "description" => "T-057: parametric key-release, pedal thump, and physical pedal-down string breath fitted to Salamander V3",
        ))
    println("wrote $(NOISE_DIR)")
    for f in readdir(NOISE_DIR)
        @printf("  %-24s %6.1f kB\n", f, filesize(joinpath(NOISE_DIR, f)) / 1000)
    end
end

function check_noises()
    T, _ = build_tables6(; attack = true, noises = true)
    T_clean = with_noises(T, nothing)
    fs = Float64(FS)
    mkpath(OUT57)

    # 1. Key release reconstruction error (sampled across keyboard; attack off so release isn't masked in shared RNG diff)
    T_rel_only = with_attack(T, nothing)
    T_rel_clean = with_noises(T_rel_only, nothing)
    rel_errs = Float64[]
    rel_keys_check = [21, 33, 45, 57, 60, 69, 81, 93, 105]
    for midi in rel_keys_check
        k = midi - FIRST_KEY + 1
        x, _ = read_wav(joinpath(SAMPLES, "rel$(k).wav"))
        on = noise_onset(x, fs)
        g = exp10(SFZ_REL_DB / 20)
        N = round(Int, 0.30 * fs)
        # Render key strike + immediate release (hold=0, vel=127) minus no-noise render
        ev = [Event(0, ON, midi, 127.0), Event(0, OFF, midi)]
        y_rel = render_events(T_rel_only, ev, N) .- render_events(T_rel_clean, ev, N)
        rec = zeros(N, 2)
        len = min(N, size(x, 1) - on + 1)
        rec[1:len, :] .= Float64.(view(x, on:on+len-1, :)) .* g
        for c in 1:2
            Re = band_envelopes(rec[:, c], fs, 1, 25, NOISE_CENTRES; hop = 480, win = 2048)
            Me = band_envelopes(y_rel[:, c], fs, 1, 25, NOISE_CENTRES; hop = 480, win = 2048)
            push!(rel_errs, envelope_error(Re, Me))
        end
    end

    # 2. Pedal up reconstruction error
    pu_errs = Float64[]
    N_pu = round(Int, 0.55 * fs)
    # Press pedal silently? No: pedal_down at t=0, wait 6s, then pedal_up at t=6s minus no-noise;
    # or just trigger pedal_down at 0, pedal_up at 10 samples (breath hasn't risen) -> isolate pedal_up
    ev_pu = [Event(0, PEDAL_DOWN), Event(1, PEDAL_UP)]
    y_pu = render_events(T, ev_pu, N_pu)
    for fn in ("pedalU1.wav", "pedalU2.wav")
        x, _ = read_wav(joinpath(SAMPLES, fn))
        on = noise_onset(x, fs)
        g = exp10(SFZ_PEDAL_UP_DB / 20)
        rec = zeros(N_pu, 2)
        len = min(N_pu, size(x, 1) - on + 1)
        rec[1:len, :] .= Float64.(view(x, on:on+len-1, :)) .* g
        for c in 1:2
            Re = band_envelopes(rec[:, c], fs, 1, 50, NOISE_CENTRES; hop = 480, win = 2048)
            Me = band_envelopes(y_pu[:, c], fs, 2, 50, NOISE_CENTRES; hop = 480, win = 2048)
            push!(pu_errs, envelope_error(Re, Me))
        end
    end

    # 3. Pedal down (thump + breath) reconstruction error on 0–0.5 s and 0.5–3.0 s
    pd_early_errs = Float64[]; pd_late_errs = Float64[]
    N_pd = round(Int, 3.2 * fs)
    y_pd = render_events(T, [Event(0, PEDAL_DOWN)], N_pd)
    for fn in ("pedalD1.wav", "pedalD2.wav")
        x, _ = read_wav(joinpath(SAMPLES, fn))
        on = noise_onset(x, fs)
        g = exp10(SFZ_PEDAL_DOWN_DB / 20)
        rec = zeros(N_pd, 2)
        len = min(N_pd, size(x, 1) - on + 1)
        rec[1:len, :] .= Float64.(view(x, on:on+len-1, :)) .* g
        for c in 1:2
            Re = band_envelopes(rec[:, c], fs, 1, 50, NOISE_CENTRES; hop = 480, win = 2048)
            Me = band_envelopes(y_pd[:, c], fs, 1, 50, NOISE_CENTRES; hop = 480, win = 2048)
            push!(pd_early_errs, envelope_error(Re, Me))
            Rl = band_envelopes(rec[:, c], fs, round(Int, 0.5 * fs), 25, NOISE_CENTRES; hop = 4800, win = 8192)
            Ml = band_envelopes(y_pd[:, c], fs, round(Int, 0.5 * fs), 25, NOISE_CENTRES; hop = 4800, win = 8192)
            push!(pd_late_errs, envelope_error(Rl, Ml))
        end
    end

    @printf("\nT-057 reconstruction band-envelope error (energy-weighted, median dB):\n")
    @printf("  key release (9 keys across A0–A7, 0–0.25 s): %.2f dB\n", quantile(rel_errs, 0.5))
    @printf("  pedal up    (pedalU1/2, 0–0.50 s):           %.2f dB\n", quantile(pu_errs, 0.5))
    @printf("  pedal down  (pedalD1/2, 0–0.50 s):           %.2f dB\n", quantile(pd_early_errs, 0.5))
    @printf("  pedal down  (pedalD1/2, 0.5–3.0 s breath):   %.2f dB\n", quantile(pd_late_errs, 0.5))

    # Write short listening clips in data/t057/ (normalized modestly for ear inspection)
    s(t) = round(Int, t * FS)
    # 1. Dry pedal down (3 s) then pedal up (1.5 s)
    y_ped = render_events(T, [Event(s(0.2), PEDAL_DOWN), Event(s(3.2), PEDAL_UP)], s(4.8))
    write_wav(joinpath(OUT57, "pedal_down_then_up.wav"), y_ped .* 8.0, FS)  # +18 dB boosted so quiet pedal is easy to audition
    # 2. Isolated C4 & A1 & C6 note releases (with vs without noises)
    ev_rel_clip = Event[
        Event(s(0.1), ON, 33, 95.0), Event(s(0.7), OFF, 33),
        Event(s(1.6), ON, 60, 95.0), Event(s(2.2), OFF, 60),
        Event(s(3.1), ON, 84, 95.0), Event(s(3.7), OFF, 84),
    ]
    y_r_on = render_events(T, ev_rel_clip, s(4.8))
    y_r_off = render_events(T_clean, ev_rel_clip, s(4.8))
    write_wav(joinpath(OUT57, "releases_off_then_on.wav"), vcat(y_r_off, zeros(s(0.5), 2), y_r_on), FS)
    # 3. Fast repeated C4 notes (with noises)
    ev_rep = Event[]
    for i in 0:9
        push!(ev_rep, Event(s(0.1 + 0.16i), ON, 60, 85.0), Event(s(0.1 + 0.16i + 0.10), OFF, 60))
    end
    write_wav(joinpath(OUT57, "repeated_c4.wav"), render_events(T, ev_rep, s(3.0)), FS)
    println("wrote listening clips in $(OUT57)")
end

function main57(args)
    mode = isempty(args) ? "fit" : args[1]
    mode == "fit" ? fit_noises() : mode == "check" ? check_noises() : error("unknown mode $mode (fit, check)")
end

if abspath(PROGRAM_FILE) == @__FILE__
    main57(ARGS)
end
