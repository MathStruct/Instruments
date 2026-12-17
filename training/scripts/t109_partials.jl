# T-109, measurement only: how many partials the low bass needs, and whether the missing energy
# lies at the partials at all; docs/backlog/piano/t-109-missing-string-energy.md.
#
#   julia --project=training -t 8 training/scripts/t109_partials.jl measure        # partials above the fits, energy by place, band levels per cap
#   julia --project=training -t 8 training/scripts/t109_partials.jl export DIR     # cost models DIR/p<cap>/ for crates/piano/examples/bass_cost.rs
#
# Needs T-012's residuals (data/t012/). Output: training/results/salamander/t109_*.csv (CC BY 4.0).
# No shipped model changes: the extension is a linear fit per partial with T-038's decay laws held.

include(joinpath(@__DIR__, "t108_attack_noise.jl"))

using FFTW: rfft
using LinearAlgebra: dot, norm
using InstrumentsTraining.Piano.ReferencePiano: rates, NoisesTable, DB_FLOOR, NKEYS

const KEYS109 = [21, 24, 27, 30, 33, 36]      # A0 … C2: 60 partials end below about 5.5 kHz
const CAPS = [60, 75, 90, 105, 120]
const TOP_HZ = 8000.0
const LINE_WIN = 32768                        # 0.68 s; Blackman–Harris: ±4 bins = ±5.9 Hz
const SNR_DB = 10.0                           # a line counts from here above the local floor
const BANDS109 = ((1000.0, 2000.0), (2000.0, 3000.0), (3000.0, 5000.0), (5000.0, 8000.0))
const SPANS109 = ((0.0, 0.3), (0.3, 1.5))

ton_sample(q, ton) = round(Int, ton[(q.note, q.vel)] * q.fs) + 1     # 1-based: the sample an event at the onset sounds from

"Power spectrum of `LINE_WIN` samples from 20 ms after the strike."
function line_spectrum(x, fs, t0)
    a = t0 + round(Int, 0.02fs)
    return abs2.(rfft(x[a:a+LINE_WIN-1] .* blackman_harris(LINE_WIN)))
end

"Level over the local floor (dB, 0–30) of every bin of a summed spectrum: against the median within ±40 Hz."
function line_snr(P, fs)
    h = round(Int, 40 / (fs / LINE_WIN)); n = min(length(P), round(Int, 1.1TOP_HZ / (fs / LINE_WIN)))
    return [clamp(10log10(P[i] / med(P[max(1, i - h):min(end, i + h)])), 0.0, 30.0) for i in 1:n]
end

"""
One key's partials over all its samples (`Ss`: their `line_snr`): frequencies `n => f`. A single B
does not describe them (D#1's 52nd lies 28 Hz below the curve), so this follows the series: the
path through the mean level over the floor with the smoothest change of its distance from the curve
(Viterbi over distance and its step from partial to partial, 1-bin grid, `BEND` dB per bin of bend).
"""
const BEND = 4.0
const N1 = 5                                  # the path starts here, on the curve
function follow(Ss, fs, f0, B)
    df = fs / LINE_WIN; S = sum(Ss) ./ length(Ss)
    lo, hi, D = -400, 120, 12                 # distance (bins) and its largest step per partial
    ns = N1:findlast(n -> mode_freq(f0, B, n) < 1.08TOP_HZ, 1:1000)     # the series falls below the curve
    sc(n, o) = (i = round(Int, mode_freq(f0, B, n) / df) + 1 + o; 2 <= i < length(S) ? max(S[i-1], S[i], S[i+1]) : 0.0)
    V = fill(-Inf, hi - lo + 1, 2D + 1); back = Array{Int8}(undef, hi - lo + 1, 2D + 1, length(ns))
    for o in -3:3, d in -1:1
        V[o-lo+1, d+D+1] = sc(N1, o)
    end
    for (j, n) in enumerate(ns)
        j == 1 && continue
        W = fill(-Inf, size(V))
        for d in -D:D, o in lo:hi
            lo <= o - d <= hi || continue
            best, arg = -Inf, 0
            for e in max(-D, d - 3):min(D, d + 3)
                v = V[o-d-lo+1, e+D+1] - BEND * abs(d - e)
                v > best && ((best, arg) = (v, e))
            end
            W[o-lo+1, d+D+1] = best + sc(n, o); back[o-lo+1, d+D+1, j] = arg
        end
        V = W
    end
    o, d = Tuple(argmax(V)) .+ (lo - 1, -D - 1)
    f = Dict{Int,Float64}()
    for j in length(ns):-1:1
        f[ns[j]] = mode_freq(f0, B, ns[j]) + o * df
        j > 1 && ((o, d) = (o - d, Int(back[o-lo+1, d+D+1, j])))
    end
    filter!(p -> p.second < TOP_HZ, f)
    return f
