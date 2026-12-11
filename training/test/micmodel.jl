module TestMicModel

using Test
using InstrumentsTraining
using InstrumentsTraining.MicModel
using LinearAlgebra: norm
using Random
using FFTW: rfft, irfft

roots_of_biquad(a1, a2) = ((-a1 + sqrt(complex(a1^2 - 4a2))) / 2,
                            (-a1 - sqrt(complex(a1^2 - 4a2))) / 2)

@testset "Microphone model" begin
    rate = 48_000.0
    source = (0.0, 0.0, 0.0)
    neutral = Capsule((0.0, -1.0, 0.0), 0.0, 0.0, -0.7)
    scene = Scene(source, (neutral, neutral); rate)
    impulse = [1.0; zeros(1023)]
    dropped = [zeros(24); impulse[1:end-24]]
    @test render(scene, impulse) == hcat(dropped, dropped)
    @test delay_kernel(31.0)[2] == ntuple(i -> Float64(i == 24), 48)

    # Move the source by 17 sound-travel samples on the capsule axis.
    moved = Scene((0.0, 17 * 343 / rate, 0.0), scene.capsules; rate, r0 = 1.0)
    path = coefficients(moved)[1].paths[1]
    @test path.delay ≈ 17.0
    @test path.gain ≈ 1 / (1 + 17 * 343 / rate)

    close = Capsule((0.0, -0.01, 0.0), 0.0, 0.0, 0.0)
    path = coefficients(Scene(source, (close, close); rate))[1].paths[1]
    @test path.delay == 0
    @test path.gain == 1
    @test coefficients(Scene(source, (close, close); rate, r0 = 0.025))[1].paths[1].gain == 0.5
    @test_throws ArgumentError coefficients(Scene((NaN, 0.0, 0.0), scene.capsules; rate))
    @test_throws ArgumentError coefficients(Scene(source, scene.capsules; rate = Inf))
    @test_throws ArgumentError coefficients(Scene(source, scene.capsules;
        rate, images = [ImageSource(source, Inf)]))

    left = Capsule((-0.3, -1.0, 0.0), 0.0, 0.0, 50.0)
    right = Capsule((0.3, -1.0, 0.0), 0.0, 0.0, 50.0)
    off = Scene((-0.2, 0.1, 0.15), (left, right); rate)
    mirror = Scene((0.2, 0.1, 0.15), off.capsules; rate)
    output = render(off, impulse)
    @test render(mirror, impulse) == output[:, [2, 1]]
    on_axis = render(Scene((0.0, 0.1, 0.15), off.capsules; rate), impulse)
    @test on_axis[:, 1] == on_axis[:, 2]
    rl = norm(collect(off.source .- left.position))
    rr = norm(collect(off.source .- right.position))
    for f in (0.01, 0.1, 0.17, 0.3)
        ω = 2π * f
        observed = abs(sum((output[:, 1] + output[:, 2]) .* cis.(-ω .* (0:1023))))
        expected = abs(1 + rl / rr * cis(-ω * (rr - rl) * rate / 343))
        @test isapprox(observed, expected; atol = 0.002)
    end

    for fraction in (0.0, 0.01, 0.13, 0.27, 0.5, 0.81, 0.99)
        start, taps = delay_kernel(8.0 + fraction)
        indices = start .+ (0:47)
        for f in range(0.0, 0.4; length = 401)
            terms = collect(taps) .* cis.(-2π * f .* indices)
            h = sum(terms)
            @test abs(20log10(abs(h))) ≤ 0.1
            @test abs(real(sum(indices .* terms) / h) - (32 + fraction)) ≤ 0.02
        end
    end

    colour = ((-0.1, 0.2, 0.3), (0.2, -0.3, -0.1), (0.5, 0.1, 0.4), (0.8, -0.2, 0.1))
    coloured = Capsule(left.position, 0.37, 0.1, 0.3, colour)
    reflected = Scene(off.source, (coloured, right); rate,
        images = [ImageSource((-0.2, 0.1, -1.15), -0.5)])
    @test abs(colour_response(coefficients(reflected)[1], 2π * 1000 / rate)) ≈ 1
    mirror_point((x, y, z)) = (-x, y, z)
    mirror_capsule(c) = Capsule(mirror_point(c.position), -c.azimuth, c.elevation, c.directivity, c.colour)
    mirrored = Scene(mirror_point(reflected.source), reverse(map(mirror_capsule, reflected.capsules)); rate,
        images = [ImageSource(mirror_point(i.position), i.reflection) for i in reflected.images])
    @test render(mirrored, impulse) == render(reflected, impulse)[:, [2, 1]]
    bad_colour = Capsule(left.position, 0.0, 0.0, 0.0, ntuple(_ -> (0.0, NaN, 0.0), 4))
    @test_throws ArgumentError coefficients(Scene(source, (bad_colour, right); rate))
    # Compare using a band-limited pulse, with room on both sides for an exact FFT delay.
    pulse = irfft([cis(-2π * k * 384 / 4096) * exp(-(k / 450)^4) for k in 0:2048], 4096)
    @test norm(render(reflected, pulse) - render_reference(reflected, pulse)) /
        norm(render_reference(reflected, pulse)) ≤ 0.001

    for fs in (44100.0, 48000.0, 96000.0), frequency in (-50.0, 50.0),
            gain in (-50.0, 50.0), q in (-50.0, 50.0)
        extreme = Capsule(neutral.position, neutral.azimuth, neutral.elevation, 0.0,
                          ntuple(_ -> (frequency, gain, q), 4))
        s = Scene(source, (extreme, extreme); rate = fs)
        for (b0, b1, b2, a1, a2) in coefficients(s)[1].filters
            @test all(isfinite, (b0, b1, b2))
            @test all(abs.(roots_of_biquad(a1, a2)) .< 1)
        end
        @test all(isfinite, render(s, impulse))
    end

    # Spec: section gain is 12 tanh(w) dB, so a peak or shelf saturates at ±12 dB.
    for kind in 1:4, w in (-50.0, 50.0)
        b0, b1, b2, a1, a2 = InstrumentsTraining.MicModel.biquad(kind, (0.0, w, 0.0), rate)
        ω = kind == 1 ? 1e-6 : kind == 4 ? π - 1e-6 : 2π * 50 * sqrt(0.44 * rate / 50) / rate
        z = cis(-ω)
        h = (b0 + b1*z + b2*z^2) / (1 + a1*z + a2*z^2)
        @test isapprox(20log10(abs(h)), 12 * sign(w); atol = 1e-3)
    end

    # Independent formulas (from the GLM review probes): geometry and RBJ cookbook.
    rng = Random.MersenneTwister(777)
    σ(x) = 1 / (1 + exp(-x))
    for _ in 1:100
        src = Tuple(randn(rng, 3))
        cap = Capsule(Tuple(randn(rng, 3) .+ (0.0, -1.0, 0.0)), randn(rng), randn(rng), randn(rng))
        imgs = [ImageSource(Tuple(randn(rng, 3)), randn(rng)) for _ in 1:rand(rng, 0:3)]
        ch = coefficients(Scene(src, (cap, cap); images = imgs, rate))[1]
        r0 = max(0.05, sqrt(sum(abs2, src .- cap.position)))
        axis = (sin(cap.azimuth)cos(cap.elevation), cos(cap.azimuth)cos(cap.elevation), sin(cap.elevation))
        α = σ(cap.directivity)
        for (p, pos, ρ) in zip(ch.paths, [src; [i.position for i in imgs]], [1.0; [σ(i.reflection) for i in imgs]])
            d = pos .- cap.position
            r = sqrt(sum(abs2, d))
            rd = max(r, 0.05)
            @test p.delay ≈ (rd - r0) / 343 * rate atol = 1e-9
            @test p.gain ≈ ρ * (α + (1 - α) * sum(axis .* d) / r) * r0 / rd atol = 1e-12
        end
    end
    function cookbook(kind, f, db, q, fs)
        A, w0 = 10^(db / 40), 2π * f / fs
        c, al = cos(w0), sin(w0) / (2q)
        t = 2sqrt(A) * al
        b, a = kind in (2, 3) ? ((1 + al*A, -2c, 1 - al*A), (1 + al/A, -2c, 1 - al/A)) :
            kind == 1 ? ((A*((A+1) - (A-1)*c + t), 2A*((A-1) - (A+1)*c), A*((A+1) - (A-1)*c - t)),
                         ((A+1) + (A-1)*c + t, -2((A-1) + (A+1)*c), (A+1) + (A-1)*c - t)) :
                        ((A*((A+1) + (A-1)*c + t), -2A*((A-1) + (A+1)*c), A*((A+1) + (A-1)*c - t)),
                         ((A+1) - (A-1)*c + t, 2((A-1) - (A+1)*c), (A+1) - (A-1)*c - t))
        return (b ./ a[1]..., a[2] / a[1], a[3] / a[1])
    end
    for fs in (44100.0, 96000.0), u in -4:2.0:4, w in -4:2.0:4, q in -4:2.0:4, kind in 1:4
        want = cookbook(kind, 50 * (0.44fs / 50)^σ(u), 12tanh(w), 0.3 + 3.7σ(q), fs)
        @test all(isapprox.(InstrumentsTraining.MicModel.biquad(kind, (u, w, q), fs), want; rtol = 1e-12, atol = 1e-14))
    end

    # Active source x, azimuth, elevation, alpha, reflection, peak f/gain/Q.
    # Explicit r0 fixes the time gauge and puts the first direct delay on either side of 19.
    function mic_objective(p, r0, input, target)
        c = Capsule((-0.3, -1.0, 0.0), p[2], p[3], p[4],
            ((0.0, 0.0, 0.0), (p[6], p[7], p[8]), (0.0, 0.0, 0.0), (0.0, 0.0, 0.0)))
        s = Scene((p[1], 0.1, 0.15), (c, c); rate = 48000.0, r0,
            images = [ImageSource((-0.2, 0.1, -0.43), p[5])])
        y = render(s, input)
        loss = 0.0
        for i in eachindex(target)
            loss += (y[i, 1] - target[i])^2
        end
        return loss
    end
    p = [-0.2, 0.4, 0.56, -0.4, -0.2, 0.42, 0.3, 0.12]
    input = [sin(0.55i) * exp(-((i - 40) / 17)^2) for i in 1:220]
    target = [cos(0.31i) * exp(-((i - 72) / 28)^2) for i in 1:220]
    distance = sqrt(0.1^2 + 1.1^2 + 0.15^2)
    for delay in (19.0, 19.31)
        r0 = distance - delay * 343 / rate
        gradient = parameter_gradient(mic_objective, p, r0, input, target)
        for i in eachindex(p)
            h = 2e-6
            plus, minus = copy(p), copy(p)
            plus[i] += h
            minus[i] -= h
            central = (mic_objective(plus, r0, input, target) -
                       mic_objective(minus, r0, input, target)) / (2h)
            @test isapprox(gradient[i], central; rtol = 1e-4)
        end
    end
end

end # module
