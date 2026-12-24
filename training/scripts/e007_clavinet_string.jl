# Spike E-007: how to compute a string whose end is made by the key (the Clavinet).
#
#   julia --project=training training/scripts/e007_clavinet_string.jl
#
# Reference: a stiff, lossy string over its whole length by finite differences, struck and held
# by a rubber tip against an anvil, with a yarn at the pin end. Candidates, all at 48 kHz:
#   modal   held modes and released modes, the state projected at release;
#   fitted  held modes, and released modes started with fixed amplitudes and phases;
#   guide   a digital waveguide whose end switches, dispersion lumped into allpasses.
# Compared at a pickup, in velocity. Lengths, masses, tip and yarn are ASSUMED: nothing was
# published (docs/electric-piano/electric-piano-18-...). SI units.

using FFTW, LinearAlgebra, Printf, Statistics

const FS = 48_000
const SPLIT = 4 // 25              # non-speaking part of the whole string (3.0 semitones)

Base.@kwdef struct Str
    name::String
    f0::Float64                    # held fundamental (ideal string)
    B::Float64                     # held inharmonicity
    L::Float64                     # speaking length
    mu::Float64                    # mass per length
    s0::Float64 = 0.4              # loss, 1/s
    s1::Float64 = 2e-4             # loss growing with frequency squared, m^2/s (scaled below)
    yarn::Float64 = 250.0          # extra loss under the yarn, 1/s
end
wavespeed(s) = 2s.L * s.f0
kappa(s) = wavespeed(s) * s.L * sqrt(s.B) / π
whole(s) = s.L / (1 - float(SPLIT))
pickup(s) = whole(s) - 0.21 * s.L  # from the pin
# At the anvil the stiff string runs on: it bends round the support, which moves the point
# where the vibrating part seems to be pinned by half the bending length towards the tailpiece.
shift(s) = kappa(s) / wavespeed(s) / 2
heldlength(s) = s.L - shift(s)
bend0(s) = 1 / (whole(s) - s.L) + 1 / s.L     # static force over tension and depth
stiffness(s) = s.mu * wavespeed(s)^2 * bend0(s) # the string's static pull on the key, N/m

const LOW = Str(name = "F1", f0 = 43.65, B = 5e-4, L = 0.60, mu = 6e-3)
const MID = Str(name = "D3", f0 = 146.8, B = 9e-5, L = 0.50, mu = 1.5e-3)
const HIGH = Str(name = "F5", f0 = 698.5, B = 9e-5, L = 0.25, mu = 0.6e-3)

"The key: tip speed down, lift time and speed; the anvil lies `d` below the string's rest."
Base.@kwdef struct Key
    v::Float64 = 2.0
    d::Float64 = 1e-3
    release::Float64 = 0.3
    lift::Float64 = 1.0
    again::Float64 = Inf           # a second strike starts here
    tip::Float64 = 3e3             # rubber stiffness, N/m
    preload::Float64 = 2.0         # force on the held tip over the string's own pull
    anvil::Float64 = 3e5           # N/m
end

"How far the tip is compressed while held, so that the string stays on the anvil."
squeeze(s, k) = k.preload * stiffness(s) * k.d / k.tip

"Position of the tip's face; it moves at constant speed and is heavy (its motion is given)."
function tipface(k::Key, squeeze, t)
    low = -(k.d + squeeze)
    down(t0) = max(low, -k.v * (t - t0))
    t < k.release && return down(0.0)
    up = low + k.lift * (t - k.release)
    t < k.again && return min(up, 2e-3)
    max(low, min(up, 2e-3) - k.v * (t - k.again))
end

# ------------------------------------------------------------------ finite differences

