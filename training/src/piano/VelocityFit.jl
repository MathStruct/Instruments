"""
    VelocityFit

T-048: the *Velocity curve* calibrated on MAESTRO (decisions D1–D3 on the T-048 page).

1. [`read_smf`](@ref): notes (on, off, key, velocity) and sustain-pedal changes of a
   Standard MIDI File, times in seconds through the tempo map.
2. [`isolated`](@ref) and [`sounding_until`](@ref): the onsets with no other onset nearby,
   and how long each note still rings (held, or under the pedal, plus a release).
3. [`band_power`](@ref): the power of a signal in frequency bands of one Hann window,
   scaled so that a sine of amplitude ``A`` gives ``A^2/2``.
4. [`fit_gamma`](@ref): the exponent ``\\gamma`` of the curve ``v = 127 (u/127)^\\gamma`` and
   free offsets per group, minimising a Huber loss of ``M(v) - D - \\text{offsets}``.
5. T-050: [`shape_velocity`](@ref) with the *Hardest touch* ``H``, [`fit_curve`](@ref) fitting
   ``\\gamma`` and ``H`` together, and [`fit_below_first`](@ref), the model's law below its
   first layer fitted on Salamander's soft layers.
6. T-035: [`tilt_pivot`](@ref), the pivot of the tilt below the first layer that keeps T-050's band level,
   and [`fit_tilt_curve`](@ref), the tilt's slope per velocity step as a curve over the keys.
"""
module VelocityFit

using FFTW: rfft
using LinearAlgebra: qr, ColumnNorm

export Note, read_smf, write_smf, isolated, sounding_until, band_power, fit_gamma, curve_c, curve_gamma,
       shape_velocity, fit_curve, fit_below_first, tilt_pivot, fit_tilt_curve, curve_value

# ------------------------------------------------------------------------------- MIDI

"A note: onset and release (s), MIDI key, MIDI velocity 1–127."
struct Note
    on::Float64
    off::Float64
    key::Int
    vel::Int
end

function varlen(b, i)
    v = 0
    while true
        c = b[i]; i += 1
        v = (v << 7) | (c & 0x7f)
        c & 0x80 == 0 && return v, i
    end
end

be16(b, i) = (Int(b[i]) << 8) | Int(b[i+1])
be32(b, i) = (Int(b[i]) << 24) | (Int(b[i+1]) << 16) | (Int(b[i+2]) << 8) | Int(b[i+3])

"""
    read_smf(path_or_bytes) -> (notes::Vector{Note}, pedal::Vector{Tuple{Float64,Bool}})

Notes of all tracks and channels, sorted by onset, and the sustain pedal (CC 64, down at
values ≥ 64) as `(time, down)` at each change of state. A note-on with velocity 0 is a
note-off; a key struck again before its note-off ends the earlier note there; a note never
released ends at the file's last event. Running status (cancelled by meta and sysex events, as SMF 1.0 says), meta and sysex events are handled;
tempo changes (meta `51`) in any track apply to all (format 0 and 1; format 2 and SMPTE division refused).
"""
read_smf(path::AbstractString) = read_smf(read(path))

