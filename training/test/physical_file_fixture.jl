UK, US, UQ, UP, UM, UC = 88, 1, 2, 4, 8, 2

ucopy(x::AbstractDict) = Dict{String,Any}(k => ucopy(v) for (k, v) in x)
ucopy(x::AbstractVector) = map(ucopy, x)
ucopy(x::AbstractArray) = copy(x)
ucopy(x) = x

# A small one-string-per-key physical model: v10 by default, `strings` optional (the uncoupled
# variant needs `coupled_soundboard_modes = 0` and an all-zero bridge mu), optionally at
# another format version, with or without `[board_response]` / `attack.fitted_for_board`.
function v10_physical(; version = 10, strings = "uncoupled", n_coupled = 0,
        with_board_response = false, fitted_for_board = nothing)
    np = UInt16[k <= 40 ? 4 : 2 for k in 1:UK, _ in 1:US]
    f = zeros(Float32, UK, US, UQ, UP)
    si = zeros(Float32, UK, US, UQ, UP)
    sd = zeros(Float32, UK, US, UQ, UP)
    bg = zeros(Float32, UK, US, UQ, UP)
    breath = zeros(Float32, UK, US, UQ, UP)
    for k in 1:UK, s in 1:US, q in 1:UQ, p in 1:np[k, s]
        f0 = 27.5 * 2^((k - 1) / 12)
        f[k, s, q, p] = min(Float32(p * f0 + 0.1s + 0.05q), 20000.0f0)
        si[k, s, q, p] = Float32(q == 1 ? 6.0 + 0.05p : 0.4)     # fitted two-stage decay
        sd[k, s, q, p] = 30.0f0
        bg[k, s, q, p] = Float32(q == 1 ? 10.0 : 1.5)
        breath[k, s, q, p] = -200.0f0
    end
    t = Dict{String,Array}(
        "key.n_strings" => fill(UInt8(1), UK),
        "key.has_damper" => UInt8[k + 20 < 90 for k in 1:UK],
        "key.modal_mass_kg" => fill(0.01f0, UK),
        "key.hammer_mass_kg" => fill(0.008f0, UK),
        "key.felt_k" => fill(1.0f9, UK),
        "key.felt_p" => fill(2.5f0, UK),
        "key.felt_alpha" => fill(0.05f0, UK),
        "key.strike_pos" => fill(0.12f0, UK),
        "key.width_ratio" => fill(0.01f0, UK),
        "key.pol_angle" => fill(0.25f0, UK),
        "key.uc_felt_scale" => fill(0.75f0, UK),
        "string.n_partials" => np,
        "partial.freq_hz" => f,
        "partial.sigma_int" => si,
        "partial.sigma_damped" => sd,
        "partial.bridge_gamma" => bg,
        "soundboard.freq_hz" => Float32[50, 125, 300, 500, 900, 1500, 3000, 6000],
        "soundboard.sigma" => fill(12.0f0, UM),
        "soundboard.bridge_mu" => Float32[m <= n_coupled ? 0.25f0 : 0.0f0 for m in 1:UM],
        "soundboard.out_gain" => fill(0.1f0, UC, UM, 2),
        "attack.velocities" => Float32[40, 100],
        "attack.keys" => UInt8[36, 60, 96],
        "attack.band_hz" => Float32[100, 1000, 8000],
        "attack.power_db" => Float32[-40 - 3v - k - c - b - 2τ for v in 1:2, k in 1:3,
                                      c in 1:UC, b in 1:3, τ in 1:5],
        "noise.band_hz" => Float32[100, 1000, 8000],
        "noise.release_keys" => UInt8[36, 60, 96],
        "noise.release_power_db" => Float32[-50 - k - c - b - 2τ for k in 1:3, c in 1:UC,
                                            b in 1:3, τ in 1:4],
        "noise.pedal_down_power_db" => Float32[-55 - c - b - 2τ for c in 1:UC, b in 1:3, τ in 1:5],
        "noise.pedal_up_power_db" => Float32[-58 - c - b - 2τ for c in 1:UC, b in 1:3, τ in 1:4],
        "noise.pedal_breath_excite_db" => breath,
    )
    m = Dict{String,Any}(
        "format" => "piano-modal", "format_version" => version, "model" => "physical",
        "name" => "small-uncoupled", "model_version" => "2026-12-14", "units" => "SI",
        "reference_rate_hz" => 48000,
        "keys" => Dict("first_midi" => 21, "count" => 88),
        "max_strings" => US, "polarisations" => UQ, "max_partials" => UP,
        "channels" => UC, "channel_names" => ["l", "r"],
        "soundboard_modes" => UM, "coupled_soundboard_modes" => n_coupled,
        "velocity" => Dict("v_min" => 0.08, "v_max" => 19.0, "gamma" => 0.26),
        "bridge" => Dict("y0" => 0.002, "direct_gain" => [0.001, 0.002]),
        "damper" => Dict("placeholder" => false),
        "license" => "CC-BY-4.0",
        "sources" => [Dict("name" => "test", "license" => "CC0-1.0")],
        "fit" => Dict("commit" => "abc", "julia_manifest_sha256" => "def", "tasks" => ["T-092"]),
        "attack" => Dict("kind" => "noise_bands", "step_s" => 0.01,
                         "below_first_db_per_velocity" => 0.36),
        "noises" => Dict("kind" => "noise_bands", "step_s" => 0.01, "release_vel_track" => 0.82,
                         "release_hold_decay_db_per_s" => 2.0, "release_max_hold_decay_db" => 12.0,
                         "pedal_breath_rise_s" => 0.03),
    )
    strings === nothing || (m["strings"] = strings)
    if with_board_response
        m["board_response"] = Dict("rate_hz" => 48000, "seconds" => 0.01)
        t["board_response.ir"] = Float32[0.001f0 * exp(-Float32(i) / 48f0) for i in 0:479, _ in 1:2]
    end
    fitted_for_board === nothing || (m["attack"]["fitted_for_board"] = fitted_for_board)
    return t, m
end
