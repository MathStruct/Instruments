"""
    ClavinetString

E-010, the part that needs no model file: one key of a Clavinet as a single set of modes of the
**whole** string, from the tuning pin to the tailpiece, with the key's tip and the anvil as
springs at one point (Electric piano 16 and 17). Strike, hold, release and a new strike on a
moving string all follow from the contact; the held string's modes are never needed. The yarn is a
row of dashpots where it lies. (Spread over the modes as extra decay it would damp the held note
too, which it does not touch.)

Every mode is advanced exactly over a step under a constant force. The contact force is the
difference of the springs' energy divided by the way the string moved, and the dashpots' force follows from the way
moved in the step. So while the key rests the energy of string and springs is conserved without losses
and never grows with them, whatever the step. One small loss is the method's own: the static
compliance (below) loses some of what it holds when a contact ends.

What the modes above the highest one computed would give way under the force is kept as a static
compliance. SI units.
"""
module ClavinetString

using LinearAlgebra: Diagonal, I, eigen

export StiffString, Tip, Strike, play, string_modes, pickup_weights, resting_modes

"The whole string between its pinned ends; `anvil` is where the key meets it, from the pin."
Base.@kwdef struct StiffString
    length::Float64
    anvil::Float64
    tension::Float64
    mass::Float64                      # per length
    bending::Float64                   # EI
    loss::Float64 = 0.4                # 1/s
    loss2::Float64 = 2e-4              # m²/s: decay grows with the wavenumber squared
    yarn::Float64 = 250.0              # extra decay where the yarn is, 1/s
    yarn_from::Float64 = 0.1 * anvil
    yarn_to::Float64 = 0.6 * anvil
    yarn_points::Int = 8
end

"The key's parts at the string. The tip is pressed on by `press` (m) beyond the anvil at `depth`."
Base.@kwdef struct Tip
    depth::Float64 = 1e-3
    press::Float64
    tip::Float64 = 3e3                 # N/m
    anvil::Float64 = 3e5               # N/m
    rest::Float64 = 2e-3               # height of the raised tip above the string
end

"One key stroke: speed down, moment of release, speed up."
Base.@kwdef struct Strike
    at::Float64 = 0.0
    speed::Float64 = 2.0
    release::Float64 = Inf
    lift::Float64 = 1.0
end

"Height of the tip's face at time `t`; from the first strike on it starts at the string."
function face(tip::Tip, strikes, t)
    low = -(tip.depth + tip.press)
    y = 0.0
    for (i, s) in enumerate(strikes)
        t < s.at && break
        start = i == 1 ? 0.0 : y
        stop = min(t, s.release)
        y = max(low, start - s.speed * (stop - s.at))
        if t > s.release
            until = i < length(strikes) ? min(t, strikes[i+1].at) : t
            y = min(tip.rest, y + s.lift * (until - s.release))
        end
    end
    y
end

"""
    string_modes(s, fmax) -> (; ω, σ, k)

Angular frequencies (undamped), decays (without the yarn's) and wavenumbers of the modes below `fmax` Hz.
"""
function string_modes(s::StiffString, fmax)
    k1 = π / s.length
    freq(k) = sqrt((s.tension * k^2 + s.bending * k^4) / s.mass)
    n = 1
    while freq((n + 1) * k1) < 2π * fmax
        n += 1
    end
    k = k1 .* (1:n)
    σ = [s.loss + s.loss2 * q^2 for q in k]
    (; ω = freq.(k), σ, k)
end

"Weight of each mode at a pickup `z` metres from the tailpiece."
pickup_weights(s::StiffString, k, z) = sin.(k .* (s.length - z))

energy(tip::Tip, y, face) = (tip.tip * max(y - face, 0.0)^2 + tip.anvil * max(-tip.depth - y, 0.0)^2) / 2