function read_smf(b::AbstractVector{UInt8})
    String(b[1:4]) == "MThd" || throw(ArgumentError("not a MIDI file"))
    hlen = be32(b, 5)
    be16(b, 9) in (0, 1) || throw(ArgumentError("SMF format $(be16(b, 9)) is not supported (0 or 1)"))
    ntrk = be16(b, 11)
    div = be16(b, 13)
    div & 0x8000 == 0 || throw(ArgumentError("SMPTE time division is not supported"))
    i = 9 + hlen
    raw = Tuple{Int,Int,Int,Int,Int}[]    # (tick, order, kind, a, b): kind 1 on, 2 off, 3 cc64, 4 tempo
    order = 0
    for _ in 1:ntrk
        String(b[i:i+3]) == "MTrk" || throw(ArgumentError("track chunk expected at byte $i"))
        len = be32(b, i + 4)
        j, stop = i + 8, i + 8 + len
        tick, status = 0, 0
        while j < stop
            d, j = varlen(b, j)
            tick += d
            c = Int(b[j])
            if c == 0xff
                typ = b[j+1]
                n, j = varlen(b, j + 2)
                typ == 0x51 && push!(raw, (tick, order += 1, 4, (Int(b[j]) << 16) | (Int(b[j+1]) << 8) | Int(b[j+2]), 0))
                j += n
                typ == 0x2f && break
                status = 0                          # meta and sysex events cancel running status
                continue
            elseif c == 0xf0 || c == 0xf7
                n, j = varlen(b, j + 1)
                j += n
                status = 0
                continue
            end
            if c & 0x80 != 0
                status = c; j += 1
            end
            status == 0 && throw(ArgumentError("running status without a status byte"))
            hi = status & 0xf0
            nd = hi in (0xc0, 0xd0) ? 1 : 2
            d1 = Int(b[j]); d2 = nd == 2 ? Int(b[j+1]) : 0
            j += nd
            ch = status & 0x0f
            if hi == 0x90 && d2 > 0
                push!(raw, (tick, order += 1, 1, ch * 128 + d1, d2))
            elseif hi == 0x80 || hi == 0x90
                push!(raw, (tick, order += 1, 2, ch * 128 + d1, 0))
            elseif hi == 0xb0 && d1 == 64
                push!(raw, (tick, order += 1, 3, d2, 0))
            end
        end
        i = stop
    end
    sort!(raw; by = r -> (r[1], r[2]))
    # tempo map: seconds at each event's tick
    tempo, lasttick, secs = 500_000, 0, 0.0
    open_notes = Dict{Int,Tuple{Float64,Int}}()        # channel*128+key → (on, vel)
    notes = Note[]
    pedal = Tuple{Float64,Bool}[]
    down = false
    t = 0.0
    for (tick, _, kind, a, v) in raw
        secs += (tick - lasttick) * tempo / (1e6 * div)
        lasttick = tick
        t = secs
        if kind == 4
            tempo = a
        elseif kind == 1
            if haskey(open_notes, a)
                on, vel = open_notes[a]
                push!(notes, Note(on, t, a % 128, vel))
            end
            open_notes[a] = (t, v)
        elseif kind == 2
            if haskey(open_notes, a)
                on, vel = pop!(open_notes, a)
                push!(notes, Note(on, t, a % 128, vel))
            end
        elseif kind == 3
            d = a >= 64
            d == down || push!(pedal, (t, d))
            down = d
        end
    end
    for (a, (on, vel)) in open_notes
        push!(notes, Note(on, t, a % 128, vel))
    end
    sort!(notes; by = n -> (n.on, n.key))
    return notes, pedal
end

