module TestRoomModel

using Test
using Enzyme: Forward, Const, Duplicated, autodiff
using FFTW: rfft
using LinearAlgebra: dot, norm
using InstrumentsTraining: MicModel as Mic, RoomModel as Room

function objective(raw, noise, rate, r0 = 1.)
    wet = Room.late_response(raw, noise, rate, r0)
    # A time-weighted, asymmetric observation avoids the energy gauge cancelling derivatives.
    loss = 0.0
    for i in axes(wet, 1)
        loss += (i / size(wet, 1)) * (wet[i, 1]^2 + 0.3wet[i, 2]^2)
    end
    return loss
end

@testset "Stereo room model" begin
    state = UInt64(0)
    for expected in (0xe220a8397b1dcdaf, 0x6e789e6aa1b965f4, 0x06c45d188009454f)
        state, bits = Room.splitmix64(state)
        @test bits == expected
    end

    for u in (-50., 50.)
        raw = fill(u, 17)
        @test all(isfinite, Room.decay_times(raw))
        @test minimum(Room.decay_times(raw)) ≥ 0.05
    end

    fade(t) = Room.fade_in(t)
    h = 1e-8
    for endpoint in (0., 0.01)
        @test abs((fade(endpoint + h) - fade(endpoint)) / h) < 0.001
        @test abs((fade(endpoint) - fade(endpoint - h)) / h) < 0.001
    end
    @test fade(-h) == fade(0.) == 0
    @test fade(0.005) ≈ 0.5
    @test fade(0.01) == fade(0.01 + h) == 1

    source = (0., 0., 0.)
    capsule = Mic.Capsule((0., -1., 0.), 0., 0., 0.)
    decays = (1.45, 1.15, 0.95, 0.82, 0.74, 0.64, 0.57, 0.50)
    raw = [log(expm1(0.42)); log(expm1(0.035)); log.(expm1.(collect(decays) .- 0.05)); zeros(7)]
    for rate in (44100., 48000., 96000.)
        @testset "At $rate Hz" begin
            impulse = [1.; zeros(32767)]
            bands = Room.filter_bands(impulse, rate)
            # Absolute dB excursion of a zero-padded numerical impulse FFT.
            @test maximum(abs, 20 .* log10.(abs.(rfft(vec(sum(bands; dims = 2)))))) < 1e-9
            n = Room.response_length(raw, rate)
            @test n == 24 + ceil(Int, (0.035 + 0.01 + 1.2maximum(decays)) * rate)
            noise = Room.filtered_noise(0x0000000000000042, n, rate)
            late = Room.late_response(raw, noise, rate)
            @test abs(sum(abs2, late) / 2 - 0.42^2) < 1e-9
            @test Room.late_response(raw, noise, rate, 1.) == late
            @test Room.late_response(raw, noise, rate, 2.) == 2 .* late
            distant = Room.late_response(raw, noise, rate, 4.12)
            @test abs(sum(abs2, distant) / 2 - (0.42 * 4.12)^2) < 1e-9
            first_live = floor(Int, 24 + 0.035rate) + 2
            for c in 1:2
                @test all(iszero, late[1:first_live - 1, c])
                @test late[first_live, c] != 0
            end
            l, r = eachcol(late[first_live:end, :])
            l .-= sum(l) / length(l)
            r .-= sum(r) / length(r)
            @test abs(dot(l, r) / (norm(l) * norm(r))) ≤ 0.1
            # A T60 is the slope of expected energy. Average independent observations
            # before fitting it, since single low-octave realisations have few degrees of freedom.
            power = abs2.(Room.late_components(raw, noise, rate))
            for seed in UInt64.(100:106)
                trial = Room.filtered_noise(seed, n, rate)
                power .+= abs2.(Room.late_components(raw, trial, rate))
            end
            for c in 1:2, b in 1:8
                measured = Room.band_t60(sqrt.(view(power, :, b, c)), rate)
                @test isapprox(measured, decays[b]; rtol = 0.05)
            end

            input = sin.(0.04 .* (1:512))
            dryscene = Mic.Scene(source, (capsule, capsule); rate)
            bypass = copy(raw)
            bypass[1] = -Inf
            delayed = [zeros(24); input[1:end-24]]
            @test Room.render(dryscene, input, bypass) == hcat(delayed, delayed)

            other = Mic.Capsule((0.3, -1.17, 0.1), 0.18, 0.1, 0.)
            stereo = Mic.Scene(source, (capsule, other); rate)
            early = Mic.render(stereo, impulse)
            wet = Room.render(stereo, impulse, raw)
            @test Room.render(stereo, impulse, raw; r0 = 1.) == wet
            @test maximum(abs, (Room.render(stereo, impulse, raw; r0 = 2.) - early) - 2 .* (wet - early)) < 1e-12
            for c in 1:2
                direct_lag = Mic.coefficients(stereo)[c].paths[1].delay
                window = 1:ceil(Int, 49 + direct_lag)
                # Compare fractional group delay and direct level inside the entire direct kernel.
                arrival(y) = sum((window .- 1) .* y) / sum(y)
                @test abs(arrival(wet[window, c]) - arrival(early[window, c])) ≤ 0.05
                @test abs(20log10(abs(sum(wet[window, c]) / sum(early[window, c])))) ≤ 0.1
            end
        end
    end

    rate = 48000.
    noise = Room.filtered_noise(UInt64(9), 8192, rate)
    for i in (1, 5, 12, 2)
        direction = zeros(length(raw))
        direction[i] = 1
        ad = only(autodiff(Forward, objective, Duplicated(raw, direction), Const(noise), Const(rate)))
        h = 1e-6
        central = (objective(raw + h * direction, noise, rate) -
                   objective(raw - h * direction, noise, rate)) / (2h)
        @test isapprox(ad, central; rtol = 1e-4)
    end
    flexible = [raw; log(expm1(0.016))]
    direction = zeros(18)
    direction[end] = 1.
    @test Room.fade_seconds(flexible) ≈ 0.018
    @test Room.response_length(flexible, rate) == 24 + ceil(Int, (0.035 + 0.018 + 1.2maximum(decays)) * rate)
    ad = only(autodiff(Forward, objective, Duplicated(flexible, direction), Const(noise), Const(rate)))
    h = 1e-6
    central = (objective(flexible + h * direction, noise, rate) -
               objective(flexible - h * direction, noise, rate)) / (2h)
    @test abs(central) > 1e-6
    @test isapprox(ad, central; rtol = 1e-4)

    @test_throws ArgumentError Room.late_response(raw, noise, rate, 0.049)
    @test_throws ArgumentError Room.late_response(raw, noise, rate, Inf)
    weth = zeros(length(raw))
    weth[1] = 1.
    r0 = 4.12
    ad = only(autodiff(Forward, objective, Duplicated(raw, weth), Const(noise), Const(rate), Const(r0)))
    central = (objective(raw + h*weth, noise, rate, r0) -
               objective(raw - h*weth, noise, rate, r0)) / (2h)
    @test isapprox(ad, central; rtol = 1e-4)

end

end
