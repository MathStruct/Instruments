//! Review probes for T-025 (defects only). Scratch tests; not part of the shipped suite.

use super::tests::EDIT_LIMITS;
use super::*;

const GAIN: ParamDesc = ParamDesc {
    id: 1,
    name: "Gain",
    key: "gain",
    short: "Gain",
    description: "Test setting for gain.",
    group: "",
    unit: "dB",
    labels: &[],
    min: -60.0,
    max: 6.0,
    default: 0.0,
    scale: Scale::Linear,
    class: Class::Smoothed,
    decimals: 1,
    automatable: true,
};

const SUSTAIN: ParamDesc = ParamDesc {
    id: 2,
    name: "Sustain",
    key: "sustain",
    short: "Sustain",
    description: "Test setting for sustain.",
    group: "",
    unit: "×",
    labels: &[],
    min: 0.25,
    max: 4.0,
    default: 1.0,
    scale: Scale::Log,
    class: Class::Recompute,
    decimals: 2,
    automatable: true,
};

const A4: ParamDesc = ParamDesc {
    id: 3,
    name: "A4",
    key: "a4",
    short: "A4",
    description: "Test setting for a4.",
    group: "",
    unit: "Hz",
    labels: &[],
    min: 415.0,
    max: 466.0,
    default: 440.0,
    scale: Scale::Linear,
    class: Class::Recompute,
    decimals: 2,
    automatable: true,
};

const TABLE: ParamTable = ParamTable::new(&[GAIN, SUSTAIN, A4]);
const LEGACY: &[&[u32]] = &[&[1], &[1, 2, 3]];

fn v3(records: &[(u32, f32)]) -> Vec<u8> {
    let mut bytes = vec![3, records.len() as u8, 0];
    for (id, value) in records {
        bytes.extend(id.to_le_bytes());
        bytes.extend(value.to_le_bytes());
    }
    bytes
}

#[test]
fn probe_v3_duplicate_ids_last_record_wins() {
    let store = ParamStore::new(TABLE);
    assert!(store.load_state(
        EDIT_LIMITS,
        &v3(&[(1, -10.0), (1, -20.0), (3, 450.0)]),
        LEGACY
    ));
    assert_eq!(store.cell(0).unwrap().value(), -20.0, "last record wins");
    assert_eq!(store.cell(2).unwrap().value(), 450.0);
    assert_eq!(
        store.cell(1).unwrap().value(),
        1.0,
        "missing id gets default"
    );
}

#[test]
fn probe_v3_count_zero_is_accepted_and_resets_to_defaults() {
    let store = ParamStore::new(TABLE);
    store.cell(0).unwrap().set_from_host(-30.0);
    assert!(store.load_state(EDIT_LIMITS, &[3, 0, 0], LEGACY));
    assert_eq!(store.cell(0).unwrap().value(), 0.0);
}

#[test]
fn probe_v3_unknown_and_zero_ids_are_skipped() {
    let store = ParamStore::new(TABLE);
    assert!(store.load_state(
        EDIT_LIMITS,
        &v3(&[(0, -5.0), (99, 123.0), (2, 3.0)]),
        LEGACY
    ));
    assert_eq!(store.cell(0).unwrap().value(), 0.0, "id 0 unknown: default");
    assert_eq!(store.cell(1).unwrap().value(), 3.0);
}

#[test]
fn probe_legacy_v1_and_v2_reject_wrong_lengths() {
    let store = ParamStore::new(TABLE);
    // v1 with 8 bytes of data (trailing bytes) must be refused, as v2 decode did.
    let mut v1_extra = vec![1];
    v1_extra.extend(8u8.to_le_bytes().iter().flat_map(|_| 0u8.to_le_bytes()));
    assert!(!store.load_state(EDIT_LIMITS, &v1_extra, LEGACY));
    // v2 with only 8 bytes.
    assert!(!store.load_state(EDIT_LIMITS, &[2, 0, 0, 0, 0, 0, 0, 0, 0], LEGACY));
    // v2 correct length loads.
    let mut v2 = vec![2];
    for value in [-12.5f32, 2.0, 450.0] {
        v2.extend(value.to_le_bytes());
    }
    assert!(store.load_state(EDIT_LIMITS, &v2, LEGACY));
    // v1 with no legacy table entry for the version is refused.
    assert!(!store.load_state(EDIT_LIMITS, &[2, 0, 0, 0, 0], &[]));
}