"""
    write_smf([path,] notes, pedal; division = 960) -> Vector{UInt8}

A format-0 MIDI file at 60 bpm (one quarter note per second, `division` ticks each), channel 1:
the notes and the sustain pedal changes `(time, down)` as CC 64 127/0. Times are rounded to
ticks; at one tick, note-offs come before pedal changes and those before note-ons, so
[`read_smf`](@ref) reads back what was written. With `path` the bytes are also written there.
"""
function write_smf(notes::AbstractVector{Note}, pedal; division::Integer = 960)
    tick(t) = (t >= 0 && isfinite(t)) ? round(Int, t * division) :
              throw(ArgumentError("time $t is not a finite time ≥ 0"))
    events = Tuple{Int,Int,UInt8,UInt8,UInt8}[]           # (tick, order, status, data1, data2)
    for n in notes
        0 <= n.key <= 127 || throw(ArgumentError("key $(n.key) is outside 0…127"))
        1 <= n.vel <= 127 || throw(ArgumentError("velocity $(n.vel) is outside 1…127"))
        on, off = tick(n.on), tick(n.off)
        off > on || throw(ArgumentError("note $(n.key) at $(n.on) s does not end after it starts"))
        push!(events, (on, 3, 0x90, UInt8(n.key), UInt8(n.vel)), (off, 1, 0x80, UInt8(n.key), 0x00))
    end
    for (t, down) in pedal
        push!(events, (tick(t), 2, 0xb0, 0x40, down ? 0x7f : 0x00))
    end
    sort!(events; by = e -> (e[1], e[2]))
    vlq(n) = (b = UInt8[n & 0x7f]; n >>= 7; while n > 0; pushfirst!(b, 0x80 | (n & 0x7f)); n >>= 7; end; b)
    trk = UInt8[0x00, 0xff, 0x51, 0x03, 0x0f, 0x42, 0x40]   # tempo 1 000 000 µs per quarter note
    last = 0
    for (t, _, status, a, b) in events
        append!(trk, vlq(t - last), (status, a, b))
        last = t
    end
    append!(trk, (0x00, 0xff, 0x2f, 0x00))
    be(n, k) = UInt8[(n >> (8 * (k - i))) & 0xff for i in 1:k]
    vcat(Vector{UInt8}("MThd"), be(6, 4), be(0, 2), be(1, 2), be(division, 2),
         Vector{UInt8}("MTrk"), be(length(trk), 4), trk)
end

function write_smf(path::AbstractString, notes::AbstractVector{Note}, pedal; kwargs...)
    b = write_smf(notes, pedal; kwargs...)
    write(path, b)
    b
end

# ---------------------------------------------------------------------------- onsets

"""
    isolated(notes; before = 0.15, after = 0.10) -> Vector{Int}

Indices of the notes (sorted by onset) with no other onset in `[on - before, on + after]`;
two onsets at the same time are both not isolated.
"""
function isolated(notes::AbstractVector{Note}; before = 0.15, after = 0.10)
    on = [n.on for n in notes]
    issorted(on) || throw(ArgumentError("notes must be sorted by onset"))
    keep = Int[]
    for i in eachindex(notes)
        ok = (i == firstindex(notes) || on[i] - on[i-1] > before) &&
             (i == lastindex(notes) || on[i+1] - on[i] > after)
        ok && push!(keep, i)
    end
    return keep
end

"""
    sounding_until(notes, pedal; release = 0.3) -> Vector{Float64}

For each note, the time it stops ringing: its release, or, if the sustain pedal is down then,
the next pedal release after it; plus `release` seconds of damped decay. A later onset of
the same key ends it no later than that onset (the hammer restrikes the string).
"""
function sounding_until(notes::AbstractVector{Note}, pedal::AbstractVector{Tuple{Float64,Bool}}; release = 0.3)
    function pedal_down_at(t)
        d = false
        for (tp, dn) in pedal
            tp <= t || break
            d = dn
        end
        return d
    end
    next_up(t) = (k = findfirst(p -> p[1] > t && !p[2], pedal)) === nothing ? Inf : pedal[k][1]
    ends = Vector{Float64}(undef, length(notes))
    nextsame = Dict{Int,Float64}()
    for i in reverse(eachindex(notes))
        n = notes[i]
        e = pedal_down_at(n.off) ? next_up(n.off) : n.off
        ends[i] = min(e + release, get(nextsame, n.key, Inf))
        nextsame[n.key] = n.on
    end
    return ends
end

# ---------------------------------------------------------------------------- feature

