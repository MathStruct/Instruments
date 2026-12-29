"""
    BarPiano

E-009, the part that needs no model file: an offline reference for one key of a Rhodes or a
Wurlitzer. Hammer pulse → bar modes → static pickup curve → time derivative.

- The bar is clamped at one end and may carry a tip mass ([`clamped_bar`](@ref); Electric
  piano 01).
- The hammer gives one half-sine force pulse; it does not feel the bar (Electric piano 03).
  The modes' motion follows in closed form.
- The pickup sees the tip through a bell `Φ(x) = (1 + ((x - rest)/width)²)^(-3/2)`, with its own
  width on each side for the Wurlitzer. The output is `dΦ/dt = Φ'(x) ẋ`, evaluated
  analytically at `over` times the rate and band-limited. What the bell makes above `over`/2 times
  the rate folds back; the tests bound it for swings up to 5 widths.

SI units; the tip's displacement and the pickup's width share one unit, only their ratio counts.
"""
module BarPiano

using FFTW: rfft, irfft

export clamped_bar, BarKey, Damper, bar_motion, pickup, render_key

"""
    clamped_bar(n; tip_mass = 0) -> (ratios, shape)

First `n` modes of a uniform bar clamped at `z = 0` and free at `z = 1`, carrying `tip_mass`
(in bar masses) at its end. `ratios` are the frequencies over that of the first mode;
`shape(i, z)` is mode `i`'s deflection, 1 at the tip. At most 100 modes.
"""
function clamped_bar(n::Integer; tip_mass = 0.0)
    1 <= n <= 100 || throw(ArgumentError("1 to 100 modes, not $n"))
    g(b) = 1 / cosh(b) + cos(b) + tip_mass * b * (cos(b) * tanh(b) - sin(b))   # over cosh
    roots = Float64[]
    b, step = 0.1, 0.01
    while length(roots) < n
        if signbit(g(b)) != signbit(g(b + step))
            lo, hi = b, b + step
            for _ in 1:60
                mid = (lo + hi) / 2
                signbit(g(mid)) == signbit(g(lo)) ? (lo = mid) : (hi = mid)
            end
            push!(roots, (lo + hi) / 2)
        end
        b += step
    end
    function shape(i, z)
        b = roots[i]
        # The textbook form is a small difference of large terms; here the growing part is
        # taken out by hand: cosh - k sinh = exp(-) + (1 - k) sinh.
        d = sin(b) + sinh(b)
        k = (cos(b) + cosh(b)) / d
        rest = (sin(b) - cos(b) - exp(-b)) / d                # 1 - k
        w(z) = exp(-b * z) + rest * sinh(b * z) - cos(b * z) + k * sin(b * z)
        w(z) / w(1.0)
    end
    return (roots ./ roots[1]) .^ 2, shape
end

"Extra decay (1/s) from `at` seconds on, when the damper falls: after the hammer has left."
Base.@kwdef struct Damper
    at::Float64
    rate::Float64
end

"""
One key. `amp[i]` is mode `i`'s velocity at the tip per unit of hammer impulse (its shape at the
strike point over its modal mass). `rest`, `width` and `width_far` describe the pickup's bell;
`width_far` applies where the tip is beyond the bell's middle.
"""
Base.@kwdef struct BarKey
    freq::Vector{Float64}
    t60::Vector{Float64}
    amp::Vector{Float64}
    contact::Float64 = 2e-3
    rest::Float64 = 0.5
    width::Float64 = 1.0
    width_far::Float64 = width
end

"Integral of `sin(a s) e^(-p s)` from 0 to `t`."
function pulse_integral(a, p, t)
    d = p^2 + a^2
    # A bar that swings with the pulse (p = ±ia): the quotient becomes 0/0, its limit is finite.
    abs(d) < 1e-7a^2 && return complex(sin(a * t)^2 / 2a, -sign(imag(p)) * (t / 2 - sin(2a * t) / 4a))
    return (a - exp(-p * t) * (p * sin(a * t) + a * cos(a * t))) / d
