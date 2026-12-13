# julia --project=training -t 8 training/scripts/t092_uncoupled.jl fit|export|check
module T092
using InstrumentsTraining.Piano.PianoModelFile: validate_piano_model
using InstrumentsTraining.Piano.PhysicalPiano
using InstrumentsTraining.Piano.PhysicalFit
using InstrumentsTraining.NoteFit: STFTLoss
using InstrumentsTraining.NoteAnalysis: find_onset
using InstrumentsTraining.Wav: read_wav
using FFTW: rfft, irfft
using LinearAlgebra: BLAS, dot
using Statistics: mean
using Printf, TOML, Optimisers, Random
include("t060_phantom.jl")
import .T060.T058
import InstrumentsTraining.Piano.PhysicalFit as PF

const FS = 48000
const VERSION_DATE = "2026-12-13"
const BASS = filter(<=(42), T061_TRAIN_KEYS)
const SOURCE_DIR = joinpath(T058.ROOT, "models/piano/salamander-c5-physical/2026-12-10")
const MODEL_DIR = joinpath(T058.ROOT, "models/piano/salamander-c5-physical-uncoupled", VERSION_DATE)
path(dir, name) = joinpath(dir, "t092_" * name)
splitinfo() = Dict(
    "train_keys" => T061_TRAIN_KEYS,
    "train_layers" => T061_TRAIN_LAYERS,
    "held_out_keys" => T061_HELD_OUT_KEYS,
    "held_out_layers" => T061_HELD_OUT_LAYERS,
)
function check_split(info)
    assert_no_leakage(info["train_keys"], info["train_layers"])
    all(info[k] == v for (k, v) in splitinfo()) || error("checkpoint split differs from T-061")
end

"""Collapse the T-061 coupled physical model to 1 effective string × 2 polarisations (fast q=1,
slow q=2) with feed-forward soundboard (coupled_soundboard_modes = 0) and Weinreich prompt
initialisation for q=1."""
function initial_model()
    raw = validate_piano_model(SOURCE_DIR)
    m = T058.physical_from_f32_tensors(raw.tensors, raw.manifest)
    sb0 = m.soundboard
    y0 = sb0.y0
    keys = map(m.keys) do k
        ns = k.n_strings
        np = k.n_partials
        f = zeros(1, 2, np)
        si = zeros(1, 2, np)
        sd = zeros(1, 2, np)
        bg = zeros(1, 2, np)
        for p in 1:np, q in 1:2
            f[1, q, p] = exp(mean(log.(view(k.freq_hz, 1:ns, q, p))))
            g_eff = sqrt(ns) * mean(view(k.bridge_gamma, 1:ns, q, p))
            bg[1, q, p] = g_eff
            sd_v = mean(view(k.sigma_damped, 1:ns, q, p))
            sd[1, q, p] = sd_v
            si_base = mean(view(k.sigma_int, 1:ns, q, p))
            if q == 1
                # Prompt stage includes bridge radiation loss 0.5 * y0 * gamma_eff^2.
                si[1, q, p] = clamp(si_base + 0.5 * y0 * g_eff^2, 1e-4, 0.95 * sd_v)
            else
                si[1, q, p] = clamp(si_base, 1e-4, 0.95 * sd_v)
            end
        end
        H = k.hammer
        H1 = HammerParams(
            H.mass_kg, H.felt_k, H.felt_p, H.felt_alpha,
            H.strike_pos, max(0.012, H.width_ratio), H.pol_angle, H.uc_felt_scale,
        )
        KeyPhysical(k.midi, 1, k.has_damper, ns * k.modal_mass_kg, np, f, si, sd, bg, H1)
    end
    out_re = copy(sb0.out_re)
    out_im = copy(sb0.out_im)
    for j in 1:sb0.n_coupled
        μ = sb0.bridge_mu[j]
        if μ > 0
            out_re[:, j] .*= μ
            out_im[:, j] .*= μ
        end
    end
    sb = SoundboardModal(
        y0, 0, copy(sb0.freq_hz), copy(sb0.sigma), zeros(length(sb0.freq_hz)),
        out_re, out_im, copy(sb0.direct_gain),
    )
    PhysicalPianoModel(keys, sb, m.velocity_law;
        half_pedal_start = m.half_pedal_start,
        half_pedal_end = m.half_pedal_end,
        strings = :uncoupled)