"""
    band_power(x, fs, t0, t1, centres, halfwidth; nfft = nothing) -> Vector{Float64}

Power of `x` (a vector, sample `j` at time `(j-1)/fs`) in `[t0, t1)` under a Hann window, in
each band `centre ± halfwidth` (Hz; `halfwidth` a number or one per band), summed over the
one-sided spectrum's bins and scaled so that a sine of amplitude `A` well inside a band gives
`A^2/2`. Samples outside `x` count as zero. `nfft` defaults to the next power of two ≥ 4×
the window.
"""
function band_power(x::AbstractVector, fs, t0, t1, centres, halfwidth; nfft = nothing)
    a = round(Int, t0 * fs) + 1
    n = round(Int, (t1 - t0) * fs)
    n >= 2 || throw(ArgumentError("window too short"))
    w = [sinpi(j / n)^2 for j in 0:n-1]
    seg = zeros(nfft === nothing ? nextpow(2, 4n) : nfft)
    for j in 1:n
        k = a + j - 1
        1 <= k <= length(x) && (seg[j] = x[k] * w[j])
    end
    N = length(seg)
    X = abs2.(rfft(seg))
    scale = 2 / (N * sum(abs2, w))
    hw = halfwidth isa Number ? fill(halfwidth, length(centres)) : halfwidth
    return map(eachindex(centres)) do b
        lo = max(1, ceil(Int, (centres[b] - hw[b]) * N / fs) + 1)
        hi = min(length(X), floor(Int, (centres[b] + hw[b]) * N / fs) + 1)
        lo > hi ? 0.0 : scale * sum(view(X, lo:hi))
    end
end

# ------------------------------------------------------------------------------- fit

"The *Velocity curve* parameter `c` of exponent `γ` (T-018 D2: ``\\gamma = 4^{-c}``)."
curve_c(γ) = -log(γ) / log(4)
"The exponent of *Velocity curve* `c`."
curve_gamma(c) = 4.0^(-c)

huber_w(r, δ) = abs(r) <= δ ? 1.0 : δ / abs(r)

# weighted least squares for the offsets of fixed residuals r0 (one offset per used group of
# each grouping; the first level of every grouping but the first is fixed at 0). Where the
# groupings are not connected the offsets are not unique; the fitted values (and residuals) are.
function offsets(r0, groups, w)
    levels = [sort(unique(g)) for g in groups]
    cols = Vector{Vector{Float64}}()
    names = Tuple{Int,Any}[]
    for (gi, (g, lv)) in enumerate(zip(groups, levels))
        for (li, l) in enumerate(lv)
            gi > 1 && li == 1 && continue
            push!(cols, Float64.(g .== l)); push!(names, (gi, l))
        end
    end
    A = reduce(hcat, cols)
    sw = sqrt.(w)
    β = qr(A .* sw, ColumnNorm()) \ (r0 .* sw)     # pivoted: groups that are not connected leave it rank-deficient
    return A * β, Dict(names[j] => β[j] for j in eachindex(β))
end

