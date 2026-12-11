# T-042: hammer contact at the onset. Decisions D1–D6 (maintainer, Dec 2026) on
# docs/backlog/piano/t-042-hammer-contact-onset.md. The contact law and the model build are in
# t007_reference_piano.jl (`contact_law`, `build`); this driver measures and checks.
#
#   julia --project=training -t 4 training/scripts/t042_contact.jl measure  # onset rise per sample → t042_rise.csv (~1 min)
#   julia --project=training -t 4 training/scripts/t042_contact.jl check    # attack level and onset steps (~2 min)
#
# Both need the Salamander samples. Output: training/results/salamander/t042_rise.csv,
# t042_check.csv (CC BY 4.0).

include(joinpath(@__DIR__, "t007_reference_piano.jl"))

using InstrumentsTraining.Piano.ReferencePiano: hann_rise, f0_of

const RISE_CSV = joinpath(T006, "t042_rise.csv")
const CHECK_CSV = joinpath(T006, "t042_check.csv")
const TC_GRID = exp.(range(log(5e-5), log(1e-2), 80))

"2nd-order Butterworth high-pass (RBJ biquad)."
function highpass(x, fc, fs)
    w = 2π * fc / fs; α = sin(w) / sqrt(2); cw = cos(w)
    b0 = (1 + cw) / 2; b1 = -(1 + cw); b2 = b0; a0 = 1 + α; a1 = -2cw; a2 = 1 - α
    y = zeros(length(x)); x1 = x2 = y1 = y2 = 0.0
    for i in eachindex(x)
        v = (b0 * x[i] + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2) / a0
        x2, x1, y2, y1 = x1, x[i], y1, v
        y[i] = v
    end
    return y
end

movavg(x, w) = (c = cumsum(vcat(0.0, x)); [(c[i+1] - c[max(1, i - w + 1)]) / w for i in eachindex(x)])

"""
    rise(x, fs, on) -> (t30, t50, t90) in s

The onset rise of `x` from sample `on` (1-based): the amplitude envelope of `x` high-passed at
500 Hz (so that the bass's periods do not ripple it) and smoothed over 0.5 ms; times from its
10 % point to its 30, 50 and 90 % points, relative to its peak within 30 ms of the onset.
"""
function rise(x, fs, on)
    h = highpass(x, 500.0, fs)
    e = sqrt.(max.(0.0, movavg(h .^ 2, round(Int, 0.0005fs))))
    seg = e[max(1, on - round(Int, 0.002fs)):min(length(e), on + round(Int, 0.03fs))]
    pk = maximum(seg)
    ix(q) = findfirst(>=(q * pk), seg)
    return Tuple((ix(q) - ix(0.1)) / fs for q in (0.3, 0.5, 0.9))
end

"One note of the reference without contact (the impulse), `n` samples, struck at sample `t0` (0-based)."
impulse_note(T, key, vel, n, t0) = render_events(T, [Event(t0, ON, key, vel)], n)

