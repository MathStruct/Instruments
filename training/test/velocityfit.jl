# Tests of the T-048 code (InstrumentsTraining.Piano.VelocityFit): the SMF reader, isolated onsets,
# how long notes ring, the band-power feature and the γ fit.
using InstrumentsTraining.Piano.VelocityFit
using Random: Xoshiro

vlq(n) = (b = UInt8[n & 0x7f]; n >>= 7; while n > 0; pushfirst!(b, 0x80 | (n & 0x7f)); n >>= 7; end; b)
track(bytes) = vcat(Vector{UInt8}("MTrk"), reinterpret(UInt8, [hton(UInt32(length(bytes)))]), bytes)
header(fmt, ntrk, div) = vcat(Vector{UInt8}("MThd"), UInt8[0, 0, 0, 6, 0, fmt, 0, ntrk, div >> 8, div & 0xff])

@testset "VelocityFit" begin
    @testset "read_smf: format 1, tempo change, running status, CC64, sysex" begin
        # division 480; tempo track: 500 000 µs/qn, at tick 960 → 250 000 µs/qn
        t0 = vcat(vlq(0), [0xff, 0x51, 0x03, 0x07, 0xa1, 0x20],
                  vlq(960), [0xff, 0x51, 0x03, 0x03, 0xd0, 0x90],
                  vlq(0), [0xff, 0x2f, 0x00])
        t1 = vcat(vlq(0), [0xf0, 0x03, 0x7e, 0x09, 0xf7],                 # sysex, skipped
                  vlq(0), [0x90, 60, 100],                                 # C4 on at 0 s
                  vlq(480), [64, 80],                                      # running status: E4 on at 0.5 s
                  vlq(0), [0xb0, 64, 127],                                 # pedal down at 0.5 s
                  vlq(0), [0xc0, 5],                                       # program change (1 data byte)
                  vlq(480), [0x90, 60, 0],                                 # C4 off (vel 0) at 1.0 s
                  vlq(0), [0xb0, 64, 100],                                 # still down: no change
                  vlq(480), [0x80, 64, 0],                                 # E4 off at 1.25 s (faster tempo)
                  vlq(0), [0xb0, 64, 10],                                  # pedal up at 1.25 s
                  vlq(480), [0x90, 67, 50],                                # G4 on at 1.5 s, never released
                  vlq(480), [0xff, 0x2f, 0x00])                            # end at 1.75 s
        b = UInt8.(vcat(header(1, 2, 480), track(t0), track(t1)))
        notes, pedal = read_smf(b)
        @test [(n.key, n.vel) for n in notes] == [(60, 100), (64, 80), (67, 50)]
        @test [n.on for n in notes] ≈ [0.0, 0.5, 1.5]
        @test [n.off for n in notes] ≈ [1.0, 1.25, 1.5]           # G4 ends at the last note event
        @test first.(pedal) ≈ [0.5, 1.25]
        @test last.(pedal) == [true, false]
        @test_throws ArgumentError read_smf(UInt8[0x00, 0x01, 0x02, 0x03])
    end

    @testset "read_smf: a restrike ends the earlier note" begin
        t = vcat(vlq(0), [0x90, 60, 30], vlq(96), [0x90, 60, 90], vlq(96), [0x80, 60, 0], vlq(0), [0xff, 0x2f, 0x00])
        notes, _ = read_smf(UInt8.(vcat(header(0, 1, 96), track(t))))
        @test [(n.on, n.off, n.vel) for n in notes] == [(0.0, 0.5, 30), (0.5, 1.0, 90)]
    end

    @testset "read_smf: meta and sysex cancel running status; format 2 refused" begin
        # after a meta event a data byte without a status byte is malformed (SMF 1.0)
        t = vcat(vlq(0), [0x90, 60, 64], vlq(0), [0xff, 0x01, 0x01, 0x41], vlq(10), [62, 64],
                 vlq(0), [0xff, 0x2f, 0x00])
        @test_throws ArgumentError read_smf(UInt8.(vcat(header(0, 1, 96), track(t))))
        t = vcat(vlq(0), [0x90, 60, 64], vlq(0), [0xf0, 0x01, 0xf7], vlq(10), [62, 64],
                 vlq(0), [0xff, 0x2f, 0x00])
        @test_throws ArgumentError read_smf(UInt8.(vcat(header(0, 1, 96), track(t))))
        ok = vcat(vlq(0), [0x90, 60, 64], vlq(0), [0xff, 0x2f, 0x00])
        @test_throws ArgumentError read_smf(UInt8.(vcat(header(2, 1, 96), track(ok))))
        @test length(read_smf(UInt8.(vcat(header(0, 1, 96), track(ok))))[1]) == 1
    end

    @testset "write_smf: round trip through read_smf" begin
        notes = [Note(0.0, 1.5, 48, 70), Note(0.0, 1.5, 52, 71), Note(0.25, 0.75, 60, 1),
                 Note(0.75, 2.0, 60, 127), Note(1.0, 1.0625, 108, 64)]
        pedal = [(0.5, true), (1.25, false), (1.3125, true), (2.5, false)]
        b = write_smf(notes, pedal)
        back, bp = read_smf(b)
        @test [(n.on, n.off, n.key, n.vel) for n in back] ==
              [(n.on, n.off, n.key, n.vel) for n in sort(notes; by = n -> (n.on, n.key))]
        @test bp == pedal
        path = tempname() * ".mid"
        write_smf(path, notes, pedal)
        @test read(path) == b
        @test_throws ArgumentError write_smf([Note(0.0, 1.0, 60, 0)], [])
        @test_throws ArgumentError write_smf([Note(1.0, 0.5, 60, 64)], [])
        @test_throws ArgumentError write_smf([Note(0.0, 1.0, 128, 64)], [])
    end

    @testset "isolated" begin
        N(t) = Note(t, t + 0.1, 60, 64)
        notes = N.([0.0, 1.0, 1.05, 2.0, 2.0, 3.0, 3.2, 3.29])
        # 0.0: alone · 1.0, 1.05: 0.05 apart · 2.0 twice · 3.0: neighbours −1.0 and +0.2 → isolated ·
        # 3.2, 3.29: 0.09 apart; with 0.04 either side all but the two at 2.0 are isolated
        @test isolated(notes) == [1, 6]
        @test isolated(notes; before = 0.04, after = 0.04) == [1, 2, 3, 6, 7, 8]
        @test isolated(Note[]) == Int[]
        @test_throws ArgumentError isolated(N.([1.0, 0.0]))
    end

    @testset "sounding_until" begin
        notes = [Note(0.0, 1.0, 60, 64), Note(0.5, 1.5, 64, 64), Note(2.0, 2.5, 60, 64), Note(3.0, 3.5, 67, 64)]
        pedal = [(0.9, true), (2.8, false)]
        e = sounding_until(notes, pedal; release = 0.3)
        @test e[1] ≈ 2.0          # under the pedal until 3.1, but C4 is struck again at 2.0
        @test e[2] ≈ 3.1          # released under the pedal: pedal up 2.8 + 0.3
        @test e[3] ≈ 3.1
        @test e[4] ≈ 3.8
    end

    @testset "band_power: a sine gives A²/2, bands are separate" begin
        fs = 44100.0
        t = (0:round(Int, 0.3fs)-1) ./ fs
        x = 0.5 .* sin.(2π * 440 .* t) .+ 0.05 .* sin.(2π * 880 .* t .+ 1)
        P = band_power(x, fs, 0.1, 0.16, [440.0, 880.0, 1320.0], 60.0)
        @test 10log10(P[1] / (0.5^2 / 2)) ≈ 0 atol = 0.5
        @test 10log10(P[2] / (0.05^2 / 2)) ≈ 0 atol = 0.5
        @test P[3] < 1e-4 * P[2]
        @test band_power(x, fs, 0.1, 0.16, [440.0], 60.0)[1] ≈ P[1]
        # outside the signal counts as zero
        @test band_power(x, fs, 10.0, 10.06, [440.0], 60.0) == [0.0]
    end

    @testset "curve_c / curve_gamma" begin
        @test curve_gamma(0) == 1
        @test curve_gamma(1) ≈ 1 / 4
        @test curve_gamma(-1) ≈ 4
        @test curve_c(curve_gamma(0.37)) ≈ 0.37
    end

    @testset "fit_gamma recovers a known γ under offsets, noise and outliers" begin
        rng = Xoshiro(7)
        n = 3000
        γtrue = 0.62
        u = rand(rng, 10:120, n)
        year = rand(rng, 1:5, n)
        oct = rand(rng, 1:6, n)
        gy = [0.0, 3.0, -2.0, 5.5, 1.0]
        go = [0.0, -4.0, 2.0, 1.0, -1.5, 3.0]
        model(v) = v < 40 ? 40log10(v / 40) : 25log10(v / 40)   # a kinked model level
        D = [model(127 * (u[i] / 127)^γtrue) - gy[year[i]] - go[oct[i]] + 0.5randn(rng) for i in 1:n]
        D[1:30] .+= 25                                          # outliers
        f = fit_gamma((i, v) -> model(v), u, D, (year, oct))
        @test f.γ ≈ γtrue rtol = 0.01
        @test f.offsets[(1, 4)] - f.offsets[(1, 1)] ≈ gy[4] - gy[1] atol = 0.1
        @test f.offsets[(2, 2)] ≈ go[2] - go[1] atol = 0.1
        @test sort(abs.(f.resid))[n ÷ 2] < 0.6
        @test_throws DimensionMismatch fit_gamma((i, v) -> model(v), u, D[1:10], (year, oct))
    end

    @testset "shape_velocity: identity at the defaults, the hardest touch saturates" begin
        @test shape_velocity(64, 1.0, 127.0) ≈ 64
        @test shape_velocity(127, 2.0, 127.0) ≈ 127
        @test shape_velocity(104, 2.0, 104.0) ≈ 127
        @test shape_velocity(120, 2.0, 104.0) ≈ 127                  # held above H
        @test shape_velocity(52, 2.0, 104.0) ≈ 127 / 4
        v = [shape_velocity(u, 1.7, 99.0) for u in 1:127]
        @test issorted(v)
    end

    @testset "fit_curve recovers a known γ and hardest touch under offsets and noise" begin
        rng = Xoshiro(11)
        n = 3000
        γtrue, Htrue = 1.9, 104.0
        u = rand(rng, 10:120, n)
        g1 = rand(rng, 1:8, n)
        go = 4 .* randn(rng, 8); go[1] = 0
        model(v) = v < 40 ? 0.36 * (v - 40) : 25log10(v / 40)
        D = [model(shape_velocity(u[i], γtrue, Htrue)) - go[g1[i]] + 0.3randn(rng) for i in 1:n]
        f = fit_curve((i, v) -> model(v), u, D, (g1,))
        @test f.H ≈ Htrue atol = 1.5
        @test f.γ ≈ γtrue rtol = 0.05
        @test sort(abs.(f.resid))[n ÷ 2] < 0.4
        # with H = 127 the curve is fit_gamma's
        f1 = fit_gamma((i, v) -> model(v), u, D, (g1,))
        @test f.loss <= f1.loss
    end

    @testset "the fits stay within the plugin's exponents (γ ∈ [1/4, 4], c ∈ ±100 %)" begin
        rng = Xoshiro(3)
        n = 400
        u = rand(rng, 10:120, n)
        g = rand(rng, 1:3, n)
        model(v) = 25log10(v / 40)
        for γtrue in (4.8, 0.21)
            D = [model(shape_velocity(u[i], γtrue, 127.0)) for i in 1:n]
            f = fit_gamma((i, v) -> model(v), u, D, (g,))
            @test 1 / 4 - 1e-9 <= f.γ <= 4 + 1e-9
            @test -1 - 1e-9 <= curve_c(f.γ) <= 1 + 1e-9
            fc = fit_curve((i, v) -> model(v), u, D, (g,); Hs = 96:16:128)
            @test 1 / 4 - 1e-9 <= fc.γ <= 4 + 1e-9
        end
    end

    @testset "fit_below_first: both laws through the first layer" begin
        first = 40.0
        vel = repeat([13.5, 30.5, 35.5], 5)
        rel = 0.36 .* (vel .- first)
        f = fit_below_first(vel, rel, first)
        @test f.per_velocity ≈ 0.36
        @test f.rms_velocity < 1e-12
        @test f.rms_decade > 0.1
        rel2 = 20 .* log10.(vel ./ first)
        f2 = fit_below_first(vel, rel2, first)
        @test f2.per_decade ≈ 20
        @test f2.rms_decade < 1e-12
    end

    # T-035 (written from its page): the pivot that keeps T-050's band level (D3), and the
    # tilt's slope as a curve over the keys (D1 b).
    @testset "tilt_pivot: band level unchanged (D3)" begin
        level(P) = 10log10(sum(P))
        tilted(P, t, c) = [P[n] * 10^(t * (log2(n) - c) / 10) for n in eachindex(P)]
        # one spectrum, one tilt: the pivot makes the level exactly unchanged
        P = [1.0, 0.5, 0.3, 0.1, 0.05, 0.02]
        c = tilt_pivot([P], [-6.0])
        @test level(tilted(P, -6.0, c)) ≈ level(P) atol = 1e-9
        @test 0 < c < log2(6)
        # only the fundamental: the pivot is at partial 1
        @test tilt_pivot([[1.0, 0.0, 0.0]], [-3.0]) ≈ 0 atol = 1e-12
        # several spectra and tilts: least squares, so moving c either way does worse
        Ps = [P, [0.2, 1.0, 0.8, 0.4, 0.1, 0.1], [1.0, 1.0, 1.0, 1.0, 1.0, 1.0]]
        ts = [-6.0, -2.0, -4.5]
        c = tilt_pivot(Ps, ts)
        loss(c) = sum(abs2, level(tilted(P, t, c)) - level(P) for (P, t) in zip(Ps, ts))
        @test loss(c) < loss(c + 0.01)
        @test loss(c) < loss(c - 0.01)
        @test_throws ArgumentError tilt_pivot([P], [0.0])
    end

    @testset "fit_tilt_curve: piecewise-linear slope over the keys, held outside, not negative" begin
        knots = [36.0, 48.0, 66.0, 78.0, 90.0]
        truth = [0.12, 0.25, 0.30, 0.15, 0.0]
        sk(k) = curve_value(knots, truth, k)
        @test sk(30) == 0.12 && sk(100) == 0.0
        @test sk(57) ≈ 0.275
        first = 40.0
        ks = repeat(36:3:93, inner = 3)
        vel = repeat([13.5, 30.5, 35.5], length(36:3:93))
        tilt = [sk(k) * (v - first) for (k, v) in zip(ks, vel)]
        f = fit_tilt_curve(ks, vel, tilt, first, knots)
        @test f.values ≈ truth atol = 1e-9
        @test f.rms < 1e-9
        # a knot the data push below zero is held at zero (darker when softer, never brighter)
        tilt2 = [(k >= 84 ? -0.1 : sk(k)) * (v - first) for (k, v) in zip(ks, vel)]
        f2 = fit_tilt_curve(ks, vel, tilt2, first, knots)
        @test all(>=(0), f2.values)
        @test f2.values[end] == 0.0
        # review (Codex): a knot held at zero early must be able to come back (exact constrained optimum)
        f3 = fit_tilt_curve([36, 42, 48, 54, 60], fill(39.0, 5), [1, -0.5, -2, -0.995, 0.01], 40.0, [36.0, 48.0, 60.0])
        @test f3.values ≈ [0, 1.8275862068965518, 0.024482758620689655] atol = 1e-9
        @test_throws ArgumentError fit_tilt_curve(ks, vel, tilt, first, [36.0, 36.0])
    end
end