"""
    fit_gamma(M, u, D, groups; δ = 2.0, γs = exp.(range(log(1/4), log(4); length = 401)), hardest = 127)
        -> (; γ, offsets, resid, loss)

`u[i]` the input velocity (1–127) of observation `i`, `D[i]` its measured level (dB),
`M(i, v)` the model's level (dB) of observation `i` at MIDI velocity `v`, and `groups` a
tuple of vectors, each assigning every observation a group (e.g. recording year, octave).
Finds ``\\gamma`` minimising the Huber loss (threshold `δ` dB, by IRLS) of
``M(i, 127 (u_i/127)^\\gamma) - D_i - \\sum_g o_g`` with free offsets: one per level of each
grouping, the first level of every grouping after the first fixed at 0. The default grid spans
the plugin's exponents, ``4^{\\mp 1}`` (*Velocity curve* ±100 %). With `hardest = H`
the curve is [`shape_velocity`](@ref)`(u, γ, H)`. Grid search over
`γs`, then golden-section refinement between the grid neighbours. `offsets` maps
`(grouping index, level)` to its offset; `resid` is per observation.
"""
function fit_gamma(M, u, D, groups::Tuple; δ = 2.0, γs = exp.(range(log(1 / 4), log(4); length = 401)), hardest = 127)
    n = length(u)
    length(D) == n && all(g -> length(g) == n, groups) || throw(DimensionMismatch("u, D and groups differ in length"))
    function solve(γ)
        r0 = [M(i, shape_velocity(u[i], γ, hardest)) - D[i] for i in 1:n]
        w = ones(n)
        fit = nothing
        for _ in 1:20
            fit = offsets(r0, groups, w)
            r = r0 .- fit[1]
            wn = huber_w.(r, δ)
            maximum(abs.(wn .- w)) < 1e-6 && break
            w = wn
        end
        r = r0 .- fit[1]
        loss = sum(abs(x) <= δ ? x^2 / 2 : δ * (abs(x) - δ / 2) for x in r)
        return loss, r, fit[2]
    end
    L = [solve(γ)[1] for γ in γs]
    j = argmin(L)
    a, b = log(γs[max(j - 1, 1)]), log(γs[min(j + 1, end)])
    φ = (sqrt(5) - 1) / 2
    for _ in 1:40
        c, d = b - φ * (b - a), a + φ * (b - a)
        solve(exp(c))[1] < solve(exp(d))[1] ? (b = d) : (a = c)
    end
    γ = exp((a + b) / 2)
    loss, r, off = solve(γ)
    return (; γ, offsets = off, resid = r, loss)
end

"""
    shape_velocity(u, γ, H) -> v

T-050 D2: the MIDI velocity the model plays for input velocity `u` (1–127):
``v = 127 \\min(1, u/H)^\\gamma``. `H = 127` is T-018's curve ``127 (u/127)^\\gamma``; a smaller
*Hardest touch* `H` reaches the loudest layer at `u = H`. The plugin's `shape_velocity` is the
same on ``x = u/127``.
"""
shape_velocity(u, γ, H) = 127 * min(1.0, u / H)^γ

"""
    fit_curve(M, u, D, groups; Hs = 64:4:128, γs = exp.(range(log(1/4), log(4); length = 81)), kw...)
        -> (; γ, H, offsets, resid, loss)

[`fit_gamma`](@ref) for each *Hardest touch* in `Hs` (MIDI, a coarse grid), keeping the `H` of
least loss, then refined between its grid neighbours by golden-section search (each `fit_gamma`
refines `γ` the same way, so its grid `γs` is coarse too); `kw` go to `fit_gamma`. `H` is clamped to
127 at most.
"""
function fit_curve(M, u, D, groups::Tuple; Hs = 64:4:128, γs = exp.(range(log(1 / 4), log(4); length = 81)), kw...)
    Hs = min.(Hs, 127)
    fits = [fit_gamma(M, u, D, groups; hardest = H, γs, kw...) for H in Hs]
    j = argmin([f.loss for f in fits])
    a, b = Float64(Hs[max(j - 1, 1)]), Float64(Hs[min(j + 1, end)])
    best = (fits[j], Float64(Hs[j]))
    φ = (sqrt(5) - 1) / 2
    loss(H) = (f = fit_gamma(M, u, D, groups; hardest = H, γs, kw...); f.loss < best[1].loss && (best = (f, H)); f.loss)
    for _ in 1:20
        c, d = b - φ * (b - a), a + φ * (b - a)
        loss(c) < loss(d) ? (b = d) : (a = c)
    end
    loss((a + b) / 2)
    f, H = best
    return (; f.γ, H, f.offsets, f.resid, f.loss)
end