end

function save_model(dir, m, origin)
    sb, law = m.soundboard, m.velocity_law
    params = merge(splitinfo(), Dict(
        "license" => "CC-BY-4.0",
        "sources" => origin["sources"],
        "strings" => "uncoupled",
        "velocity_law" => Dict("v_min" => law.v_min, "v_max" => law.v_max, "gamma" => law.gamma),
        "direct_gain" => sb.direct_gain,
        "y0" => sb.y0,
        "n_coupled" => sb.n_coupled,
        "half_pedal_start" => m.half_pedal_start,
        "half_pedal_end" => m.half_pedal_end,
    ))
    header = (:midi, :n_strings, :has_damper, :modal_mass_kg, :n_partials, :f0_hz, :B,
        :freq_hz, :sigma_int, :sigma_damped, :bridge_gamma, fieldnames(HammerParams)...)
    tuning = T058.rows("t058_keys.csv")
    T058.csvwrite(path(dir, "keys.csv"), header, [(
        k.midi, k.n_strings, k.has_damper, k.modal_mass_kg,
        k.n_partials, tuning[k.midi-20].f0_hz, tuning[k.midi-20].B,
        (T058.pack(vec(x)) for x in (k.freq_hz, k.sigma_int, k.sigma_damped, k.bridge_gamma))...,
        (getfield(k.hammer, n) for n in fieldnames(HammerParams))...,
    ) for k in m.keys])
    T058.csvwrite(path(dir, "soundboard.csv"), (:freq, :sigma, :mu, :re1, :re2, :im1, :im2),
        zip(sb.freq_hz, sb.sigma, sb.bridge_mu, eachrow(sb.out_re)..., eachrow(sb.out_im)...))
    open(io -> TOML.print(io, params; sorted = true), path(dir, "params.toml"), "w")
end

function readrows(file)
    lines = readlines(file)
    names = Tuple(Symbol.(split(first(lines), ',')))
    [NamedTuple{names}(Tuple(split(line, ','))) for line in lines[2:end]]
end

function load_model(dir; phantom = nothing)
    d = TOML.parsefile(path(dir, "params.toml"))
    check_split(d)
    v = d["velocity_law"]
    law = VelocityLaw(v["v_min"], v["v_max"], v["gamma"])
    br = readrows(path(dir, "soundboard.csv"))
    col(s) = parse.(Float64, getproperty.(br, s))
    sb = SoundboardModal(d["y0"], d["n_coupled"], col(:freq), col(:sigma), col(:mu),
        permutedims(hcat(col(:re1), col(:re2))), permutedims(hcat(col(:im1), col(:im2))), d["direct_gain"])
    rows = readrows(path(dir, "keys.csv"))
    keys = map(rows) do r
        ns, np = parse(Int, r.n_strings), parse(Int, r.n_partials)
        modes(s) = reshape(T058.unpack(r[s]), ns, 2, np)
        H = HammerParams((T058.number(r[f]) for f in fieldnames(HammerParams))...)
        KeyPhysical(parse(Int, r.midi), ns, parse(Bool, r.has_damper), T058.number(r.modal_mass_kg),
            np, modes(:freq_hz), modes(:sigma_int), modes(:sigma_damped), modes(:bridge_gamma), H)
    end
    PhysicalPianoModel(keys, sb, law;
        half_pedal_start = d["half_pedal_start"],
        half_pedal_end = d["half_pedal_end"],
        phantom = phantom,
        strings = :uncoupled)
end

function recording(dir, key, layer, n)
    assert_no_leakage([key], [layer])
    x, fs = read_wav(joinpath(dir, "$(T058.note(key))v$(layer).wav"))
    fs == FS && size(x, 2) == 2 || error("expected 48 kHz stereo")
    onset = minimum(find_onset(view(x, :, c), fs) for c in 1:2)
    onset + n - 1 <= size(x, 1) || error("short recording at key $key, layer $layer")
    x[onset:onset+n-1, :]
end