end

"The line of one spectrum nearest the path at `f`: highest bin within ±2, interpolated; and its level over the floor."
function line_at(P, S, fs, f)
    df = fs / LINE_WIN; i0 = round(Int, f / df) + 1; i = i0 - 3 + argmax(P[i0-2:i0+2])
    a, b, c = log.(P[i-1:i+1]); den = a - 2b + c
    return (i - 1 + (den < 0 ? clamp(0.5 * (a - c) / den, -0.5, 0.5) : 0.0)) * df, S[i]
end

"Amplitudes (prompt, slow) at the strike of the partial at `f` with rates `σp, σs`: least-squares fit of one phase to its 0.2 s Hann envelope over 1.5 s; and the envelope's own rate."
function line_amps(x, fs, t0, f, σp, σs)
    L = round(Int, 0.2fs); hop = round(Int, 0.025fs); w = [0.5 - 0.5cospi(2i / L) for i in 0:L-1]; w ./= sum(w)
    starts = t0 + round(Int, 0.006fs) : hop : min(t0 + round(Int, 1.5fs), length(x) - L)
    z = [2 * sum(w[i+1] * x[a+i] * cispi(-2 * f * (a + i - t0) / fs) for i in 0:L-1) for a in starts]
    col(σ) = [sum(w[i+1] * exp(-σ * (a + i - t0) / fs) for i in 0:L-1) for a in starts]
    M = [col(σp) col(σs)]
    function at_phase(φ)                         # one phase, amplitudes ≥ 0: no cancelling pair
        y = real.(cis(-φ) .* z); a = M \ y
        if minimum(a) < 0
            one_(m) = max(dot(m, y) / dot(m, m), 0.0)
            ps = ([one_(M[:, 1]), 0.0], [0.0, one_(M[:, 2])])
            a = ps[argmin([norm(y - M * p) for p in ps])]
        end
        return norm(z - cis(φ) .* (M * a)), a
    end
    φ = argmin(φ -> at_phase(φ)[1], range(0, 2π; length = 73)[1:72])
    a = cis(φ) .* max.(at_phase(φ)[2], 1e-9)
    t = [(s - t0) / fs for s in starts]; e = log.(abs.(z) .+ 1e-12); k = t .<= 0.5
    tm = sum(t[k]) / count(k)
    return a, -sum((t[k] .- tm) .* e[k]) / sum(abs2, t[k] .- tm)
end

"The samples with their partials from 25 up refitted where T-038 placed them more than `OFF_HZ` from the line, and with those above the fits; the lines; the self-check."
const OFF_HZ = 3.0                            # below that: beating strings, which T-038 describes
function extend(samples, qs, ton, C)
    ext = copy(samples); lines = NamedTuple[]; selfcheck = NamedTuple[]; paths = Dict{Int,Dict{Int,Float64}}()
    f38 = Dict((r["note"], parse(Int, r["velocity"]), parse(Int, r["n"])) => num(r, "f_hz") for r in read_csv(PARTIALS38))
    lk = ReentrantLock()
    Threads.@threads :greedy for key in KEYS109
        qk = filter(q -> q.key == key, qs); fs = qk[1].fs
        Ps = [sum(line_spectrum(q.rec[:, c], fs, ton_sample(q, ton)) for c in 1:2) for q in qk]; Ss = [line_snr(P, fs) for P in Ps]
        path = follow(Ss, fs, f0_of(C, key), B_of(C, key))
        for (q, P, S) in zip(qk, Ps, Ss)
            j = findfirst(s -> s.key == key && s.layer == q.vel, samples)
            j === nothing && continue
            s = samples[j]; m = size(s.A, 3); t0 = ton_sample(q, ton); mx = maximum(keys(path))
            A = zeros(ComplexF64, size(s.A, 1), size(s.A, 2), mx); A[:, :, 1:m] .= s.A
            rows = NamedTuple[]; sc = NamedTuple[]
            for n in 25:mx
                f, snr = line_at(P, S, fs, path[n]); σp, σs = rates(C, key, n)
                fits = [line_amps(q.rec[:, c], fs, t0, f, σp, σs) for c in 1:2]
                f0 = get(f38, (q.note, q.vel, n), NaN)
                found = snr >= SNR_DB
                if found && n <= m && abs(f - f0) <= OFF_HZ
                    append!(sc, ((; key, d = 20log10(abs(sum(fits[c][1])) / abs(sum(s.A[c, 1:3, n])))) for c in 1:2))
                elseif found || n > m                # above the fits also the weak ones: a layer may not decide for the others by a gap
                    A[:, :, n] .= 0
                    for c in 1:2
                        A[c, 1, n], A[c, 2, n] = fits[c][1]
                    end
                end
                push!(rows, (; q.note, key, q.vel, n, f, f38 = f0, snr, level = 10log10(sum(abs2, A[:, 1:3, n])), sp = σp, ss = σs, measured = (fits[1][2] + fits[2][2]) / 2))
            end
            lock(lk) do
                paths[key] = path
                ext[j] = SampleFit(s.key, s.layer, A, vcat(s.fb, zeros(mx - m)))
                append!(lines, rows); append!(selfcheck, sc)
            end
        end
    end
    return ext, sort(lines; by = r -> (r.key, r.vel, r.n)), selfcheck, paths
