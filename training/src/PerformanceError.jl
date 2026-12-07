"""
    PerformanceError

T-066: where the model goes wrong on performances. A MAESTRO performance is rendered through the
engine (`render-demos measure`, which writes the events it played), both signals are cut into
third-octave band energies per frame, the levels are aligned per band over the whole piece, and
each frame's band-envelope error is labelled with what the MIDI was doing then (isolated note,
overlap, re-strike, pedal, after a release). The difference between a context's error and the
isolated notes' error on the same recording is what context costs the model.

1. [`read_events`](@ref): the engine's events (`events.csv`).
2. [`note_spans`](@ref): each strike, when its key goes up and when its damper stops it.
3. [`contexts`](@ref): the labels per frame.
4. [`band_error`](@ref): per-band level alignment and the per-frame error.
5. [`best_lag`](@ref): the recording's offset against the render.
6. [`context_table`](@ref): each context's mean error and excess over the baseline.
"""
module PerformanceError

median66(v) = (s = sort(v); n = length(s); isodd(n) ? s[(n+1)÷2] : (s[n÷2] + s[n÷2+1]) / 2)
mean66(v) = sum(v) / length(v)

using FFTW: rfft
using LinearAlgebra: qr, svd, norm

export PerfEvent, Span, read_events, note_spans, contexts, band_error, band_group_error,
       partial_band_envelopes, best_lag, context_table, context_costs, select_excerpt

"""An engine event at `t` seconds: `kind` ∈ `:on, :off, :sustain, :soft, :sostenuto, …`."""
struct PerfEvent
    t::Float64
    kind::Symbol
    key::Int
    value::Float64
end

"""One strike of `key`: struck at `on`, key up at `up`, string stopped by the damper (or the
next strike) at `damped`; `restrike` when the key's previous strike still sounded at `on`."""
struct Span
    key::Int
    on::Float64
    up::Float64
    damped::Float64
    restrike::Bool
end

"""
    read_events(path; fs = 48000) -> Vector{PerfEvent}

Reads `events.csv` (`sample,event,key,value`) as written by `render-demos measure`.
"""
function read_events(path::AbstractString; fs = 48000)
    out = PerfEvent[]
    for (i, line) in enumerate(eachline(path))
        i == 1 && continue
        isempty(strip(line)) && continue
        s, k, key, v = split(line, ',')
        push!(out, PerfEvent(parse(Int, s) / fs, Symbol(k), parse(Int, key), parse(Float64, v)))
    end
    return out
end

"""
    note_spans(events; undamped_from = 89, half = (0.35, 0.65)) -> Vector{Span}

Each `:on` opens a span and ends its key's previous one. `up` is the key's next `:off`. `damped`
is the first time ≥ `up` at which the sustain travel is ≤ `half[1]` and the sostenuto does not
hold the key (it holds the keys down when it went down, until it goes up); keys ≥
`undamped_from` have no damper. `damped` is at most the key's next strike. Spans are sorted by
`on`.
"""
function note_spans(events::AbstractVector{PerfEvent}; undamped_from = 89, half = (0.35, 0.65))
    # damper state over time: dampers are lifted for a released key while sustain > half[1],
    # or while sostenuto holds it
    sustain = 0.0
    sost_down = false
    held = Set{Int}()            # keys the sostenuto holds
    down = Set{Int}()            # keys down
    open = Dict{Int,Int}()       # key → index of its open span in `spans`
    spans = Span[]
    waiting = Set{Int}()         # keys up whose span is not yet damped
    damp!(key, t) = begin
        i = open[key]; s = spans[i]
        spans[i] = Span(s.key, s.on, s.up, t, s.restrike)
        delete!(waiting, key)
    end
    lifted(key) = sustain > half[1] || (sost_down && key in held)
    for e in events
        if e.kind === :on
            restrike = false
            if haskey(open, e.key)
                i = open[e.key]; s = spans[i]
                if s.damped == Inf    # still sounding: the new strike ends it
                    restrike = true
                    spans[i] = Span(s.key, s.on, s.up == Inf && e.key in down ? e.t : s.up, e.t, s.restrike)
                    delete!(waiting, e.key)
                end
            end
            push!(spans, Span(e.key, e.t, Inf, Inf, restrike))
            open[e.key] = length(spans)
            push!(down, e.key)
        elseif e.kind === :off
            e.key in down || continue
            delete!(down, e.key)
            haskey(open, e.key) || continue
            i = open[e.key]; s = spans[i]
            s.up == Inf && s.damped == Inf || continue
            spans[i] = Span(s.key, s.on, e.t, Inf, s.restrike)
            if e.key < undamped_from
                lifted(e.key) ? push!(waiting, e.key) : damp!(e.key, e.t)
            end
        elseif e.kind === :sustain
            sustain = e.value
        elseif e.kind === :sostenuto
            if e.value > 0.5 && !sost_down
                sost_down = true
                held = copy(down)
            elseif e.value <= 0.5 && sost_down
                sost_down = false
                empty!(held)
            end
        elseif e.kind === :all_off
            for (key, i) in open
                s = spans[i]
                s.damped == Inf || continue
                spans[i] = Span(s.key, s.on, s.up == Inf && key in down ? e.t : s.up, e.t, s.restrike)
            end
            sustain = 0.0
            sost_down = false
            empty!(down)
            empty!(waiting)
            empty!(held)
            continue
        else
            continue
        end
        if e.kind === :sustain || e.kind === :sostenuto
            for key in collect(waiting)
                lifted(key) || damp!(key, e.t)
            end
        end
    end
    sort!(spans; by = s -> s.on)
    return spans