"""
Reference. Returns the pickup's velocity at FS, the end's displacement at the anvil at the
fine rate, the times the string was free, and the relative energy drift of a lossless check.
"""
function reference(s::Str, k::Key, T; over = 8, lossless = false, held = false)
    dt = 1 / (over * FS)
    c, kap, Lw = wavespeed(s), kappa(s), whole(s)
    hmin = sqrt((c^2 * dt^2 + sqrt(c^4 * dt^4 + 16kap^2 * dt^2)) / 2) * 1.02
    N = 25 * floor(Int, Lw / hmin / 25)
    h = Lw / N
    a = Int(SPLIT * N) + 1
    p = pickup(s) / h
    ip = floor(Int, p)
    w = p - ip
    s0 = lossless ? 0.0 : s.s0
    s1 = lossless ? 0.0 : s.s1
    loss = [s0 + (lossless ? 0.0 : (0.1a < i < 0.6a ? s.yarn : 0.0)) for i in 1:N+1]
    u, v, y = zeros(N + 1), zeros(N + 1), zeros(N + 1)      # now, before, next
    lam, m = (c * dt / h)^2, (kap * dt / h^2)^2
    q = 2s1 * dt / h^2
    out = Float64[]
    path = Float64[]
    contact = Float64[]
    energies = Float64[]
    load = dt^2 / (s.mu * h)
    press = squeeze(s, k)
    for n in 0:round(Int, T / dt)-1
        t = n * dt
        @inbounds @simd for i in 2:N
            l2 = u[i-1] - 2u[i] + u[i+1]
            lo = i == 2 ? -u[2] : u[i-2]                    # pinned ends: odd reflection
            hi = i == N ? -u[N] : u[i+2]
            l4 = lo - 4u[i-1] + 6u[i] - 4u[i+1] + hi
            dl = l2 - (v[i-1] - 2v[i] + v[i+1])
            y[i] = (2u[i] - (1 - loss[i] * dt) * v[i] + lam * l2 - m * l4 + q * dl) /
                   (1 + loss[i] * dt)
        end
        # Tip and anvil: the force is the difference of the springs' energies over two steps
        # divided by the way, so a resting tip neither adds nor takes energy.
        face = tipface(k, press, t)
        y[a], touch = contact_step(y[a], v[a], load / (1 + loss[a] * dt), face, k)
        touch && push!(contact, t)
        touch && !held && empty!(energies)
        push!(path, u[a])
        push!(out, ((1 - w) * (y[ip+1] - v[ip+1]) + w * (y[ip+2] - v[ip+2])) / 2dt)
        if lossless && t > (held ? 0.03 : k.release + 0.03) && n % 50 == 0
            springs = held ? (spring(y[a], face, k) + spring(u[a], face, k)) / 2s.mu : 0.0
            push!(energies, energy(y, u, c, kap, h, dt) + springs)
        end
        v, u, y = u, y, v
    end
    drift = isempty(energies) ? NaN : maximum(abs, energies ./ energies[1] .- 1)
    (; out = downsample(out, over), path, contact, drift, dt, N)
end

"Energy stored in tip and anvil with the string at `x`."
spring(x, face, k) = (k.tip * max(x - face, 0.0)^2 + k.anvil * max(-k.d - x, 0.0)^2) / 2

"""
Solves `x = free + r F`, with `F = -(V(x) - V(before)) / (x - before)` and `V` the springs'
energy. `F` falls with `x`, so there is one solution; Newton's steps are kept in a bracket.
"""
function contact_step(free, before, r, face, k)
    V0 = spring(before, face, k)
    slope(x) = k.tip * max(x - face, 0.0) - k.anvil * max(-k.d - x, 0.0)
    force(x) = abs(x - before) < 1e-13 ? -slope((x + before) / 2) : -(spring(x, face, k) - V0) / (x - before)
    F0 = force(free)
    F0 == 0 && return free, false
    lo, hi = minmax(free, free + r * F0)
    x = (lo + hi) / 2
    for _ in 1:60
        g = x - free - r * force(x)
        g > 0 ? (hi = x) : (lo = x)
        h = 1e-9
        dg = 1 - r * (force(x + h) - force(x - h)) / 2h
        next = x - g / dg
        lo < next < hi || (next = (lo + hi) / 2)
        abs(next - x) < 1e-15 && break
        x = next
    end
    x, true