end

"The tables with only the first `np[k]` partials of every key; the rest as `expand` leaves unused ones."
function trimmed(T, np)
    fr, de, da, ex, g = copy(T.freq), copy(T.decay), copy(T.damped), copy(T.excite_db), copy(T.out_gain)
    for i in eachindex(np)
        r = np[i]+1:size(fr, 3)
        fr[i, :, r] .= 0; de[i, :, r] .= 0; da[i, :, r] .= 0; ex[:, i, :, r] .= DB_FLOOR; g[:, i, :, r] .= 0
    end
    return PianoTables(T.fs_ref, T.layer_vel, T.layers, np, T.has_damper, fr, de, da, ex, g, T.contact, T.attack, T.noises)
end

const LOW109 = 1:KEYS109[end]-19              # key indices the extension reaches (A0 … C#2)
"The sampled keys' partials at the followed frequencies (the curves' B puts them elsewhere); beats kept."
function retuned(T, paths)
    fr = copy(T.freq)
    for (k, path) in paths, (n, f) in path, s in axes(fr, 2)
        i = k - 20
        n <= T.npart[i] && fr[i, s, n] > 0 && (fr[i, s, n] += f - T.freq[i, 1, n])
    end
    return PianoTables(T.fs_ref, T.layer_vel, T.layers, T.npart, T.has_damper, fr, T.decay, T.damped, T.excite_db, T.out_gain, T.contact, T.attack, T.noises)
end
"At most `cap` partials on the low keys."
capped(T, cap) = trimmed(T, [i in LOW109 ? min(n, cap) : n for (i, n) in enumerate(T.npart)])
"The low keys' partials below `hz`."
capped_hz(T, hz) = trimmed(T, [i in LOW109 ? min(n, count(f -> 0 < f < hz, T.freq[i, 1, :])) : n for (i, n) in enumerate(T.npart)])

"Energy of a signal per band (rows) and span (columns), Hann frames of 2048."
function band_energy(x, fs, t0; bands = BANDS109)
    W = 2048; hop = 512; w = [0.5 - 0.5cospi(2i / W) for i in 0:W-1]; f = (0:W÷2) .* (fs / W)
    E = zeros(length(bands), length(SPANS109))
    for (k, (ta, tb)) in enumerate(SPANS109), a in t0 + round(Int, ta * fs):hop:t0+round(Int, tb * fs)-W
        a + W - 1 <= length(x) || break
        P = abs2.(rfft(w .* view(x, a:a+W-1)))
        for (b, (lo, hi)) in enumerate(bands)
            E[b, k] += sum(P[lo .<= f .< hi])
        end
    end
    return E
end

"""
Where a band's energy lies in 0.68 s: shares within ±6 Hz of the transverse partials, of the
phantom partials' places (f_a + f_b, b = a or a + 1; not already at a partial) and elsewhere, each
with the share of the bins there (what an even spread would give).
"""
function places(P, fs, trans, fn)
    f = (0:length(P)-1) .* (fs / LINE_WIN)
    phan = [fn(a) + fn(b) for a in 1:75 for b in (a, a + 1)]
    near(v, L) = (i = searchsortedfirst(L, v); min(i <= length(L) ? L[i] - v : Inf, i > 1 ? v - L[i-1] : Inf) <= 6)
    tr = sort(trans); ph = sort(phan)
    map(BANDS109) do (lo, hi)
        s = findall(v -> lo <= v < hi, f)
        t = [near(f[i], tr) for i in s]; p = [near(f[i], ph) for i in s] .& .!t
        e = P[s]; E = sum(e)
        (; trans = sum(e[t]) / E, trans0 = count(t) / length(s), phantom = sum(e[p]) / E, phantom0 = count(p) / length(s))
    end
