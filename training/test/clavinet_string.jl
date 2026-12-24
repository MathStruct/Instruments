using InstrumentsTraining.ClavinetString
using InstrumentsTraining.ClavinetString: contact, energy, face, static_give
using FFTW: rfft

@testset "Clavinet: string, tip and anvil" begin
    fs = 48_000.0
    # The D3 of E-007: 0.5 m speaking, 16 % of the whole beyond the anvil, B = 9e-5.
    L, f0, μ, B = 0.5, 146.8, 1.5e-3, 9e-5
    c = 2L * f0
    κ = c * L * sqrt(B) / π
    string_(; kw...) = StiffString(; length = L / 0.84, anvil = 0.16L / 0.84, tension = μ * c^2,
        mass = μ, bending = μ * κ^2, kw...)
    s = string_()
    pull = s.tension * (1 / s.anvil + 1 / L)                  # static force per depth
    tip = Tip(press = 2 * pull * 1e-3 / 3e3)
    "Frequency of the strongest line within 40 cents of `f`, by a parabola on a long spectrum."
    function line(x, f)
        n = length(x)
        N = nextpow(2, 8n)
        m = log.(abs.(rfft([x .* [sinpi(i / n)^2 for i in 0:n-1]; zeros(N - n)])) .+ 1e-300)
        lo, hi = round.(Int, f .* (2^(-40 / 1200), 2^(40 / 1200)) .* N ./ fs) .+ 1
        k = lo - 1 + argmax(m[lo:hi])
        (k - 1 + 0.5 * (m[k-1] - m[k+1]) / (m[k-1] - 2m[k] + m[k+1])) * fs / N
    end
    cents(a, b) = 1200log2(a / b)

    @testset "the tip's path" begin
        k = [Strike(speed = 2.0, release = 0.1, lift = 1.0), Strike(at = 0.2, speed = 2.0)]
        low = -(tip.depth + tip.press)
        @test face(tip, k, 0.0) == 0
        @test face(tip, k, 0.05) == low
        @test face(tip, k, 0.1005) ≈ low + 0.5e-3
        @test face(tip, k, 0.19) == tip.rest
        @test face(tip, k, 0.2005) ≈ tip.rest - 1e-3
        @test face(tip, k, 0.3) == low
    end

    @testset "one stroke after the other" begin
        two = [Strike(release = 0.1), Strike(at = 0.05)]
        @test_throws ArgumentError play(s, tip, two, fs, 0.01; pickups = [0.1])
    end

    @testset "static give" begin
        k = string_modes(s, 3e6).k
        φ2 = sin.(k .* s.anvil) .^ 2
        @test static_give(s) ≈ sum(φ2 ./ (s.length / 2 .* (s.tension .* k .^ 2 .+ s.bending .* k .^ 4))) rtol = 1e-4
        @test static_give(string_(bending = 0.0)) ≈ s.anvil * L / (s.length * s.tension)
    end

    @testset "the force and the springs' energy" begin
        # Across the anvil's edge, by less than a picometre.
        for (a, b) in ((-1e-3 + 4e-13, -1e-3 - 4e-13), (-1e-3 - 1e-5, -1e-3 + 1e-6), (-2e-3, -2e-3 + 1e-9))
            F = contact(tip, b, a, 0.0, tip.rest)
            work = energy(tip, a, tip.rest) - energy(tip, b, tip.rest)
            @test F * (b - a) ≈ work rtol = 1e-3 atol = 1e-28
            @test F > 0
        end
    end

    @testset "no energy from a contact that ends" begin
        # A stroke for which dropping what the compliance holds would add 6 % at one step.
        free = string_(loss = 0.0, loss2 = 0.0, yarn = 0.0)
        hard = Tip(press = 0.002150208478793095, anvil = 794105.7645725742)
        k = Strike(speed = 8.344227826915013, release = 0.01722789785799597, lift = 11.57528544342017)
        r = play(free, hard, [k], 8_000.0, 0.15; pickups = [0.1], fmax = 3_000)
        up = k.release + (hard.rest + hard.depth + hard.press) / k.lift
        i = ceil(Int, 8000up) + 2:length(r.energy)            # the tip is up and rests
        @test any(!=(0), r.force[i])
        @test all(<=(1e-9 * r.energy[i[1]]), diff(r.energy[i]))
    end

    @testset "contact and modes agree on the position" begin
        # With the yarn's dashpots acting on the anvil's point in the same step.
        for over in (1, 4)
            @test play(s, tip, [Strike(release = 0.05)], fs, 0.1; pickups = [0.1], over).mismatch < 1e-13
        end
    end

    @testset "energy" begin
        high = Tip(; press = tip.press, rest = 0.01)            # the string never reaches it again
        free = string_(loss = 0.0, loss2 = 0.0, yarn = 0.0)
        for over in (1, 4)
            # Only the moving key changes the energy: constant while it rests and after it left.
            r = play(free, high, [Strike(release = 0.1)], fs, 0.4; pickups = [0.1], over)
            e = r.energy
            at(t) = e[round(Int, t * fs)]
            @test all(i -> isapprox(e[i], at(0.02); rtol = 1e-9), round(Int, 0.02fs):round(Int, 0.099fs))
            after = round(Int, 0.12fs):length(e)
            @test all(==(0), r.force[after])
            @test all(i -> isapprox(e[i], at(0.12); rtol = 1e-9), after)
            # With losses it never grows.
            e = play(s, high, [Strike(release = 0.1)], fs, 0.2; pickups = [0.1], over).energy
            for (a, b) in ((0.02, 0.099), (0.12, 0.2))
                part = e[round(Int, a * fs):round(Int, b * fs)]
                @test all(<=(1e-12 * part[1]), diff(part))
            end
        end
    end

    @testset "the resting system's own modes" begin
        firm = Tip(press = 4.0 / 3e3)                           # 4 N
        for held in (true, false)
            r = resting_modes(s, firm, 18_000; held)
            @test all(l -> real(l) < 0, r.λ)
        end
        # Held at rest: the springs carry what bends the string down to where they meet.
        r = resting_modes(s, firm, 18_000; held = true)
        @test r.y0 ≈ -(3e3 * (1e-3 + firm.press) + 3e5 * 1e-3) / (3e3 + 3e5 + 1 / static_give(s)) rtol = 1e-9
        k = [Strike(release = 0.1), Strike(at = 0.15, release = 0.25)]
        a = play(s, firm, k, fs, 0.35; pickups = [0.21L], over = 4)
        b = play(s, firm, k, fs, 0.35; pickups = [0.21L], over = 4, settle = 0.005)
        @test a.own == 0
        @test b.own == count(isnan, b.energy) > 0.8 * length(b.energy)
        @test sum(abs2, a.out .- b.out) < 0.05^2 * sum(abs2, a.out)
        # A finger too weak to hold the string down: the contact keeps being needed.
        k = [Strike()]
        for over in (1, 4)
            a = play(s, Tip(press = 0.5 / 3e3), k, fs, 0.1; pickups = [0.21L], over)
            b = play(s, Tip(press = 0.5 / 3e3), k, fs, 0.1; pickups = [0.21L], over, settle = 0.005)
            @test 0 < b.own < 0.8 * length(b.energy)
            @test sum(abs2, a.out .- b.out) < 0.1^2 * sum(abs2, a.out)
        end
        # The next strike may lie beyond the end; a string may have no yarn.
        k = [Strike(release = 0.02), Strike(at = 0.2)]
        @test size(play(s, firm, k, fs, 0.05; pickups = [0.1], settle = 0.002).out) == (2400, 1)
        @test all(isfinite, play(string_(yarn = 0.0), firm, k, fs, 0.05; pickups = [0.1], settle = 0.002).out)
        @test all(isfinite, play(string_(yarn_points = 0), firm, k, fs, 0.05; pickups = [0.1], settle = 0.002).out)
    end

    @testset "pitch" begin
        r = play(s, tip, [Strike(release = 1.0)], fs, 1.2; pickups = [0.21L], over = 4, fmax = 18_000)
        held = r.out[round(Int, 0.1fs):round(Int, 0.9fs), 1]
        # The stiff string's law for the length up to half a bending length beyond the anvil.
        len = L - κ / c / 2
        law(n) = n * c / 2len * sqrt(1 + (κ * n * π / (len * c))^2)
        for n in (1, 2, 3, 6, 10)
            @test cents(line(held, law(n)), law(n)) ≈ 0 atol = 2.5       # tip and anvil give a little
        end
        quiet = string_(yarn = 5.0)                             # so that the released tone can be read
        r = play(quiet, tip, [Strike(release = 0.5)], fs, 1.0; pickups = [0.21L], over = 4, fmax = 18_000)
        after = r.out[round(Int, 0.52fs):end, 1]
        whole = c / 2s.length
        @test cents(line(held, law(1)), line(after, whole)) ≈ 1200log2(1 / 0.84) atol = 5
    end

    @testset "the pickup's comb" begin
        k = string_modes(s, 5_000).k
        @test pickup_weights(s, k, s.length / 4)[4] ≈ 0 atol = 1e-9        # a node of mode 4
        # Held: a pickup at a fifth of the speaking part misses partial 5.
        r = play(s, tip, [Strike()], fs, 0.5; pickups = [L / 5, L / 7], over = 2, fmax = 18_000).out
        level(x, f) = (y = x[round(Int, 0.1fs):end]; n = length(y);
            abs(sum(y .* [sinpi(i / n)^2 * cispi(-2f * i / fs) for i in 0:n-1])))
        f5 = line(r[round(Int, 0.1fs):end, 2], 5 * f0)
        @test level(r[:, 1], f5) < level(r[:, 2], f5) / 100
        f1 = line(r[round(Int, 0.1fs):end, 2], f0)
        @test level(r[:, 1], f1) / level(r[:, 2], f1) ≈ sinpi(1 / 5) / sinpi(1 / 7) rtol = 0.01
    end
end