end

"Every `over`-th sample after removing what lies above half the new rate."
function downsample(x, over)
    n = length(x) ÷ over
    m = nextpow(2, n + 1000)
    X = rfft([x[1:n*over]; zeros((m - n) * over)])[1:m÷2+1]
    f = (0:m÷2) .* (FS / m)
    X .*= [g < 18_000 ? 1.0 : g > 22_000 ? 0.0 : cospi((g - 18_000) / 8_000)^2 for g in f]
    irfft(X, m)[1:n] ./ over
end

"The scheme's conserved quantity over the mass per length."
function energy(y, u, c, kap, h, dt)
    N = length(u) - 1
    kin = sum(abs2, (y .- u) ./ dt) * h / 2
    ten = c^2 / 2 * sum((y[i+1] - y[i]) * (u[i+1] - u[i]) for i in 1:N) / h
    curv(x, i) = (x[i-1] - 2x[i] + x[i+1])
    kin + ten + kap^2 / 2 * sum(curv(y, i) * curv(u, i) for i in 2:N) / h^3
end

# ------------------------------------------------------------------------------- modal

omega(s, len, n) = (g = n * π / len; sqrt((wavespeed(s) * g)^2 + (kappa(s) * g^2)^2))
sigma(s, len, n) = s.s0 + s.s1 * (n * π / len)^2
count_modes(s, len, fmax) = findlast(n -> omega(s, len, n) < 2π * fmax, 1:2000)

"Extra loss of released mode `m` under the yarn: the diagonal of the damping in the modes."
function yarnloss(s, m)
    Lw = whole(s)
    a, b = 0.1 * float(SPLIT) * Lw, 0.6 * float(SPLIT) * Lw
    F(z) = z / 2 - Lw / (4π * m) * sin(2π * m * z / Lw)
    s.yarn * 2 / Lw * (F(b) - F(a))
end

struct Modes
    w::Vector{Float64}             # damped angular frequency
    s::Vector{Float64}             # decay
    at::Vector{Float64}            # shape at the pickup
end
function Modes(s::Str, held::Bool, fmax)
    len = held ? heldlength(s) : whole(s)
    n = 1:count_modes(s, len, fmax)
    sg = [sigma(s, len, i) + (held ? 0.0 : yarnloss(s, i)) for i in n]
    x = held ? pickup(s) - (whole(s) - len) : pickup(s)
    Modes([sqrt(max(omega(s, len, i)^2 - g^2, 1.0)) for (i, g) in zip(n, sg)], sg,
          [sin(i * π * x / len) for i in n])
end

"Free motion of every mode over `t` seconds; q and p are displacement and velocity."
function advance!(q, p, m::Modes, t)
    @inbounds for i in eachindex(q)
        w, g = m.w[i], m.s[i]
        e, (sn, cs) = exp(-g * t), sincos(w * t)
        b = (p[i] + g * q[i]) / w
        x = e * (q[i] * cs + b * sn)
        p[i] = e * ((b * w - g * q[i]) * cs - (q[i] * w + g * b) * sn)
        q[i] = x
    end
end

"Overlap of released mode `m` with the held mode `n` and with the static bend of depth 1."
function overlaps(s, M, H)
    Lw, len = whole(s), heldlength(s)
    a = Lw - len
    P = zeros(M, H)
    bend = zeros(M)
    for m in 1:M
        g = m * π / Lw
        bend[m] = 2 / Lw * sin(g * a) / g^2 * (1 / a + 1 / len)      # the triangle's series
        for n in 1:H
            k = n * π / len
            # integral over the speaking part of sin(g z) sin(k (z - a))
            P[m, n] = abs(g - k) < 1e-9 ? len * cos(g * a) / Lw :
                      2 / Lw * k * (sin(g * a) - (-1)^n * sin(g * Lw)) / (k^2 - g^2)
        end
    end
    P, bend