"""
    measure()

D3 (a): per sample and mic, the recording's 10→50 % rise (`rise`) and the contact time at
which the reference's rise, through the same analysis, equals it (NaN if no contact up to
10 ms reaches it).
"""
function measure()
    d38 = load_thetas(joinpath(OUT38, "env_b.csv"))
    T, _ = build_tables(; contact = false)
    ks = sort(collect(keys(d38)); by = k -> (note_midi(k[1]), k[2]))
    res = Vector{Any}(undef, length(ks))
    t = @elapsed Threads.@threads :greedy for j in eachindex(ks)
        note, vel = ks[j]
        x, fs = read_wav(joinpath(SAMPLES, "$(note)v$(vel).wav"))
        n = round(Int, 0.06fs); t0 = round(Int, 0.01fs)
        y0 = impulse_note(T, note_midi(note), layer_vel(vel), n, t0)
        row = Any[]
        for c in 1:2
            on = find_onset(view(x, :, c), fs)
            rr = rise(Float64.(x[1:min(size(x, 1), on + round(Int, 0.05fs)), c]), fs, on)
            rm = [rise([hann_rise((i - 1 - t0) / (Tc * fs)) * y0[i, c] for i in 1:n], fs, t0 + 1)[2] for Tc in TC_GRID]
            i = findfirst(>=(rr[2]), rm)
            push!(row, (rr, rm[1], i === nothing ? NaN : TC_GRID[i]))
        end
        res[j] = (note, note_midi(note), vel, row)
    end
    open(RISE_CSV, "w") do io
        println(io, "note,key,velocity,channel,rec_t30_ms,rec_t50_ms,rec_t90_ms,impulse_t50_ms,contact_ms")
        for (note, k, vel, row) in res, (c, (rr, r0, tc)) in enumerate(row)
            @printf(io, "%s,%d,%d,%d,%.3f,%.3f,%.3f,%.3f,%.3f\n", note, k, vel, c, (1000 .* rr)..., 1000r0, 1000tc)
        end
    end
    @printf("measure: %d samples in %.0f s → %s\n", length(ks), t, RISE_CSV)
    println("\n### Contact time matching each recording's 10→50 % rise (ms): median [q25, q75] (reached / measured)\n")
    println("| keys | rise 10→50 %, recording | contact | per key: mics' ratio, median |")
    println("| --- | --- | --- | --- |")
    for (name, lo, hi) in ATTACK_REGISTERS
        rs = [(r[2], c, rr, tc) for r in res if lo <= r[2] <= hi for (c, (rr, _, tc)) in enumerate(r[4])]
        isempty(rs) && continue
        tcs = [x[4] for x in rs if !isnan(x[4])]
        ratios = Float64[]
        for r in res
            lo <= r[2] <= hi || continue
            a, b = r[4][1][3], r[4][2][3]
            isnan(a) || isnan(b) || push!(ratios, max(a, b) / min(a, b))
        end
        q(v, p) = isempty(v) ? NaN : quantile(v, p)
        @printf("| %s | %.1f | %.1f [%.1f, %.1f] (%d / %d) | %.1f |\n", name, 1000med(x[3][2] for x in rs),
                1000q(tcs, 0.5), 1000q(tcs, 0.25), 1000q(tcs, 0.75), length(tcs), length(rs), q(ratios, 0.5))
    end
end

"Largest sample-to-sample step in `r` of `y` (both channels)."
maxstep(y, r) = maximum(abs, diff(y[r, :]; dims = 1))

"""
    attack_peaks(y, fs, on, freqs, f0) -> per channel, each partial's peak in the first 0.5 s

`NoteAnalysis.partial_envelopes`, as T-007's attack check.
"""
function attack_peaks(y, fs, on, freqs, f0)
    map(1:2) do c
        e = partial_envelopes(y[:, c], fs, on, freqs, f0; stop = size(y, 1))
        sel = findall(<=(0.5), e.t); isempty(sel) && (sel = [1])
        [maximum(view(e.amp, sel, i)) for i in eachindex(freqs)]
    end
end

