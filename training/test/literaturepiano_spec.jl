using Test
using LinearAlgebra: eigen
using Statistics: std
using InstrumentsTraining: tensor_list
include(joinpath(@__DIR__, "../scripts/t096_literature_piano.jl"))
import InstrumentsTraining.Piano.LiteraturePiano as LP
import InstrumentsTraining.Piano.PhysicalPiano as Phys
import InstrumentsTraining.Piano.PhysicalExport as PE
using InstrumentsTraining.Piano.PianoModelFile: read_model, validate_piano_model

"""
Paths at which two manifests differ: floating-point numbers beyond a relative 1e-12 (their last
bits depend on the CPU), everything else unless equal.
"""
function manifest_differences(a, b, path="")
    if a isa AbstractDict && b isa AbstractDict
        return reduce(vcat, [haskey(a, k) && haskey(b, k) ?
            manifest_differences(a[k], b[k], "$path.$k") : ["$path.$k"]
            for k in sort!(collect(union(keys(a), keys(b))))]; init=String[])
    elseif a isa AbstractVector && b isa AbstractVector && length(a) == length(b)
        return reduce(vcat, [manifest_differences(a[i], b[i], "$path[$i]") for i in eachindex(a, b)];
            init=String[])
    elseif a isa AbstractFloat && b isa AbstractFloat
        return a == b || isapprox(a, b; rtol=1e-12) ? String[] : [path]
    elseif (a isa Bool) != (b isa Bool) || (a isa AbstractFloat) != (b isa AbstractFloat)
        return [path]
    end
    return isequal(a, b) ? String[] : [path]
end

@testset "Manifest comparison" begin
    m = Dict("a" => Dict("x" => [0.26605775962203326, 2.0]), "n" => 3, "b" => true, "s" => "v")
    with(change!) = (c = deepcopy(m); change!(c); c)
    @test isempty(manifest_differences(m, with(c -> c["a"]["x"][1] = 0.2660577596220332)))
    @test manifest_differences(m, with(c -> c["a"]["x"][1] *= 1 + 1e-9)) == [".a.x[1]"]
    @test manifest_differences(m, with(c -> pop!(c["a"]["x"]))) == [".a.x"]
    @test manifest_differences(m, with(c -> c["n"] = 4)) == [".n"]
    @test manifest_differences(m, with(c -> c["n"] = 3.0)) == [".n"]
    @test manifest_differences(m, with(c -> c["n"] = 3.0 + 1e-13)) == [".n"]
    @test manifest_differences(m, with(c -> c["b"] = 1)) == [".b"]
    @test manifest_differences(m, with(c -> c["b"] = 1.0)) == [".b"]
    @test isempty(manifest_differences(Dict("m" => missing), Dict("m" => missing)))
    @test manifest_differences(Dict("m" => missing), Dict("m" => 1)) == [".m"]
    @test manifest_differences(m, with(c -> c["s"] = "w")) == [".s"]
    @test manifest_differences(m, with(c -> delete!(c, "s"))) == [".s"]
    @test manifest_differences(m, with(c -> c["t"] = 1)) == [".t"]
end

@testset "T-115 listening clips" begin
    # After T-116, zero bass/tenor dead spots remain; only natural upper-mid roll-off (< 2 s) on shorter/lighter boards.
    expected = Dict(
        "german-classical-piano-1" => Pair{Int,Float64}[],
        "japanese-jazz-piano-1" => [71 => 1.9250, 72 => 1.8398],
        "parlour-grand-piano-1" => [71 => 1.9197, 72 => 1.8291],
        "studio-upright-piano-1" => [65 => 1.9219, 66 => 1.8355, 67 => 1.7526, 68 => 1.6730,
            69 => 1.5967, 70 => 1.5236, 71 => 1.4536, 72 => 1.3864])
    for d in LP.DESIGNS
        spots = LP.dead_spots(d)
        @test all(s -> s.midi <= 72 && s.t60 < 2.0, spots)
        if haskey(expected, d.name)
            @test [s.midi for s in spots] == first.(expected[d.name])
            @test [s.t60 for s in spots] ≈ last.(expected[d.name]) atol = 1e-3
        else
            @test length(spots) == 9   # D4 and F4–C5 smooth roll-off after T-116 sub-critical rescaling
        end
        notes = LP.listening_notes(d)
        keys = [n.key for n in notes]
        @test keys[1:9] == [21, 24, 36, 48, 60, 72, 84, 96, 108]
        @test keys[10:end] == (d.hybrid ? Int[] : [s.midi for s in spots])
        @test allunique(n.id for n in notes)
        @test issorted(n.id for n in notes)
        @test all(n -> n.velocity == 80 && n.release_s < n.duration_s, notes)
    end
    chord = LP.listening_chord()
    @test chord.pedal == []
    @test length(chord.notes) == 5 && all(n -> n.on == 0.0, chord.notes)
    phrase = LP.listening_phrase()
    @test issorted(first.(phrase.pedal)) && last.(phrase.pedal) == repeat([true, false], 4)
    @test all(n -> n.off > n.on && 21 <= n.key <= 108 && 1 <= n.vel <= 127, phrase.notes)
    # pedal changes: each lift lands after the next harmony's bass, the new press just after it
    @test all(p -> any(n -> n.on < first(p) && first(p) - n.on < 0.2, phrase.notes), phrase.pedal[2:2:end-2])
    noises = LP.listening_noises()
    @test !isempty(noises.notes) && !isempty(noises.pedal)
    @test issorted(first.(noises.pedal))
    @test all(n -> n.off > n.on && 21 <= n.key <= 108 && 1 <= n.vel <= 127, noises.notes)