end

"""
`pulse_integral(a, p, t) * exp(p t)`, the mode's state at `t`. In closed form, because `exp(-p t)`
alone overflows for a mode that dies out many times within the contact.
"""
function pulse_state(a, p, t)
    d = p^2 + a^2
    abs(d) < 1e-7a^2 && return pulse_integral(a, p, t) * exp(p * t)
    return (a * exp(p * t) - (p * sin(a * t) + a * cos(a * t))) / d
end

"""
    bar_motion(key, impulse, t; damper = nothing) -> (x, ẋ)

Displacement and velocity of the tip at times `t` (s, the hammer lands at 0). A damper adds to the
decay from its moment on; displacement and velocity stay continuous.
"""
function bar_motion(key::BarKey, impulse, t::AbstractVector; damper = nothing)
    damper === nothing || damper.at >= key.contact ||
        throw(ArgumentError("the damper falls while the hammer still touches"))
    x, v = zeros(length(t)), zeros(length(t))
    a = π / key.contact
    peak = impulse * a / 2                                    # so that the pulse's area is `impulse`
    for (f, t60, amp) in zip(key.freq, key.t60, key.amp)
        σ, ω = 3log(10) / t60, 2π * f
        p = complex(-σ, ω)
        whole = pulse_state(a, p, key.contact)          # when the hammer leaves
        if damper !== nothing
            z = peak * amp / ω * whole * exp(p * (damper.at - key.contact))
            x0, v0 = imag(z), imag(p * z)
            σd = σ + damper.rate
            σ^2 + ω^2 > σd^2 || throw(ArgumentError("the damper stops the mode at $f Hz without a swing"))
            ωd = sqrt(σ^2 + ω^2 - σd^2)
        end
        for (i, s) in enumerate(t)
            s <= 0 && continue
            q = s < key.contact ? pulse_state(a, p, s) : whole * exp(p * (s - key.contact))
            if damper !== nothing && s > damper.at
                τ = s - damper.at
                e, (sn, cs) = exp(-σd * τ), sincos(ωd * τ)
                b = (v0 + σd * x0) / ωd
                x[i] += e * (x0 * cs + b * sn)
                v[i] += e * (v0 * cs - (σd * b + ωd * x0) * sn)
                continue
            end
            z = peak * amp / ω * q
            x[i] += imag(z)
            v[i] += imag(p * z)
        end
    end
    return x, v
end

"The pickup's curve and its slope at tip displacement `x`."
function pickup(key::BarKey, x)
    w = x > key.rest ? key.width_far : key.width
    u = (x - key.rest) / w
    s = 1 + u^2
    return s^-1.5, -3u / w * s^-2.5
end

"""
    render_key(key, impulse, fs, dur; damper = nothing, over = 8) -> Vector

The pickup's signal at rate `fs` for `dur` seconds, without what the computed signal holds above
`fs`/2. Modes must lie below a quarter of the computing rate `over * fs`; harmonics beyond half of
it fold back, which is negligible in the range the tests cover.
"""
function render_key(key::BarKey, impulse, fs, dur; damper = nothing, over = 8)
    maximum(key.freq) < over * fs / 4 || throw(ArgumentError("a mode is too high for over = $over"))
    n = round(Int, dur * fs)
    m = nextpow(2, n + round(Int, 0.05fs))                    # room, so that the end does not wrap
    x, v = bar_motion(key, impulse, (0:m*over-1) ./ (over * fs); damper)
    y = [pickup(key, a)[2] * b for (a, b) in zip(x, v)]
    fade = round(Int, 0.02fs) * over
    y[end-fade+1:end] .*= range(1, 0; length = fade)
    Y = rfft(y)
    keep = Y[1:m÷2+1]
    keep[end] = 0
    return irfft(keep, m)[1:n] ./ over
end

end