"Way the string gives at the anvil per static force, m/N, with all its modes."
function static_give(s::StiffString)
    a, b, L = s.anvil, s.length - s.anvil, s.length
    λ = sqrt(s.tension / s.bending)                           # 1 / length over which it bends
    bend = isfinite(λ) ? expm1(-2λ * a) * expm1(-2λ * b) / (-2λ * expm1(-2λ * L)) : 0.0
    (a * b / L - bend) / s.tension
end

"""
Position after the step, from where the string would go without force (`free`), where it was
(`before`) and how far a unit force moves it in the step (`give`): `y = free + give·F` with
`F = -(E(y) - E(before)) / (y - before)`. `F` falls with `y`, so the solution is unique;
Newton's steps are kept in a bracket.
"""
function contact(tip::Tip, free, before, give, face)
    # Difference quotient of max(x, 0)^2 / 2 between a and b, without cancellation.
    part(b, a) = (p = max(b, 0.0); o = max(a, 0.0); (p + o) / 2 * (b == a ? float(b > 0) : (p - o) / (b - a)))
    force(y) = tip.anvil * part(-tip.depth - y, -tip.depth - before) - tip.tip * part(y - face, before - face)
    F0 = force(free)
    F0 == 0 && return 0.0
    lo, hi = minmax(free, free + give * F0)
    y = (lo + hi) / 2
    for _ in 1:60
        g = y - free - give * force(y)
        g > 0 ? (hi = y) : (lo = y)
        next = y - g / (1 - give * (force(y + 1e-9) - force(y - 1e-9)) / 2e-9)
        lo < next < hi || (next = (lo + hi) / 2)
        abs(next - y) < 1e-16 && break
        y = next
    end
    force(y)
end

"Last sample up to which the key rests, if it has for `settle` seconds at time `t`; else 0."
function quiet(tip::Tip, strikes, t, settle, fs, N)
    isfinite(settle) || return 0
    way = tip.depth + tip.press
    stop = 0.0
    for (i, s) in enumerate(strikes)
        t < s.at && return i == 1 || t < stop + settle ? 0 : floor(Int, min(N, s.at * fs))
        stop = s.at + (i == 1 ? way : way + tip.rest) / s.speed
        t < s.release && return t < stop + settle ? 0 : floor(Int, min(N, s.release * fs))
        stop = s.release + (way + tip.rest) / s.lift
    end
    t < stop + settle ? 0 : N
end

