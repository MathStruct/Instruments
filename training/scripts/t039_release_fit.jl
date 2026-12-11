# T-039: the release fit. Damped decay rates from Salamander's string-release samples
# (`harmL/S/V3<note>`, 23 keys A0–D#6, 3 layers), decisions H1–H5 (maintainer, Dec 2026) on
# docs/backlog/piano/t-039-release-fit.md.
#
#   julia --project=training -t 4 training/scripts/t039_release_fit.jl fit     # analysis, law, check (~1 min)
#   julia --project=training -t 4 training/scripts/t039_release_fit.jl build   # = t007 build with the law
#
# `fit` needs the Salamander samples. Output: training/results/salamander/t039_damper.csv (per
# sample, mic and partial), t039_samples.csv (per sample and mic: onset, residual),
# t039_damper.toml (the law; `t007_reference_piano.jl build` reads it), renders in data/t039/.

include(joinpath(@__DIR__, "t007_reference_piano.jl"))

using InstrumentsTraining.Piano.ReleaseFit
using InstrumentsTraining.Piano.ReleaseFit: huber_line

const OUT39 = joinpath(ROOT, "data", "t039")
const HARM_NOTES = [n * string(o) for o in 0:6 for n in ("C", "D#", "F#", "A")
                    if 21 <= note_midi(n * string(o)) <= 87]
const HARM_LAYERS = ("L", "S", "V3")
const PERIODS = 6            # envelope windows: 6 periods of f0 (a damped T60 of 0.4 s needs short windows)
const SPAN_DB = 30.0         # H2: the rate over the first 30 dB after the onset
const WITHIN_DB = 40.0       # the law uses partials within 40 dB of the sample's strongest …
const MIN_SPAN_DB = 20.0     # … whose fitted span covers at least 20 dB (a quiet release reaches the residual early)
const REG39 = (("A0–G#2", 21, 44), ("A2–B3", 45, 59), ("C4–F#5", 60, 78), ("G5–D#6", 79, 87))

struct PartialRow
    note::String
    layer::String
    ch::Int
    n::Int
    f::Float64
    sigma::Float64       # damped rate (1/s), NaN if not measurable
    level::Float64       # dB at the first frame after the onset
    drop::Float64        # dB the fitted span covers
    npoints::Int
    free::Float64        # the reference's free (slow) rate
    rms_law::Float64     # envelope RMS (dB) over the fitted frames: the law's rate, the placeholder's
    rms_ph::Float64
end

struct SampleRow
    note::String
    layer::String
    ch::Int
    t0::Float64          # damping onset in the file (s)
    slope::Float64       # broadband slope after the onset (dB/s)
    res1::Float64        # broadband level 1 s after the onset, relative to the onset (dB)
    res_slope::Float64   # broadband slope 0.6–1.4 s after the onset (dB/s)
end

"RMS (dB) of a line at rate σ through the first fitted frame against the envelope over the fitted frames."
function line_rms(t, e, t1, idx, σ)
    isempty(idx) && return NaN
    m = e[idx[1]] .- 20 / log(10) * σ .* (t[idx] .- t1)
    return sqrt(sum(abs2, m .- e[idx]) / length(idx))
end

function analyse(T, note, layer)
    x, fs = read_wav(joinpath(SAMPLES, "harm$(layer)$(note).wav"))
    k = note_midi(note); i = k - FIRST_KEY + 1
    m = T.npart[i]
    freqs = T.freq[i, 1, 1:m]; f0 = freqs[1]
    # onset from both mics together (one damper)
    t, L = level_db(vec(sum(abs2.(Float64.(x)); dims = 2)) .|> sqrt, fs)
    o = damping_onset(t, L)
    prow = PartialRow[]; srow = SampleRow[]
    for c in 1:size(x, 2)
        xc = Float64.(x[:, c])
        tc, Lc = level_db(xc, fs)
        at(τ) = (j = searchsortedfirst(tc, τ); j <= length(Lc) ? Lc[j] : NaN)
        sel = findall(τ -> o.t0 + 0.6 <= τ <= o.t0 + 1.4, tc)
        rs = length(sel) > 10 ? huber_line(tc[sel], Lc[sel])[2] : NaN
        push!(srow, SampleRow(note, layer, c, o.t0, o.slope_after, at(o.t0 + 1.0) - at(o.t0), rs))
        e = partial_envelopes(xc, fs, 1, freqs, f0; periods = PERIODS)
        w = e.window / fs
        for n in 1:m
            env = 20log10.(e.amp[:, n] .+ 1e-30)
            r = damped_rate(e.t, env, 20log10(e.floor[n] + 1e-30), o.t0; window_s = w, span_db = SPAN_DB)
            σlaw = T.damped[i, 2, n]
            rl = rp = NaN
            if isfinite(r.sigma)
                i1 = findfirst(>=(o.t0 + w / 2), e.t)
                idx = i1:i1+r.npoints-1
                rl = line_rms(e.t, env, e.t[i1], idx, σlaw)
                rp = line_rms(e.t, env, e.t[i1], idx, max(T.decay[i, 2, n], log(1000) / DAMPED_T60))
            end
            lev = (i1 = findfirst(>=(o.t0 + w / 2), e.t); i1 === nothing ? NaN : env[i1])
            push!(prow, PartialRow(note, layer, c, n, freqs[n], r.sigma, lev, r.drop_db, r.npoints, T.decay[i, 2, n], rl, rp))
        end
    end
    return prow, srow