end

"""The sustain travel at each of the sorted `times` (0 before the first pedal event or after `:all_off`)."""
function sustain_at(events, times)
    pts = [(e.t, e.kind === :all_off ? 0.0 : e.value) for e in events if e.kind === :sustain || e.kind === :all_off]
    out = zeros(length(times))
    j = 0; v = 0.0
    for (i, t) in enumerate(times)
        while j < length(pts) && pts[j+1][1] <= t
            j += 1; v = pts[j][2]
        end
        out[i] = v
    end
    return out
end

"""
    contexts(spans, events, times; win, release = 0.5, after = 0.2, half = (0.35, 0.65))

For frames centred at the sorted `times` (seconds) covering `[t − win/2, t + win/2]`: a named
tuple with `sounding` (number of spans sounding in the frame) and the `BitVector`s `overlap`,
`silent`, `onset`, `restrike`, `pedal_down`, `half_pedal`, `pedal_up`, `after_release`,
`isolated` (definitions on T-066's page, *Design*).
"""
function contexts(spans::AbstractVector{Span}, events::AbstractVector{PerfEvent}, times::AbstractVector;
                  win, release = 0.5, after = 0.2, half = (0.35, 0.65))
    n = length(times)
    sounding = zeros(Int, n)
    onset = falses(n); restrike = falses(n); recent_damp = falses(n)
    h = win / 2
    ons = sort([s.on for s in spans])
    reons = sort([s.on for s in spans if s.restrike])
    damps = sort([s.damped for s in spans if isfinite(s.damped)])
    any_in(v, a, b) = (i = searchsortedfirst(v, a); i <= length(v) && v[i] <= b)
    keys_buf = Int[]
    for (i, t) in enumerate(times)
        a, b = t - h, t + h
        empty!(keys_buf)
        for s in spans
            if s.on < b && s.damped > a
                s.key in keys_buf || push!(keys_buf, s.key)
            end
        end
        sounding[i] = length(keys_buf)
        onset[i] = any_in(ons, a, b)
        restrike[i] = any_in(reons, a - after, b)
        recent_damp[i] = any_in(damps, a - release, b)
    end
    sus = sustain_at(events, times)
    pedal_down = BitVector(sus .>= half[2])
    pedal_up = BitVector(sus .<= half[1])
    half_pedal = .!(pedal_down .| pedal_up)
    overlap = BitVector(sounding .>= 2)
    silent = BitVector(sounding .== 0)
    after_release = recent_damp .& .!onset
    isolated = BitVector(sounding .== 1) .& pedal_up .& .!restrike .& .!recent_damp
    return (; sounding, overlap, silent, onset, restrike, pedal_down, half_pedal, pedal_up,
            after_release, isolated)
end