end

"""
The end's path by rule, without a string: the tip works against the string's static pull and
the waves it sends out to both sides, `2Z y' + pull y + tip (y - face) = 0`, one state per key.
Returns the path at `dt` and the time the string is free.
"""
function rule(s::Str, k::Key, dt)
    Z2, pull, press = 2 * s.mu * wavespeed(s), stiffness(s), squeeze(s, k)
    y, path = 0.0, [0.0]
    for n in 1:round(Int, (k.release + 0.02) / dt)
        face = tipface(k, press, n * dt)
        y > face || return path, n * dt                     # the tip outruns the string
        y = (Z2 / dt * y + k.tip * face) / (Z2 / dt + pull + k.tip)
        y = max(y, -k.d)
        push!(path, y)
    end
    path, Inf
end

"The end's path from the reference, as velocity steps."
function steps(path, dt, until)
    n = min(length(path) - 1, round(Int, until / dt))
    vel = [0.0; diff(path[1:n+1]) ./ dt]
    [((i - 1) * dt, vel[i+1] - vel[i]) for i in 1:n if vel[i+1] != vel[i]]
end

"When the string last left the key after the release."
function leaves(r, k)
    i = findlast(t -> k.release < t < k.release + 0.02, r.contact)
    r.contact[i] + r.dt
end

"""
Two mode sets. `kicks` drive the held end; `free` is the time the string leaves the key;
`start` replaces the projected state (the fitted variant).
"""
function modal(s::Str, T, kicks, free; fmax = 16_000, start = nothing, back = Inf, more = [], depth = 0.0)
    H, R = Modes(s, true, fmax), Modes(s, false, fmax)
    q, p = zeros(length(H.w)), zeros(length(H.w))
    drive = [2 / (π * n) for n in eachindex(q)]
    out = zeros(round(Int, T * FS))
    t, j = 0.0, 1
    z, zv = 0.0, 0.0                                        # the end's position and speed
    line = 0.21 * s.L / heldlength(s)                       # its share at the pickup
    state = nothing
    tz = 0.0
    for n in eachindex(out)
        now = (n - 1) / FS
        if state === nothing
            while j <= length(kicks) && kicks[j][1] <= min(now, free)
                advance!(q, p, H, kicks[j][1] - t)
                t = kicks[j][1]
                @. p -= drive * kicks[j][2]
                z += zv * (t - tz)
                tz = t
                zv += kicks[j][2]
                j += 1
            end
            if free <= now
                advance!(q, p, H, free - t)
                P, bend = overlaps(s, length(R.w), length(q))
                state = start === nothing ? (P * q .+ (z + zv * (free - tz)) .* bend, P * p .+ zv .* bend) : deepcopy(start)
                q, p = copy.(state)                         # `state` stays as it was at release
                t = free
            end
        end
        advance!(q, p, state === nothing ? H : R, now - t)
        t = now
        if back <= now                                      # struck again while still moving
            # Onto the held modes, less the straight line to the end's position and speed.
            P, _ = overlaps(s, length(R.w), length(H.w))
            advance!(q, p, R, back - now)
            scale = whole(s) / heldlength(s)
            z, zv, tz, t = depth, more[1][2], back, back
            q, p = scale .* (P' * q) .- drive .* z, scale .* (P' * p) .- drive .* zv
            kicks, j, free, back, state = more, 2, Inf, Inf, nothing
            now - t > 0 && advance!(q, p, H, now - t)
            t = now
        end
        out[n] = state === nothing ? dot(p, H.at) + zv * line : dot(p, R.at)
    end
    out, state
end

# --------------------------------------------------------------------------- waveguide

