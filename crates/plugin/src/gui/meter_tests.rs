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
