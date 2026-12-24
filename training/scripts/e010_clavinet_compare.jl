# E-010: the whole-string modal model with a contact point against E-007's reference.
#
#   julia -t5 --project=training training/scripts/e010_clavinet_compare.jl

include(joinpath(@__DIR__, "e007_clavinet_string.jl"))
using InstrumentsTraining.ClavinetString

function same(s::Str, k::Key)
    c = wavespeed(s)
    str = StiffString(length = whole(s), anvil = whole(s) - s.L, tension = s.mu * c^2, mass = s.mu,
        bending = s.mu * kappa(s)^2, loss = s.s0, loss2 = s.s1, yarn = s.yarn)
    tip = Tip(depth = k.d, press = squeeze(s, k), tip = k.tip, anvil = k.anvil)
    first_ = Strike(speed = k.v, release = k.release, lift = k.lift)
    str, tip, isfinite(k.again) ? [first_, Strike(at = k.again, speed = k.v)] : [first_]
end

# At the contact's rate from t = 0, then through the same filter as the reference.
function model(str, tip, strikes, z, T, over)
    x = play(str, tip, strikes, float(over * FS), T; pickups = [z], fmax = 18_000).out[:, 1]
    downsample([0.0; x[1:end-1]], over)
end

# First touch of the second strike, as in E-007.
back(r, k) = r.contact[findfirst(>=(k.again), r.contact)]

function compare()
    cases = [(s, Key(; v, lift, again)) for s in (LOW, MID, HIGH)
             for (v, lift, again) in ((1.0, 1.0, Inf), (4.0, 1.0, Inf), (2.0, 5.0, Inf), (2.0, 1.0, 0.32))]
    println("third-octave RMS error in dB (relative waveform error); contact at 1, 2, 4, 8 times 48 kHz")
    println("| String | v | lift | again | part | 1x | 2x | 4x | 8x |\n|", " --- |"^9)
    foreach(print, inparallel(cases) do (s, k)
        r = reference(s, k, 0.6; over = fine(s))
        str, tip, strikes = same(s, k)
        x = [model(str, tip, strikes, 0.21 * s.L, 0.6, over) for over in (1, 2, 4, 8)]
        free = leaves(r, k)
        parts = isfinite(k.again) ? (("again", back(r, k), back(r, k) + 0.05),) :
                (("attack", 0.0, 0.05), ("held", 0.1, 0.3), ("key-up", k.release, k.release + 0.05), ("free", free, free + 0.05))
        join(map(parts) do (part, a, b)
            "| $(s.name) | $(k.v) | $(k.lift) | $(isfinite(k.again)) | $part | " *
            join([@sprintf("%.1f (%.2f)", distance(y, r.out, a, b), waveform(y, r.out, a, b)) for y in x], " | ") * " |\n"
        end)
    end)
end

"""
The resting system's own modes from 5 ms after the key has stopped, against the contact at every
sample, for several forces of the finger. They stop as soon as the string would lift off. The string is struck again while it still moves.
"""
function handover(; settle = 0.005)
    println("\nhand-over to the resting system's modes: third-octave RMS error in dB (relative waveform")
    println("error); share of the samples these modes computed while held (0.01-0.3 s) and in all")
    println("| String | v | string's pull, N | finger, N | attack | held | free | again | own, held | own, all |\n|", " --- |"^10)
    cases = [(s, v, N) for s in (LOW, MID, HIGH) for v in (1.0, 4.0) for N in (0.0, 0.5, 1.0, 2.0, 4.0, 8.0)]
    foreach(print, inparallel(cases) do (s, v, N)
        k = Key(; v)
        str, tip, _ = same(s, k)
        N > 0 && (tip = Tip(depth = tip.depth, press = N / tip.tip, tip = tip.tip, anvil = tip.anvil))
        strikes = [Strike(speed = v, release = 0.3), Strike(at = 0.35, speed = v, release = 0.55)]
        go(; kw...) = play(str, tip, strikes, float(FS), 0.6; pickups = [0.21 * s.L], fmax = 18_000, kw...)
        a, b = go(), go(; settle)
        e(t0, t1) = @sprintf("%.2f (%.2f)", distance(b.out[:, 1], a.out[:, 1], t0, t1), waveform(b.out[:, 1], a.out[:, 1], t0, t1))
        own(t0, t1) = @sprintf("%.0f %%", 100 * mean(isnan, b.energy[round(Int, t0 * FS)+1:round(Int, t1 * FS)]))
        "| $(s.name) | $v | $(@sprintf("%.2f | %.2f", stiffness(s) * k.d, tip.press * tip.tip)) | " *
        "$(e(0.0, 0.05)) | $(e(0.1, 0.3)) | $(e(0.3, 0.35)) | $(e(0.35, 0.4)) | $(own(0.01, 0.3)) | $(own(0.0, 0.6)) |\n"
    end)
end

abspath(PROGRAM_FILE) == @__FILE__() && (compare(); handover())