function targets(clips, n, keys)
    result = Vector{Tuple{STFTLoss,STFTLoss,Float64}}(undef, length(clips))
    Threads.@threads for i in eachindex(clips)
        key = keys[clips[i].midi-20]
        max_hz = clamp(1.15 * maximum(key.freq_hz[1, 1, :]), 2500.0, 16000.0)
        L, R = ntuple(c -> STFTLoss(view(clips[i].audio, 1:n, c); nffts = (512, 2048, 8192),
            fs = FS, noise_halfwidth = 60, max_hz = max_hz, span_edges = (0.3,)), 2)
        active = 0
        total = 0
        for obj in (L, R), r in obj.res
            for j in axes(r.target, 2), k in 1:r.nbins
                total += 1
                r.target[k, j] > log(max(r.floor[k], r.eps) * 1.5 + r.eps) && (active += 1)
            end
        end
        weight = 1.0 / clamp(active / max(total, 1), 0.08, 1.0)
        result[i] = (L, R, weight * 0.25)
    end
    result
end

hann(n) = 0.5 .- 0.5cospi.(2 .* (0:n-1) ./ (n - 1))
spectrum(audio, start, w) = rfft(view(audio, start:start+length(w)-1, :) .* w, 1)
stereopower(X) = vec(sum(abs2, X; dims = 2))
function add_power_grad!(dy, start, w, X, dPower)
    d = X .* dPower
    d[1, :] .*= 2
    iseven(length(w)) && (d[end, :] .*= 2)
    @views dy[start:start+length(w)-1, :] .+= (length(w) .* w) .* irfft(d, length(w), 1)
end

function feature_target(clip, obj, key)
    w = hann(min(FS ÷ 2, size(clip.audio, 1)))
    hz = (0:length(w)÷2) .* (FS / length(w))
    bins = findall(>=(20), hz)
    loghz = log.(hz[bins])
    power = stereopower(spectrum(clip.audio, 1, w))[bins]
    centroid = dot(loghz, power) / (sum(power) + eps())
    N = 8192
    win = hann(N)
    fl1 = obj[1].res[end].floor .^ 2
    fl2 = obj[2].res[end].floor .^ 2
    floor_st = fl1 .+ fl2
    bands = [b-1:b+1 for b in round.(Int, key.freq_hz[1, 1, :] .* (N / FS)) .+ 1 if 2 <= b <= N ÷ 2]
    frames = NamedTuple[]
    for tc in (0.09, 0.25, 0.65, 1.45)
        start = round(Int, tc * FS - N / 2) + 1
        (start >= 1 && start + N - 1 <= size(clip.audio, 1)) || continue
        P = abs2.(spectrum(clip.audio, start, win))
        active = UnitRange{Int}[]
        ref_log = Tuple{Float64,Float64}[]
        fl_band = Tuple{Float64,Float64}[]
        for band in bands
            f1 = sum(fl1[band]) + 1e-24
            f2 = sum(fl2[band]) + 1e-24
            p1 = sum(view(P, band, 1))
            p2 = sum(view(P, band, 2))
            if (p1 > 4 * f1 || p2 > 4 * f2)
                push!(active, band)
                push!(ref_log, (0.5 * log(p1 + f1), 0.5 * log(p2 + f2)))
                push!(fl_band, (f1, f2))
            end
        end
        isempty(active) || push!(frames, (; start, active, ref_log, fl_band))
    end
    spans = NamedTuple[]
    for (a, b) in ((0.09, 0.25), (0.4, 1.8))
        first_i, last_i = round.(Int, (a * FS - N / 2, b * FS - N / 2)) .+ 1
        (first_i >= 1 && last_i + N - 1 <= size(clip.audio, 1)) || continue
        pa, pb = (stereopower(spectrum(clip.audio, t, win)) for t in (first_i, last_i))
        active = filter(band -> min(sum(pa[band]), sum(pb[band])) > 4 * sum(floor_st[band]) + eps(), bands)
        fl_band = [sum(floor_st[band]) + 1e-24 for band in active]
        rates = [log((sum(pa[band]) + fl) / (sum(pb[band]) + fl)) / (2 * (b - a)) for (band, fl) in zip(active, fl_band)]
        isempty(active) || push!(spans, (; first = first_i, last = last_i, dt = b - a, active, fl_band, rates))
    end
    (; w, bins, loghz, centroid, win, frames, spans)
end

