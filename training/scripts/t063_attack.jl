# T-063: the parametric attack — the knock and ring after the strike as band noise, decided
# with T-012 (maintainer, 2026-12-07); docs/backlog/piano/t-063-parametric-attack.md.
#
#   julia --project=training -t 4 training/scripts/t063_attack.jl fit     # band powers per sample (~5 min)
#   julia --project=training -t 4 training/scripts/t063_attack.jl check   # the attack against T-012's targets (~10 min)
#
# Needs T-012's residuals (`t012_soundboard.jl residual`, data/t012/) and the Salamander samples.
# Output: training/results/salamander/t063_attack/ (the table, CC BY 4.0), t063_check.csv;
# renders in data/t063/renders/.

include(joinpath(@__DIR__, "t012_analyse.jl"))

using InstrumentsTraining.Attack
using InstrumentsTraining.ReferencePiano: AttackTable, with_attack, PianoTables
using InstrumentsTraining: write_model, read_model

const ATTACK_STEP = 0.01                 # s between the envelope's points …
const ATTACK_POINTS = 51                 # … 0–0.5 s; the last is silent
const LONG = (hop = 480, win = 2048)     # analysis frames, centred 0, 10, …, 500 ms after the strike
const SHORT = (hop = 480, win = 512)     # … and short ones for the knock, from SHORT_FROM_HZ
const SHORT_FROM_HZ = 1000.0
const ATTACK_DIR = joinpath(T006, "t063_attack")
const OUT63 = joinpath(ROOT, "data", "t063")

"The frame kernels at 48 kHz: (Q, W) for the long and the short frames."
function kernels(fs)
    F = [band_filter(fc, fs) for fc in CENTRES]
    return [(band_kernel(F, CENTRES, fr.win, fs), frame_weights(ATTACK_POINTS, fr.hop, fr.win, ATTACK_STEP, ATTACK_POINTS, fs))
            for fr in (LONG, SHORT)]
end

"One sample and mic: the residual's band energies between its partials in both frame sets, and the fitted band powers [B, T]."
function fit_sample(q, c, K)
    freqs = [p.f for p in q.info[c].fits]
    r = q.r[:, c]
    targets = map(zip((LONG, SHORT), K)) do (fr, (Q, W))
        E = masked_band_envelopes(r, q.fs, q.on, ATTACK_POINTS, CENTRES, freqs; hop = fr.hop, win = fr.win,
                                  halfwidth = 2q.fs / fr.win)
        fr === SHORT && (E[CENTRES.<SHORT_FROM_HZ, :] .= NaN)
        (E, Q, W)
    end
    return fit_band_power(targets; iters = 400)
end

"The table [V, K', C, B, T] in dB from the fits by (key, layer); a missing layer from the neighbouring keys' (mean in dB)."
function table_from(fits, skeys)
    P = fill(NaN, length(LAYERS), length(skeys), 2, length(CENTRES), ATTACK_POINTS)
    for ((k, L), a) in fits
        P[findfirst(==(L), LAYERS), findfirst(==(k), skeys), :, :, :] .= a
    end
    for v in eachindex(LAYERS), j in eachindex(skeys)
        isnan(P[v, j, 1, 1, 1]) || continue
        nb = [jj for jj in (j - 1, j + 1) if 1 <= jj <= length(skeys) && !isnan(P[v, jj, 1, 1, 1])]
        P[v, j, :, :, :] .= sum(P[v, jj, :, :, :] for jj in nb) ./ length(nb)
        @printf("  %s v%d: from its neighbours\n", midi_name12(skeys[j]), LAYERS[v])
    end
    return P
end

midi_name12(k) = ("C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B")[mod(k, 12)+1] * string(k ÷ 12 - 1)