end

function setup109()
    C = curves(); ton = onsets38(); samples = load_samples38(; fast = true); qs = load_all()
    ext, lines, sc, paths = extend(samples, qs, ton, C)
    return (; C, ton, samples, qs, ext, lines, sc, paths)
end

function measure()
    (; C, ton, samples, qs, ext, lines, sc, paths) = setup109()
    println("### Self-check: this fit against T-038's amplitude at the strike, partials from 25 up where both have the same line (dB)\n")
    for k in KEYS109
        d = [r.d for r in sc if r.key == k]
        isempty(d) || @printf("- %s: median %+.1f, median |d| %.1f (%d)\n", midi_name12(k), med(d), med(abs.(d)), length(d))
    end
    open(joinpath(T006, "t109_lines.csv"), "w") do io
        println(io, "note,key,velocity,n,f_hz,t038_f_hz,snr_db,level_db,sigma_p,sigma_s,sigma_measured")
        for r in lines
            @printf(io, "%s,%d,%d,%d,%.2f,%.2f,%.1f,%.1f,%.3f,%.3f,%.3f\n", r.note, r.key, r.vel, r.n, r.f, r.f38, r.snr, r.level, r.sp, r.ss, r.measured)
        end
    end
    println("\n### The fitted partials' distance from the line (T-038 less the line, Hz, median over the layers) and how many of the lines found were missed by more than $OFF_HZ Hz\n")
    for k in KEYS109
        rs = filter(r -> r.key == k && isfinite(r.f38) && r.snr >= SNR_DB, lines)
        print("- $(midi_name12(k)):")
        for a in 25:5:60
            d = [r.f38 - r.f for r in rs if a <= r.n < a + 5]; isempty(d) || @printf(" n%d %+.1f (%d/%d)", a, med(d), count(>(OFF_HZ), abs.(d)), length(d))
        end
        println()
    end
    println("\n### The shipped model's partials (the curves) less the line, Hz\n")
    for k in KEYS109
        println("- $(midi_name12(k)): ", join((@sprintf("n%d %+.0f", n, mode_freq(f0_of(C, k), B_of(C, k), n) - paths[k][n]) for n in 20:10:60), ", "))
    end
    println("\n### All lines from 25 up: share found ($(SNR_DB) dB over the floor), median measured rate / slow law / prompt law (1/s)\n")
    for k in KEYS109, (lo, hi) in BANDS109
        rs = filter(r -> r.key == k && lo <= r.f < hi, lines); isempty(rs) && continue
        ok = filter(r -> r.snr >= SNR_DB, rs)
        @printf("- %s %.0f–%.0f Hz: %d of %d, n %d–%d", midi_name12(k), lo, hi, length(ok), length(rs), extrema(r.n for r in rs)...)
        isempty(ok) ? println() : @printf(", %.1f / %.1f / %.1f\n", med(r.measured for r in ok), med(r.ss for r in ok), med(r.sp for r in ok))
    end
    T0, _ = build_tables(samples, C; attack = true)
    TX, _ = build_tables(ext, C; attack = true); TX = retuned(TX, paths)
    println("\npartials at A0 … C2: shipped ", [T0.npart[k-20] for k in KEYS109], ", extended ", [TX.npart[k-20] for k in KEYS109])
    Ts = [("shipped", T0); [("cap$c", capped(TX, c)) for c in CAPS]; ("to 5 kHz", capped_hz(TX, 5000.0)); ("all", TX)]
    sel = filter(q -> q.key in KEYS109 && haskey(ton, (q.note, q.vel)), qs)
    res = Vector{Any}(undef, length(sel)); pl = Vector{Any}(undef, length(sel))
    Threads.@threads :greedy for j in eachindex(sel)
        q = sel[j]; fs = q.fs; N = size(q.rec, 1); t0 = ton_sample(q, ton)
        Er = sum(band_energy(q.rec[:, c], fs, t0) for c in 1:2)
        res[j] = map(Ts) do (name, T)
            y = render_events(T, [Event(t0 - 1, ON, q.key, layer_vel(q.vel))], N)
            (; name, d = 10log10.(sum(band_energy(y[:, c], fs, t0) for c in 1:2) ./ Er))
        end
        path = paths[q.key]; fn(n) = n < N1 ? mode_freq(f0_of(C, q.key), B_of(C, q.key), n) : get(path, n, Inf)
        pl[j] = places(sum(line_spectrum(q.rec[:, c], fs, t0) for c in 1:2), fs, [fn(n) for n in 1:maximum(keys(path))], fn)
    end
    open(joinpath(T006, "t109_caps.csv"), "w") do io
        println(io, "note,key,velocity,tables,span,band_lo_hz,band_hi_hz,model_less_recording_db")
        for (q, rs) in zip(sel, res), r in rs, (k, sp) in enumerate(SPANS109), (b, bd) in enumerate(BANDS109)
            @printf(io, "%s,%d,%d,%s,%.1f-%.1f,%.0f,%.0f,%.2f\n", q.note, q.key, q.vel, r.name, sp..., bd..., r.d[b, k])
        end
    end
    for (k, sp) in enumerate(SPANS109)
        println("\n### Model less recording, $(sp[1])–$(sp[2]) s, dB, median over the layers (bands 1–2 / 2–3 / 3–5 / 5–8 kHz)\n")
        println("| key | ", join(first.(Ts), " | "), " |\n|", " --- |"^(length(Ts) + 1))
        for key in KEYS109
            print("| $(midi_name12(key)) |")
            for i in eachindex(Ts)
                print(" ", join((@sprintf("%+.0f", med(r[i].d[b, k] for (q, r) in zip(sel, res) if q.key == key)) for b in eachindex(BANDS109)), " / "), " |")
            end
            println()
        end
    end
    println("\n### Share of the recording's energy at the partials / at the phantoms' places only (in brackets: an even spread)\n")
    println("| key | ", join(("$(Int(lo))–$(Int(hi)) Hz" for (lo, hi) in BANDS109), " | "), " |\n|", " --- |"^(length(BANDS109) + 1))
    for key in KEYS109
        print("| $(midi_name12(key)) |")
        for b in eachindex(BANDS109)
            m(g) = 100med(g(p[b]) for (q, p) in zip(sel, pl) if q.key == key)
            @printf(" %.0f (%.0f) / %.0f (%.0f) %% |", m(p -> p.trans), m(p -> p.trans0), m(p -> p.phantom), m(p -> p.phantom0))
        end
        println()
    end