function feature_loss_grad!(dy, a, f; include_partials = true)
    X = spectrum(a, 1, f.w)
    p = stereopower(X)
    total = sum(p[f.bins]) + eps()
    centroid = dot(f.loghz, p[f.bins]) / total
    e = centroid - f.centroid
    loss = 0.15 * e^2
    dp = zero(p)
    dp[f.bins] .= (0.30 * e / total) .* (f.loghz .- centroid)
    add_power_grad!(dy, 1, f.w, X, dp)
    include_partials || return loss
    nf = length(f.frames)
    if nf > 0
        δ = 0.05
        for fr in f.frames
            Xfr = spectrum(a, fr.start, f.win)
            Pfr = abs2.(Xfr)
            dP = zeros(size(Pfr))
            scale = 0.25 / (nf * length(fr.active) * 2)
            for (band, rlog, flb) in zip(fr.active, fr.ref_log, fr.fl_band)
                for c in 1:2
                    E = sum(view(Pfr, band, c)) + flb[c]
                    err = 0.5 * log(E) - rlog[c]
                    h = hypot(δ, err)
                    loss += scale * (h - δ)
                    dP[band, c] .+= scale * (err / h) * (0.5 / E)
                end
            end
            add_power_grad!(dy, fr.start, f.win, Xfr, dP)
        end
    end
    for span in f.spans
        xa, xb = (spectrum(a, t, f.win) for t in (span.first, span.last))
        pa, pb = stereopower(xa), stereopower(xb)
        da, db = zero(pa), zero(pb)
        for (band, flb, target) in zip(span.active, span.fl_band, span.rates)
            a2, b2 = sum(pa[band]) + flb, sum(pb[band]) + flb
            e = log(a2 / b2) / (2span.dt) - target
            scale = 0.015 / length(span.active)
            loss += scale * (hypot(0.25, e) - 0.25)
            de = scale * e / (hypot(0.25, e) * 2span.dt)
            da[band] .+= de / a2
            db[band] .-= de / b2
        end
        add_power_grad!(dy, span.first, f.win, xa, da)
        add_power_grad!(dy, span.last, f.win, xb, db)
    end
    loss
end

function stage!(p, x, stage, steps, clips, objectives, forces, batch, history, checkpoint)
    steps == 0 && return x
    a = PF.layout(p)
    lr = (0.03, 0.025, 0.012)[stage]
    opt = Optimisers.setup(Optimisers.Adam(lr), x)
    order = shuffle(MersenneTwister(92 + stage), eachindex(clips))
    batch = min(batch, length(order))
    features = [feature_target(c, obj, p.base.keys[c.midi-20]) for (c, obj) in zip(clips, objectives)]
    started = time()
    for step in 1:steps
        ids = [order[mod1((step - 1) * batch + j, length(order))] for j in 1:batch]
        m = unpack_physical_model(p, x)
        grads = Vector{Tuple{Int,NoteGrad}}(undef, batch)
        losses = zeros(batch)
        feature_losses = zeros(batch)
        Threads.@threads for j in eachindex(ids)
            i = ids[j]
            clip = clips[i]
            key = m.keys[clip.midi-20]
            L, R, w_stft = objectives[i]
            if stage == 3
                r = board_forward_and_grad(m.soundboard, forces[i], L, R, FS)
                value = r.loss * w_stft
                g = NoteGrad(key, m.soundboard)
                g.dout_re .= r.dout_re .* w_stft
                g.dout_im .= r.dout_im .* w_stft
                g.ddirect_gain .= r.ddirect_gain .* w_stft
                r = (; loss = value)
            else
                tr = render_single_note_trace(key, m.soundboard, m.velocity_law, clip.vel, L.len, FS;
                    strings = :uncoupled)
                value, dy = PF.stereo_loss(tr.audio, L, R)
                value *= w_stft
                dy .*= w_stft
                feature_losses[j] = feature_loss_grad!(dy, tr.audio, features[i]; include_partials = (stage == 2))
                g = backprop_single_note(tr.trace, dy)
                r = (; loss = value)
            end
            grads[j] = (clip.midi, g)
            losses[j] = r.loss
        end
        reg = regularization_loss_and_grad(p, x; w_smooth = 5e-4, w_dev = 5e-4, w_board = 1e-10)
        gradient = pullback_physical_param(p, x, grads) ./ batch .+ reg.grad
        if stage == 1
            curves = reshape(view(gradient, a.curves), length(p.knots), :)
            curves[:, 8:end] .= 0
        elseif stage == 3
            gradient[1:first(a.direct)-1] .= 0
        end
        loss = sum(losses) / batch
        isfinite(loss) && all(isfinite, gradient) || error("nonfinite objective in stage $stage step $step")
        law = m.velocity_law
        elapsed = time() - started
        push!(history, (stage, step, loss, sum(feature_losses) / batch, reg.loss, law.v_min, law.v_max, law.gamma, elapsed))
        if step == 1 || step % 10 == 0 || step == steps
            @printf("stage %d step %3d/%d STFT %.5f feat %.5f reg %.5g velocity (%.3f %.3f %.3f) %.1fs\n",
                stage, step, steps, loss, sum(feature_losses) / batch, reg.loss, law.v_min, law.v_max, law.gamma, elapsed)
            flush(stdout)
        end
        Optimisers.adjust!(opt, lr * (0.05 + 0.95 * (1 + cospi((step - 1) / steps)) / 2))
        opt, x = Optimisers.update!(opt, x, gradient)
        (step % 10 == 0 || step == steps) && checkpoint(x)
    end
    x