"""
Lumped dispersion: `M` equal first-order allpasses, coefficient chosen for the round-trip
phase of partial `n` up to `fmax`; returns the coefficient and the remaining pure delay.
"""
function dispersion(s, len, M, fmax)
    ns = 1:max(3, count_modes(s, len, fmax))
    w = [omega(s, len, n) / FS for n in ns]
    phase(a, w) = w + 2atan(-a * sin(w), 1 + a * cos(w)) * 1.0      # lag of (a + z⁻¹)/(1 + a z⁻¹)
    best = (Inf, 0.0, 0.0)
    for a in -0.95:0.005:0.0
        lag = [2π * n - M * phase(a, x) for (n, x) in zip(ns, w)]
        d = dot(lag, w) / dot(w, w)
        e = maximum(abs, (lag .- d .* w) ./ (2π .* ns))
        d > 4 && e < best[1] && (best = (e, a, d))
    end
    best
end

"The fewest allpasses that keep every partial to 5 kHz within 0.2 %, at most 32."
function allpasses(s)
    for M in (1, 2, 4, 8, 16)
        dispersion(s, heldlength(s), M, 5_000)[1] < 0.002 && return M
    end
    32
end

"""
Velocity waves in two delay lines over the whole string. While the key is down an end with the
given motion sits at the anvil; when it leaves, the two parts join. Loss (one pole, right at
the fundamental and at 3 kHz) and dispersion are lumped at the tailpiece, for the held string.
"""
function guide(s::Str, T, kicks, free; M = allpasses(s), fmax = 5_000, over = 4)
    len = heldlength(s)
    err, a, d = dispersion(s, len, M, fmax)
    total = d * over
    D = floor(Int, (total - 0.5) / 2)                       # one way, speaking part
    frac = total - 2D                                       # rest: a first-order allpass
    c = (1 - frac) / (1 + frac)
    E = round(Int, D * (whole(s) / len - 1))
    right, left = zeros(D + E), zeros(D + E)
    at = D + E - round(Int, 0.21 * s.L / len * D)
    trip = 2len / wavespeed(s)
    gain(n) = exp(-sigma(s, len, n) * trip)
    hi = count_modes(s, len, 3000)
    g1, g2 = gain(1), gain(hi)
    # one pole b with gain g: |H|^2 = g^2 (1-b)^2 / (1 - 2 b cos w + b^2)
    w2 = omega(s, len, hi) / (FS * over)
    b = argmin(b -> abs(g1 * (1 - b) / sqrt(1 - 2b * cos(w2) + b^2) - g2), 0:0.001:0.95)
    ax, ay = zeros(M, over), zeros(M, over)                 # interleaved allpass states
    fx = fy = lp = 0.0
    yarn = exp(-s.yarn * 0.5 * float(SPLIT) * whole(s) / wavespeed(s))
    out = zeros(round(Int, T * FS) * over)
    zv, j = 0.0, 1
    for n in 0:length(out)-1
        t = n / (over * FS)
        while j <= length(kicks) && kicks[j][1] <= t
            zv += kicks[j][2]
            j += 1
        end
        x = right[end]
        i = n % over + 1
        for m in 1:M
            z = a * x + ax[m, i] - a * ay[m, i]
            ax[m, i], ay[m, i] = x, z
            x = z
        end
        z = c * x + fx - c * fy
        fx, fy = x, z
        lp = b * lp + (1 - b) * g1 * z
        end_in, pin_in = -lp, -yarn^2 * left[1]
        from_right, from_left = left[E+1], right[E]
        copyto!(right, 2, right, 1, D + E - 1)
        copyto!(left, 1, left, 2, D + E - 1)
        right[1], left[end] = pin_in, end_in
        if t < free                                         # a moving rigid end at the anvil
            right[E+1] = zv - from_right
            left[E] = zv - from_left
        end
        out[n+1] = right[at] + left[at]
    end
    downsample(out, over), (; err, a, M, delay = d)
end

# ---------------------------------------------------------------------------- measures