"""
    resting_modes(s, tip, fmax; held) -> (; λ, V, Vi, q0, y, y0, rest)

While the key rests, string, springs and yarn are one linear system: tip and anvil both pressed
(`held`) or the string free. These are its own modes, over the string's modes up to `fmax`:
`(q - q0, q') = V c` with `c' = λ c` and `c = Vi (q - q0, q')`; the contact's position is
`y0 + real(y ⋅ c)`. Taking over `q` and `q'` is a change of basis and loses nothing; what the
compliance holds is set anew.
"""
function resting_modes(s::StiffString, tip::Tip, fmax; held)
    m = string_modes(s, fmax)
    n = length(m.k)
    M = s.mass * s.length / 2
    φ = sin.(m.k .* s.anvil)
    stiff = M .* m.ω .^ 2
    rest = max(0.0, static_give(s) - sum(φ .^ 2 ./ stiff))
    # F = (load - K φ⋅q) / (1 + K rest), from both springs and y = φ⋅q + rest F.
    K = held ? tip.tip + tip.anvil : 0.0
    load = held ? -tip.tip * (tip.depth + tip.press) - tip.anvil * tip.depth : 0.0
    soft = 1 + K * rest
    points = s.yarn > 0 ? s.yarn_points : 0
    width = (s.yarn_to - s.yarn_from) / max(points, 1)
    ψ = [sin(q * (s.yarn_from + (i - 0.5) * width)) for q in m.k, i in 1:points]
    A = [zeros(n, n) I
         (-Diagonal(m.ω .^ 2) - φ * φ' .* (K / soft / M)) (-Diagonal(2 .* m.σ) - ψ * ψ' .* (2 * s.yarn * s.mass * width / M))]
    q0 = (Diagonal(stiff) + φ * φ' .* (K / soft)) \ (φ .* (load / soft))
    λ, V = eigen(A)
    y = transpose(V[1:n, :]) * φ ./ soft
    (; λ, V, Vi = inv(V), q0, y, y0 = (φ' * q0 + rest * load) / soft, K, load, rest)
end

"""
    play(s, tip, strikes, fs, dur; pickups, fmax = 0.45fs, over = 1, settle = Inf)
        -> (; out, force, energy, mismatch, own)

`out` has the string's velocity at each of `pickups` (distances from the tailpiece) as columns,
at rate `fs`; the contact is computed `over` times as often. `force` is that of the key on the
string, `energy` that of string and springs, both per output sample. `mismatch`
is the largest difference (m) between the contact's position and that of the modes.

With a finite `settle`, the resting system's own modes ([`resting_modes`]) take over that many
seconds after the key has come to rest, if the string then presses on both springs or on none.
They need no contact. As soon as the string would leave that state the contact takes over again,
for at least `settle` seconds. `own` counts the samples these modes computed; `energy` is `NaN` there.
"""
function play(s::StiffString, tip::Tip, strikes, fs, dur; pickups, fmax = 0.45fs, over = 1, settle = Inf)
    all(i -> strikes[i].release <= strikes[i+1].at, 1:length(strikes)-1) ||
        throw(ArgumentError("a key must be released before it is struck again"))
    all(k -> k.at <= k.release && k.speed > 0 && k.lift > 0, strikes) ||
        throw(ArgumentError("a stroke needs speeds above zero and a release after its start"))
    m = string_modes(s, fmax)
    M = s.mass * s.length / 2                                 # modal mass of a sine
    dt = 1 / (fs * over)
    φ = sin.(m.k .* s.anvil)
    # Exact step of q'' + 2σ q' + ω² q = φ F / M with F constant.
    all(m.ω .> m.σ) || throw(ArgumentError("a mode is overdamped"))
    wd = sqrt.(m.ω .^ 2 .- m.σ .^ 2)
    e = exp.(-m.σ .* dt)
    c, sn = cos.(wd .* dt), sin.(wd .* dt)
    a = @. e * (c + m.σ / wd * sn)                            # q -> q
    b = @. e * sn / wd                                        # q' -> q
    a2 = @. -m.ω^2 * b                                        # q -> q'
    b2 = @. e * (c - m.σ / wd * sn)                           # q' -> q'
    gq = @. φ / M * (1 - a) / m.ω^2                           # force -> q
    gp = @. φ / M * b                                         # force -> q'
    stiff = @. M * m.ω^2
    n = length(m.k)
    # Static give at the anvil of all modes that are not computed: the closed form for the stiff
    # string between pinned ends, less the computed modes.
    rest = max(0.0, static_give(s) - sum(φ .^ 2 ./ stiff))
    # The yarn: forces Y = -R (z - z before) / dt at its points, with z = zfree + Gyy Y + Gya F.
    K = s.yarn > 0 ? s.yarn_points : 0
    width = (s.yarn_to - s.yarn_from) / max(K, 1)
    ψ = [sin(q * (s.yarn_from + (i - 0.5) * width)) for q in m.k, i in 1:K]
    R = 2 * s.yarn * s.mass * width / dt
    gy = ψ ./ M .* (1 .- a) ./ m.ω .^ 2                       # as gq, per point
    py = ψ ./ M .* b
    Y0 = -((I + R .* (ψ' * gy)) \ Matrix(R * I, K, K))        # forces per way moved freely
    YF = Y0 * (ψ' * gq)                                       # forces per contact force
    ay = Y0' * (gy' * φ)                                      # their effect at the anvil
    give = sum(φ .* gq) + 2rest + sum((gy' * φ) .* YF; init = 0.0)
    way, Y = zeros(K), zeros(K)
    q, p = zeros(n), zeros(n)
    weights = reduce(hcat, [pickup_weights(s, m.k, z) for z in pickups])
    N = round(Int, dur * fs)
    out, forces, energies = zeros(N, length(pickups)), zeros(N), zeros(N)
    # `w` is what the uncomputed modes give way: a spring without mass, taken at the middle of the
    # step, so that it too returns what it takes. A step that
    # ends without force is done again with the spring taken at its end, which can only lose energy.
    F, y, w, mismatch = 0.0, 0.0, 0.0, 0.0
    rests = Dict{Bool,Any}()
    own, i, wait = 0, 0, 0
    while i < N
        i += 1
        last_ = i > wait ? quiet(tip, strikes, (i - 1) / fs, settle, fs, N) : 0
        if last_ > i
            h = face(tip, strikes, i / fs)
            held = h < -tip.depth
            fits(y) = held ? h < y < -tip.depth : -tip.depth < y < h
            r = get!(() -> resting_modes(s, tip, fmax; held), rests, held)
            c = r.Vi * [q .- r.q0; p]
            turn = exp.(r.λ .* dt)
            read = transpose(r.V[n+1:end, :]) * weights
            l = i - 1
            while fits(y) && l < last_
                next, there = c, y
                for _ in 1:over                               # as often as the contact would look
                    next = next .* turn
                    there = r.y0 + real(sum(r.y .* next))
                    fits(there) || break
                end
                fits(there) || break
                l, c, y = l + 1, next, there
                out[l, :] .= real.(vec(transpose(c) * read))
                forces[l] = held ? -tip.tip * (y - h) - tip.anvil * (y + tip.depth) : 0.0
                energies[l] = NaN
            end
            wait = l < last_ ? l + ceil(Int, settle * fs) : 0
            if l >= i
                own += l - i + 1
                x = real.(r.V * c)
                q .= x[1:n] .+ r.q0
                p .= x[n+1:end]
                F = forces[l]
                w = rest * F
                i = l
                continue
            end
        end
        for j in 1:over
            t = ((i - 1) * over + j) * dt
            fy = 0.0
            @inbounds @simd for r in 1:n
                fy += φ[r] * (a[r] * q[r] + b[r] * p[r])
            end
            for i in 1:K
                moved = 0.0
                @inbounds @simd for r in 1:n
                    moved += ψ[r, i] * ((a[r] - 1) * q[r] + b[r] * p[r])
                end
                way[i] = moved
                fy += ay[i] * moved
            end
            h = face(tip, strikes, t)
            before, free = y, fy - w
            F = contact(tip, free, y, give, h)
            y = free + give * F
            w = 2rest * F - w
            if F == 0
                F = contact(tip, fy, before, give - rest, h)
                y = fy + (give - rest) * F
                w = rest * F
            end
            @inbounds @simd for r in 1:n
                x = a[r] * q[r] + b[r] * p[r] + gq[r] * F
                p[r] = a2[r] * q[r] + b2[r] * p[r] + gp[r] * F
                q[r] = x
            end
            for i in 1:K
                Y[i] = YF[i] * F
                for l in 1:K
                    Y[i] += Y0[i, l] * way[l]
                end
                @inbounds @simd for r in 1:n
                    q[r] += gy[r, i] * Y[i]
                    p[r] += py[r, i] * Y[i]
                end
            end
            mismatch = max(mismatch, abs(y - w - sum(φ[r] * q[r] for r in 1:n)))
            j == over && (energies[i] = energy(tip, y, h) + (rest > 0 ? w^2 / 2rest : 0.0))
        end
        out[i, :] .= weights' * p
        forces[i] = F
        energies[i] += sum(M / 2 * p[r]^2 + stiff[r] / 2 * q[r]^2 for r in 1:n)
    end
    (; out, force = forces, energy = energies, mismatch, own)
end

end