"""
    fit_below_first(vel, rel, first) -> (; per_decade, per_velocity, rms_decade, rms_velocity)

T-050 D1: least-squares fits, through the first layer's level, of the two laws below it:
``s \\log_{10}(v / v_1)`` (dB per decade, format v2) and ``r (v - v_1)`` (dB per MIDI velocity
step, format v3). `vel` and `rel` are the soft layers' velocities and their levels (dB)
relative to the first layer at velocity `first`.
"""
function fit_below_first(vel, rel, first)
    a = log10.(vel ./ first)
    b = vel .- first
    s = sum(a .* rel) / sum(abs2, a)
    r = sum(b .* rel) / sum(abs2, b)
    rms(e) = sqrt(sum(abs2, e) / length(e))
    return (per_decade = s, per_velocity = r, rms_decade = rms(rel .- s .* a), rms_velocity = rms(rel .- r .* b))
end

"""
    tilt_pivot(P, t) -> c

T-035 D3: the pivot ``c`` (octaves of partial number) of a tilt ``t`` dB per octave, applied as
``P_n 10^{t (\\log_2 n - c)/10}`` to band powers `P[i][n]` (partial ``n``), that keeps the total
band level unchanged in the least-squares sense over the spectra `P[i]` and their tilts `t[i]`.
The level change is ``A_i - t_i c`` with ``A_i = 10 \\log_{10}(\\sum_n P_n 10^{t_i \\log_2 n/10} / \\sum_n P_n)``,
so ``c = \\sum A_i t_i / \\sum t_i^2``.
"""
function tilt_pivot(P, t)
    length(P) == length(t) || throw(ArgumentError("P and t differ in length"))
    any(!iszero, t) || throw(ArgumentError("all tilts are zero: the pivot is undetermined"))
    A = [10log10(sum(p[n] * 10^(ti * log2(n) / 10) for n in eachindex(p)) / sum(p)) for (p, ti) in zip(P, t)]
    return sum(A .* t) / sum(abs2, t)
end

"""
    curve_value(knots, values, x)

A curve through `(knots, values)`: linear between the knots, held outside them (the model
file's curve rule).
"""
function curve_value(knots, values, x)
    x <= knots[1] && return float(values[1])
    x >= knots[end] && return float(values[end])
    j = findlast(<=(x), knots)
    w = (x - knots[j]) / (knots[j+1] - knots[j])
    return (1 - w) * values[j] + w * values[j+1]
end

"""
    fit_tilt_curve(keys, vel, tilt, first, knots) -> (; knots, values, rms)

T-035 D1 (b): the slope ``s(k)`` (dB per octave of partial number per velocity step) of the
tilt below the first layer, ``\\mathrm{tilt} = s(k)\\,(v - v_1)``, as a curve over the MIDI keys
with values at `knots` ([`curve_value`](@ref)), least squares over the points `(keys, vel,
tilt)`, constrained to values ≥ 0 (a softer note never gets brighter): the exact constrained
optimum, from every subset of knots left free.
"""
function fit_tilt_curve(keys, vel, tilt, first, knots)
    all(diff(knots) .> 0) || throw(ArgumentError("knots must be strictly increasing"))
    m = length(knots)
    hat(j, k) = curve_value(knots, [i == j ? 1.0 : 0.0 for i in 1:m], k)
    X = [hat(j, k) * (v - first) for (k, v) in zip(keys, vel), j in 1:m]
    # exact non-negative least squares: every subset of free knots (2^m, m is a handful), the best
    # unconstrained fit on a subset that comes out non-negative (the others held at zero)
    m <= 16 || throw(ArgumentError("at most 16 knots"))
    values = zeros(m)
    best = sum(abs2, tilt)
    for mask in 1:(2^m - 1)
        free = [((mask >> (j - 1)) & 1) == 1 for j in 1:m]
        v = zeros(m)
        v[free] = X[:, free] \ tilt
        all(>=(-1e-12), v) || continue
        v .= max.(v, 0.0)
        e = sum(abs2, tilt .- X * v)
        e < best - 1e-12 && (best = e; values = v)
    end
    r = tilt .- X * values
    return (knots = collect(float.(knots)), values, rms = sqrt(sum(abs2, r) / length(r)))
end

end # module
