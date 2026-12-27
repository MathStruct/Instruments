using InstrumentsTraining.BarPiano, InstrumentsTraining.FittedPianos, InstrumentsTraining.PublishedPianos

@testset "electric piano: the model fitted to jRhodes3d" begin
    results = joinpath(@__DIR__, "..", "results", "epiano")
    tones, strokes = read_table(joinpath(results, "e016_keys.csv")), read_table(joinpath(results, "e016_strokes.csv"))
    model, base = fitted_tine_piano(tones, strokes), tine_piano()
    key(m) = model.keys[m-model.first+1]
    swing(m) = model.impulse[m-model.first+1] * PublishedPianos.unit_swing(key(m).freq[1], key(m).contact)

    wild = [3.0, 5, 90, 9, 11, 13, 15]
    @test all(robust_line(1.0:7.0, wild) .≈ (1.0, 2.0))          # one wild value moves nothing
    @test through([1.0, 3.0], [0.0, 4.0], 2.0) == 2.0 && through([1.0, 3.0], [0.0, 4.0], 9.0) == 4.0
    @test velocity_law([Dict("key" => 40.0, "layer" => Float64(l), "swing" => v^1.3) for (l, v) in ((1, 119.5), (2, 103.5), (3, 84.0), (4, 60.0))]) ≈ 1.3

    @test model.name == "tine-piano-fitted"                    # shown to users: no maker's name (Spec 006)
    @test length(model.keys) == 73 && model.first == 28
    for (i, k) in enumerate(model.keys)
        @test k.freq[1] ≈ base.keys[i].freq[1]
        @test issorted(k.freq) && allunique(k.freq) && all(>(0), k.amp) && all(>(0), k.t60)
        @test isfinite(model.gain[i]) && model.gain[i] > 0
    end
    # Recorded keys keep what was measured there.
    for t in tones
        m = Int(t["key"])
        @test key(m).t60[1] ≈ t["t60_s"] rtol = 1e-6
        m <= 71 && @test key(m).rest ≈ t["rest"] atol = 1e-9
        m <= 62 && @test swing(m) ≈ t["top_swing"] * (127 / 119.5)^model.velocity_exponent rtol = 1e-6
    end
    # Above, the swing goes on falling without a step.
    @test all(m -> 0.7 < swing(m + 1) / swing(m) < 1.2, 28:99)
    @test all(m -> length(key(m).freq) == 4, 35:71)           # both measured lines, and the third mode
    # No softer strike swings wider.
    for m in 28:100
        s = [(q = strike(model, m, v); q[1] * PublishedPianos.unit_swing(key(m).freq[1], q[2])) for v in 1:127]
        @test issorted(s)
    end
    # Each key is as loud as in the first model, and the measured level of a line comes out of the strike.
    level(k, m, i) = 20log10(k.amp[i] / k.amp[1] * PublishedPianos.unit_swing(k.freq[i], k.contact) / PublishedPianos.unit_swing(k.freq[1], k.contact))
    low = [level(key(Int(t["key"])), 0, 2) - t["low_level_db"] for t in tones if haskey(t, "low_level_db")]
    @test abs(sort(low)[end÷2+1]) < 2.0                        # the smoothed line passes through them
    @test sort(abs.(low))[end÷2+1] < 8.0                       # and near most of them
    # Late enough that the upper modes, which differ, have faded.
    rms(p, m) = (x = render_notes(p, [PlayedNote(m, 127, 0.0, 1.0)], 48_000.0, 0.5)[9600:end]; sqrt(sum(abs2, x) / length(x)))
    for m in (28, 45, 60, 76, 100)
        @test 0.5 < rms(model, m) / rms(base, m) < 2.0
    end
    @test count(v -> v.status == :fitted, model.values) >= 5 && count(v -> v.status == :estimate, model.values) >= 5
end