end

function fit(steps, batch; dry = false)
    assert_no_leakage(T061_TRAIN_KEYS, T061_TRAIN_LAYERS)
    p = PhysicalCurveParam(initial_model(); n_dev_partials = 12)
    m = p.base
    n = 2FS
    ids = [(k, l, v) for k in T061_TRAIN_KEYS for (l, v) in zip(T061_TRAIN_LAYERS, T061_TRAIN_VELOCITIES)]
    dry && (ids = ids[[1, end]])
    dir = dry ? "" : T058.sample_directory("A0v1.wav")
    clips = map(ids) do (midi, layer, vel)
        audio = dry ? render_single_note_trace(m.keys[midi-20], m.soundboard, m.velocity_law,
            vel, n, FS; strings = :uncoupled).audio : recording(dir, midi, layer, n)
        (; midi, vel, audio)
    end
    function train(resultdir)
        x = pack_physical_param(p)
        origin = TOML.parsefile(T058.out("params.toml"))
        history = Tuple[]
        function checkpoint(x)
            dest = path(resultdir, "checkpoint.toml")
            mktemp(resultdir) do temp, io
                laststage, laststep = isempty(history) ? (0, 0) : last(history)[1:2]
                TOML.print(io, merge(splitinfo(), Dict("theta" => x, "stage" => laststage, "step" => laststep)))
                close(io)
                Base.Filesystem.rename(temp, dest)
            end
            T058.csvwrite(path(resultdir, "history.csv"),
                (:stage, :step, :train_stft, :partial_and_centroid, :regularization, :v_min, :v_max, :gamma, :elapsed_s), history)
        end
        if steps[1] > 0
            x = stage!(p, x, 1, steps[1], clips, targets(clips, min(n, FS ÷ 2), m.keys), nothing, batch, history, checkpoint)
        end
        if steps[2] + steps[3] > 0
            obj = targets(clips, n, m.keys)
            x = stage!(p, x, 2, steps[2], clips, obj, nothing, batch, history, checkpoint)
            if steps[3] > 0
                frozen = unpack_physical_model(p, x)
                forces = Vector{Vector{Float64}}(undef, length(clips))
                Threads.@threads for i in eachindex(clips)
                    c = clips[i]
                    forces[i] = render_single_note_trace(frozen.keys[c.midi-20], frozen.soundboard,
                        frozen.velocity_law, c.vel, n, FS; strings = :uncoupled).bridge_force
                end
                x = stage!(p, x, 3, steps[3], clips, obj, forces, batch, history, checkpoint)
            end
        end
        checkpoint(x)
        save_model(resultdir, unpack_physical_model(p, x), origin)
        dry && check_energy(load_model(resultdir))
    end
    dry ? mktempdir(train) : train(T058.RESULTS)
end

function export_model(; dir = T058.sample_directory("A0v1.wav"), results = T058.RESULTS, out_dir = MODEL_DIR)
    assert_no_leakage(T061_TRAIN_KEYS, T058.LAYERS)
    T058.LAYERS == T061_TRAIN_LAYERS && T058.VELOCITIES == T061_TRAIN_VELOCITIES || error("attack split mismatch")
    assert_no_leakage(BASS, T060.EVAL_LAYERS)
    m = load_model(results)
    table = T060.fit_modes(m, dir, BASS)
    T060.save_phantom_toml(path(results, "phantom.toml"), table;
        provenance = Dict("train_keys" => BASS, "train_layers" => T060.EVAL_LAYERS))
    model = load_model(results; phantom = T060.load_phantom_config(path(results, "phantom.toml")))
    T058.export_model(; dir, model, out_dir, key_rows = readrows(path(results, "keys.csv")),
        attack_keys = T061_TRAIN_KEYS, version = VERSION_DATE,
        model_name = "salamander-c5-physical-uncoupled",
        extra_tasks = ["T-061", "T-092"])
