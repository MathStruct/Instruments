using InstrumentsTraining.PerformanceError
using Test

@testset "PerformanceError" begin
    # SPEC.md fixes neither the order of note_spans' output nor of context_table's
    # rows, so the tests look entries up instead of trusting positions.
    function span_for(spans, key, on)
        i = findfirst(s -> s.key == key && s.on == on, spans)
        i === nothing && error("no span for key $key struck at t = $on")
        return spans[i]
    end

    function row_for(table, context)
        i = findfirst(r -> r.context == context, table)
        i === nothing && error("no context_table row for $context")
        return table[i]
    end

    # A slowly rising bed with four sharp onsets: the positive first differences
    # of log are small but nonzero everywhere and large only at the onsets, so a
    # correlation is well defined at every lag and peaks at the true one.
    function onset_train(n)
        x = [0.01 + 0.0001 * i for i in 1:n]
        for p in (6, 16, 26, 36)
            x[p] = 1.0
        end
        return x
    end

    @testset "read_events" begin
        dir = mktempdir()
        path = joinpath(dir, "events.csv")
        open(path, "w") do io
            println(io, "sample,event,key,value")
            println(io, "48000,on,60,0.5")
            println(io, "60000,off,60,0")
            println(io, "72000,on,62,0.75")
            println(io, "72000,sustain,-1,1.0")
            println(io, "96000,sostenuto,-1,1.0")
        end
        ev = read_events(path)
        @test ev isa Vector{PerfEvent}
        @test length(ev) == 5
        @test ev[1].t == 1.0            # 48000 samples at the default fs = 48000
        @test ev[1].kind == :on
        @test ev[1].key == 60
        @test ev[1].value == 0.5
        @test ev[2].t == 1.25
        @test ev[2].kind == :off
        @test ev[2].key == 60
        @test ev[2].value == 0
        @test ev[3].t == 1.5
        @test ev[3].kind == :on
        @test ev[3].key == 62
        @test ev[3].value == 0.75
        @test ev[4].t == 1.5
        @test ev[4].kind == :sustain
        @test ev[4].value == 1.0        # key column of pedal rows is not asserted: SPEC does not fix it
        @test ev[5].t == 2.0
        @test ev[5].kind == :sostenuto
        @test ev[5].value == 1.0

        # the fs keyword rescales sample indices to seconds
        path2 = joinpath(dir, "events_fs.csv")
        open(path2, "w") do io
            println(io, "sample,event,key,value")
            println(io, "250,on,60,0.5")
            println(io, "750,off,60,0")
            println(io, "1000,on,61,0.9")
        end
        ev2 = read_events(path2; fs = 1000)
        @test length(ev2) == 3
        @test ev2[1].t == 0.25
        @test ev2[2].t == 0.75
        @test ev2[3].t == 1.0
        @test ev2[3].kind == :on
        @test ev2[3].key == 61

        # events read from a file feed note_spans like hand-built ones
        spans = note_spans(ev)
        @test length(spans) == 2
        s = span_for(spans, 60, 1.0)
        @test s.up == 1.25
        @test s.damped == 1.25          # the pedal goes down only at 1.5, after the key-up
        @test !s.restrike
        s = span_for(spans, 62, 1.5)
        @test s.up == Inf               # never released
        @test s.damped == Inf
        @test !s.restrike
    end

    @testset "note_spans" begin
        @testset "empty event list" begin
            @test isempty(note_spans(PerfEvent[]))
        end

        @testset "plain notes: overlap, no restrike, never released" begin
            events = [
                PerfEvent(0.9, :soft, -1, 0.5),
                PerfEvent(1.0, :on, 60, 0.5),
                PerfEvent(1.25, :on, 62, 0.7),
                PerfEvent(1.5, :off, 60, 0),
                PerfEvent(2.0, :off, 62, 0),
                PerfEvent(2.25, :on, 60, 0.6),
                PerfEvent(2.75, :off, 60, 0),
                PerfEvent(3.0, :on, 64, 0.4),
            ]
            spans = note_spans(events)
            @test spans isa Vector{Span}
            @test length(spans) == 4
            s = span_for(spans, 60, 1.0)
            @test s.up == 1.5
            @test s.damped == 1.5          # damper falls at the key-up
            @test !s.restrike
            s = span_for(spans, 62, 1.25)  # overlaps key 60's first note
            @test s.up == 2.0
            @test s.damped == 2.0
            @test !s.restrike
            s = span_for(spans, 60, 2.25)  # struck again only after its damper fell
            @test s.up == 2.75
            @test s.damped == 2.75
            @test !s.restrike
            s = span_for(spans, 64, 3.0)   # never released
            @test s.up == Inf
            @test s.damped == Inf
            @test !s.restrike
        end

        @testset "sustain holds a released key; restrike while sounding" begin
            events = [
                PerfEvent(0.75, :sustain, -1, 1.0),
                PerfEvent(1.0, :on, 60, 0.5),
                PerfEvent(1.5, :off, 60, 0),
                PerfEvent(2.0, :on, 60, 0.6),
                PerfEvent(2.5, :off, 60, 0),
                PerfEvent(3.0, :sustain, -1, 0.0),
            ]
            spans = note_spans(events)
            @test length(spans) == 2
            s1 = span_for(spans, 60, 1.0)
            @test s1.up == 1.5
            @test s1.damped == 2.0          # pedal holds it past its key-up, but at most the key's next on
            @test !s1.restrike
            s2 = span_for(spans, 60, 2.0)
            @test s2.up == 2.5
            @test s2.damped == 3.0          # released key rings until the pedal-up event
            @test s2.restrike              # the previous note was still sounding at the second strike
        end

        @testset "half-pedal: not damped inside the zone" begin
            events = [
                PerfEvent(0.75, :sustain, -1, 0.5),
                PerfEvent(1.0, :on, 60, 0.5),
                PerfEvent(1.5, :off, 60, 0),
                PerfEvent(3.0, :sustain, -1, 0.25),
                PerfEvent(3.5, :on, 60, 0.6),
                PerfEvent(4.0, :off, 60, 0),
            ]
            spans = note_spans(events)
            s1 = span_for(spans, 60, 1.0)
            @test s1.up == 1.5
            @test s1.damped == 3.0          # 0.5 travel is above half[1]; damped only when travel drops to 0.25
            @test !s1.restrike
            s2 = span_for(spans, 60, 3.5)
            @test s2.up == 4.0
            @test s2.damped == 4.0
            @test !s2.restrike
        end

        @testset "sostenuto holds only the keys down when it went down" begin
            events = [
                PerfEvent(0.5, :on, 60, 0.5),
                PerfEvent(0.6, :on, 62, 0.5),
                PerfEvent(1.0, :sostenuto, -1, 1.0),
                PerfEvent(1.25, :off, 62, 0),
                PerfEvent(1.5, :off, 60, 0),
                PerfEvent(1.75, :on, 64, 0.5),
                PerfEvent(2.25, :off, 64, 0),
                PerfEvent(3.0, :sostenuto, -1, 0.0),
            ]
            spans = note_spans(events)
            @test length(spans) == 3
            s = span_for(spans, 60, 0.5)    # down when the sostenuto went down: held
            @test s.up == 1.5
            @test s.damped == 3.0
            @test !s.restrike
            s = span_for(spans, 62, 0.6)    # still down when the sostenuto went down: held
            @test s.up == 1.25
            @test s.damped == 3.0
            @test !s.restrike
            s = span_for(spans, 64, 1.75)   # struck while the sostenuto is down: not held
            @test s.up == 2.25
            @test s.damped == 2.25
            @test !s.restrike
        end

        @testset "keys at or above undamped_from" begin
            events = [
                PerfEvent(1.0, :on, 89, 0.5),
                PerfEvent(1.25, :on, 95, 0.5),
                PerfEvent(1.5, :off, 89, 0),
                PerfEvent(1.75, :off, 95, 0),
                PerfEvent(2.0, :on, 89, 0.6),
                PerfEvent(2.5, :off, 89, 0),
            ]
            spans = note_spans(events)
            @test length(spans) == 3
            s = span_for(spans, 89, 1.0)    # undamped_from itself
            @test s.up == 1.5
            @test s.damped == 2.0            # no damper, but in every case at most the key's next on
            @test !s.restrike
            s = span_for(spans, 89, 2.0)
            @test s.up == 2.5
            @test s.damped == Inf            # no damper, never restruck
            @test s.restrike                # the undamped string was still sounding
            s = span_for(spans, 95, 1.25)
            @test s.up == 1.75
            @test s.damped == Inf
            @test !s.restrike
        end

        @testset "undamped_from and half keywords" begin
            events = [
                PerfEvent(1.0, :on, 61, 0.5),
                PerfEvent(2.0, :off, 61, 0),
            ]
            @test span_for(note_spans(events), 61, 1.0).damped == 2.0
            @test span_for(note_spans(events; undamped_from = 61), 61, 1.0).damped == Inf
            events2 = [
                PerfEvent(0.75, :sustain, -1, 0.5),
                PerfEvent(1.0, :on, 60, 0.5),
                PerfEvent(1.5, :off, 60, 0),
                PerfEvent(2.5, :sustain, -1, 0.3),
                PerfEvent(3.5, :sustain, -1, 0.1),
            ]
            @test span_for(note_spans(events2), 60, 1.0).damped == 2.5                       # 0.3 <= 0.35
            @test span_for(note_spans(events2; half = (0.25, 0.75)), 60, 1.0).damped == 3.5   # 0.3 > 0.25
        end
    end

    @testset "contexts" begin
        @testset "sounding, overlap, silent, onset" begin
            spans = [
                Span(60, 1.0, 1.5, 1.5, false),
                Span(62, 1.25, 2.0, 2.0, false),
                Span(64, 3.0, 3.5, 3.5, false),
            ]
            events = [
                PerfEvent(1.0, :on, 60, 0.5),
                PerfEvent(1.25, :on, 62, 0.7),
                PerfEvent(1.5, :off, 60, 0),
                PerfEvent(2.0, :off, 62, 0),
                PerfEvent(3.0, :on, 64, 0.4),
                PerfEvent(3.5, :off, 64, 0),
            ]
            times = [0.5, 1.0, 1.25, 1.75, 3.0]
            ctx = contexts(spans, events, times; win = 0.5)
            @test ctx.sounding isa Vector{Int}
            # 1.25 == 1.0 + win/2 is excluded and 1.5 == 1.75 - win/2 too: both comparisons are strict
            @test ctx.sounding == [0, 1, 2, 1, 1]
            for k in (:overlap, :silent, :onset, :restrike, :pedal_down, :half_pedal,
                      :pedal_up, :after_release, :isolated)
                @test ctx[k] isa BitVector
                @test length(ctx[k]) == 5
            end
            @test ctx.overlap == [false, false, true, false, false]
            @test ctx.silent == [true, false, false, false, false]
            @test ctx.onset == [false, true, true, false, true]
        end

        @testset "restrike flag and the after extension" begin
            spans = [
                Span(60, 1.0, 1.5, 2.5, false),
                Span(60, 2.5, 3.0, 3.5, true),
                Span(62, 3.6, 4.1, 4.6, false),
            ]
            events = [
                PerfEvent(1.0, :on, 60, 0.5),
                PerfEvent(1.5, :off, 60, 0),
                PerfEvent(2.5, :on, 60, 0.6),
                PerfEvent(3.0, :off, 60, 0),
                PerfEvent(3.6, :on, 62, 0.5),
                PerfEvent(4.1, :off, 62, 0),
            ]
            # window [t - win/2 - after, t + win/2] = [t - 0.5, t + 0.25]:
            # 2.25 puts the restrike exactly on the closed right edge,
            # 3.0 is inside only thanks to `after`, 3.25 is just past it,
            # 4.0 has a non-restrike strike inside the window (must stay false)
            times = [2.0, 2.25, 2.5, 3.0, 3.25, 4.0]
            ctx = contexts(spans, events, times; win = 0.5, after = 0.25)
            @test ctx.restrike == [false, true, true, true, false, false]
        end

        @testset "pedal flags" begin
            events = [
                PerfEvent(0.5, :sustain, -1, 1.0),
                PerfEvent(1.5, :sustain, -1, 0.5),
                PerfEvent(2.5, :sustain, -1, 0.35),
                PerfEvent(3.5, :sustain, -1, 0.65),
                PerfEvent(4.5, :sustain, -1, 0.25),
            ]
            times = [0.25, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0]
            ctx = contexts(Span[], events, times; win = 0.5)
            @test ctx.sounding == zeros(Int, 7)
            @test ctx.silent == trues(7)
            @test ctx.onset == falses(7)
            # 0.25 is before any sustain event; 1.5 sits exactly on the 1.0 -> 0.5 event
            # (the new travel applies from its own timestamp); 0.35 is pedal_up
            # (<= half[1]) and 0.65 is pedal_down (>= half[2]); neither is half_pedal
            @test ctx.pedal_down == [false, true, false, false, false, true, false]
            @test ctx.half_pedal == [false, false, true, true, false, false, false]
            @test ctx.pedal_up == [true, false, false, false, true, false, true]
        end

        @testset "after_release and isolated" begin
            spans = [Span(60, 1.0, 1.75, 1.75, false)]
            events = [
                PerfEvent(1.0, :on, 60, 0.5),
                PerfEvent(1.75, :off, 60, 0),
            ]
            # win = 1.0, release = 0.5: damped window [t - 1.0, t + 0.5], strike window [t - 0.5, t + 0.5]
            # 1.25: damped inside but a strike in the window vetoes;
            # 2.75: damped exactly on the closed left edge of the release extension;
            # 3.25: just past it; 2.25: damped == t - win/2 so the note stopped sounding
            times = [1.0, 1.25, 1.75, 2.25, 2.75, 3.25]
            ctx = contexts(spans, events, times; win = 1.0, release = 0.5)
            @test ctx.sounding == [1, 1, 1, 0, 0, 0]
            @test ctx.silent == [false, false, false, true, true, true]
            @test ctx.overlap == falses(6)
            @test ctx.after_release == [false, false, true, true, true, false]
            @test ctx.isolated == [true, false, false, false, false, false]
            # the same sounding frame with the pedal down is not isolated
            events_down = [
                PerfEvent(0.9, :sustain, -1, 1.0),
                PerfEvent(1.0, :on, 60, 0.5),
                PerfEvent(1.75, :off, 60, 0),
            ]
            ctx2 = contexts(spans, events_down, [1.0]; win = 1.0)
            @test ctx2.sounding == [1]
            @test ctx2.pedal_down == [true]
            @test ctx2.isolated == [false]
        end

        @testset "a restrike keeps a frame from being isolated" begin
            spans = [
                Span(90, 1.0, 1.5, 2.5, false),
                Span(90, 2.5, 3.0, Inf, true),
            ]
            events = [
                PerfEvent(1.0, :on, 90, 0.5),
                PerfEvent(1.5, :off, 90, 0),
                PerfEvent(2.5, :on, 90, 0.6),
                PerfEvent(3.0, :off, 90, 0),
            ]
            # win = 0.5, after = 0.5, release = 0.25: at 3.125 the damper of the old
            # span (2.5) is outside [t - 0.5, t + 0.25] and the pedal is up, so only
            # the restrike can keep these frames from being isolated
            times = [2.75, 3.0, 3.125]
            ctx = contexts(spans, events, times; win = 0.5, release = 0.25, after = 0.5)
            @test ctx.sounding == [1, 1, 1]
            @test ctx.restrike == [true, true, true]
            @test ctx.isolated == [false, false, false]
        end
    end

    @testset "band_error" begin
        @testset "per-band level offsets align the levels" begin
            rec = [1.0 2.0 4.0; 4.0 2.0 1.0]
            ren = [2.0 4.0 8.0; 2.0 1.0 0.5]     # band 1: 2x rec, band 2: 0.5x rec
            r = band_error(rec, ren)
            @test length(r.err) == 3
            @test length(r.signed) == 3
            @test length(r.offsets) == 2
            @test r.offsets[1] ≈ -10 * log10(2)   # 10log10(rec/ren)
            @test r.offsets[2] ≈ 10 * log10(2)
            @test r.err ≈ [0.0, 0.0, 0.0] atol = 1e-9
            @test r.signed ≈ [0.0, 0.0, 0.0] atol = 1e-9
        end

        @testset "one loud frame: the median keeps the others at zero" begin
            rec = [1.0 2.0 4.0; 8.0 4.0 2.0; 1.0 1.0 1.0]
            ren = [1.0 2.0 4.0; 8.0 16.0 2.0; 1.0 1.0 1.0]   # band 2, frame 2: 4x = +6 dB
            r = band_error(rec, ren)
            @test r.offsets ≈ [0.0, 0.0, 0.0] atol = 1e-9    # median over 3 frames
            @test r.signed[2] > 0
            @test r.err[2] ≈ 4 * 10 * log10(4) / 7 atol = 1e-9   # rec-weighted: (2, 4, 1)
            @test r.signed[2] ≈ 4 * 10 * log10(4) / 7 atol = 1e-9
            @test r.err[1] ≈ 0.0 atol = 1e-9
            @test r.err[3] ≈ 0.0 atol = 1e-9
            @test r.signed[1] ≈ 0.0 atol = 1e-9
            @test r.signed[3] ≈ 0.0 atol = 1e-9
        end

        @testset "a band entirely below the floor is left out" begin
            rec = [1.0 1.0; 1e-8 1e-8]          # band 2 all below the floor 1e-5
            ren = [1.0 1.0; 1.0 1.0]
            r = band_error(rec, ren)
            @test isnan(r.offsets[2])
            @test r.offsets[1] ≈ 0.0 atol = 1e-9
            @test r.err ≈ [0.0, 0.0] atol = 1e-9   # the band does not drag the frames
            @test r.signed ≈ [0.0, 0.0] atol = 1e-9
        end

        @testset "an all-NaN frame has NaN error" begin
            rec = [1.0 1.0 NaN; 1.0 1.0 NaN]
            ren = [1.0 1.0 1.0; 1.0 1.0 1.0]
            r = band_error(rec, ren)
            @test isnan(r.err[3])
            @test isnan(r.signed[3])
            @test r.err[1] ≈ 0.0 atol = 1e-9   # the floor still comes from the loudest finite cell
            @test r.err[2] ≈ 0.0 atol = 1e-9
            @test r.offsets ≈ [0.0, 0.0] atol = 1e-9
        end

        @testset "the floor clamps the aligned render" begin
            rec = [4.0 4.0 4.0]
            ren = [4.0 4.0 1e-9]              # aligned ren below the floor 4e-5
            r = band_error(rec, ren)
            @test r.signed[3] ≈ -50.0 atol = 1e-9   # 10log10(floor/rec) = 10log10(1e-5)
            @test r.err[3] ≈ 50.0 atol = 1e-9
            @test r.err[1] ≈ 0.0 atol = 1e-9
            @test r.err[2] ≈ 0.0 atol = 1e-9
        end

        @testset "range_db keyword" begin
            rec = [4.0 4.0 4.0]
            ren = [4.0 4.0 0.01]              # below the floor 4e-2 at range_db = 20
            r = band_error(rec, ren; range_db = 20)
            @test r.signed[3] ≈ -20.0 atol = 1e-9   # 10log10(4e-2/4) = 10log10(1e-2)
            @test r.err[3] ≈ 20.0 atol = 1e-9
        end
    end

    @testset "best_lag" begin
        a = onset_train(48)
        # b[i] = a[i-3], so a[i] = b[i+3] = b[i - (-3)]: L = -3
        b = vcat([0.01 + 0.0001 * i for i in 1:3], a[1:45])
        lag = best_lag(a, b; maxlag = 5)
        @test lag isa Int
        @test lag == -3
        # b[i] = a[i+2], so a[i] = b[i-2]: L = +2
        b2 = vcat(a[3:48], [0.01 + 0.0001 * i for i in 49:50])
        @test best_lag(a, b2; maxlag = 5) == 2
        @test best_lag(a, a; maxlag = 5) == 0
        @test best_lag(a, b; maxlag = 0) == 0   # only candidate: 0:0
        # frames without energy (bands with no FFT bin give NaN): skipped, the lag still found
        an = copy(a); an[1] = NaN; bn = copy(b); bn[end] = NaN
        @test best_lag(an, bn; maxlag = 5) == -3
    end

    @testset "context_table" begin
        err = [1.0, 2.0, NaN, 4.0]
        ctx = (
            sounding = [0, 1, 2, 1],
            isolated = [true, false, false, true],
            overlap = [false, true, false, false],
            silent = [false, false, true, true],
        )
        table = context_table(err, ctx)
        @test table isa Vector
        @test length(table) == 3               # the Int vector `sounding` is not a context
        @test !any(r -> r.context == :sounding, table)
        r = row_for(table, :isolated)
        @test r.frames == 2
        @test r.mean ≈ 2.5 atol = 1e-12
        @test r.excess ≈ 0.0 atol = 1e-12       # baseline :isolated
        r = row_for(table, :overlap)
        @test r.frames == 1
        @test r.mean ≈ 2.0 atol = 1e-12
        @test r.excess ≈ -0.5 atol = 1e-12      # 2.0 - 2.5
        r = row_for(table, :silent)
        @test r.frames == 1                     # the NaN frame 3 is skipped, not counted
        @test r.mean ≈ 4.0 atol = 1e-12
        @test r.excess ≈ 1.5 atol = 1e-12       # 4.0 - 2.5

        table2 = context_table(err, ctx; baseline = :overlap)
        @test row_for(table2, :overlap).excess ≈ 0.0 atol = 1e-12
        @test row_for(table2, :isolated).excess ≈ 0.5 atol = 1e-12
        @test row_for(table2, :silent).excess ≈ 2.0 atol = 1e-12

        # the output of contexts feeds straight in
        spans = [
            Span(60, 1.0, 1.5, 1.5, false),
            Span(62, 1.25, 2.0, 2.0, false),
            Span(64, 3.0, 3.5, 3.5, false),
        ]
        events = [
            PerfEvent(1.0, :on, 60, 0.5),
            PerfEvent(1.25, :on, 62, 0.7),
            PerfEvent(1.5, :off, 60, 0),
            PerfEvent(2.0, :off, 62, 0),
            PerfEvent(3.0, :on, 64, 0.4),
            PerfEvent(3.5, :off, 64, 0),
        ]
        times = [0.5, 1.0, 1.25, 1.75, 3.0]
        ctx2 = contexts(spans, events, times; win = 0.5)
        table3 = context_table([1.0, 2.0, 3.0, 4.0, 5.0], ctx2)
        @test length(table3) == 9
        @test !any(r -> r.context == :sounding, table3)
        r = row_for(table3, :isolated)          # frames 2 and 5 (err 2.0 and 5.0)
        @test r.frames == 2
        @test r.mean ≈ 3.5 atol = 1e-12
        @test r.excess ≈ 0.0 atol = 1e-12
        r = row_for(table3, :overlap)           # frame 3 only (err 3.0)
        @test r.frames == 1
        @test r.mean ≈ 3.0 atol = 1e-12
        @test r.excess ≈ -0.5 atol = 1e-12
    end

    @testset "note_spans :all_off" begin
        ev(t, kind, key = 0, v = 0.0) = PerfEvent(t, kind, key, v)
        bykey(sp, k) = filter(s -> s.key == k, sp)

        @testset "empty and lone :all_off" begin
            @test note_spans(PerfEvent[]) == Span[]
            @test isempty(note_spans([ev(1.0, :all_off)]))
        end

        @testset "keys still down are released and damped" begin
            sp = note_spans([ev(0.0, :on, 60, 0.6), ev(0.1, :on, 64, 0.6), ev(1.0, :all_off)])
            for k in (60, 64)
                s = only(bykey(sp, k))
                @test s.up == 1.0
                @test s.damped == 1.0
                @test !s.restrike
            end
        end

        @testset "span already damped keeps its damping time" begin
            sp = note_spans([ev(0.0, :on, 60, 0.6), ev(0.2, :off, 60), ev(1.0, :all_off)])
            s = only(bykey(sp, 60))
            @test s.up == 0.2
            @test s.damped == 0.2
        end

        @testset "held by sustain pedal" begin
            sp = note_spans([ev(0.0, :sustain, -1, 1.0), ev(0.1, :on, 60, 0.6),
                             ev(0.5, :off, 60), ev(1.0, :all_off)])
            s = only(bykey(sp, 60))
            @test s.up == 0.5
            @test s.damped == 1.0
        end

        @testset "held by sostenuto" begin
            sp = note_spans([ev(0.0, :on, 60, 0.6), ev(0.1, :sostenuto, -1, 1.0),
                             ev(0.2, :off, 60), ev(1.0, :all_off)])
            s = only(bykey(sp, 60))
            @test s.up == 0.2
            @test s.damped == 1.0
        end

        @testset "keys >= undamped_from (never damped by release)" begin
            sp = note_spans([ev(0.0, :on, 95, 0.6), ev(0.5, :off, 95), ev(1.0, :all_off)])
            s = only(bykey(sp, 95))
            @test s.up == 0.5
            @test s.damped == 1.0

            sp = note_spans([ev(0.0, :on, 95, 0.6), ev(1.0, :all_off)])
            s = only(bykey(sp, 95))
            @test s.up == 1.0
            @test s.damped == 1.0

            sp = note_spans([ev(0.0, :on, 72, 0.6), ev(0.5, :off, 72), ev(1.0, :all_off)];
                            undamped_from = 70)
            s = only(bykey(sp, 72))
            @test s.up == 0.5
            @test s.damped == 1.0
        end

        @testset "state is reset: later notes behave normally" begin
            sp = note_spans([ev(0.0, :sustain, -1, 1.0),
                             ev(0.05, :on, 61, 0.6),
                             ev(0.1, :on, 60, 0.6),
                             ev(0.2, :sostenuto, -1, 1.0),
                             ev(1.0, :all_off),
                             ev(2.0, :on, 60, 0.6),
                             ev(2.2, :off, 60),
                             ev(2.3, :on, 62, 0.6),
                             ev(2.4, :off, 62)])
            first60 = first(sort(bykey(sp, 60); by = s -> s.on))
            last60 = last(sort(bykey(sp, 60); by = s -> s.on))
            @test first60.damped == 1.0
            @test last60.on == 2.0
            @test !last60.restrike
            @test last60.up == 2.2
            @test isapprox(last60.damped, 2.2; atol = 1e-9)
            s62 = only(bykey(sp, 62))
            @test !s62.restrike
            @test s62.up == 2.4
            @test isapprox(s62.damped, 2.4; atol = 1e-9)
            s61 = only(bykey(sp, 61))
            @test s61.up == 1.0
            @test s61.damped == 1.0
        end
    end

    @testset "context_costs" begin
        idx = collect(1:60)
        group = (idx .- 1) .÷ 20 .+ 1
        a = iseven.(idx)
        b = (idx .% 3) .== 0
        c = (idx .% 5) .== 0
        base = [0.5, -2.0, 7.0]
        err = base[group] .+ 1.5 .* Float64.(a) .+ 2.5 .* Float64.(b) .- 0.7 .* Float64.(c)
        getrow(res, name) = only(filter(r -> r.context == name, res))

        @testset "exact recovery, multi-group, overlapping predictors" begin
            res = context_costs(err, (a = a, b = b, c = c), group)
            @test [r.context for r in res] == [:a, :b, :c]
            @test getrow(res, :a).cost ≈ 1.5 atol = 1e-9
            @test getrow(res, :b).cost ≈ 2.5 atol = 1e-9
            @test getrow(res, :c).cost ≈ -0.7 atol = 1e-9
            @test getrow(res, :a).frames == count(a)
            @test getrow(res, :b).frames == count(b)
            @test getrow(res, :c).frames == count(c)
        end

        @testset "invariant to per-group offsets of err" begin
            err2 = err .+ [10.0, -5.0, 3.0][group]
            res = context_costs(err2, (a = a, b = b, c = c), group)
            @test getrow(res, :a).cost ≈ 1.5 atol = 1e-8
            @test getrow(res, :b).cost ≈ 2.5 atol = 1e-8
            @test getrow(res, :c).cost ≈ -0.7 atol = 1e-8
        end

        @testset "group labels can be any type" begin
            sgroup = [:x, :y, :z][group]
            res = context_costs(err, (a = a, b = b, c = c), sgroup)
            @test getrow(res, :b).cost ≈ 2.5 atol = 1e-9
        end

        @testset "single group = one intercept" begin
            e1 = 3.0 .+ 1.5 .* Float64.(a) .- 0.7 .* Float64.(c)
            res = context_costs(e1, (a = a, c = c), ones(Int, 60))
            @test getrow(res, :a).cost ≈ 1.5 atol = 1e-9
            @test getrow(res, :c).cost ≈ -0.7 atol = 1e-9
        end

        @testset "non-finite err frames are ignored" begin
            e = copy(err)
            e[[3, 17, 41]] .= NaN
            res = context_costs(e, (a = a, b = b, c = c), group)
            fin = isfinite.(e)
            @test getrow(res, :a).frames == count(a .& fin)
            @test getrow(res, :b).frames == count(b .& fin)
            @test getrow(res, :c).frames == count(c .& fin)
            @test getrow(res, :a).cost ≈ 1.5 atol = 1e-9
            @test getrow(res, :b).cost ≈ 2.5 atol = 1e-9
            @test getrow(res, :c).cost ≈ -0.7 atol = 1e-9
            @test all(isfinite, (getrow(res, n).cost for n in (:a, :b, :c)))
        end

        @testset "a group whose frames are all NaN contributes no intercept" begin
            e = copy(err)
            e[41:60] .= NaN
            res = context_costs(e, (a = a, b = b, c = c), group)
            @test getrow(res, :a).cost ≈ 1.5 atol = 1e-9
            @test getrow(res, :b).cost ≈ 2.5 atol = 1e-9
            @test getrow(res, :c).cost ≈ -0.7 atol = 1e-9
        end

        @testset "no finite frames: frames 0, cost NaN, no throw" begin
            res = context_costs(fill(NaN, 60), (a = a, b = b), group)
            @test length(res) == 2
            @test all(r.frames == 0 for r in res)
            @test all(isnan(r.cost) for r in res)

            res = context_costs(Float64[], (a = Bool[], b = Bool[]), Int[])
            @test length(res) == 2
            @test all(r.frames == 0 for r in res)
            @test all(isnan(r.cost) for r in res)
            @test [r.context for r in res] == [:a, :b]
        end

        @testset "column never true among finite frames" begin
            z = falses(60)
            res = context_costs(err, (a = a, z = z, b = b), group)
            @test getrow(res, :z).frames == 0
            @test isnan(getrow(res, :z).cost)
            @test getrow(res, :a).cost ≈ 1.5 atol = 1e-9
            @test getrow(res, :b).cost ≈ 2.5 atol = 1e-9

            e = copy(err)
            e[3] = NaN
            z2 = falses(60)
            z2[3] = true
            res = context_costs(e, (a = a, z = z2, b = b, c = c), group)
            @test getrow(res, :z).frames == 0
            @test isnan(getrow(res, :z).cost)
            @test getrow(res, :a).cost ≈ 1.5 atol = 1e-9
        end

        @testset "constant-true column is collinear with the intercepts" begin
            res = context_costs(err, (a = a, t = trues(60), b = b), group)
            @test getrow(res, :t).frames == 60
            @test isnan(getrow(res, :t).cost)
            @test getrow(res, :a).cost ≈ 1.5 atol = 1e-9
            @test getrow(res, :b).cost ≈ 2.5 atol = 1e-9

            res = context_costs(3.0 .+ 2.0 .* Float64.(a), (a = a, t = trues(60)), ones(Int, 60))
            @test isnan(getrow(res, :t).cost)
            @test getrow(res, :a).cost ≈ 2.0 atol = 1e-9
        end

        @testset "identical columns: both NaN, others exact" begin
            res = context_costs(err, (a = a, b = b, b2 = copy(b), c = c), group)
            @test isnan(getrow(res, :b).cost)
            @test isnan(getrow(res, :b2).cost)
            @test getrow(res, :b).frames == count(b)
            @test getrow(res, :b2).frames == count(b)
            @test getrow(res, :a).cost ≈ 1.5 atol = 1e-9
            @test getrow(res, :c).cost ≈ -0.7 atol = 1e-9
        end

        @testset "columns summing to 1 are collinear with the intercepts" begin
            res = context_costs(err, (a = a, na = .!a, c = c), group)
            @test isnan(getrow(res, :a).cost)
            @test isnan(getrow(res, :na).cost)
            @test getrow(res, :c).cost ≈ -0.7 atol = 1e-9
        end

        @testset "column equal to a group indicator is non-identifiable" begin
            g1 = group .== 1
            res = context_costs(err, (g1 = g1, a = a, b = b), group)
            @test isnan(getrow(res, :g1).cost)
            @test getrow(res, :a).cost ≈ 1.5 atol = 1e-9
            @test getrow(res, :b).cost ≈ 2.5 atol = 1e-9
        end

        @testset "linear combination of other columns" begin
            d1 = (idx .% 4) .== 0
            d2 = (idx .% 4) .== 1
            d3 = d1 .| d2
            e = (idx .% 3) .== 0
            err3 = base[group] .+ 1.0 .* Float64.(d1) .- 3.0 .* Float64.(d2) .+ 2.0 .* Float64.(e)
            res = context_costs(err3, (d1 = d1, d2 = d2, d3 = d3, e = e), group)
            @test isnan(getrow(res, :d1).cost)
            @test isnan(getrow(res, :d2).cost)
            @test isnan(getrow(res, :d3).cost)
            @test getrow(res, :e).cost ≈ 2.0 atol = 1e-9
            @test getrow(res, :d3).frames == count(d3)
        end
    end

    @testset "band_group_error" begin
        nb, nf = 4, 6
        rec = [10.0^(-b / 2) * (1 + 0.1j) for b in 1:nb, j in 1:nf]
        ren = [10.0^(-b / 2) * (1.3 + 0.15 * sin(j * b)) for b in 1:nb, j in 1:nf]
        rec[4, :] .= [1e-9 * j for j in 1:nf]
        ren[4, :] .= 1e-3

        nanapprox(x, y) = length(x) == length(y) &&
            all(((p, q),) -> (isnan(p) && isnan(q)) || isapprox(p, q; atol = 1e-9), zip(x, y))

        function gexp(rec, ren, offsets, bs, range_db)
            fl = maximum(v for v in rec if isfinite(v)) * 10^(-range_db / 10)
            n = size(rec, 2)
            e = fill(NaN, n)
            s = fill(NaN, n)
            for j in 1:n
                w = 0.0; se = 0.0; ss = 0.0
                for b in bs
                    (isfinite(offsets[b]) && isfinite(rec[b, j]) && isfinite(ren[b, j]) &&
                     rec[b, j] >= fl) || continue
                    d = 10 * log10(max(ren[b, j] * 10^(offsets[b] / 10), fl) / rec[b, j])
                    w += rec[b, j]; se += rec[b, j] * abs(d); ss += rec[b, j] * d
                end
                if w > 0
                    e[j] = se / w
                    s[j] = ss / w
                end
            end
            return e, s
        end

        @testset "structure" begin
            groups = (low = 1:2, high = 3:4)
            r = band_group_error(rec, ren, groups)
            @test keys(r.err) == keys(groups)
            @test keys(r.signed) == keys(groups)
            for k in keys(groups)
                @test r.err[k] isa Vector{Float64}
                @test r.signed[k] isa Vector{Float64}
                @test length(r.err[k]) == nf
                @test length(r.signed[k]) == nf
            end
            @test length(r.offsets) == nb
        end

        @testset "dimension mismatch" begin
            @test_throws DimensionMismatch band_group_error(rec, ren[:, 1:end-1], (all = 1:nb,))
            @test_throws DimensionMismatch band_group_error(rec, ren[1:end-1, :], (all = 1:nb,))
        end

        @testset "equivalence to band_error with one all-bands group" begin
            for range_db in (50, 20, 10)
                ref = band_error(rec, ren; range_db)
                r = band_group_error(rec, ren, (all = 1:nb,); range_db)
                @test nanapprox(r.err.all, ref.err)
                @test nanapprox(r.signed.all, ref.signed)
                @test nanapprox(collect(r.offsets), collect(ref.offsets))
            end
        end

        @testset "matches the specified weighted means" begin
            groups = (low = 1:2, high = 3:4, odd = [1, 3], one = 2:2, overlap = 2:3)
            for range_db in (50, 20)
                r = band_group_error(rec, ren, groups; range_db)
                ref = band_error(rec, ren; range_db)
                @test nanapprox(collect(r.offsets), collect(ref.offsets))
                for (name, bs) in pairs(groups)
                    e, s = gexp(rec, ren, r.offsets, bs, range_db)
                    @test nanapprox(r.err[name], e)
                    @test nanapprox(r.signed[name], s)
                end
            end
        end

        @testset "empty group and below-floor group are NaN" begin
            r = band_group_error(rec, ren, (none = Int[], low = 1:2, quiet = 4:4))
            @test all(isnan, r.err.none)
            @test all(isnan, r.signed.none)
            @test all(isnan, r.err.quiet)
            @test all(isnan, r.signed.quiet)
            @test any(isfinite, r.err.low)
            @test length(r.err.none) == nf
        end

        @testset "all-NaN rec" begin
            r = band_group_error(fill(NaN, nb, nf), ren, (all = 1:nb, low = 1:2))
            @test all(isnan, r.err.all)
            @test all(isnan, r.signed.all)
            @test all(isnan, r.err.low)
            @test length(r.err.all) == nf
        end

        @testset "non-finite cells are skipped" begin
            rec2 = copy(rec); ren2 = copy(ren)
            ren2[2, 3] = NaN
            rec2[1, 5] = NaN
            r = band_group_error(rec2, ren2, (low = 1:2, high = 3:4, one = 1:1, two = 2:2))
            for (name, bs) in pairs((low = 1:2, high = 3:4, one = 1:1, two = 2:2))
                e, s = gexp(rec2, ren2, r.offsets, bs, 50)
                @test nanapprox(r.err[name], e)
                @test nanapprox(r.signed[name], s)
            end
            @test isnan(r.err.two[3])
            @test isnan(r.err.one[5])
        end

        @testset "ren far below floor is clamped to the floor" begin
            ren2 = copy(ren)
            ren2[1, 2] = 1e-12
            r = band_group_error(rec, ren2, (one = 1:1, low = 1:2))
            for (name, bs) in pairs((one = 1:1, low = 1:2))
                e, s = gexp(rec, ren2, r.offsets, bs, 50)
                @test nanapprox(r.err[name], e)
                @test nanapprox(r.signed[name], s)
            end
        end

        @testset "|signed| <= err" begin
            r = band_group_error(rec, ren, (low = 1:2, all = 1:nb))
            for k in (:low, :all)
                m = isfinite.(r.err[k])
                @test all(abs.(r.signed[k][m]) .<= r.err[k][m] .+ 1e-12)
                @test all(r.err[k][m] .>= 0)
            end
        end
    end

    @testset "partial_band_envelopes" begin
        fs = 48000.0
        win = 4096
        hop = 1024
        nframes = 3
        start = win ÷ 2 + 1
        times = [0.1, 0.2, 0.3]
        N4sq = (win / 4)^2
        tone_energy = 1.5 * N4sq
        always = [Span(60, -1.0, Inf, Inf, false)]
        nanapprox(x, y; kw...) = size(x) == size(y) &&
            all(((p, q),) -> (isnan(p) && isnan(q)) || isapprox(p, q; kw...), zip(x, y))
        tone(m, n, w = win; amp = 1.0) = [amp * sin(2π * m * (i - 1) / w) for i in 1:n]
        mfreq(m, w = win) = m * fs / w

        function bins(c, pfs; w = win, halfwidth = 2 * fs / w, rel_tol = 0.005)
            f = [(k - 1) * fs / w for k in 1:(w ÷ 2 + 1)]
            sb = findall(v -> c * 2^(-1 / 6) <= v < c * 2^(1 / 6), f)
            isonp(v) = any(pf -> abs(v - pf) <= max(halfwidth, rel_tol * pf), pfs)
            on = filter(k -> isonp(f[k]), sb)
            off = setdiff(sb, on)
            return (; sb, on, off)
        end

        run_pbe(x, centres, spans, kf; kw...) =
            partial_band_envelopes(x, fs, start, nframes, centres, spans, times, kf; hop, win, kw...)

        x85 = tone(85, 8192)
        kf = Dict(60 => [mfreq(85)])
        centres = [500.0, 1000.0, 2000.0]

        @testset "tone at a sounding partial lands in `on`" begin
            bb = bins(1000.0, [mfreq(85)])
            @test !isempty(bb.on)
            @test length(bb.off) >= 3
            @test isempty(bins(500.0, [mfreq(85)]).on)
            @test isempty(bins(2000.0, [mfreq(85)]).on)

            r = run_pbe(x85, centres, always, kf)
            @test size(r.on) == (3, nframes)
            @test size(r.off) == (3, nframes)
            for j in 1:nframes
                @test isapprox(r.on[2, j], tone_energy; rtol = 1e-3)
                @test r.off[2, j] < 1e-8 * r.on[2, j]
                @test r.off[2, j] >= 0
                @test isnan(r.on[1, j])
                @test isnan(r.on[3, j])
                @test isfinite(r.off[1, j]) && r.off[1, j] < 1e-8 * tone_energy
                @test isfinite(r.off[3, j]) && r.off[3, j] < 1e-8 * tone_energy
            end
        end

        @testset "tone away from the sounding partial lands in `off`" begin
            bb = bins(1000.0, [mfreq(85)])
            x80 = tone(80, 8192)
            r = run_pbe(x80, centres, always, kf)
            expected = tone_energy * length(bb.sb) / length(bb.off)
            for j in 1:nframes
                @test isapprox(r.off[2, j], expected; rtol = 1e-3)
                @test isfinite(r.on[2, j])
                @test r.on[2, j] < 1e-8 * r.off[2, j]
            end
        end

        @testset "silent frames: on NaN, off is the full band energy" begin
            silent = [Span(60, 5.0, Inf, Inf, false)]
            r = run_pbe(x85, centres, silent, kf)
            @test all(isnan, r.on)
            for j in 1:nframes
                @test isapprox(r.off[2, j], tone_energy; rtol = 1e-3)
            end

            gone = [Span(60, -2.0, -1.0, -1.0, false)]
            r2 = run_pbe(x85, centres, gone, kf)
            @test all(isnan, r2.on)
            @test isapprox(r2.off[2, 1], tone_energy; rtol = 1e-3)
        end

        @testset "per-frame sounding selection" begin
            sp = [Span(60, -1.0, 0.12, 0.12, false)]
            r = run_pbe(x85, centres, sp, kf)
            @test isfinite(r.on[2, 1])
            @test isnan(r.on[2, 2])
            @test isnan(r.on[2, 3])
            @test isapprox(r.off[2, 2], tone_energy; rtol = 1e-3)
            @test r.off[2, 1] < 1e-8 * r.on[2, 1]
        end

        @testset "empty spans" begin
            cs = [100.0, 1000.0]
            @test length(bins(100.0, Float64[]).sb) < 3
            @test length(bins(1000.0, Float64[]).sb) >= 3
            r = run_pbe(x85, cs, Span[], kf)
            @test all(isnan, r.on)
            @test all(isnan, r.off[1, :])
            for j in 1:nframes
                @test isapprox(r.off[2, j], tone_energy; rtol = 1e-3)
            end
        end

        @testset "unknown key in spans is skipped without error" begin
            both = [Span(60, -1.0, Inf, Inf, false), Span(99, -1.0, Inf, Inf, false)]
            r_both = run_pbe(x85, centres, both, kf)
            r_known = run_pbe(x85, centres, always, kf)
            @test nanapprox(r_both.on, r_known.on; rtol = 1e-9)
            @test nanapprox(r_both.off, r_known.off; rtol = 1e-9)

            only_unknown = [Span(99, -1.0, Inf, Inf, false)]
            r_u = run_pbe(x85, centres, only_unknown, kf)
            r_e = run_pbe(x85, centres, Span[], kf)
            @test all(isnan, r_u.on)
            @test nanapprox(r_u.off, r_e.off; rtol = 1e-9)
        end

        @testset "multi-channel equals the sum of mono calls" begin
            x1 = tone(85, 8192)
            x2 = tone(80, 8192; amp = 0.5)
            X = hcat(x1, x2)
            for sp in (always, [Span(60, -1.0, 0.12, 0.12, false)], Span[])
                r = run_pbe(X, centres, sp, kf)
                r1 = run_pbe(x1, centres, sp, kf)
                r2 = run_pbe(x2, centres, sp, kf)
                @test size(r.on) == size(r1.on)
                @test all(isnan.(r.on) .== isnan.(r1.on))
                @test all(isnan.(r.off) .== isnan.(r1.off))
                m = .!isnan.(r.on)
                @test isapprox(r.on[m], (r1.on .+ r2.on)[m]; rtol = 1e-9, atol = 1e-9)
                m = .!isnan.(r.off)
                @test isapprox(r.off[m], (r1.off .+ r2.off)[m]; rtol = 1e-9, atol = 1e-9)
            end

            rv = run_pbe(x1, centres, always, kf)
            rm = run_pbe(reshape(x1, :, 1), centres, always, kf)
            @test nanapprox(rv.on, rm.on; rtol = 1e-12)
            @test nanapprox(rv.off, rm.off; rtol = 1e-12)
        end

        @testset "overcrowded band: off is NaN while on is finite" begin
            w = 1024
            h = 256
            st = w ÷ 2 + 1
            xs = tone(21, 3072, w)
            pfs = [1000.0]
            bb = bins(1000.0, pfs; w)
            @test length(bb.sb) == 4
            @test isempty(bb.off)
            r = partial_band_envelopes(xs, fs, st, 2, [1000.0], [Span(60, -1.0, Inf, Inf, false)],
                                       [0.1, 0.2], Dict(60 => pfs); hop = h, win = w)
            @test all(isnan, r.off)
            @test all(isfinite, r.on)
            @test all(r.on .> 0)
        end

        @testset "minbins / minshare thresholds" begin
            bb = bins(1000.0, [mfreq(85)])
            n_off, n_sb = length(bb.off), length(bb.sb)
            @test n_off >= 3
            @test n_off / n_sb < 0.9
            @test n_off / n_sb > 0.2

            r = run_pbe(x85, [1000.0], always, kf)
            @test all(isfinite, r.off)

            r = run_pbe(x85, [1000.0], always, kf; minshare = 0.9)
            @test all(isnan, r.off)
            @test all(isfinite, r.on)

            r = run_pbe(x85, [1000.0], always, kf; minshare = 0.5)
            @test all(isfinite, r.off)

            r = run_pbe(x85, [1000.0], always, kf; minbins = n_off)
            @test all(isfinite, r.off)

            r = run_pbe(x85, [1000.0], always, kf; minbins = n_off + 1)
            @test all(isnan, r.off)
            @test all(isfinite, r.on)
        end

        @testset "rel_tol widens the on-partial window at high frequency" begin
            pf = 8000.0
            m = 685
            @test 2 * fs / win < abs(mfreq(m) - pf) < 0.005 * pf
            xh = tone(m, 8192)
            kfh = Dict(60 => [pf])

            r = run_pbe(xh, [8000.0], always, kfh)
            @test all(isfinite, r.on)
            for j in 1:nframes
                @test isapprox(r.on[1, j], tone_energy; rtol = 1e-3)
                @test r.off[1, j] < 1e-8 * r.on[1, j]
            end

            r0 = run_pbe(xh, [8000.0], always, kfh; rel_tol = 0.0)
            for j in 1:nframes
                @test r0.off[1, j] > 4 * r0.on[1, j]
            end

            rw = run_pbe(xh, [8000.0], always, kfh; rel_tol = 0.0, halfwidth = 100.0)
            for j in 1:nframes
                @test isapprox(rw.on[1, j], tone_energy; rtol = 1e-3)
                @test rw.off[1, j] < 1e-8 * rw.on[1, j]
            end
        end

        @testset "samples outside 1:size(x,1) are zero" begin
            xshort = tone(85, 3000)
            r = run_pbe(xshort, centres, always, kf)
            @test size(r.on) == (3, nframes)
            @test size(r.off) == (3, nframes)

            pad = win ÷ 2
            xpad = vcat(zeros(pad), xshort, zeros(3 * win))
            rp = partial_band_envelopes(xpad, fs, start + pad, nframes, centres, always, times, kf;
                                        hop, win)
            @test nanapprox(r.on, rp.on; rtol = 1e-9, atol = 1e-6)
            @test nanapprox(r.off, rp.off; rtol = 1e-9, atol = 1e-6)
        end
    end

    @testset "select_excerpt" begin
        times = collect(0.0:0.5:20.0)
        ones_mask = trues(length(times))

        @testset "picks the best window; start/stop/score/frames" begin
            score = [(8.0 <= t <= 14.0) ? 1.0 : 0.0 for t in times]
            r = select_excerpt(times, score, ones_mask)
            @test r.start == 8.0
            @test r.stop == 14.0
            @test r.score ≈ 1.0
            @test r.frames == 13
            @test keys(r) == (:start, :stop, :score, :frames)
        end

        @testset "ties: earliest start wins" begin
            r = select_excerpt(times, fill(1.0, length(times)), ones_mask)
            @test r.start == first(times)
            @test r.stop == first(times) + 6.0
            @test r.score ≈ 1.0
            @test r.frames == 13
        end

        @testset "custom dur" begin
            score = [(8.0 <= t <= 10.0) ? 1.0 : 0.0 for t in times]
            r = select_excerpt(times, score, ones_mask; dur = 2.0, min_frames = 3)
            @test r.start == 8.0
            @test r.stop == 10.0
            @test r.frames == 5
            @test r.score ≈ 1.0
        end

        @testset "margin restricts candidate windows" begin
            score = -times
            r0 = select_excerpt(times, score, ones_mask)
            @test r0.start == 0.0
            r = select_excerpt(times, score, ones_mask; margin = 3.0)
            @test r.start == 3.0
            @test r.stop == 9.0
            @test r.frames == 13
            @test r.score ≈ -6.0

            late = select_excerpt(times, times, ones_mask; margin = 3.0)
            @test late.start == 11.0
            @test late.stop == 17.0

            exact = select_excerpt(times, score, ones_mask; margin = 7.0)
            @test exact.start == 7.0
            @test exact.stop == 13.0

            @test select_excerpt(times, score, ones_mask; margin = 7.5) === nothing
            @test select_excerpt(times, score, ones_mask; margin = 8.0) === nothing
        end

        @testset "mean (not sum) is maximised" begin
            t = [0.0, 0.5, 1.0, 1.5, 2.0, 10.0, 12.0]
            s = [1.0, 1.0, 1.0, 1.0, 1.0, 2.0, 2.0]
            r = select_excerpt(t, s, trues(7); dur = 2.0, min_frames = 1)
            @test r.start == 10.0
            @test r.stop == 12.0
            @test r.frames == 2
            @test r.score ≈ 2.0
        end

        @testset "mask and min_frames" begin
            mask = [8.0 <= t <= 10.0 for t in times]
            score = Float64.(times)
            @test select_excerpt(times, score, mask) === nothing
            r = select_excerpt(times, score, mask; min_frames = 5)
            @test r !== nothing
            @test r.frames == 5
            @test r.start == 4.0
            @test r.score ≈ 9.0
            @test select_excerpt(times, score, mask; min_frames = 6) === nothing

            r13 = select_excerpt(times, fill(1.0, length(times)), ones_mask; min_frames = 13)
            @test r13 !== nothing
            @test r13.frames == 13
            @test select_excerpt(times, fill(1.0, length(times)), ones_mask; min_frames = 14) === nothing
        end

        @testset "all-false mask" begin
            @test select_excerpt(times, fill(1.0, length(times)), falses(length(times))) === nothing
        end

        @testset "NaN scores are not counted and not averaged" begin
            score = [t <= 5.5 ? NaN : 1.0 for t in times]
            r = select_excerpt(times, score, ones_mask)
            @test r.start == 4.5
            @test r.frames == 10
            @test r.score ≈ 1.0
            @test isfinite(r.score)

            @test select_excerpt(times, fill(NaN, length(times)), ones_mask) === nothing
        end

        @testset "empty and too-short input" begin
            @test select_excerpt(Float64[], Float64[], Bool[]) === nothing
            t = collect(0.0:0.5:5.0)
            @test select_excerpt(t, ones(length(t)), trues(length(t))) === nothing
            t = collect(0.0:0.5:6.0)
            r = select_excerpt(t, ones(length(t)), trues(length(t)); min_frames = 13)
            @test r !== nothing
            @test r.start == 0.0
            @test r.stop == 6.0
            @test select_excerpt(t, ones(length(t)), trues(length(t)); margin = 0.5) === nothing
        end

        @testset "dimension mismatch" begin
            @test_throws DimensionMismatch select_excerpt(times, ones(length(times) - 1), ones_mask)
            @test_throws DimensionMismatch select_excerpt(times, ones(length(times)), trues(length(times) - 1))
            @test_throws DimensionMismatch select_excerpt(times[1:end-1], ones(length(times)), ones_mask)
        end
    end

    @testset "review regressions" begin
        @testset "C3: sustain_at / contexts resets pedal travel on :all_off" begin
            events = [
                PerfEvent(0.5, :sustain, -1, 1.0),
                PerfEvent(1.0, :all_off, -1, 0.0),
            ]
            ctx = contexts(Span[], events, [0.75, 1.0, 1.5]; win = 0.2)
            @test ctx.pedal_down == [true, false, false]
            @test ctx.pedal_up == [false, true, true]
            @test ctx.half_pedal == [false, false, false]
        end

        @testset "C4/G3: best_lag ignores isolated NaNs and breaks ties toward 0" begin
            a = fill(0.01, 50)
            a[20] = 1.0
            b = copy(a)
            b[15] = NaN
            @test best_lag(a, b; maxlag = 10) == 0
            @test best_lag(b, a; maxlag = 10) == 0
            @test best_lag(fill(1.0, 20), fill(1.0, 20); maxlag = 5) == 0
            @test best_lag(fill(NaN, 20), fill(NaN, 20); maxlag = 5) == 0
            @test best_lag([1.0], [1.0]; maxlag = 3) == 0
        end

        @testset "G1: single-key restrike counts 1 sounding key, not 2" begin
            events = [
                PerfEvent(0.5, :sustain, -1, 1.0),
                PerfEvent(1.0, :on, 60, 0.5),
                PerfEvent(1.5, :off, 60, 0.0),
                PerfEvent(2.0, :on, 60, 0.6),
                PerfEvent(2.5, :off, 60, 0.0),
                PerfEvent(3.0, :sustain, -1, 0.0),
            ]
            spans = note_spans(events)
            ctx = contexts(spans, events, [1.5, 2.0, 2.02, 2.5]; win = 0.1)
            @test ctx.sounding == [1, 1, 1, 1]
            @test ctx.overlap == falses(4)
            @test ctx.restrike[2] == true
        end

        @testset "C7: deep chained exact collinearity yields NaN for all involved columns" begin
            # 28 linked doublings: n(x_j) = 2^j, n(p_j) = n(q_j) = -2^(j-1), n(intercept) = n(h) = 0.
            # Smallest nonzero null-vector coordinate is ~2^-28 ≈ 2.4e-9 (below a naive 1e-8 cutoff).
            k = 28
            nrows = 3 * k + 4
            cols_dict = Pair{Symbol,BitVector}[]
            x = [falses(nrows) for _ in 0:k]
            p = [falses(nrows) for _ in 1:k]
            q = [falses(nrows) for _ in 1:k]
            for j in 1:k
                r = 3 * (j - 1)
                x[j][r + 1] = true; p[j][r + 1] = true
                x[j][r + 2] = true; q[j][r + 2] = true
                p[j][r + 3] = true; q[j][r + 3] = true; x[j + 1][r + 3] = true
            end
            # baseline rows (all zero) and honest column h
            h = falses(nrows)
            h[3 * k + 1] = true; h[3 * k + 2] = true
            # rows 3k+3, 3k+4 are all-false (pinning the intercept to n(intercept) = 0)
            for j in 0:k; push!(cols_dict, Symbol("x", j) => x[j + 1]); end
            for j in 1:k; push!(cols_dict, Symbol("p", j) => p[j]); end
            for j in 1:k; push!(cols_dict, Symbol("q", j) => q[j]); end
            push!(cols_dict, :h => h)
            nt = (; cols_dict...)
            y = 1.0 .+ 3.0 .* Float64.(h)
            res = context_costs(y, nt, ones(Int, nrows))
            getr(name) = only(filter(r -> r.context == name, res))
            @test isnan(getr(:x0).cost)
            @test isnan(getr(:p1).cost)
            @test isnan(getr(:q1).cost)
            @test isnan(getr(Symbol("x", k)).cost)
            @test getr(:h).cost ≈ 3.0 atol = 1e-9
        end
    end
end