"Third-octave levels in dB of `x` between two times."
function bands(x, t0, t1; fmax = 6_000)
    i = round(Int, t0 * FS)+1:round(Int, t1 * FS)
    y = x[i] .* sinpi.((0:length(i)-1) ./ (length(i) - 1)) .^ 2
    n = 1 << 17
    P = abs2.(rfft([y; zeros(n - length(y))]))
    f = (0:n÷2) .* (FS / n)
    edges = 50 .* 2 .^ (0:1/3:log2(fmax / 50))
    [10log10(sum(P[lo.<=f.<hi]) + 1e-30) for (lo, hi) in zip(edges, edges[2:end])]
end

"RMS difference of the band levels within 50 dB of the reference's strongest, in dB."
function distance(x, y, t0, t1)
    a, b = bands(x, t0, t1), bands(y, t0, t1)
    keep = b .> maximum(b) - 50
    sqrt(mean(abs2, (a.-b)[keep]))
end
waveform(x, y, t0, t1) = (i = round(Int, t0 * FS)+1:round(Int, t1 * FS); norm(x[i] - y[i]) / norm(y[i]))

"Runs `f` over `xs` on Julia's threads, in order."
inparallel(f, xs) = fetch.([Threads.@spawn(f(x)) for x in xs])

"The reference's rate over 48 kHz. The short string's contact needs the finest."
fine(s) = s === HIGH ? 128 : 32