end

function check_energy(model)
    ks = [model.keys[midi-20] for midi in (21, 48, 60, 84)]
    st = PhysicalState(PhysicalPianoModel(ks, model.soundboard, model.velocity_law; strings = :uncoupled), FS)
    apply_event!(st, PhysicalEvent(1, PHYS_SUSTAIN, 0, 1.0))
    set_mode_state!(st, 48, 1, 1, 1, 0.0, 0.01)
    set_mode_state!(st, 21, 1, 2, 1, 0.0, 0.01)
    prev = initial = mechanical_energy(st)
    for t in 1:2048
        step_sample!(st)
        now = mechanical_energy(st)
        now <= prev + 1e-13 * initial || error("passivity failed at sample $t: $now > $prev")
        prev = now
    end
end

function check(dir = MODEL_DIR; results = T058.RESULTS)
    raw = validate_piano_model(dir)
    raw.manifest["format_version"] == 10 || error("expected v10")
    raw.manifest["strings"] == "uncoupled" || error("expected uncoupled")
    raw.manifest["coupled_soundboard_modes"] == 0 || error("expected 0 coupled board modes")
    "T-092" in raw.manifest["fit"]["tasks"] || error("missing T-092 provenance")
    check_split(TOML.parsefile(path(results, "params.toml")))
    meta = TOML.parsefile(path(results, "phantom.toml"))
    assert_no_leakage(meta["train_keys"], meta["train_layers"])
    meta["train_keys"] == BASS && meta["train_layers"] == T060.EVAL_LAYERS || error("incorrect phantom fit grid")
    grid = Int.(raw.tensors["attack.keys"])
    db = raw.tensors["attack.power_db"]
    for k in setdiff(grid, T061_TRAIN_KEYS)
        l = T061_TRAIN_KEYS[clamp(searchsortedlast(T061_TRAIN_KEYS, k), 1, length(T061_TRAIN_KEYS))]
        r = T061_TRAIN_KEYS[clamp(searchsortedfirst(T061_TRAIN_KEYS, k), 1, length(T061_TRAIN_KEYS))]
        w = r == l ? 0.0 : (k - l) / (r - l)
        i, j, h = searchsortedfirst.(Ref(grid), (k, l, r))
        @views expected = Float32.((1 - w) .* db[:, j, :, :, :] .+ w .* db[:, h, :, :, :])
        db[:, i, :, :, :] == expected || error("unexpected attack interpolation at MIDI $k")
    end
    check_energy(T058.physical_from_f32_tensors(raw.tensors, raw.manifest))
    println("Validated v10 uncoupled model, training split, attack interpolation, and passive decays.")
end

function main(args)
    BLAS.set_num_threads(1)
    isempty(args) && error("usage: t092_uncoupled.jl fit|export|check")
    cmd, opts = first(args), args[2:end]
    if cmd == "fit"
        steps = [80, 260, 140]
        batch, dry = 24, false
        while !isempty(opts)
            opt = popfirst!(opts)
            if opt == "--dry-run"
                dry = true
            elseif opt in ("--steps1", "--steps2", "--steps3")
                steps[parse(Int, last(opt, 1))] = parse(Int, popfirst!(opts))
            elseif opt == "--batch"
                batch = parse(Int, popfirst!(opts))
            else
                error("unknown fit option $opt")
            end
        end
        all(>=(0), steps) && batch > 0 || error("invalid step or batch count")
        fit(steps, batch; dry)
    elseif cmd == "export" && isempty(opts)
        export_model()
    elseif cmd == "check" && isempty(opts)
        check()
    else
        error("usage: t092_uncoupled.jl fit [--steps1 N --steps2 N --steps3 N --batch N --dry-run] | export | check")
    end
end
end

if abspath(PROGRAM_FILE) == @__FILE__
    T092.main(ARGS)
end
