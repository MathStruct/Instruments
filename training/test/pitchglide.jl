using Test, Random
using InstrumentsTraining.Piano.PitchGlide

@testset "pitch glide: a common rise is found through beating strings (T-131)" begin
    fs, rng = 16000, Xoshiro(131)
    function note(κ; f0 = 60.0, seconds = 7.0)
        t = (0:round(Int, seconds * fs)-1) ./ fs
        x = 0.001 .* randn(rng, length(t))
        freqs = [f0 * n * sqrt(1 + 2e-4 * n^2) for n in 1:12]
        for f in freqs
            σ = 0.4 + 0.3rand(rng)
            # two strings 0.3 Hz apart; energy falls about as e^(-σt) in amplitude squared
            for (a, d) in ((1.0, 0.0), (0.3, 0.3rand(rng)))
                rise = f * κ * log(2) / 1200
                phase = 2π .* ((f + d) .* t .+ rise .* (1 .- exp.(-1.1 .* t)) ./ 1.1)
                x .+= a / length(freqs) .* exp.(-σ .* t) .* sin.(phase .+ 2π * rand(rng))
            end
        end
        return x, freqs
    end
    for κ in (0.0, 3.0, 12.0)
        x, freqs = note(κ)
        g = glide(x, fs, 1, freqs)
        # the glide counts from the first window, 0.125 s after the strike
        @test g.cents ≈ κ * exp(-1.1 * 0.125) atol = 1.0
        @test g.partials >= 10
    end
end