"""
    check()

Per sample (key and layer velocity of the 119 fitted samples): (1) the attack level of the
reference with contact against without, through T-007's analysis (each partial's peak in the
first 0.5 s, level-weighted median of the difference in dB over partials within 30 dB of the
strongest); (2) the first sample as a share of the note's peak and the largest step from silence to the
end of the contact time against the largest after it (to 300 ms), for the impulse, the contact
and the recording (from its onset, `find_onset`: 1 ms frames, so it may start up to 1 ms early).
"""
function check()
    d38 = load_thetas(joinpath(OUT38, "env_b.csv"))
    T0, _ = build_tables(; contact = false)
    T1 = with_contact(T0, contact_table())
    C = curves()
    ks = sort(collect(keys(d38)); by = k -> (note_midi(k[1]), k[2]))
    rows = Vector{Any}(undef, length(ks))
    tables()
    t = @elapsed Threads.@threads :greedy for j in eachindex(ks)
        note, vel = ks[j]
        k = note_midi(note); v = layer_vel(vel)
        fs = FS
        n = round(Int, 0.8fs); t0 = round(Int, 0.01fs)
        y0 = impulse_note(T0, k, v, n, t0)
        y1 = render_events(T1, [Event(t0, ON, k, v)], n)
        i = k - FIRST_KEY + 1
        m = T0.npart[i]
        f0 = f0_of(C, k)
        freqs = T0.freq[i, 1, 1:m]
        p0 = attack_peaks(y0, fs, t0 + 1, freqs, f0); p1 = attack_peaks(y1, fs, t0 + 1, freqs, f0)
        diffs = Float64[]; wts = Float64[]
        for c in 1:2
            top = maximum(p0[c])
            for q in 1:m
                p0[c][q] > top * 10^(-30 / 20) || continue
                push!(diffs, 20log10(p1[c][q] / p0[c][q])); push!(wts, p0[c][q])
            end
        end
        o = sortperm(diffs); cw = cumsum(wts[o]) ./ sum(wts)
        att = diffs[o][findfirst(>=(0.5), cw)]
        ms(x) = round(Int, x * fs)
        # the largest step from the sample before the onset to `w` after it, against the largest after that (to 300 ms)
        stepratio(y, on, w) = maxstep(y, on-1:on+ms(w)) / maxstep(y, on+ms(w):on+ms(0.3))
        tc = contact_s(T1, k, v)
        first0 = maximum(abs, y0[t0+1, :]) / maximum(abs, y0); first1 = maximum(abs, y1[t0+1, :]) / maximum(abs, y1)
        x, _ = read_wav(joinpath(SAMPLES, "$(note)v$(vel).wav"))
        on = minimum(find_onset(view(x, :, c), fs) for c in 1:2)
        rows[j] = (note, k, vel, att, first0, first1, stepratio(y0, t0 + 1, tc), stepratio(y1, t0 + 1, tc),
                   stepratio(Float64.(x), on, tc), 1000tc)
    end
    open(CHECK_CSV, "w") do io
        println(io, "note,velocity,contact_ms,attack_shift_db,first_impulse,first_contact,step_impulse,step_contact,step_recording")
        for r in rows
            @printf(io, "%s,%d,%.3f,%.3f,%.4f,%.4f,%.3f,%.3f,%.3f\n", r[1], r[3], r[10], r[4], r[5], r[6], r[7], r[8], r[9])
        end
    end
    @printf("check: %d samples in %.0f s → %s\n", length(rows), t, CHECK_CSV)
    println("\n### Onset: first sample (share of the note's peak) and the largest step from silence to the end of the contact / the largest after it (to 300 ms); attack level shift (dB, contact − impulse); medians [max] over samples\n")
    println("| keys | contact (ms) | first sample: impulse / contact | step ratio: impulse / contact / recording | attack shift (dB) |")
    println("| --- | --- | --- | --- | --- |")
    for (name, lo, hi) in ATTACK_REGISTERS
        rs = filter(r -> lo <= r[2] <= hi, rows)
        isempty(rs) && continue
        g(i) = (med(r[i] for r in rs), maximum(r[i] for r in rs))
        @printf("| %s | %.1f–%.1f | %.0f %% [%.0f] / %.2f %% [%.2f] | %.2f / %.2f / %.2f | %+.2f [%+.2f, %+.2f] |\n", name,
                minimum(r[10] for r in rs), maximum(r[10] for r in rs), 100 .* g(5)..., 100 .* g(6)...,
                med(r[7] for r in rs), med(r[8] for r in rs), med(r[9] for r in rs),
                med(r[4] for r in rs), minimum(r[4] for r in rs), maximum(r[4] for r in rs))
    end
end

function main42(args)
    mode = isempty(args) ? "check" : args[1]
    mode == "measure" ? measure() : mode == "check" ? check() : error("unknown mode $mode (measure, check)")
end

if abspath(PROGRAM_FILE) == @__FILE__
    main42(ARGS)
end