end

@testset "T-096 literature pianos" begin
    @testset "Bibliography" begin
        verified = ("https://arxiv.org/abs/1210.5109", "https://arxiv.org/abs/1212.2323",
            "https://arxiv.org/abs/1210.5688")
        @test all(entry -> isempty(entry[4]) || entry[4] in verified, T096.BIBLIOGRAPHY)
    end
    @testset "Resistive bridge termination" begin
        g = LP.string_scale(first(LP.DESIGNS))[40]
        gamma = LP.bridge_gamma(g.tension, g.length_m)
        key = Phys.build_key_physical(; midi=60, n_strings=1, has_damper=false,
            f0_hz=260.0, B=0.0, n_partials=1, sigma_int=0.10, sigma_damped=0.10,
            gamma_v=gamma, gamma_h_ratio=0.0)
        function measured_rate(y0)
            board = Phys.SoundboardModal(y0, 0, Float64[], Float64[], Float64[],
                zeros(2,0), zeros(2,0), zeros(2))
            model = Phys.PhysicalPianoModel([key], board, LP.VELOCITY)
            state = Phys.PhysicalState(model, LP.RATE)
            Phys.set_mode_state!(state, 60, 1, 1, 1, 0.0, 1.0)
            start = Phys.mechanical_energy(state)
            for _ in 1:(LP.RATE ÷ 4)
                Phys.step_sample!(state)
            end
            return -2log(Phys.mechanical_energy(state)/start)
        end
        y0 = 0.0007
        @test isapprox(measured_rate(y0) - measured_rate(0.0), g.tension/g.length_m*y0; rtol=0.05)
    end

    source = read_model(LP.SALAMANDER)
    @test length(unique(d.bass_length for d in LP.DESIGNS)) == 5
    @test LP.hammer(LP.DESIGNS[2], 60).felt_k > LP.hammer(LP.DESIGNS[1], 60).felt_k
    german, japanese, parlour, upright, _ = LP.DESIGNS
    bass_B(d) = getproperty.(LP.string_scale(d)[1:16], :B)
    for concert in (german, japanese)
        @test all(bass_B(concert) .< bass_B(parlour))
    end
    @test all(bass_B(parlour) .< bass_B(upright))
    @test all(k -> LP.hammer(japanese, k).strike_pos < LP.hammer(german, k).strike_pos, LP.MIDI)
    for d in LP.DESIGNS
        @testset "$(d.name)" begin
            (; model, geometry) = LP.build_model(d)
            @test all(g -> g.wound ? 500 <= g.tension <= 2000 : 500 <= g.tension <= 1100, geometry)
            @test all(g -> g.stress <= 0.70LP.STEEL_TENSILE, geometry)
            @test all(g -> !g.wound || g.winding_diameter > 0, geometry)
            a0, c4, c6, c8 = geometry[[1,40,64,88]]
            if d == upright
                @test c4.B <= 9e-4
                @test a0.B <= 1e-3
            else
                @test 1.8e-4 <= c4.B <= 5e-4
                @test 1e-3 <= c6.B <= 4e-3
                @test 8e-3 <= c8.B <= 2.5e-2
                @test 1e-4 <= a0.B <= 5e-4
            end
            @test 5e-5 <= minimum(g.B for g in geometry) <= (d == upright ? 2e-4 : 1.2e-4)
            heard_cents(g) = 1200log2(g.f1 / LP.et(g.midi))
            @test -35 <= heard_cents(a0) <= -10
            @test 20 <= heard_cents(c8) <= 50
            @test abs(heard_cents(c4)) <= 4
            @test issorted(heard_cents.(geometry))
            for (keys, lo, hi) in ((21:35, 0.12, 0.13), (36:84, 0.12, 0.125),
                    (97:108, 1/16, 1/12))
                @test all(k -> lo <= LP.hammer(d, k).strike_pos <= hi, keys)
            end
            @test geometry[69-20].f1 == 440.0
            partial(g,n) = n*g.f0*sqrt(1+n^2*g.B)
            for (k,n) in zip(21:12:93, (3,3,2,2,2,1,1))
                lo, hi = geometry[k-20], geometry[k+12-20]
                @test partial(lo,2n) ≈ partial(hi,n)
            end

            for (g,k) in zip(geometry, model.keys)
                @test k.modal_mass_kg ≈ g.density*g.length_m/2
                @test all(isfinite,k.freq_hz) && maximum(k.freq_hz) < 18000
                @test k.n_partials <= 60
                @test k.has_damper == (g.midi <= d.last_damped)
                @test all(k.sigma_damped .>= k.sigma_int)
                @test k.has_damper || k.sigma_damped == k.sigma_int
            end
            @test all(kp -> length(kp.freq_hz) <= 4 && maximum(kp.freq_hz) < 5000,
                values(model.phantom.keys))
            @test all(f -> real(Phys.board_admittance(model.soundboard, f)) >= 0,
                range(25, 10000; length=100))

            sb = model.soundboard
            for (g,k) in zip(geometry, model.keys)
                for p in (1, k.n_partials)
                    f = partial(g, p)
                    bridge = g.tension/g.length_m*k.n_strings*real(Phys.board_admittance(sb, f))
                    free, damped = LP.decay_times(k, g, sb; partial=p)
                    @test free ≈ LP.T60/(k.sigma_int[1,1,p] + bridge)
                    @test damped ≈ LP.T60/(k.sigma_damped[1,1,p] + bridge)
                end
            end
            # T-116: exact coupled string+board eigenvalues for every key's fundamental and low overtones,
            # plus independent rendered-audio pitch verification.
            @testset "Coupled tuning, wolf-free coupling & sustain" begin
                nc = sb.n_coupled
                # Sub-critical coupling check for every coupled board mode against keys with low partials.
                low_keys = [k for k in model.keys if k.freq_hz[1, 1, 1] < 260.0]
                geff_low_max = maximum(sqrt(k.n_strings) * k.bridge_gamma[1, 1, 1] for k in low_keys)
                sig_low_min = minimum(k.sigma_int[1, 1, 1] for k in low_keys)
                for bm in 1:nc
                    c_max = 0.5 * geff_low_max * sb.bridge_mu[bm]
                    dsig_half = 0.5 * abs(sb.sigma[bm] - sig_low_min)
                    @test c_max <= 0.85 * dsig_half
                end
                for (g, k) in zip(geometry, model.keys)
                    geff = sqrt(k.n_strings) * k.bridge_gamma[1, 1, 1]
                    # Higher partials must not be shifted by fundamental coupling compensation.
                    for p in 2:min(6, k.n_partials)
                        fp_mean = sum(k.freq_hz[s, 1, p] for s in 1:k.n_strings) / k.n_strings
                        @test abs(1200log2(fp_mean / partial(g, p))) <= 1e-3
                    end
                    # Check fundamental and all low partials (< 260 Hz) for wolf-free coupling.
                    for p in 1:min(10, k.n_partials)
                        f_str = sum(k.freq_hz[s, 1, p] for s in 1:k.n_strings) / k.n_strings
                        (p > 1 && f_str >= 260.0) && break
                        si = k.sigma_int[1, 1, p]
                        N = 1 + nc
                        M = zeros(2N, 2N)
                        sw = 2π * f_str
                        M[1, 1] = -2si - sb.y0 * geff^2
                        M[1, N+1] = -sw
                        M[N+1, 1] = sw
                        for bm in 1:nc
                            mu = sb.bridge_mu[bm]
                            bw = 2π * sb.freq_hz[bm]
                            idx = 1 + bm
                            M[1, idx] -= geff * mu
                            M[idx, 1] += mu * geff
                            M[idx, idx] = -2sb.sigma[bm]
                            M[idx, N+idx] = -bw
                            M[N+idx, idx] = bw
                        end
                        F = eigen(M)
                        x0 = zeros(2N); x0[1] = 1.0
                        coeffs = F.vectors \ x0
                        pos = findall(v -> imag(v) > 0, F.values)
                        modes = [(abs(coeffs[idx]) * abs(F.vectors[1, idx]),
                                  imag(F.values[idx]) / (2π),
                                  LP.T60 / max(-real(F.values[idx]), 1e-9)) for idx in pos]
                        sort!(modes; by=first, rev=true)
                        w0, f_eig, t60_eig = modes[1]
                        if p == 1
                            @test abs(1200log2(f_eig / g.f1)) <= 0.5
                            if g.midi <= 72
                                @test t60_eig >= 1.2
                            end
                        end
                        if length(modes) > 1
                            w1 = modes[2][1]
                            @test w1 < 0.15 * w0
                        end
                    end
                end
                # Independent rendered-audio pitch check (does not reuse coupled_fundamental matrix).
                # Measure steady-state window [1.0, 2.5] s after any narrow board transient decays,
                # block-averaged 16x (fs=3000 Hz, Nyquist=1500 Hz >> f1 <= 262 Hz) for fast exact DTFT.
                fs_eval = LP.RATE
                decim = 16
                nsamp = round(Int, 2.5 * fs_eval)
                i0_dec = round(Int, 1.0 * fs_eval) ÷ decim
                ndec = (nsamp ÷ decim) - i0_dec
                fs_dec = fs_eval / decim
                win = [0.5 - 0.5 * cos(2π * (n - 1) / (ndec - 1)) for n in 1:ndec]
                ts = [(n - 1) / fs_dec for n in 1:ndec]
                for midi in (21, 27, 30, 36, 40, 48, 60)
                    g = geometry[midi - 20]
                    y = Phys.render_physical(model, [Phys.PhysicalEvent(1, Phys.PHYS_ON, midi, 80.0)], nsamp, fs_eval)
                    mono = [begin
                        s = 0.0
                        base = (i0_dec + n - 1) * decim
                        @inbounds for j in 1:decim
                            s += y[base + j, 1] + y[base + j, 2]
                        end
                        (s / decim) * win[n]
                    end for n in 1:ndec]
                    # Fine DTFT scan over +/- 15 cents around g.f1.
                    best_mag, best_c = -1.0, 0.0
                    for c in range(-15.0, 15.0; length=61)
                        f_test = g.f1 * exp2(c / 1200)
                        ω = 2π * f_test
                        acc = 0.0 + 0.0im
                        @inbounds for n in 1:ndec
                            acc += mono[n] * cis(-ω * ts[n])
                        end
                        mag = abs(acc)
                        if mag > best_mag
                            best_mag = mag
                            best_c = c
                        end
                    end
                    @test abs(best_c) <= 2.0
                end
            end
            @testset "Aftersound and wound-to-plain continuity" begin
                i_c4 = 60 - first(LP.MIDI) + 1
                k_c4 = model.keys[i_c4]
                gh_c4 = k_c4.bridge_gamma[1, 2, 1]
                t60_after_c4 = LP.T60 / (k_c4.sigma_int[1, 2, 1] + 0.5 * k_c4.n_strings * gh_c4^2 * sb.y0)
                @test 6.0 <= t60_after_c4 <= 20.0
                i_w = d.last_wound - first(LP.MIDI) + 1
                for p in 1:3
                    ratio_wp = model.keys[i_w].sigma_int[1, 1, p] / model.keys[i_w + 1].sigma_int[1, 1, p]
                    @test 0.5 <= ratio_wp <= 2.0
                end
            end
            if !d.hybrid
                # Prompt T60 of C4's fundamental: a measured ~2 m grand gives 4.6 s (T-096 F5 note);
                # grands 2.5–8 s, the upright shorter.
                @testset "C4 prompt sustain" begin
                    i = 60 - first(LP.MIDI) + 1
                    lo, hi = occursin("upright", d.name) ? (1.5, 6.0) : (2.5, 8.0)
                    @test lo <= first(LP.decay_times(model.keys[i], geometry[i], sb)) <= hi
                end
            end
            if !d.hybrid
                @test all((sb.bridge_mu .!= 0) .== (sb.freq_hz .< 200.0))
                @test 80.0 <= sb.freq_hz[1] <= 125.0
                a, b = d.board_size
                h = d.board_thickness
                rigidity = (1.65 * 11.5e9) * h^3 / (12 * (1 - 0.30^2))
                surface_mass = (1.18 * 430.0) * h
                plate_y = 1 / (8 * sqrt(rigidity * surface_mass))
                bridge_mass = d.bridge_mass_scale * 0.45 * a * b / 2.2
                expected_y0 = real(inv(inv(plate_y) + im * 2π * 400 * bridge_mass))
                @test isapprox(sb.y0, expected_y0; rtol=1e-9, atol=0)
                @test 2e-4 <= sb.y0 <= 2e-3
                @test allunique(Float32.(sb.freq_hz[1:sb.n_coupled]))
                for i in 1:sb.n_coupled, k in model.keys, f in k.freq_hz[:,:,1]
                    @test abs(f - sb.freq_hz[i])*2π >= 2.5sb.sigma[i]
                end
                @testset "Board radiation tilt and stereo smoothness" begin
                    band_db(lo, hi) = begin
                        fs = range(lo, hi; length=60)
                        p = sum(begin
                            hl, hr = Phys.board_transfer(sb, f)
                            0.5 * (abs2(hl) + abs2(hr))
                        end for f in fs) / length(fs)
                        10log10(max(p, 1e-30))
                    end
                    ref_mid = band_db(500, 1000)
                    @test band_db(80, 195) - band_db(205, 400) >= 5.0
                    @test band_db(60, 250) - ref_mid >= 10.0
                    @test band_db(2000, 8000) - ref_mid <= -3.0
                    @test band_db(12000, 16000) - ref_mid >= -22.0
                    # Direct piston term must not dominate low-frequency modal radiation.
                    hl100, _ = Phys.board_transfer(sb, 100.0)
                    @test 20log10(abs(sb.direct_gain[1]) / max(abs(hl100), 1e-30)) <= -20.0
                    pans = [begin
                        hl, hr = Phys.board_transfer(sb, g.f1)
                        20log10(max(abs(hl), 1e-20) / max(abs(hr), 1e-20))
                    end for g in geometry]
                    sorted_pans = sort(abs.(pans))
                    @test sorted_pans[length(sorted_pans) ÷ 2] <= 2.0
                    @test maximum(abs, pans) <= 15.0
                end
                @testset "Octave radiation power and thinning edge cases" begin
                    full = LP.plate(d, geometry; max_modes=typemax(Int))
                    kept = LP.plate(d, geometry)
                    if d in (german, japanese)
                        density(board) = count(f -> 1000 <= f < 5000, board.freq_hz)/4000
                        @test 0.035 <= density(full) <= 0.060
                        @test 0.035 <= density(kept) <= 0.060
                    end
                    @test length(kept.freq_hz) <= 400
                    for lo in (400, 800, 1600, 3200, 6400, 12800), channel in 1:2
                        power(board) = sum((abs2(board.out_re[channel,i]) + abs2(board.out_im[channel,i])) / board.sigma[i]
                            for i in eachindex(board.freq_hz) if lo <= board.freq_hz[i] < 2lo)
                        @test abs(10log10(power(kept)/power(full))) <= 1
                    end
                    # Guard n_rem == 0 and n_rem == 1 thinning edge cases.
                    n_low = count(<(400.0), full.freq_hz)
                    sb0 = LP.plate(d, geometry; max_modes=n_low)
                    @test length(sb0.freq_hz) == n_low
                    @test all(isfinite, sb0.out_re) && all(isfinite, sb0.out_im)
                    sb1 = LP.plate(d, geometry; max_modes=n_low + 1)
                    @test length(sb1.freq_hz) == n_low + 1
                    @test all(isfinite, sb1.out_re) && all(isfinite, sb1.out_im)
                end
                if d == german
                    @testset "High-frequency Rayleigh grid quadrature accuracy" begin
                        # Verify 12–16 kHz plate radiation matches a 180x160 reference grid within 1 dB.
                        full = LP.plate(d, geometry; max_modes=typemax(Int))
                        fine = LP.plate(d, geometry; max_modes=typemax(Int), grid=(180, 160))
                        p_band(board) = sum((abs2(board.out_re[1,i]) + abs2(board.out_im[1,i])) / board.sigma[i]
                            for i in eachindex(board.freq_hz) if 12000 <= board.freq_hz[i] < 16000)
                        @test abs(10log10(p_band(full) / p_band(fine))) <= 1.0
                    end
                end
                y = Phys.render_physical(model, [Phys.PhysicalEvent(1, Phys.PHYS_ON, 60, 80.0)],
                    LP.RATE ÷ 4, LP.RATE)
                @test maximum(abs, y) ≈ 0.28
            end
            @testset "Hammer stiffness and contact" begin
                k1mm(midi) = begin
                    h = LP.hammer(d, midi)
                    h.felt_k / (1000.0^h.felt_p)
                end
                @test 15.0 <= k1mm(21) <= 100.0
                @test 70.0 <= k1mm(60) <= 350.0
                @test 400.0 <= k1mm(108) <= 2000.0
                contact = [LP.contact_time(model.keys[k-20], model.velocity_law) for k in (21,36,48,60,72,84,96,108)]
                @test 0.0014 <= contact[1] <= 0.005
                @test 0.0020 <= contact[2] <= 0.0045
                @test 0.0014 <= contact[4] <= 0.0030
                @test 0 < last(contact) < 0.001
                @test all(<=(0.0005), diff(contact[2:end]))
                # Single-pulse (no multi-bounce) contact across C2..C8 at velocity 80.
                flat = Phys.SoundboardModal(0.0, 0, Float64[], Float64[], Float64[], zeros(2,0), zeros(2,0), zeros(2))
                for midi in (36, 48, 60, 72, 84, 96, 108)
                    key = model.keys[midi - 20]
                    st = Phys.PhysicalState(Phys.PhysicalPianoModel([key], flat, model.velocity_law), LP.RATE)
                    Phys.apply_event!(st, Phys.PhysicalEvent(1, Phys.PHYS_ON, midi, 80.0))
                    pulses = 0; prev_pos = false
                    for _ in 1:ceil(Int, 0.010 * LP.RATE)
                        Phys.step_sample!(st)
                        h = Phys.hammer_state(st, midi)
                        cur_pos = h.last_force > 0
                        (cur_pos && !prev_pos) && (pulses += 1)
                        prev_pos = cur_pos
                        h.in_contact || break
                    end
                    @test pulses == 1
                end
            end

            dir = joinpath(LP.ROOT,"models/piano",d.name,LP.model_version(d))
            validate_piano_model(dir)
            raw = read_model(dir)
            @test all(t -> all(isfinite,t), values(raw.tensors))
            @test raw.tensors["curve.cents_et.values"] ==
                Float32[1200log2(g.f0 / LP.et(g.midi)) for g in geometry]
            @testset "Export matches generator" begin
                rebuilt = T096.model_tables(d)
                @test keys(raw.tensors) == keys(rebuilt.tensors)
                for (name, tensor) in rebuilt.tensors
                    @test eltype(raw.tensors[name]) == eltype(tensor)
                    @test isequal(raw.tensors[name], tensor)
                end
                rebuilt.manifest["tensors"] = tensor_list(rebuilt.tensors)
                for m in (rebuilt.manifest, raw.manifest), field in ("commit", "julia_manifest_sha256")
                    delete!(m["fit"], field)
                end
                # The manifest's Float64s differ in the last bits between CPUs (sums
                # reassociated); the Float32 tensors above stay bit-identical.
                @test manifest_differences(rebuilt.manifest, raw.manifest) == String[]
            end
            @test raw.manifest["license"] == (d.hybrid ? "CC-BY-4.0" : "MIT")
            @test raw.manifest["golden"]["max_abs_error_rel_peak"] == 1e-4
            @test any(s -> occursin("Salamander",s["name"]),raw.manifest["sources"]) == d.hybrid
            @test haskey(raw.manifest,"attack") && haskey(raw.manifest,"noises")
            if !d.hybrid
                @test LP.build_model(d).source === nothing
                @test read(joinpath(dir, "LICENSE")) == read(joinpath(LP.ROOT, "LICENSE"))
                for (name, tensor) in source.tensors
                    startswith(name, "soundboard.") || continue
                    @test raw.tensors[name] != tensor
                end
                # Verify MIT release table (same [30, 2, 28, 26] shape as Salamander) is genuinely distinct (> 5 dB RMS diff).
                sal_rel = Float64.(source.tensors["noise.release_power_db"])
                mit_rel = Float64.(raw.tensors["noise.release_power_db"])
                @test size(sal_rel) == size(mit_rel)
                @test sqrt(sum(abs2, mit_rel .- sal_rel) / length(mit_rel)) > 5.0
                @testset "T-117 synthetic knock and mechanical noises" begin
                    att_band = raw.tensors["attack.band_hz"]
                    noise_band = raw.tensors["noise.band_hz"]
                    @test att_band == noise_band
                    @test length(att_band) == 28
                    @test isapprox(att_band[1], 31.25f0; rtol=1e-4)
                    @test isapprox(att_band[end], 16000.0f0; rtol=1e-4)
                    @test raw.tensors["attack.keys"] == UInt8.(collect(21:3:108))
                    @test raw.tensors["noise.release_keys"] == UInt8.(collect(21:3:108))
                    @test raw.tensors["attack.velocities"] == Float32[16, 40, 64, 88, 112, 127]
                    @test 0.20 <= raw.manifest["attack"]["below_first_db_per_velocity"] <= 0.55
                    @test raw.manifest["noises"]["pedal_breath_rise_s"] == 0.0

                    # Final envelope knot is exact silence floor; all values finite and <= 20 dB.
                    ap = raw.tensors["attack.power_db"]
                    rp = raw.tensors["noise.release_power_db"]
                    pdp = raw.tensors["noise.pedal_down_power_db"]
                    pup = raw.tensors["noise.pedal_up_power_db"]
                    for arr in (ap, rp, pdp, pup)
                        @test all(isfinite, arr)
                        @test maximum(arr) <= 20.0f0
                        @test all(<=(-199.0f0), selectdim(arr, ndims(arr), size(arr, ndims(arr))))
                    end

                    # Envelope peak timing: key-bottom thump peaks 5–10 ms after impact (low bands 62–125 Hz),
                    # key release and pedal thumps peak 10–20 ms after event.
                    step_a = Float64(raw.manifest["attack"]["step_s"])
                    step_n = Float64(raw.manifest["noises"]["step_s"])
                    low_bands = findall(f -> 60.0 <= f <= 130.0, Float64.(att_band))
                    bed_profile = [sum(exp10.(Float64.(ap[6, 1, :, low_bands, j]) ./ 10)) for j in axes(ap, 5)]
                    bed_peak_s = (argmax(bed_profile) - 1) * step_a
                    @test 0.005 <= bed_peak_s <= 0.010
                    rel_profile = [sum(exp10.(Float64.(rp[14, :, :, j]) ./ 10)) for j in axes(rp, 4)]
                    @test 0.010 <= (argmax(rel_profile) - 1) * step_n <= 0.020
                    pd_profile = [sum(exp10.(Float64.(pdp[:, :, j]) ./ 10)) for j in axes(pdp, 3)]
                    @test 0.010 <= (argmax(pd_profile) - 1) * step_n <= 0.020
                    pu_profile = [sum(exp10.(Float64.(pup[:, :, j]) ./ 10)) for j in axes(pup, 3)]
                    @test 0.010 <= (argmax(pu_profile) - 1) * step_n <= 0.020

                    # Continuity across lowest velocity knot (MIDI 16) and finite below-first extrapolation.
                    av = Float64.(raw.tensors["attack.velocities"])
                    ak = Int.(raw.tensors["attack.keys"])
                    ap_f64 = Float64.(ap)
                    aslope = Float64(raw.manifest["attack"]["below_first_db_per_velocity"])
                    db16 = PE.interp_attack_db(av, ak, ap_f64, aslope, 60, 16.0)
                    db16_lo = PE.interp_attack_db(av, ak, ap_f64, aslope, 60, 15.999)
                    db16_hi = PE.interp_attack_db(av, ak, ap_f64, aslope, 60, 16.001)
                    @test maximum(abs, db16_lo .- db16) < 1e-2
                    @test maximum(abs, db16_hi .- db16) < 1e-2
                    db1 = PE.interp_attack_db(av, ak, ap_f64, aslope, 60, 1.0)
                    @test all(isfinite, db1) && isapprox(db16[1, 10, 2] - db1[1, 10, 2], 15.0 * aslope; atol=1e-6)

                    # pedal_breath_excite_db is silent on valid modes and exact 0.0 on padding.
                    pb = raw.tensors["noise.pedal_breath_excite_db"]
                    np = raw.tensors["string.n_partials"]
                    for k in 1:88, s in axes(pb, 2), q in axes(pb, 3), p in axes(pb, 4)
                        if p <= np[k, s]
                            @test pb[k, s, q, p] <= -199.0f0
                        else
                            @test pb[k, s, q, p] == 0.0f0
                        end
                    end

                    # Attack energy strictly increases with velocity on every sampled key.
                    att_energy(v, k, c) = sum(exp10.(Float64.(ap[v, k, c, :, 1:end-1]) ./ 10)) * step_a
                    for k in axes(ap, 2), c in 1:2
                        es = [att_energy(v, k, c) for v in axes(ap, 1)]
                        @test all(>(0.0), es)
                        @test all(>(0.0), diff(es))
                    end

                    # Stereo L/R balance bounded (<= 3 dB) on attack, release, and pedal thumps.
                    for v in axes(ap, 1), k in axes(ap, 2)
                        @test abs(10log10(att_energy(v, k, 1) / att_energy(v, k, 2))) <= 3.0
                    end
                    rel_energy(k, c) = sum(exp10.(Float64.(rp[k, c, :, 1:end-1]) ./ 10))
                    for k in axes(rp, 1)
                        @test abs(10log10(rel_energy(k, 1) / rel_energy(k, 2))) <= 3.0
                    end
                    pd_e = [sum(exp10.(Float64.(pdp[c, :, 1:end-1]) ./ 10)) for c in 1:2]
                    pu_e = [sum(exp10.(Float64.(pup[c, :, 1:end-1]) ./ 10)) for c in 1:2]
                    @test abs(10log10(pd_e[1] / pd_e[2])) <= 3.0
                    @test abs(10log10(pu_e[1] / pu_e[2])) <= 3.0

                    # Undamped treble keys have lighter release energy than damped bass/mid keys.
                    damped_mean = sum(rel_energy(k, 1) + rel_energy(k, 2)
                        for (k, midi) in enumerate(raw.tensors["noise.release_keys"]) if midi <= d.last_damped) /
                        count(<=(d.last_damped), raw.tensors["noise.release_keys"])
                    undamped_mean = sum(rel_energy(k, 1) + rel_energy(k, 2)
                        for (k, midi) in enumerate(raw.tensors["noise.release_keys"]) if midi > d.last_damped) /
                        count(>(d.last_damped), raw.tensors["noise.release_keys"])
                    @test undamped_mean < damped_mean

                    # Pedal-up landing has higher spectral centroid than pedal-down lift.
                    centroid(arr) = begin
                        w = [sum(exp10.(Float64.(arr[:, b, 1:end-1]) ./ 10)) for b in eachindex(att_band)]
                        sum(Float64(att_band[b]) * w[b] for b in eachindex(att_band)) / sum(w)
                    end
                    @test centroid(pup) > centroid(pdp)

                    # Rendered knock-to-string ratios at velocity 80 and mechanical noise peaks.
                    f32_model = LP.physical_from_f32_tensors(raw.tensors, raw.manifest)
                    # Helper: render only the AttackBank (by comparing full golden render vs pure physical)
                    function render_noise_only(ev_s, ev_k, ev_key, ev_v, nsamp)
                        y_full = PE.render_physical_golden(f32_model, raw.tensors, raw.manifest,
                            UInt32.(ev_s), UInt8.(ev_k), UInt8.(ev_key), Float32.(ev_v), nsamp, LP.RATE)
                        man_no = deepcopy(raw.manifest)
                        delete!(man_no, "attack"); delete!(man_no, "noises")
                        y_str = PE.render_physical_golden(f32_model, raw.tensors, man_no,
                            UInt32.(ev_s), UInt8.(ev_k), UInt8.(ev_key), Float32.(ev_v), nsamp, LP.RATE)
                        (y_full .- y_str, y_str)
                    end
                    ns = LP.RATE ÷ 4
                    k_a0, s_a0 = render_noise_only([0], [1], [21], [80.0], ns)
                    k_c4, s_c4 = render_noise_only([0], [1], [60], [80.0], ns)
                    k_c8, s_c8 = render_noise_only([0], [1], [108], [80.0], ns)
                    ratio_db(a, b) = 20log10(maximum(abs, a) / maximum(abs, b))
                    @test -40.0 <= ratio_db(k_a0, s_a0) <= -20.0
                    @test -34.0 <= ratio_db(k_c4, s_c4) <= -16.0
                    @test -18.0 <= ratio_db(k_c8, s_c8) <= 4.0
                    @test ratio_db(k_c8, s_c8) >= ratio_db(k_c4, s_c4) + 8.0

                    # Dry release (vel 127, immediate release) & pedal down/up sit in realistic range (-50..-24 dBFS).
                    rel_y, _ = render_noise_only([0, 14400], [1, 2], [60, 60], [127.0, 0.0], LP.RATE)
                    rel_pk_db = 20log10(maximum(abs, @view rel_y[14401:28800, :]))
                    @test -50.0 <= rel_pk_db <= -24.0
                    pd_y, _ = render_noise_only([0], [3], [0], [0.0], LP.RATE ÷ 2)
                    pu_y, _ = render_noise_only([0, 24000], [3, 4], [0, 0], [0.0, 0.0], LP.RATE)
                    @test -50.0 <= 20log10(maximum(abs, pd_y)) <= -24.0
                    @test -50.0 <= 20log10(maximum(abs, @view pu_y[24001:end, :])) <= -24.0
                end
            else
                for field in ("channel_names","attack","noises")
                    @test raw.manifest[field] == source.manifest[field]
                end
                @test raw.manifest["bridge"]["y0"] == source.manifest["bridge"]["y0"]
                for (name,t) in source.tensors
                    if name in ("soundboard.freq_hz", "soundboard.sigma") ||
                            startswith(name,"attack.") ||
                            (startswith(name,"noise.") && name != "noise.pedal_breath_excite_db")
                        @test raw.tensors[name] == t
                    end
                end
                # Hybrid preserves Salamander's fitted board_transfer H(f) on exported Float32 tensors
                # up to a single mic-gain scalar, and discloses its CC-BY-4.0 modifications.
                attrib = read(joinpath(dir, "ATTRIBUTION.md"), String)
                @test occursin("rescaled", lowercase(attrib)) && occursin("bridge_mu", attrib)
                src_sb = LP.physical_from_f32_tensors(source.tensors, source.manifest).soundboard
                exp_sb = LP.physical_from_f32_tensors(raw.tensors, raw.manifest).soundboard
                gain_scale = exp_sb.direct_gain[1] / src_sb.direct_gain[1]
                @test isapprox(exp_sb.direct_gain[2] / src_sb.direct_gain[2], gain_scale; rtol=1e-5)
                for f in range(30.0, 12000.0; length=200)
                    h_src = Phys.board_transfer(src_sb, f)
                    h_hyb = Phys.board_transfer(exp_sb, f)
                    @test isapprox(h_hyb[1], gain_scale * h_src[1]; rtol=1e-4, atol=1e-12)
                    @test isapprox(h_hyb[2], gain_scale * h_src[2]; rtol=1e-4, atol=1e-12)
                end
            end
        end
    end

    @testset "T-117 cross-design noise differentiation" begin
        ger = read_model(joinpath(LP.ROOT, "models/piano", german.name, LP.model_version(german)))
        jap = read_model(joinpath(LP.ROOT, "models/piano", japanese.name, LP.model_version(japanese)))
        upr = read_model(joinpath(LP.ROOT, "models/piano", upright.name, LP.model_version(upright)))
        bands = Float64.(ger.tensors["attack.band_hz"])
        hf = findall(>=(2000.0), bands)
        lf = findall(f -> 60.0 <= f <= 500.0, bands)
        # Harder felt on Japanese Jazz produces a brighter high-frequency treble knock than German Classical.
        treble_bright(raw) = begin
            ap = raw.tensors["attack.power_db"]
            e_hi = sum(exp10.(Float64.(ap[5, end, :, hf, 1:end-1]) ./ 10))
            e_lo = sum(exp10.(Float64.(ap[5, end, :, lf, 1:end-1]) ./ 10))
            e_hi / e_lo
        end
        @test treble_bright(jap) > treble_bright(ger)
        # Smaller upright case produces a higher pedal-down thump centroid than the 2.74 m concert grand.
        pd_centroid(raw) = begin
            pdp = raw.tensors["noise.pedal_down_power_db"]
            w = [sum(exp10.(Float64.(pdp[:, b, 1:end-1]) ./ 10)) for b in eachindex(bands)]
            sum(bands[b] * w[b] for b in eachindex(bands)) / sum(w)
        end
        @test pd_centroid(upr) > pd_centroid(ger)

        # Board response genuinely colours total (L+R) pedal spectrum, not only stereo balance.
        (; model, geometry) = LP.build_model(german)
        sb = model.soundboard
        # Tilt the soundboard's radiation upward with frequency while keeping the same case_m.
        tilt = [(f / 100.0)^1.5 for f in sb.freq_hz]
        sb_bright = Phys.SoundboardModal(sb.y0, sb.n_coupled, sb.freq_hz, sb.sigma, sb.bridge_mu,
            sb.out_re .* tilt', sb.out_im .* tilt', sb.direct_gain)
        m_bright = Phys.PhysicalPianoModel(model.keys, sb_bright, model.velocity_law; phantom=model.phantom)
        s_orig = LP.synthetic_attack_and_noises(german, model, geometry)
        s_bright = LP.synthetic_attack_and_noises(german, m_bright, geometry)
        c_from(t) = begin
            pdp = t["noise.pedal_down_power_db"]
            w = [sum(exp10.(Float64.(pdp[:, b, 1:end-1]) ./ 10)) for b in eachindex(bands)]
            sum(bands[b] * w[b] for b in eachindex(bands)) / sum(w)
        end
        @test c_from(s_bright.tensors) > c_from(s_orig.tensors) + 5.0
    end
end
