using Test, Random
using InstrumentsTraining.Piano.Dampers

@testset "damper nodes: a real pattern predicts another release, chance does not (T-127)" begin
    rng = Xoshiro(127)
    key(rate, spread) = [Dict(n => rate(n) * exp(spread * randn(rng)) for n in 1:20) for _ in 1:3]
    p = (c = 1.0, a = 6.0, x = 0.12)
    clean = key(n -> node_rate(p, n), 0.0)[1]
    n = sort!(collect(keys(clean)))
    f = fit_nodes(n, [clean[k] for k in n])
    @test f.x ≈ p.x atol = 0.002
    @test f.a / f.c ≈ 6.0 rtol = 0.01
    pattern = [key(k -> node_rate(p, k), 0.2) for _ in 1:20]
    chance = [key(_ -> 5.0, 0.4) for _ in 1:20]
    of(set, name) = sum(getproperty(held_out(k), name) for k in set) / length(set)
    @test of(pattern, :nodes) < 0.6 * of(pattern, :flat)
    @test of(chance, :nodes) > of(chance, :flat)
    # partials that differ in every release alike, but not by a node pattern
    odd = [(r = Dict(k => 5exp(0.5randn(rng)) for k in 1:20); key(k -> r[k], 0.1)) for _ in 1:20]
    @test of(odd, :own) < 0.4 * of(odd, :flat)
    @test of(odd, :own) < 0.6 * of(odd, :nodes)
    @test repeating_share(chance) < 0.15
    @test repeating_share(odd) > 0.9
    @test held_out([clean]) === nothing
end

@testset "damper landing: a known delay and rate are recovered (T-127)" begin
    at, window = -0.06:0.02:0.24, 0.06
    points, curves = landing_curves(at, window)
    rng = Xoshiro(1)
    fs = 8000
    for (delay, rate, rest) in ((0.0, 60.0, 0.0), (0.03, 150.0, 0.05), (0.06, 40.0, 0.1))
        # the level of a real signal under the window, not the module's own integral
        gain(t) = sqrt(t <= delay ? 1.0 : (1 - rest) * 10^(-rate * (t - delay) / 10) + rest)
        level = map(at) do c
            t = range(c - window / 2, c + window / 2; length = round(Int, window * fs))
            w = cospi.((t .- c) ./ window) .^ 2
            20log10(abs(sum(w .* gain.(t) .* cispi.(2 * 440 .* t) .* cispi.(-2 * 440 .* t)))) + 0.1randn(rng)
        end
        f = fit_landing(level, points, curves)
        @test f.delay ≈ delay atol = 0.0075
        @test f.damped ≈ rate rtol = 0.25
        @test f.rms_db < 0.3
    end
end