#[test]
fn probe_v3_truncated_and_overlong_are_refused() {
    let store = ParamStore::new(TABLE);
    let good = v3(&[(1, -10.0), (2, 2.0), (3, 450.0)]);
    assert!(store.load_state(EDIT_LIMITS, &good, LEGACY));
    assert!(
        !store.load_state(EDIT_LIMITS, &good[..good.len() - 1], LEGACY),
        "truncated"
    );
    let mut over = good.clone();
    over.extend([0u8; 8]);
    assert!(!store.load_state(EDIT_LIMITS, &over, LEGACY), "over-long");
    // One extra byte is enough to detect (the piano reads MAX+1 bytes).
    let mut over1 = good.clone();
    over1.push(0);
    assert!(
        !store.load_state(EDIT_LIMITS, &over1, LEGACY),
        "one extra byte"
    );
}

#[test]
fn probe_parse_edge_cases() {
    assert_eq!(SUSTAIN.parse("2.0×"), Some(2.0), "unit without space");
    assert_eq!(SUSTAIN.parse("×"), None, "unit alone");
    assert_eq!(SUSTAIN.parse("2.0 × ×"), None, "doubled unit");
    assert_eq!(GAIN.parse("0.5 dB extra"), None);
    assert_eq!(GAIN.parse("dB"), None);
    assert_eq!(A4.parse("440Hz"), Some(440.0));
    assert_eq!(GAIN.parse("1e1 dB"), Some(6.0), "exponent, clamped");
    assert_eq!(GAIN.parse("-0.0 dB"), Some(-0.0));
    assert_eq!(A4.parse("4e2 Hz"), Some(415.0), "400 Hz clamps to min");
    // A unit that is a suffix of another unit must not mis-strip across params.
    assert_eq!(GAIN.parse("1.0 Hz"), None, "wrong unit rejected");
}

#[test]
fn probe_format_round_trip_and_rounding() {
    let mut text = String::new();
    GAIN.format(-12.34, &mut text).unwrap();
    assert_eq!(text, "-12.3 dB");
    assert_eq!(GAIN.parse(&text), Some(-12.3));
    text.clear();
    SUSTAIN.format(1.0, &mut text).unwrap();
    assert_eq!(text, "1.00 ×");
}

#[test]
fn probe_gui_nan_and_audio_publish_nan_map_to_default() {
    let p = ParamCell::new(&GAIN);
    p.set_from_gui(f32::NAN);
    assert_eq!(p.value(), 0.0, "NaN GUI edit maps to default");
    let p2 = ParamCell::new(&GAIN);
    p2.publish_from_audio(f32::NAN, p2.host_epoch());
    assert_eq!(p2.value(), 0.0, "NaN audio write-back maps to default");
    let p3 = ParamCell::new(&GAIN);
    p3.set_from_host(f32::INFINITY);
    assert_eq!(p3.value(), 6.0, "+inf host write clamps to max");
}

#[test]
fn probe_load_during_begin_push_keeps_loaded_value_and_no_value_event() {
    let p = ParamCell::new(&GAIN);
    p.set_gesture(true);
    p.set_from_gui(-12.0);
    let mut events = Vec::new();
    let applied = p.emit_gui_change(&mut |event| {
        if matches!(event, GuiEvent::Begin) {
            p.load_value(-3.0);
        }
        events.push(event);
        true
    });
    // The Value event was already in flight when the load ran: T-043's review accepts that
    // the host may see it; the store-side invariant is what must hold.
    assert_eq!(
        applied,
        Some(-12.0),
        "the carried edit is still reported (accepted T-043)"
    );
    assert_eq!(p.applied_value(), -3.0, "the load wins in the applied word");
    assert_eq!(p.value(), -3.0);
    assert!(p.take_host_change().0);
    assert!(
        !p.needs_gui_flush() || events.contains(&GuiEvent::Value(-12.0)),
        "the pending edit was consumed"
    );
    assert_eq!(
        p.emit_gui_change(&mut |_| true),
        None,
        "nothing pending anymore"
    );
    p.set_gesture(false);
    assert_eq!(
        p.emit_gui_change(&mut |e| {
            events.push(e);
            true
        }),
        None
    );
    assert_eq!(
        events,
        [GuiEvent::Begin, GuiEvent::Value(-12.0), GuiEvent::End]
    );
    assert!(!p.needs_gui_flush());
    assert_eq!(p.applied_value(), -3.0, "still the loaded value at the end");
}

