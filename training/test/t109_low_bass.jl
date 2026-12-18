module TestLowBass109

using Test
include(joinpath(@__DIR__, "..", "scripts", "t109_treble.jl"))

@testset "the shipped model is T-109's build from the committed results" begin
    @test MODEL_TOP == MODEL_DIR
    T, C = tables_top6()
    expected = piano_tensors(T, C; extra_curves = damper_curves())
    on_disk = read_model(MODEL_DIR).tensors
    @test keys(expected) == keys(on_disk)
    @testset "$name" for (name, tensor) in expected
        same = isequal(tensor, on_disk[name])
        @test same
    end

    # From D#2 up the strings are those of the six-layer build without T-109 (T-064), but for the top keys' fast partial 1
    T0, _ = build_tables6(); T1, _ = tables109_6(); up = REJOIN_KEY-FIRST_KEY+1:88; P = 1:size(T0.freq, 3)
    @test T1.npart[up] == T0.npart[up]
    @test T1.freq[up, :, P] == T0.freq[up, :, P]
    @test T1.decay[up, :, P] == T0.decay[up, :, P]
    @test T1.damped[up, :, P] == T0.damped[up, :, P]
    @test T1.excite_db[:, up, :, P] == T0.excite_db[:, up, :, P]
    @test T1.out_gain[:, up, :, P] == T0.out_gain[:, up, :, P]
end

@testset "the top keys' fast partial 1 (T-109, with_fast_top)" begin
    T1, _ = tables109_6(); ρ, σ = fast_top(); T = with_fast_top(T1, ρ, σ)
    # everything but the fast component of partial 1 is T-109's low-bass build
    other = trues(size(T.excite_db, 3), size(T.excite_db, 4)); other[FAST, 1] = false
    @test T.excite_db[:, :, other] == T1.excite_db[:, :, other]
    @test T.out_gain[:, :, other] == T1.out_gain[:, :, other]
    @test T.decay[:, other] == T1.decay[:, other]
    @test T.damped[:, other] == T1.damped[:, other]
    @test T.freq[:, other] == T1.freq[:, other] && T.npart == T1.npart && T.contact == T1.contact
    fitted = sort(collect(keys(σ)))
    @test !isempty(fitted) && all(k -> (k - FIRST_KEY) % 3 == 0, fitted)
    for k in fitted
        i = k - FIRST_KEY + 1
        @test T.decay[i, FAST, 1] == σ[k]
        @test T.out_gain[:, i, FAST, 1] == T.out_gain[:, i, 1, 1]
        @test T.freq[i, FAST, 1] == T.freq[i, 1, 1]
        for (v, L) in enumerate(T.layers)
            haskey(ρ, (k, L)) || continue
            @test T.excite_db[v, i, FAST, 1] ≈ T.excite_db[v, i, 1, 1] + 20log10(max(ρ[(k, L)], 1e-5)) atol = 1e-9
        end
    end
    # a key nearer an unfitted sampled key keeps what it had; one between two fitted keys interpolates in dB
    for i in 1:NKEYS
        k = FIRST_KEY + i - 1; r = (k - FIRST_KEY) % 3
        r == 0 && continue
        near = r == 1 ? k - 1 : k + 1
        if near ∉ fitted
            @test T.excite_db[:, i, FAST, 1] == T1.excite_db[:, i, FAST, 1]
            @test T.decay[i, FAST, 1] == T1.decay[i, FAST, 1]
        else
            @test T.decay[i, FAST, 1] > 0
            @test all(T.excite_db[:, i, FAST, 1] .<= T.excite_db[:, i, 1, 1] .+ 40)
        end
    end
    # A6 and C7 are fitted keys with no unfitted key between: B6 (95) lies on the dB line between them
    if 93 in fitted && 96 in fitted
        i = 95 - FIRST_KEY + 1; d(k) = [20log10(max(ρ[(k, L)], 1e-5)) for L in T.layers if haskey(ρ, (93, L)) && haskey(ρ, (96, L))]
        vs = [v for (v, L) in enumerate(T.layers) if haskey(ρ, (93, L)) && haskey(ρ, (96, L))]
        @test T.excite_db[vs, i, FAST, 1] .- T.excite_db[vs, i, 1, 1] ≈ (1 / 3) .* d(93) .+ (2 / 3) .* d(96) atol = 1e-9
        @test T.decay[i, FAST, 1] ≈ exp(log(σ[93]) / 3 + 2log(σ[96]) / 3) rtol = 1e-12
    end
    # C7's v8 is left out of the model (EXCLUDED): its ρ lies on the dB line between v4 and v12 in velocity
    if 96 in fitted
        i = 96 - FIRST_KEY + 1; v4, v8, v12 = (findfirst(==(L), T.layers) for L in (4, 8, 12)); lv = T.layer_vel
        @test !haskey(ρ, (96, 8))
        r(v) = T.excite_db[v, i, FAST, 1] - T.excite_db[v, i, 1, 1]
        @test r(v8) ≈ r(v4) + (r(v12) - r(v4)) * (lv[v8] - lv[v4]) / (lv[v12] - lv[v4]) atol = 1e-9
    end
    # D4: the fitted keys are exactly those that pass the gates in the fit's record
    rows = read_csv(GAPS_TOP)
    gate(r) = num(r, "gap_10_100ms_db") < -GAP_DB && num(r, "rms_db") - num(r, "rms_with_fast_db") >= MIN_GAIN &&
              r["t062_fast_p1"] == "0" && parse(Int, r["window"]) <= MAX_WIN
    @test all(r -> (r["fitted"] == "1") == gate(r), rows)
    @test sort([parse(Int, r["key"]) for r in rows if r["fitted"] == "1"]) == fitted
end

end