end

t60(σ) = 3log(10) / σ
q(v, p) = (v = sort(filter(isfinite, collect(v))); isempty(v) ? NaN : v[clamp(round(Int, p * (length(v) - 1)) + 1, 1, length(v))])

function analyse_all(T)
    jobs = [(n, l) for n in HARM_NOTES for l in HARM_LAYERS]
    res = Vector{Any}(undef, length(jobs))
    Threads.@threads :greedy for j in eachindex(jobs)
        res[j] = analyse(T, jobs[j]...)
    end
    return vcat(first.(res)...), vcat(last.(res)...)
end

"The rows the law is fitted to: measured, and within `WITHIN_DB` of the sample's strongest partial."
function law_rows(prow)
    top = Dict{Tuple{String,String,Int},Float64}()
    for r in prow
        isfinite(r.level) && (top[(r.note, r.layer, r.ch)] = max(get(top, (r.note, r.layer, r.ch), -Inf), r.level))
    end
    return [r for r in prow if isfinite(r.sigma) && r.drop >= MIN_SPAN_DB && r.level > top[(r.note, r.layer, r.ch)] - WITHIN_DB]
end

function fit()
    C = curves(); samples = load_samples38()
    T0, _ = build_tables(samples, C; law = nothing)          # frequencies and free rates (independent of the law)
    t = @elapsed (prow, _) = analyse_all(T0)
    rows = law_rows(prow)
    law = fit_damper_law([note_midi(r.note) for r in rows], [r.f for r in rows], [r.sigma for r in rows])
    open(DAMPER_LAW, "w") do io
        println(io, "# T-039: damper law from Salamander's harmL/S/V3 release samples (CC BY 4.0). Written by t039_release_fit.jl fit.")
        TOML.print(io, damper_law_dict(law))
    end
    # the check with the law in the tables
    T, _ = build_tables(samples, C; law)
    prow, srow = analyse_all(T)
    @printf("fit: %d samples × 2 mics, %d partial rates (%d used for the law), %.0f s\n",
            length(HARM_NOTES) * length(HARM_LAYERS), count(r -> isfinite(r.sigma), prow), length(rows), t)
    open(joinpath(T006, "t039_damper.csv"), "w") do io
        println(io, "note,layer,channel,n,f_hz,sigma_damped,t60_damped_s,level_db,drop_db,npoints,sigma_free,sigma_law,rms_law_db,rms_placeholder_db")
        for r in prow
            @printf(io, "%s,%s,%d,%d,%.3f,%.4f,%.4f,%.2f,%.2f,%d,%.5f,%.4f,%.3f,%.3f\n", r.note, r.layer, r.ch, r.n, r.f,
                    r.sigma, t60(r.sigma), r.level, r.drop, r.npoints, r.free, damper_rate(law, note_midi(r.note), r.f),
                    r.rms_law, r.rms_ph)
        end
    end
    open(joinpath(T006, "t039_samples.csv"), "w") do io
        println(io, "note,layer,channel,onset_s,slope_db_per_s,residual_1s_db,residual_slope_db_per_s")
        for r in srow
            @printf(io, "%s,%s,%d,%.3f,%.1f,%.1f,%.1f\n", r.note, r.layer, r.ch, r.t0, r.slope, r.res1, r.res_slope)
        end
    end
    println("wrote t039_damper.toml, t039_damper.csv, t039_samples.csv in $(T006)")
    report(law, prow, srow)
    listen(T, T0)