"""
    band_error(rec, ren; range_db = 50) -> (; err, signed, offsets)

`rec`, `ren`: band × frame energies. Per band, the median over frames (both cells finite and ≥
the floor, `range_db` below `rec`'s loudest cell) of `10 log10(rec/ren)` aligns the levels; per
frame, over bands with a finite offset and `rec` ≥ floor, `d = 10 log10(max(ren·10^(o/10),
floor) / rec)`: `err` is the `rec`-weighted mean of `|d|`, `signed` of `d`; NaN where no band
counts.
"""
function band_error(rec::AbstractMatrix, ren::AbstractMatrix; range_db = 50)
    size(rec) == size(ren) || throw(DimensionMismatch("rec $(size(rec)) vs ren $(size(ren))"))
    nb, nf = size(rec)
    fin = filter(isfinite, rec)
    isempty(fin) && return (; err = fill(NaN, nf), signed = fill(NaN, nf), offsets = fill(NaN, nb))
    fl = maximum(fin) * 10^(-range_db / 10)
    offsets = map(1:nb) do b
        d = [10log10(rec[b, j] / ren[b, j]) for j in 1:nf
             if isfinite(rec[b, j]) && isfinite(ren[b, j]) && rec[b, j] >= fl && ren[b, j] >= fl]
        isempty(d) ? NaN : median66(d)
    end
    err = fill(NaN, nf); signed = fill(NaN, nf)
    for j in 1:nf
        num = 0.0; sig = 0.0; den = 0.0
        for b in 1:nb
            a, m, o = rec[b, j], ren[b, j], offsets[b]
            (isfinite(o) && isfinite(a) && isfinite(m) && a >= fl) || continue
            d = 10log10(max(m * 10^(o / 10), fl) / a)
            num += a * abs(d); sig += a * d; den += a
        end
        den > 0 && (err[j] = num / den; signed[j] = sig / den)
    end
    return (; err, signed, offsets)
end

"""
    band_group_error(rec, ren, groups; range_db = 50) -> (; err, signed, offsets)

As [`band_error`](@ref), using the same whole-`rec` floor and per-band `offsets`, but aggregating
per-frame `err` and `signed` separately over each band-index collection in the `NamedTuple` `groups`.
"""
function band_group_error(rec::AbstractMatrix, ren::AbstractMatrix, groups::NamedTuple; range_db = 50)
    size(rec) == size(ren) || throw(DimensionMismatch("rec $(size(rec)) vs ren $(size(ren))"))
    nb, nf = size(rec)
    gnames = keys(groups)
    fin = filter(isfinite, rec)
    if isempty(fin)
        errs = NamedTuple{gnames}(ntuple(_ -> fill(NaN, nf), length(gnames)))
        sigs = NamedTuple{gnames}(ntuple(_ -> fill(NaN, nf), length(gnames)))
        return (; err = errs, signed = sigs, offsets = fill(NaN, nb))
    end
    fl = maximum(fin) * 10^(-range_db / 10)
    offsets = map(1:nb) do b
        d = [10log10(rec[b, j] / ren[b, j]) for j in 1:nf
             if isfinite(rec[b, j]) && isfinite(ren[b, j]) && rec[b, j] >= fl && ren[b, j] >= fl]
        isempty(d) ? NaN : median66(d)
    end
    pairs_es = map(values(groups)) do bs
        e = fill(NaN, nf); s = fill(NaN, nf)
        for j in 1:nf
            num = 0.0; sig = 0.0; den = 0.0
            for b in bs
                a, m, o = rec[b, j], ren[b, j], offsets[b]
                (isfinite(o) && isfinite(a) && isfinite(m) && a >= fl) || continue
                d = 10log10(max(m * 10^(o / 10), fl) / a)
                num += a * abs(d); sig += a * d; den += a
            end
            den > 0 && (e[j] = num / den; s[j] = sig / den)
        end
        (e, s)
    end
    errs = NamedTuple{gnames}(map(first, pairs_es))
    sigs = NamedTuple{gnames}(map(last, pairs_es))
    return (; err = errs, signed = sigs, offsets)
end

