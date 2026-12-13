"""Offline fitting and convolution of the T-070 physical soundboard response."""
module BoardResponse

using FFTW: rfft, irfft
using Statistics: mean
import ..PhysicalPiano as PP

export feed_forward_board_ir, force_model, apply_board, minimum_phase_spectrum,
       shape_board_response, update_correction

const BOUND_DB = 12.0

"""Render the feed-forward impulse, observing decays for at most 10 seconds."""
function feed_forward_board_ir(board::PP.SoundboardModal, fs)
    modes = PP.Modes(board.freq_hz, fs)
    n = max(1, ceil(Int, min(10.0, 21 / minimum(board.sigma; init=Inf)) * fs))
    ir = zeros(n, 2)
    ir[1, :] .= board.direct_gain
    for j in eachindex(board.freq_hz)
        board.freq_hz[j] < 0.49fs || continue
        PP.coeff!(modes, j, 1/fs, board.sigma[j])
        θ, a, b = modes.θ[j], modes.a[j], modes.b[j]
        μ = j <= board.n_coupled && board.bridge_mu[j] > 0 ? board.bridge_mu[j] : 1.0
        drive = μ * modes.c[j] * (1 + θ^2)
        u = p = 0.0
        for i in 1:n
            dw = a*p + b*u + (i == 1 ? drive : 0.0)
            w = p + dw
            du = θ*w
            mid = u + du
            ir[i, 1] += board.out_re[1, j]*w + board.out_im[1, j]*mid
            ir[i, 2] += board.out_re[2, j]*w + board.out_im[2, j]*mid
            u += 2du
            p += 2dw
        end
    end
    trim_response(ir)
end

function trim_response(ir)
    threshold = maximum(abs, ir) * exp10(-90 / 20)
    last = findlast(i -> max(abs(ir[i, 1]), abs(ir[i, 2])) > threshold, axes(ir, 1))
    ir[1:something(last, 1), :]
end

"""Keep the string model and phantoms, and expose their summed radiation force in channel one."""
function force_model(model::PP.PhysicalPianoModel)
    board = PP.SoundboardModal(model.soundboard.y0, 0, Float64[], Float64[], Float64[],
        zeros(2, 0), zeros(2, 0), [1.0, 0.0])
    PP.PhysicalPianoModel(model.keys, board, model.velocity_law,
        model.half_pedal_start, model.half_pedal_end, model.phantom)
end

"""Linear stereo FIR convolution, returning the same window as the dry force."""
function apply_board(force, f_ir, nfft)
    n = length(force)
    f = rfft(vcat(force, zeros(nfft - n)))
    irfft(f .* f_ir, nfft, 1)[1:n, :]
end

"""Recover a causal minimum-phase spectrum from a real log-magnitude spectrum."""
function minimum_phase_spectrum(log_mag, n)
    cep = irfft(log_mag, n)
    cep[2:cld(n, 2)] .*= 2
    cep[(fld(n, 2) + 2):end] .= 0
    exp.(rfft(cep))
end

function smooth_curve(db, bands, hz)
    knots = log2.(bands)
    map(hz) do f
        f <= first(bands) && return first(db)
        f >= last(bands) && return last(db)
        x = log2(f)
        k = searchsortedlast(knots, x)
        t = (x - knots[k]) / (knots[k+1] - knots[k])
        w = t^2 * (3 - 2t)
        (1 - w)*db[k] + w*db[k+1]
    end
end

"""Apply a smooth minimum-phase correction in dB to each mic of the oracle FIR."""
function shape_board_response(ir, fs, bands, correction)
    nfft = nextpow(2, max(2size(ir, 1), fs))
    spectrum = rfft(vcat(ir, zeros(nfft - size(ir, 1), 2)), 1)
    hz = (0:nfft÷2) .* (fs/nfft)
    for c in axes(ir, 2)
        db = smooth_curve(view(correction, :, c), bands, hz)
        spectrum[:, c] .*= minimum_phase_spectrum(db .* (log(10)/20), nfft)
    end
    Float32.(trim_response(irfft(spectrum, nfft, 1)))
end

"""Update the bounded stereo correction while targeting the oracle’s mean gain."""
function update_correction(previous, measure, anchor_gain)
    residual = measure.residual
    lo = [1; 1:size(residual, 1)-1]
    hi = [2:size(residual, 1); size(residual, 1)]
    smooth = (residual[lo, :] .+ 2 .* residual .+ residual[hi, :]) ./ 4
    proposed = previous .+ 0.65 .* smooth
    # Anchor to the oracle's mean broadband gain, predicting the change with
    # each rendered note's band-power weights. Rerendering measures the actual
    # gain, including the separate attack. A shared offset preserves mic ratios.
    bounded(offset) = clamp.(proposed .+ offset, -BOUND_DB, BOUND_DB)
    lo_db, hi_db = -2BOUND_DB, 2BOUND_DB
    for _ in 1:24
        offset = (lo_db + hi_db) / 2
        gain = exp10.((bounded(offset) .- previous) ./ 10)
        predicted = measure.gain - mean(10log10(sum(p .* gain)) for p in measure.render_power)
        if predicted > anchor_gain
            lo_db = offset
        else
            hi_db = offset
        end
    end
    bounded((lo_db + hi_db) / 2)
end

end
