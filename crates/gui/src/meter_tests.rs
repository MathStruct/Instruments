use super::*;

#[test]
fn peak_holds_then_falls_at_twenty_db_per_second() {
    let mut meter = Meter::default();
    let start = Instant::now();
    meter.update(1.0, start);
    meter.update(0.0, start + Duration::from_secs_f32(1.25));
    assert_eq!(meter.held_db, 0.0);
    assert_eq!(meter.level_db, -60.0);
    meter.update(0.0, start + Duration::from_secs_f32(1.75));
    assert_eq!(meter.held_db, -5.0);
    meter.update(0.0, start + Duration::from_secs_f32(2.25));
    assert_eq!(meter.held_db, -15.0);
    meter.update(0.0, start + Duration::from_secs(8));
    assert_eq!(meter.held_db, -60.0);
}

#[test]
fn new_peak_restarts_hold_and_clip_latches_until_reset() {
    let mut meter = Meter::default();
    let start = Instant::now();
    let at = |seconds| start + Duration::from_secs_f32(seconds);
    meter.update(1.0, at(0.0));
    assert!(!meter.clipped);
    meter.update(1.5, at(1.0));
    assert!(meter.clipped);
    let peak = meter.held_db;
    meter.update(0.0, at(2.49));
    assert_eq!(meter.held_db, peak);
    meter.update(0.0, at(3.0));
    assert!(meter.clipped);
    assert!((meter.held_db - (peak - 10.0)).abs() < 1e-5);
    meter.reset_clip();
    assert!(!meter.clipped);
    meter.update(f32::INFINITY, at(3.25));
    assert_eq!(meter.level_db, 6.0);
    assert!(meter.clipped);
}

#[test]
fn meter_stays_active_for_a_held_peak_and_can_idle_while_clipped() {
    let mut meter = Meter::default();
    let now = Instant::now();
    assert!(!meter.is_active());
    meter.update(1.1, now);
    assert!(meter.is_active());
    meter.update(0.0, now + Duration::from_millis(500));
    assert!(meter.is_active());
    meter.update(0.0, now + Duration::from_secs(8));
    assert!(!meter.is_active());
    assert!(meter.clipped);
}

#[test]
fn block_peaks_are_independent_and_accumulate_until_read() {
    let view = OutputPeaks::default();
    view.publish_peaks(&[-0.75, 0.25], Some(&[0.125]));
    view.publish_peaks(&[0.5], Some(&[-1.5]));
    assert_eq!(view.take_peaks(), [0.75, 1.5]);
    assert_eq!(view.take_peaks(), [0.0, 0.0]);
    view.publish_peaks(&[-0.25], None);
    assert_eq!(view.take_peaks(), [0.25, 0.0]);
}

#[test]
fn peak_is_taken_by_this_frame_or_the_next_when_publication_races() {
    use std::sync::Barrier;

    let view = OutputPeaks::default();
    let barrier = Barrier::new(2);
    let received = std::thread::scope(|scope| {
        scope.spawn(|| {
            for _ in 0..128 {
                barrier.wait();
                view.publish_peaks(&[-1.5], Some(&[0.75]));
                barrier.wait();
            }
        });
        std::array::from_fn::<_, 128, _>(|_| {
            barrier.wait();
            let first = view.take_peaks();
            barrier.wait();
            let second = view.take_peaks();
            [first[0] + second[0], first[1] + second[1]]
        })
    });
    assert_eq!(received, [[1.5, 0.75]; 128]);
}