"""
    partial_band_envelopes(x, fs, start, nframes, centres, spans, times, key_freqs;
                           hop, win, win_s = win / fs, halfwidth = 2 * fs / win,
                           rel_tol = 0.005, minbins = 3, minshare = 0.2) -> (; on, off)

Splits third-octave band energies of `x` (mono vector or samples × channels matrix, power summed
across channels) in Hann frames of `win` samples into bins **on** the partials of the keys sounding
in each frame and bins **off** them (between the partials). A bin at frequency `f` is on-partial if
`|f - pf| ≤ max(halfwidth, rel_tol * pf)` for any partial `pf` in `key_freqs[key]` of any span with
`s.on < times[j] + win_s / 2 && s.damped > times[j] - win_s / 2`. `on[b, j]` is the sum of on-partial
bin powers (`NaN` if none); `off[b, j]` is the mean off-partial bin power times the band's bin count
(`NaN` if fewer than `minbins` or `minshare` of the band's bins remain off-partial).
"""
function partial_band_envelopes(x::AbstractVecOrMat, fs, start::Integer, nframes::Integer, centres,
                                spans::AbstractVector{Span}, times::AbstractVector,
                                key_freqs::AbstractDict{Int,<:AbstractVector{<:Real}};
                                hop::Integer, win::Integer, win_s = win / fs,
                                halfwidth = 2 * fs / win, rel_tol = 0.005,
                                minbins::Integer = 3, minshare = 0.2)
    length(times) == nframes || throw(DimensionMismatch("length(times) $(length(times)) != nframes $nframes"))
    nsamp = size(x, 1)
    nchan = ndims(x) == 1 ? 1 : size(x, 2)
    w = [sinpi(i / win)^2 for i in 0:win-1]
    df = fs / win
    nbins = win ÷ 2 + 1
    fbins = [(k - 1) * df for k in 1:nbins]
    sel = [findall(v -> fc * 2^(-1 / 6) <= v < fc * 2^(1 / 6), fbins) for fc in centres]
    nb = length(centres)
    Eon = fill(NaN, nb, nframes)
    Eoff = fill(NaN, nb, nframes)
    h = win_s / 2
    seg = zeros(win)
    P = zeros(nbins)
    on_mask = falses(nbins)
    keys_j = Int[]
    for j in 1:nframes
        t = times[j]
        a_t, b_t = t - h, t + h
        empty!(keys_j)
        for s in spans
            if s.on < b_t && s.damped > a_t
                s.key in keys_j || push!(keys_j, s.key)
            end
        end
        fill!(P, 0.0)
        a_s = start + (j - 1) * hop - win ÷ 2
        for c in 1:nchan
            for i in 1:win
                idx = a_s + i - 1
                seg[i] = 1 <= idx <= nsamp ? w[i] * (ndims(x) == 1 ? x[idx] : x[idx, c]) : 0.0
            end
            P .+= abs2.(rfft(seg))
        end
        fill!(on_mask, false)
        for k in keys_j
            pfs = get(key_freqs, k, nothing)
            pfs === nothing && continue
            for pf in pfs
                hw = max(halfwidth, rel_tol * pf)
                lo = max(1, floor(Int, (pf - hw) / df) + 1)
                hi = min(nbins, ceil(Int, (pf + hw) / df) + 1)
                for idx in lo:hi
                    abs(fbins[idx] - pf) <= hw && (on_mask[idx] = true)
                end
            end
        end
        for b in 1:nb
            sb = sel[b]
            isempty(sb) && continue
            sum_on = 0.0; n_on = 0
            sum_off = 0.0; n_off = 0
            for idx in sb
                if on_mask[idx]
                    sum_on += P[idx]; n_on += 1
                else
                    sum_off += P[idx]; n_off += 1
                end
            end
            n_on > 0 && (Eon[b, j] = sum_on)
            if n_off >= minbins && n_off >= minshare * length(sb)
                Eoff[b, j] = sum_off * (length(sb) / n_off)
            end
        end
    end
    return (; on = Eon, off = Eoff)
end

"""
    best_lag(a, b; maxlag) -> Int

The lag `L ∈ −maxlag:maxlag` at which `a[i]` matches `b[i − L]` best: the largest correlation
of the positive first differences of `log` of both (their onsets). `a`, `b`: energies per frame.
"""
function best_lag(a::AbstractVector, b::AbstractVector; maxlag::Integer)
    function flux(x)
        n = length(x)
        f = zeros(max(n - 1, 0))
        for i in 2:n
            if isfinite(x[i]) && isfinite(x[i-1])
                f[i-1] = max(log(max(x[i], 1e-30)) - log(max(x[i-1], 1e-30)), 0.0)
            end
        end
        return f
    end
    fa, fb = flux(a), flux(b)
    (isempty(fa) || isempty(fb)) && return 0
    fa .-= mean66(fa); fb .-= mean66(fb)
    best, bestc = 0, -Inf
    lags = Int[0]
    for d in 1:maxlag
        push!(lags, d, -d)
    end
    for L in lags
        c = 0.0
        for i in eachindex(fa)
            k = i - L
            1 <= k <= length(fb) && (c += fa[i] * fb[k])
        end
        if c > bestc
            best, bestc = L, c
        end
    end
    return best
end