end

function report(law, prow, srow)
    println("\n### Damper law: a(k), b(k) and the damped T60 (s) it gives at partials 1, 4, 8, 16\n")
    println("| key | a | b | T60 n=1 | n=4 | n=8 | n=16 | measured T60 n=1–4: median [p10, p90] | rates used |")
    println("| --- | --- | --- | --- | --- | --- | --- | --- | --- |")
    used = law_rows(prow)
    for (j, k) in enumerate(law.keys)
        note = HARM_NOTES[findfirst(n -> note_midi(n) == k, HARM_NOTES)]
        fs_ = [r.f for r in prow if r.note == note && r.ch == 1]
        tl(n) = n <= length(fs_) ? @sprintf("%.2f", t60(damper_rate(law, k, fs_[n]))) : "–"
        ms = [t60(r.sigma) for r in prow if r.note == note && r.n <= 4 && isfinite(r.sigma)]
        @printf("| %s | %.2f | %.2f | %s | %s | %s | %s | %.2f [%.2f, %.2f] | %d |\n", note, law.a[j], law.b[j], tl(1), tl(4), tl(8),
                tl(16), q(ms, 0.5), q(ms, 0.1), q(ms, 0.9), count(r -> r.note == note, used))
    end
    println("\n### Per register: law vs measured, onset, residual\n")
    println("| keys | log ratio measured/law of the rate: median abs (dB of T60) | envelope RMS over the fitted span (dB): law / placeholder | broadband slope after the onset (dB/s) | level 1 s after the onset (dB) | residual slope 0.6–1.4 s (dB/s) |")
    println("| --- | --- | --- | --- | --- | --- |")
    for (name, lo, hi) in REG39
        rs = [r for r in used if lo <= note_midi(r.note) <= hi]
        isempty(rs) && continue
        lr = [abs(20log10(r.sigma / damper_rate_row(law, r))) for r in rs]
        ss = [s for s in srow if lo <= note_midi(s.note) <= hi]
        @printf("| %s | %.1f | %.1f / %.1f | %.0f [%.0f, %.0f] | %.0f [%.0f, %.0f] | %.0f [%.0f, %.0f] |\n", name, med(lr),
                med(r.rms_law for r in rs), med(r.rms_ph for r in rs),
                med(s.slope for s in ss), q([s.slope for s in ss], 0.1), q([s.slope for s in ss], 0.9),
                med(s.res1 for s in ss), q([s.res1 for s in ss], 0.1), q([s.res1 for s in ss], 0.9),
                med(s.res_slope for s in ss), q([s.res_slope for s in ss], 0.1), q([s.res_slope for s in ss], 0.9))
    end
    println("\n### Layers: median damped T60 of partials 1–8 (s), L / S / V3\n")
    for (name, lo, hi) in REG39
        v = [med(t60(r.sigma) for r in used if lo <= note_midi(r.note) <= hi && r.layer == l && r.n <= 8) for l in HARM_LAYERS]
        @printf("- %s: %.2f / %.2f / %.2f\n", name, v...)
    end
    ons = [s.t0 for s in srow if s.ch == 1]
    @printf("\nonset in the files: median %.2f s [%.2f, %.2f]\n", med(ons), minimum(ons), maximum(ons))
end

damper_rate_row(law, r) = damper_rate(law, note_midi(r.note), r.f)

"Renders: a held C2, C4 and A4 released after 1 s, with the placeholder and then with the law."
function listen(T, T0)
    mkpath(OUT39)
    s(t) = round(Int, t * FS)
    for note in ("C2", "C4", "A4")
        k = note_midi(note)
        ev = [Event(0, ON, k, 80.0), Event(s(1.0), OFF, k)]
        y0 = render_events(T0, ev, 3FS); y = render_events(T, ev, 3FS)
        pk = max(maximum(abs, y0), maximum(abs, y))
        write_wav(joinpath(OUT39, "release_$(note)_placeholder_then_fitted.wav"),
                  vcat(y0, zeros(FS ÷ 2, 2), y) ./ max(pk / 0.5, 1.0), FS)
    end
    println("\nrenders in $(OUT39)")
end

function main39(args)
    mode = isempty(args) ? "fit" : args[1]
    mode == "fit" ? fit() : mode == "build" ? build() : error("unknown mode $mode (fit, build)")
end

if abspath(PROGRAM_FILE) == @__FILE__
    main39(ARGS)
end