function fit()
    qs = load_all()
    K = kernels(qs[1].fs)
    fits = Dict{Tuple{Int,Int},Array{Float64,3}}()
    lk = ReentrantLock()
    t = @elapsed Threads.@threads :greedy for q in qs
        a = cat((fit_sample(q, c, K) for c in 1:2)...; dims = 3)          # [B, T, C]
        d = permutedims(10log10.(max.(a, 1e-20)), (3, 1, 2))              # [C, B, T]
        lock(lk) do
            fits[(q.key, q.vel)] = d
        end
    end
    @printf("fit: %d samples in %.0f s\n", length(qs), t)
    skeys = sort(unique(q.key for q in qs))
    P = table_from(fits, skeys)
    rm(ATTACK_DIR; recursive = true, force = true)
    write_model(ATTACK_DIR; tensors = Dict("attack.keys" => UInt8.(skeys), "attack.band_hz" => Float32.(CENTRES),
                                          "attack.power_db" => Float16.(max.(P, -200.0))),
                manifest = Dict("architecture" => "t063-attack", "step_s" => ATTACK_STEP, "layers" => LAYERS,
                                "license" => "CC-BY-4.0",
                                "sources" => [Dict("name" => "Salamander Grand Piano V3", "author" => "Alexander Holm",
                                                   "license" => "CC-BY-3.0", "url" => "https://sfzinstruments.github.io/pianos/salamander")],
                                "description" => "T-063: band powers (dB re unit-power noise) of the residual's attack, [V, K', C, B, T]"))
    println("wrote $(ATTACK_DIR)")
    println("\n### The attack's energy per register (dB re the loudest band-point, median over samples and mics)\n")
    println("| register | 0–50 ms | 50–150 ms | 150–300 ms | 300–500 ms | loudest band |")
    println("| --- | --- | --- | --- | --- | --- |")
    for (rn, k1, k2) in REGISTERS12
        vs = [d for ((k, _), d) in fits if k1 <= k <= k2]
        span(a, b) = med(10log10(sum(exp10.(d[c, :, a:b] ./ 10)) / maximum(exp10.(d[c, :, :] ./ 10))) for d in vs for c in 1:2)
        lb = med(CENTRES[argmax(vec(sum(exp10.(d[c, :, :] ./ 10); dims = 2)))] for d in vs for c in 1:2)
        @printf("| %s | %.1f | %.1f | %.1f | %.1f | %.0f Hz |\n", rn, span(1, 5), span(6, 15), span(16, 30), span(31, 50), lb)
    end
end

"The table from `ATTACK_DIR`, at the keys `keep` (all by default)."
function load_attack(; drop = nothing)
    m = read_model(ATTACK_DIR)
    keys_ = Int.(m.tensors["attack.keys"]); P = Float64.(m.tensors["attack.power_db"])
    sel = drop === nothing ? eachindex(keys_) : findall(!=(drop), keys_)
    return AttackTable(keys_[sel], Float64.(m.tensors["attack.band_hz"]), m.manifest["step_s"], P[:, sel, :, :, :])
end