end

"Cost models: the shipped six layers with the low bass capped at each of CAPS (no golden data: not for shipping)."
function export_cost(dir)
    (; C, ext) = setup109()
    soft = load_samples38(; fast = true, partials_path = SOFT_PARTIALS, fast_path = SOFT_FAST)
    T4, _ = build_tables(ext, C; attack = true)
    T6 = with_soft_layers(ext, soft, C, T4)
    for (cap, T) in [[(string(c), capped(T6, c)) for c in CAPS]; ("5k", capped_hz(T6, 5000.0))]
         P = maximum(T.npart); cut(a) = copy(selectdim(a, ndims(a), 1:P))
        N = noises_table(); b = N.pedal_breath_excite_db
        br = fill(DB_FLOOR, size(b)[1:3]..., P); n = min(P, size(b, 4)); br[:, :, :, 1:n] .= b[:, :, :, 1:n]
        Nx = NoisesTable((f === :pedal_breath_excite_db ? br : getfield(N, f) for f in fieldnames(NoisesTable))...)
        Tc = PianoTables(T.fs_ref, T.layer_vel, T.layers, T.npart, T.has_damper, cut(T.freq), cut(T.decay), cut(T.damped),
                         cut(T.excite_db), cut(T.out_gain), T.contact, T.attack, Nx)
        out = joinpath(dir, "p$cap"); golden, _ = golden_set(Tc)
        write_piano_model(out; tensors = piano_tensors(Tc, C; extra_curves = damper_curves()), manifest = manifest(Tc), golden)
        println("wrote $out: P = $P, partials A0 … C2 ", [Tc.npart[k-20] for k in KEYS109])
    end
end

if abspath(PROGRAM_FILE) == @__FILE__
    mode = isempty(ARGS) ? "measure" : ARGS[1]
    mode == "measure" ? measure() : mode == "export" ? export_cost(ARGS[2]) : error("unknown mode $mode (measure, export DIR)")
end
