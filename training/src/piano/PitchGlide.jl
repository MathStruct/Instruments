"""
Does a loud note start sharp? (T-131)

A large vibration raises the string's tension, by an amount proportional to its energy, and the
tension moves every partial by the same interval. So the frequency of partial `n` is
`f_n·(1 + κ·e(t))` with `e(t)` the note's energy relative to its start, and `κ` (in cents) the
glide. Beating strings also move the measured frequency, but differently in every partial and
alike in a soft and a loud strike: the median over partials and the difference between layers
take most of it out.
"""
module PitchGlide

using Statistics: median, mean

export partial_course, glide

"""
    partial_course(x, fs, onset, f; window = 0.2, hop = 0.05, stop) -> (t, cents, power)

Frequency (cents from `f`) and power of the partial near `f` (Hz) over time, from the phase
between two Hann windows `hop` apart. `t` counts from `onset` (a sample index).
"""
function partial_course(x::AbstractVector, fs, onset::Integer, f; window = 0.2, hop = 0.05, stop = 6.0)
    n, h = round(Int, window * fs), round(Int, hop * fs)
    w = [sinpi(j / n)^2 for j in 0:n-1]
    turn = [cispi(-2f * j / fs) for j in 0:n-1]
    at(s) = sum(x[s+j] * w[j+1] * turn[j+1] for j in 0:n-1) * cispi(-2f * (s - onset) / fs)
    starts = onset:h:min(length(x) - n + 1, onset + round(Int, stop * fs))
    z = [at(s) for s in starts]
    t = [(starts[i] - onset + (n + h) / 2) / fs for i in 1:length(z)-1]
    cents = [1200 * log2(1 + angle(z[i+1] * conj(z[i])) / (2π * hop * f)) for i in 1:length(z)-1]
    return t, cents, [abs(z[i] * z[i+1]) for i in 1:length(z)-1]
end

"""
    glide(x, fs, onset, freqs; range_db = 35, ...) -> (cents, spread, partials)

`κ` in cents: per partial the slope of its frequency over the note's energy (least squares, points
within `range_db` of the partial's start), then the median; `spread` is the median absolute
deviation of the partials' values.
"""
function glide(x, fs, onset, freqs; range_db = 35.0, options...)
    courses = [partial_course(x, fs, onset, f; options...) for f in freqs]
    energy = sum(c[3] for c in courses)
    e = energy ./ energy[1]
    slopes = Float64[]
    for (_, cents, power) in courses
        power[1] > 1e-4 * maximum(c[3][1] for c in courses) || continue
        ok = findall(p -> p > power[1] * 10^(-range_db / 10), power)
        length(ok) >= 10 || continue
        u, v = e[ok] .- mean(e[ok]), cents[ok] .- mean(cents[ok])
        sum(abs2, u) > 0.05 && push!(slopes, sum(u .* v) / sum(abs2, u))
    end
    isempty(slopes) && return (cents = NaN, spread = NaN, partials = 0)
    m = median(slopes)
    return (cents = m, spread = median(abs.(slopes .- m)), partials = length(slopes))
end

end