function check()
    T, _ = build_tables()
    qs = load_all()
    A = load_attack()
    ton = onsets38()
    byk = Dict((q.key, q.vel) => q for q in qs)
    res = Vector{Any}(undef, length(qs))
    mkpath(joinpath(OUT63, "renders"))
    Threads.@threads :greedy for j in eachindex(qs)
        q = qs[j]; fs = q.fs; N = size(q.rec, 1)
        k = q.key; v = layer_vel(q.vel)
        ev = [Event(round(Int, ton[(q.note, q.vel)] * fs), ON, k, v)]
        y = render_events(T, ev, N)
        yP = render_events(with_attack(T, A), ev, N)
        yL = render_events(with_attack(T, load_attack(; drop = k)), ev, N)    # this key from its neighbours only
        nb = get(byk, (k - 3, q.vel), get(byk, (k + 3, q.vel), nothing))
        pre = round(Int, 0.002fs)
        out = Any[]
        for c in 1:2
            a = zeros(N)                                    # T-012's candidate A: the neighbour's residual
            if nb !== nothing
                seg = nb.r[nb.on-pre:end, c]
                for i in eachindex(seg)
                    t = (i - pre - 1) / fs
                    w = t <= A_FADE[1] ? 1.0 : t >= A_FADE[2] ? 0.0 : cospi((t - A_FADE[1]) / (A_FADE[2] - A_FADE[1]) / 2)^2
                    d = q.on - pre + i - 1
                    1 <= d <= N && (a[d] = w * seg[i])
                end
            end
            env(x, fr, st) = band_envelopes(x, fs, st, fr.n, CENTRES; hop = fr.hop, win = fr.win)
            rec = q.rec[:, c]
            Re = env(rec, EARLY_FRAMES, q.on); Rl = env(rec, LATE_FRAMES, q.on + round(Int, 0.3fs))
            for (cn, m) in (("none", y[:, c]), ("P", yP[:, c]), ("P_loo", yL[:, c]), ("A", y[:, c] .+ a))
                (cn == "A" && nb === nothing) && continue
                Me = env(m, EARLY_FRAMES, q.on); Ml = env(m, LATE_FRAMES, q.on + round(Int, 0.3fs))
                push!(out, (; c, cand = cn, early = envelope_error(Re, Me), late = envelope_error(Rl, Ml),
                            early_u = envelope_error(Re, Me; weighted = false), late_u = envelope_error(Rl, Ml; weighted = false)))
            end
        end
        if (q.note, q.vel) in RENDER_CASES
            for (nm, sig) in (("recording", q.rec), ("reference", y), ("reference+P", yP), ("P", yP .- y))
                write_wav(joinpath(OUT63, "renders", "$(q.note)v$(q.vel)_$(nm).wav"), sig, fs; bits = 32, float = true)
            end
        end
        res[j] = (; q.note, q.vel, q.key, out)
    end
    open(joinpath(T006, "t063_check.csv"), "w") do io
        println(io, "note,velocity,channel,candidate,err_0_300ms_db,err_300ms_2s_db,err_0_300ms_unweighted_db,err_300ms_2s_unweighted_db")
        for r in res, o in r.out
            @printf(io, "%s,%d,%d,%s,%.3f,%.3f,%.3f,%.3f\n", r.note, r.vel, o.c, o.cand, o.early, o.late, o.early_u, o.late_u)
        end
    end
    for (title, f) in (("energy-weighted", o -> o.early), ("every cell alike", o -> o.early_u))
        println("\n### Band-envelope error 0–0.3 s against the recording ($title, dB), median over samples and mics\n")
        println("| register | none | + P | + P (key left out) | + A (T-012) |")
        println("| --- | --- | --- | --- | --- |")
        for (rn, k1, k2) in (REGISTERS12..., ("all", 21, 108))
            os = [o for r in res if k1 <= r.key <= k2 for o in r.out]
            e(cn) = med(f(o) for o in os if o.cand == cn)
            @printf("| %s | %.2f | %.2f | %.2f | %.2f |\n", rn, e("none"), e("P"), e("P_loo"), e("A"))
        end
    end
    println("\n### 0.3–2 s (energy-weighted): none / + P\n")
    for (rn, k1, k2) in (REGISTERS12..., ("all", 21, 108))
        os = [o for r in res if k1 <= r.key <= k2 for o in r.out]
        @printf("- %s: %.2f / %.2f\n", rn, med(o.late for o in os if o.cand == "none"), med(o.late for o in os if o.cand == "P"))
    end
    println("\nrenders in $(joinpath(OUT63, "renders"))")
end

function main63(args)
    mode = isempty(args) ? "fit" : args[1]
    mode == "fit" ? fit() : mode == "check" ? check() : error("unknown mode $mode (fit, check)")
end

if abspath(PROGRAM_FILE) == @__FILE__
    main63(ARGS)
end