function main()
    println("strings (assumed lengths and masses):")
    foreach(println, inparallel((LOW, MID, HIGH)) do s
        r = reference(s, Key(release = 0.02), 0.2; lossless = true, over = fine(s) ÷ 4)
        rest = reference(s, Key(release = 1.0), 0.2; lossless = true, held = true, over = fine(s) ÷ 4)
        held, all = length(Modes(s, true, 16_000).w), length(Modes(s, false, 16_000).w)
        g = dispersion(s, heldlength(s), allpasses(s), 5_000)
        @sprintf("  %s: L %.2f m, tension %.1f N, modes to 16 kHz held %d, released %d; lossless energy drift %.1e free, %.1e on the resting tip (%d points); guide: %d allpasses, error %.4f",
                s.name, s.L, s.mu * wavespeed(s)^2, held, all, r.drift, rest.drift, r.N, allpasses(s), g[1])
    end)
    println("\nerror against the reference: third-octave RMS in dB (relative waveform error)")
    println("| String | v m/s | lift m/s | free at (true, rule) ms after key-up | part | reference at twice the step | modal, rule | modal, true path | guide, true path |")
    println("| --- | --- | --- | --- | --- | --- | --- | --- | --- |")
    cases = [(s, v, lift) for s in (LOW, MID, HIGH) for (v, lift) in ((1.0, 1.0), (4.0, 1.0), (2.0, 5.0))]
    foreach(print, inparallel(cases) do (s, v, lift)
        k = Key(; v, lift)
        r = reference(s, k, 0.6; over = fine(s))
        r2 = reference(s, k, 0.6; over = fine(s) ÷ 2)
        free = leaves(r, k)
        simple, rulefree = rule(s, k, 1 / 8FS)
        path = steps(r.path, r.dt, free)
        ideal, _ = modal(s, 0.6, steps(simple, 1 / 8FS, rulefree), rulefree)
        real, _ = modal(s, 0.6, path, free)
        g, _ = guide(s, 0.6, path, free)
        rows = map((("attack", 0.0, 0.05), ("held", 0.1, 0.3), ("release", free, free + 0.05))) do (part, t0, t1)
            cell(x) = @sprintf("%.1f (%.2f)", distance(x, r.out, t0, t1), waveform(x, r.out, t0, t1))
            @sprintf("| %s | %g | %g | %.2f, %.2f | %s | %s | %s | %s | %s |\n", s.name, v, lift,
                    1e3 * (free - k.release), 1e3 * (rulefree - k.release), part,
                    cell(r2.out), cell(ideal), cell(real), cell(g))
        end
        join(rows)
    end)
    println("\nrelease started from a fixed state instead of the projected one, over 8 moments in one period")
    foreach(println, inparallel((LOW, MID, HIGH)) do s
        times = 0.3 .+ (0:7) ./ 8 ./ s.f0
        starts = map(times) do t
            k = Key(release = t, lift = 5.0)
            (x = rule(s, k, 1 / 8FS); modal(s, t + 0.021, steps(x[1], 1 / 8FS, x[2]), x[2])[2])
        end
        avg = (mean(first.(starts)), mean(last.(starts)))
        e = map(times) do t
            k = Key(release = t, lift = 5.0)
            r = reference(s, k, t + 0.08; over = fine(s) ÷ 2)
            free = leaves(r, k)
            path = steps(r.path, r.dt, free)
            f(st) = distance(modal(s, t + 0.08, path, free; start = st)[1], r.out, free, free + 0.05)
            (f(avg), f(starts[1]), f(nothing))
        end
        @sprintf("  %s: mean state %.1f dB, one fixed state %.1f dB, projected %.1f dB", s.name,
                mean(getindex.(e, 1)), mean(getindex.(e, 2)), mean(getindex.(e, 3)))
    end)
    println("\nstruck again 20 ms after key-up, while the string still moves: error over the 50 ms after")
    foreach(println, inparallel((LOW, MID, HIGH)) do s
        k = Key(again = 0.32)
        r, r2 = reference(s, k, 0.5; over = fine(s)), reference(s, k, 0.5; over = fine(s) ÷ 2)
        free = leaves(r, k)
        i = findfirst(>(k.again), r.contact)
        back = r.contact[i]
        n = round(Int, back / r.dt)
        path = steps(r.path, r.dt, free)
        later = steps(r.path[n+1:end], r.dt, 1.0)
        more = [(t + back, dv) for (t, dv) in later]
        x, _ = modal(s, 0.5, path, free; back, more, depth = r.path[n+1])
        # The same strike on a string at rest: what forgetting the old motion would give.
        k0 = Key(release = 1.0)
        fresh = reference(s, k0, 0.2; over = fine(s))
        i0 = round(Int, back * FS)
        y = [zeros(i0); fresh.out][1:length(r.out)]
        @sprintf("  %s: modal %.1f dB (%.2f), reference at twice the step %.1f dB (%.2f), string restarted from rest %.1f dB (%.2f)",
                s.name, distance(x, r.out, back, back + 0.05), waveform(x, r.out, back, back + 0.05),
                distance(r2.out, r.out, back, back + 0.05), waveform(r2.out, r.out, back, back + 0.05),
                distance(y, r.out, back, back + 0.05), waveform(y, r.out, back, back + 0.05))
    end)
    println("\nprojection of a held string at rest on the anvil: what a band around equal wavelengths drops")
    for s in (LOW, MID, HIGH)
        H = Modes(s, true, 16_000)
        q, p = zeros(length(H.w)), zeros(length(H.w))
        k = Key()
        p .= [2k.v / (π * n) for n in eachindex(p)]
        advance!(q, p, H, k.d / k.v)
        p .-= [2k.v / (π * n) for n in eachindex(p)]
        advance!(q, p, H, 0.3)
        len, Lw = heldlength(s), whole(s)
        P, _ = overlaps(s, count_modes(s, Lw, 16_000), length(q))
        kin0, kin1 = len / 4 * sum(abs2, p), Lw / 4 * sum(abs2, P * p)
        keep = map((2, 4, 8, 16)) do b
            Q = [abs(m - n * Lw / len) <= b ? P[m, n] : 0.0 for m in axes(P, 1), n in axes(P, 2)]
            10log10(sum(abs2, (P - Q) * p) / sum(abs2, P * p))
        end
        @printf("  %s: kinetic energy after over before %.4f; a band of 2, 4, 8, 16 modes each side drops %s dB of the velocity\n",
                s.name, kin1 / kin0, join(round.(keep; digits = 1), ", "))
    end
end

abspath(PROGRAM_FILE) == @__FILE__() && main()