"""
    context_table(err, ctx; baseline = :isolated) -> Vector of (; context, frames, mean, excess)

For every Bool-vector entry of the named tuple `ctx`, over frames with finite `err`: the
number of frames, the mean error, and that mean minus the `baseline` context's mean.
"""
function context_table(err::AbstractVector, ctx::NamedTuple; baseline = :isolated)
    ok = isfinite.(err)
    m(sel) = (k = sel .& ok; c = count(k); c == 0 ? NaN : sum(err[k]) / c)
    base = m(ctx[baseline])
    rows = NamedTuple{(:context, :frames, :mean, :excess),Tuple{Symbol,Int,Float64,Float64}}[]
    for (name, v) in pairs(ctx)
        eltype(v) == Bool || continue
        mu = m(v)
        push!(rows, (; context = name, frames = count(v .& ok), mean = mu, excess = mu - base))
    end
    return rows
end

"""
    context_costs(err, cols, group) -> Vector of (; context, frames, cost)

Least squares of `err` (frames with finite error) on the Bool columns of the named tuple `cols`
plus one intercept per `group` (the piece): each `cost` is what its context adds to the error
with the other columns held fixed, i.e. over the frames where all columns are false (one note,
pedal up, no onset …, when the columns are chosen so). Columns that are never true, or that
the others determine, get NaN.
"""
function context_costs(err::AbstractVector, cols::NamedTuple, group::AbstractVector)
    names = collect(keys(cols))
    ok = findall(isfinite, err)
    if isempty(ok)
        return [(; context = n, frames = 0, cost = NaN) for n in names]
    end
    gs = unique(group[ok])
    ng = length(gs)
    nc = length(names)
    m = length(ok)
    p = ng + nc
    X = zeros(m, p)
    gi = Dict(g => i for (i, g) in enumerate(gs))
    for (r, i) in enumerate(ok)
        X[r, gi[group[i]]] = 1.0
        for (c, n) in enumerate(names)
            X[r, ng+c] = cols[n][i] ? 1.0 : 0.0
        end
    end
    y = Float64.(err[ok])
    F = qr(X)
    k = min(m, p)
    R = Matrix(F.R)
    Qty = (F.Q' * y)[1:k]
    S = svd(R; full = true)
    s1 = isempty(S.S) ? 0.0 : S.S[1]
    tol = max(m, p) * eps(Float64) * s1
    rank = count(>(tol), S.S)
    b = zeros(p)
    if rank > 0
        z = S.U[:, 1:rank]' * Qty
        b = S.V[:, 1:rank] * (z ./ S.S[1:rank])
    end
    null_tol = p * eps(Float64) * 1e3
    return map(enumerate(names)) do (c, n)
        j = ng + c
        cnt = count(cols[n][ok])
        identifiable = cnt > 0 && (rank == p || norm(view(S.V, j, rank+1:p)) <= null_tol)
        (; context = n, frames = cnt, cost = identifiable ? b[j] : NaN)
    end
end

"""
    select_excerpt(times, score, mask; dur = 6.0, min_frames = 10, margin = 0.0)

Picks the window `[times[i], times[i] + dur]` (within `[first(times) + margin, last(times) - margin]`)
that maximises the mean of finite `score[k]` over masked frames `k` inside the window, requiring at
least `min_frames` such frames. Earliest start breaks ties. Returns `(; start, stop, score, frames)`
or `nothing` if no candidate qualifies.
"""
function select_excerpt(times::AbstractVector, score::AbstractVector, mask::AbstractVector{Bool};
                        dur = 6.0, min_frames::Integer = 10, margin = 0.0)
    n = length(times)
    length(score) == n && length(mask) == n ||
        throw(DimensionMismatch("times ($n), score ($(length(score))), mask ($(length(mask)))"))
    n == 0 && return nothing
    dur < 0 && return nothing
    t_min = first(times) + margin
    t_max = last(times) - margin
    t_min + dur <= t_max || return nothing
    best = nothing
    best_score = -Inf
    left = 1
    right = 1
    for i in 1:n
        ti = times[i]
        ti < t_min && continue
        stop = ti + dur
        stop > t_max && break
        while left < n && times[left] < ti
            left += 1
        end
        while right <= n && times[right] <= stop
            right += 1
        end
        cnt = 0
        tot = 0.0
        for k in left:(right-1)
            if mask[k] && isfinite(score[k])
                cnt += 1
                tot += Float64(score[k])
            end
        end
        if cnt >= min_frames
            mu = tot / cnt
            if best === nothing || mu > best_score
                best_score = mu
                best = (; start = Float64(ti), stop = Float64(stop), score = mu, frames = cnt)
            end
        end
    end
    return best
end

end # module