#[test]
fn probe_host_set_during_value_push_wins_in_applied_but_event_was_sent() {
    // Accepted by T-043's review for loads; check the plain host write too.
    let p = ParamCell::new(&GAIN);
    p.set_from_gui(-12.0);
    let mut events = Vec::new();
    let applied = p.emit_gui_change(&mut |event| {
        if matches!(event, GuiEvent::Value(_)) {
            p.set_from_host(-6.0);
        }
        events.push(event);
        true
    });
    assert_eq!(applied, Some(-12.0), "the carried edit is reported");
    assert_eq!(
        p.applied_value(),
        -6.0,
        "the newer host write wins in the store"
    );
    assert_eq!(p.value(), -6.0);
    assert!(
        p.take_host_change().0,
        "the host write still needs applying"
    );
    assert!(!p.needs_gui_flush(), "the pending edit was cleared");
}

#[test]
fn probe_store_load_clears_every_cells_pending_edit() {
    let store = ParamStore::new(TABLE);
    store.cell(0).unwrap().set_from_gui(-12.0);
    store.cell(1).unwrap().set_from_gui(2.0);
    assert!(store.load_state(EDIT_LIMITS, &v3(&[(1, -3.0), (2, 1.5), (3, 442.0)]), LEGACY));
    let mut events = Vec::new();
    store.emit_gui_changes(
        |_, e| {
            events.push(e);
            true
        },
        |_, _| {},
    );
    assert!(
        events.iter().all(|e| !matches!(e, GuiEvent::Value(_))),
        "no pending edit survives a load"
    );
    assert!(!store.needs_gui_flush());
}

#[test]
fn probe_save_includes_pending_gui_value_and_load_restores_it() {
    let store = ParamStore::new(TABLE);
    store.cell(0).unwrap().set_from_gui(-9.0);
    let bytes = store.save_state();
    let fresh = ParamStore::new(TABLE);
    assert!(fresh.load_state(EDIT_LIMITS, &bytes, LEGACY));
    assert_eq!(fresh.cell(0).unwrap().value(), -9.0);
    assert!(
        fresh.cell(0).unwrap().take_host_change().0,
        "loaded values carry the flag"
    );
}

#[test]
fn probe_threaded_load_vs_audio_publish_and_gui_edits() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    let cell = Arc::new(ParamCell::new(&GAIN));
    let stop = Arc::new(AtomicBool::new(false));

    // "Audio" thread: the process pattern — take flag, apply, publish automation with the
    // epoch taken with the flag.
    let audio = {
        let cell = Arc::clone(&cell);
        let stop = Arc::clone(&stop);
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let (changed, since) = cell.take_host_change();
                if changed {
                    let _ = cell.applied_value();
                }
                cell.publish_from_audio(-6.0, since);
                let v = cell.applied_value();
                assert!(
                    (GAIN.min..=GAIN.max).contains(&v),
                    "applied value out of range: {v}"
                );
            }
        })
    };
    // "GUI" thread: edits and gestures.
    let gui = {
        let cell = Arc::clone(&cell);
        let stop = Arc::clone(&stop);
        std::thread::spawn(move || {
            let mut i = 0u32;
            while !stop.load(Ordering::Relaxed) {
                i += 1;
                cell.set_from_gui(-12.0 + (i % 7) as f32);
                cell.set_gesture(i.is_multiple_of(2));
            }
        })
    };
    // "Main" thread: state loads and emits.
    let emitter = {
        let cell = Arc::clone(&cell);
        let stop = Arc::clone(&stop);
        std::thread::spawn(move || {
            let mut n = 0u32;
            while !stop.load(Ordering::Relaxed) {
                n += 1;
                cell.load_value(-3.0 - (n % 5) as f32);
                let mut sink = Vec::new();
                let _ = cell.emit_gui_change(&mut |e| {
                    sink.push(e);
                    true
                });
                let v = cell.value();
                assert!(
                    (GAIN.min..=GAIN.max).contains(&v),
                    "value out of range: {v}"
                );
            }
        })
    };
    std::thread::sleep(std::time::Duration::from_millis(300));
    stop.store(true, Ordering::Relaxed);
    audio.join().unwrap();
    gui.join().unwrap();
    emitter.join().unwrap();

    // After everything stopped, a publish with a stale epoch must not move the applied value.
    cell.load_value(-9.0);
    let since = cell.host_epoch().wrapping_sub(1);
    cell.publish_from_audio(-60.0, since);
    assert_eq!(
        cell.applied_value(),
        -9.0,
        "a stale-epoch publish never overwrites a load"
    );
}
