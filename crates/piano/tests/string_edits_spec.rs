//! Spec-driven tests of the per-string edits (T-068): the six fields of the inspector's String
//! scope, their composition with the instrument and note values, the physical coefficient
//! build they enter, and live swaps while chords sound.
//!
//! Written from the specification and the agreed public API only, before the implementation
//! exists: this file has not been compiled or executed. Choices the specification leaves open
//! (the polarisation the inferred inharmonicity is read from, the worker's latency bound) are
//! made here with the tolerances noted at their assertions.

use std::f64::consts::PI;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::thread::sleep;
use std::time::{Duration, Instant};

use assert_no_alloc::assert_no_alloc;
use instruments_dsp::{Event, Processor};
use instruments_piano::PianoEngine;
use instruments_piano::dsp::physical::{PhysicalCoeffSet, PhysicalMode, PhysicalModelData};
use instruments_piano::dsp::{
    KeyTargets, MAX_STRINGS, NoteEdits, NoteField, Settings, SettingsRequests, StringEdits,
    StringField,
};
use instruments_piano::model_file::{FIRST_MIDI, KEYS, PianoModelV8};
use instruments_tuning::mts::NOTES;

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

const RATE: f64 = 48_000.0;

type Stereo = [Vec<f32>; 2];

// -----------------------------------------------------------------------------------------
// The six string fields
// -----------------------------------------------------------------------------------------

#[test]
fn string_fields_match_the_public_contract() {
    assert_eq!(MAX_STRINGS, 3);
    assert_eq!(StringField::COUNT, 6);
    assert_eq!(
        StringField::ALL,
        [
            StringField::Detune,
            StringField::Sustain,
            StringField::Release,
            StringField::Inharmonicity,
            StringField::BridgeCoupling,
            StringField::PolarisationCoupling,
        ]
    );
    for (index, field) in StringField::ALL.into_iter().enumerate() {
        assert_eq!(field as usize, index, "{field:?} moved");
        assert_eq!(field.neutral(), if index == 0 { 0.0 } else { 1.0 });
        assert_eq!(field.is_factor(), index != 0, "{field:?}");
    }
    // composition: cents add, the five factors multiply
    assert_eq!(StringField::Detune.compose(-5.0, 3.0), -2.0);
    for field in StringField::ALL {
        assert_eq!(field.compose(0.75, field.neutral()), 0.75, "{field:?}");
        assert_eq!(
            field.compose(0.75, if field.is_factor() { 2.0 } else { 0.25 }),
            if field.is_factor() { 1.5 } else { 1.0 },
            "{field:?}"
        );
    }
    // the note fields three of them compose with
    assert_eq!(
        StringField::Detune.note_counterpart(),
        Some(NoteField::Tune)
    );
    assert_eq!(
        StringField::Sustain.note_counterpart(),
        Some(NoteField::Sustain)
    );
    assert_eq!(
        StringField::Release.note_counterpart(),
        Some(NoteField::Release)
    );
    assert_eq!(StringField::Inharmonicity.note_counterpart(), None);
    assert_eq!(StringField::BridgeCoupling.note_counterpart(), None);
    assert_eq!(StringField::PolarisationCoupling.note_counterpart(), None);
}

#[test]
fn string_edits_set_get_clear_count_and_iterate() {
    let mut edits = StringEdits::default();
    assert!(edits.is_empty());
    assert_eq!(edits.value(60, 1, StringField::Detune), 0.0);
    assert_eq!(edits.value(60, 1, StringField::Sustain), 1.0);
    assert_eq!(edits.value(20, 0, StringField::Sustain), 1.0, "outside");
    assert_eq!(edits.get(60, 1, StringField::Detune), None);

    assert!(edits.set(60, 1, StringField::Detune, 12.0));
    assert!(edits.set(60, 1, StringField::Sustain, 1.0)); // neutral, still an override
    assert!(edits.set(21, 0, StringField::Inharmonicity, 2.0));
    assert!(edits.set(60, 2, StringField::Release, 0.5));
    assert!(!edits.set(20, 0, StringField::Detune, 1.0), "below A0");
    assert!(!edits.set(109, 0, StringField::Detune, 1.0), "above C8");
    assert!(!edits.set(60, 3, StringField::Detune, 1.0), "string 3");
    assert!(!edits.set(60, 0, StringField::Detune, f32::NAN), "NaN");
    assert!(!edits.set(60, 0, StringField::Detune, f32::INFINITY), "Inf");

    assert_eq!(edits.get(60, 1, StringField::Detune), Some(12.0));
    assert_eq!(edits.get(60, 1, StringField::Sustain), Some(1.0));
    assert_eq!(edits.get(60, 1, StringField::Release), None);
    assert_eq!(edits.get(61, 1, StringField::Detune), None);
    assert_eq!(edits.value(60, 1, StringField::Detune), 12.0);
    assert_eq!(edits.value(60, 1, StringField::Release), 1.0, "unset");
    assert_eq!(edits.key_value(39, 1, StringField::Detune), 12.0);
    assert_eq!(edits.key_value(0, 0, StringField::Inharmonicity), 2.0);
    assert_eq!(edits.count(60, 1), 2);
    assert_eq!(edits.count(60, 2), 1);
    assert_eq!(edits.count(61, 0), 0);
    assert_eq!(edits.count_note(60), 3);
    assert_eq!(edits.count_note(61), 0);
    assert_eq!(
        edits.iter().collect::<Vec<_>>(),
        [
            (21, 0, StringField::Inharmonicity, 2.0),
            (60, 1, StringField::Detune, 12.0),
            (60, 1, StringField::Sustain, 1.0),
            (60, 2, StringField::Release, 0.5),
        ]
    );

    edits.clear(60, 1, StringField::Detune);
    assert_eq!(edits.get(60, 1, StringField::Detune), None);
    assert_eq!(edits.value(60, 1, StringField::Detune), 0.0);
    assert_eq!(edits.count(60, 1), 1);
    edits.clear_string(60, 2);
    assert_eq!(edits.count(60, 2), 0);
    edits.clear_note(60);
    edits.clear_note(21);
    assert!(edits.is_empty());
    assert_eq!(edits, StringEdits::default());

    // the same overrides in another insertion order are the same edits
    let mut a = StringEdits::default();
    assert!(a.set(60, 0, StringField::Detune, 5.0));
    assert!(a.set(61, 2, StringField::Sustain, 2.0));
    let mut b = StringEdits::default();
    assert!(b.set(61, 2, StringField::Sustain, 2.0));
    assert!(b.set(60, 0, StringField::Detune, 5.0));
    assert_eq!(a, b);
    assert!(a.set(60, 0, StringField::Detune, 6.0));
    assert_ne!(a, b);
}

#[test]
fn settings_requests_carry_string_edits() {
    let requests = SettingsRequests::default();
    assert_eq!(requests.string_edits(), StringEdits::default());
    let mut edits = StringEdits::default();
    assert!(edits.set(60, 1, StringField::Detune, 33.0));
    requests.set_string_edits(&edits);
    assert_eq!(requests.string_edits(), edits);
    // publishing the same edits again changes nothing
    requests.set_string_edits(&edits);
    assert_eq!(requests.string_edits(), edits);
    let mut other = edits.clone();
    assert!(other.set(60, 1, StringField::Detune, 0.0)); // a neutral override
    requests.set_string_edits(&other);
    assert_eq!(requests.string_edits(), other);
    assert_ne!(requests.string_edits(), edits);
}

// -----------------------------------------------------------------------------------------
// The coefficient build
// -----------------------------------------------------------------------------------------

fn repo_dir(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn model() -> &'static PhysicalModelData {
    static M: OnceLock<PhysicalModelData> = OnceLock::new();
    M.get_or_init(|| {
        let m = PianoModelV8::load(&repo_dir("models/piano/salamander-c5-physical/2026-12-10"))
            .expect("committed physical model loads");
        PhysicalModelData::new(&m).expect("engine layout")
    })
}

/// The same model without the fitted inharmonicity curve, so `B` has to be inferred.
fn model_without_fitted_b() -> PhysicalModelData {
    let mut m = model().clone();
    m.log10_b = None;
    m
}

/// The build under test; the targets, note edits and string edits are what the tests vary.
fn build(
    model: &PhysicalModelData,
    fs: f64,
    settings: &Settings,
    targets: Option<&KeyTargets>,
    edits: Option<&NoteEdits>,
    strings: Option<&StringEdits>,
) -> PhysicalCoeffSet {
    PhysicalCoeffSet::build(model, fs, settings, targets, edits, strings)
}

/// The model's modes of key `k` that the layout keeps, each with its bank index, in the
/// order the build fills them in.
fn bank_modes<'a>(
    model: &'a PhysicalModelData,
    set: &PhysicalCoeffSet,
    k: usize,
    fs: f64,
) -> impl Iterator<Item = (&'a PhysicalMode, usize)> {
    let mut i = set.spans[k].start;
    model.keys[k].modes.iter().filter_map(move |mode| {
        let kept = mode.freq_hz < 0.49 * fs;
        let mode_at = kept.then_some((mode, i));
        i += usize::from(kept);
        mode_at
    })
}

/// The tuned frequency a `theta` encodes.
fn freq_of(theta: f64, fs: f64) -> f64 {
    theta.atan() * fs / PI
}

/// The inharmonicity factor of partial `n` when the coefficient `B` is stretched by `s_b`.
fn inharmonicity_ratio(b: f64, s_b: f64, n: f64) -> f64 {
    ((1.0 + b * s_b * n * n) / (1.0 + b * n * n) * (1.0 + b) / (1.0 + b * s_b)).sqrt()
}

/// A whole key's bank slice is the same in both sets.
fn assert_untouched(plain: &PhysicalCoeffSet, edited: &PhysicalCoeffSet, k: usize, what: &str) {
    let span = plain.spans[k].clone();
    assert_eq!(
        &edited.theta[span.clone()],
        &plain.theta[span.clone()],
        "{what}: key {k} theta"
    );
    assert_eq!(
        &edited.sigma_int[span.clone()],
        &plain.sigma_int[span.clone()],
        "{what}: key {k} sigma_int"
    );
    assert_eq!(
        &edited.sigma_damped[span.clone()],
        &plain.sigma_damped[span.clone()],
        "{what}: key {k} sigma_damped"
    );
    assert_eq!(
        &edited.gamma[span.clone()],
        &plain.gamma[span.clone()],
        "{what}: key {k} gamma"
    );
    assert_eq!(
        &edited.a_free[span.clone()],
        &plain.a_free[span.clone()],
        "{what}: key {k} a_free"
    );
    assert_eq!(
        &edited.muted[span.clone()],
        &plain.muted[span],
        "{what}: key {k} muted"
    );
}

/// Two whole coefficient sets are bit-identical.
fn assert_identical(a: &PhysicalCoeffSet, b: &PhysicalCoeffSet, what: &str) {
    let checks = [
        ("spans", a.spans == b.spans),
        ("n_modes", a.n_modes == b.n_modes),
        ("total", a.total == b.total),
        ("a_free", a.a_free == b.a_free),
        ("b_free", a.b_free == b.b_free),
        ("c_free", a.c_free == b.c_free),
        ("c_gamma_free", a.c_gamma_free == b.c_gamma_free),
        ("a_damped", a.a_damped == b.a_damped),
        ("b_damped", a.b_damped == b.b_damped),
        ("c_damped", a.c_damped == b.c_damped),
        ("c_gamma_damped", a.c_gamma_damped == b.c_gamma_damped),
        ("two_theta", a.two_theta == b.two_theta),
        ("gamma", a.gamma == b.gamma),
        ("theta", a.theta == b.theta),
        ("sigma_int", a.sigma_int == b.sigma_int),
        ("sigma_damped", a.sigma_damped == b.sigma_damped),
        ("base_g", a.base_g == b.base_g),
        ("string_idx", a.string_idx == b.string_idx),
        ("muted", a.muted == b.muted),
        ("gs_free", a.gs_free == b.gs_free),
        ("gs_damped", a.gs_damped == b.gs_damped),
        ("n_strings", a.n_strings == b.n_strings),
        ("has_damper", a.has_damper == b.has_damper),
        ("felt_k", a.felt_k == b.felt_k),
        ("level_db", a.level_db == b.level_db),
        ("level_scale", a.level_scale == b.level_scale),
        ("board.y", a.board.y == b.board.y),
        (
            "board.direct_gain",
            a.board.direct_gain == b.board.direct_gain,
        ),
        ("board.nc", a.board.nc == b.board.nc),
        ("board.theta", a.board.theta == b.board.theta),
        ("board.a", a.board.a == b.board.a),
        ("board.b", a.board.b == b.board.b),
        ("board.drive", a.board.drive == b.board.drive),
        ("board.feedback", a.board.feedback == b.board.feedback),
        ("board.re1", a.board.re1 == b.board.re1),
        ("board.im1", a.board.im1 == b.board.im1),
        ("board.re2", a.board.re2 == b.board.re2),
        ("board.im2", a.board.im2 == b.board.im2),
        ("board.ff.len", a.board.ff.len == b.board.ff.len),
        ("board.ff.a", a.board.ff.a == b.board.ff.a),
        ("board.ff.b", a.board.ff.b == b.board.ff.b),
        ("board.ff.theta", a.board.ff.theta == b.board.ff.theta),
        ("board.ff.drive", a.board.ff.drive == b.board.ff.drive),
        ("board.ff.re1", a.board.ff.re1 == b.board.ff.re1),
        ("board.ff.im1", a.board.ff.im1 == b.board.ff.im1),
        ("board.ff.re2", a.board.ff.re2 == b.board.ff.re2),
        ("board.ff.im2", a.board.ff.im2 == b.board.ff.im2),
    ];
    for (field, same) in checks {
        assert!(same, "{what}: {field} differs");
    }
}

#[test]
fn neutral_string_edits_build_what_no_edits_build() {
    let settings = Settings::default();
    let plain = build(model(), RATE, &settings, None, None, None);
    let empty = build(
        model(),
        RATE,
        &settings,
        None,
        None,
        Some(&StringEdits::default()),
    );
    assert_identical(&plain, &empty, "empty string edits");

    // every field of every string of every key, explicitly set to its neutral value
    let mut neutral = StringEdits::default();
    for midi in FIRST_MIDI..=108 {
        for string in 0..MAX_STRINGS {
            for field in StringField::ALL {
                assert!(neutral.set(midi, string as u8, field, field.neutral()));
            }
        }
    }
    assert!(!neutral.is_empty());
    let explicit = build(model(), RATE, &settings, None, None, Some(&neutral));
    assert_identical(&plain, &explicit, "neutral overrides");
}

#[test]
fn string_detune_moves_every_mode_of_only_its_string() {
    const FS: f64 = 48_000.0;
    let key = 39; // C4 = MIDI 60, three strings
    let cents = 50.0f32;
    let settings = Settings::default();
    let plain = build(model(), FS, &settings, None, None, None);

    let mut edits = StringEdits::default();
    assert!(edits.set(60, 1, StringField::Detune, cents));
    let edited = build(model(), FS, &settings, None, None, Some(&edits));

    assert_eq!(plain.spans, edited.spans);
    assert_eq!(plain.total, edited.total);
    let mut moved = 0;
    for (mode, i) in bank_modes(model(), &plain, key, FS) {
        assert!(
            !plain.muted[i] || edited.muted[i],
            "the edit unmuted a mode"
        );
        if mode.string_idx != 1 {
            assert_eq!(edited.theta[i], plain.theta[i], "another string moved");
            assert_eq!(edited.sigma_int[i], plain.sigma_int[i]);
            assert_eq!(edited.gamma[i], plain.gamma[i]);
            continue;
        }
        if edited.muted[i] {
            // tuned to or beyond 0.49 fs: muted in place, zeroed coefficients
            assert_eq!(edited.a_free[i], 0.0);
            assert_eq!(edited.gamma[i], 0.0);
            continue;
        }
        moved += 1;
        let moved_cents =
            1200.0 * (freq_of(edited.theta[i], FS) / freq_of(plain.theta[i], FS)).log2();
        assert!(
            (moved_cents - f64::from(cents)).abs() < 1e-9,
            "partial {} of string 1 moved by {moved_cents} cents",
            mode.partial
        );
        // only the frequency changes; gamma keeps raw bridge_gamma with the new theta prewarp
        assert_eq!(edited.sigma_int[i], plain.sigma_int[i]);
        let want_gamma = (mode.bridge_gamma * (1.0 + edited.theta[i].powi(2)).sqrt()) as f32;
        assert_eq!(edited.gamma[i], want_gamma);
    }
    assert!(moved > 0, "C4 has no modes on its second string");
    for k in 0..KEYS {
        if k != key {
            assert_untouched(&plain, &edited, k, "another key");
        }
    }

    // The same ratio on top of the instrument tuning, an external target and a note tune.
    let mut notes = NoteEdits::default();
    assert!(notes.set(60, NoteField::Tune, 25.0));
    let mut frequencies = [0.0f64; NOTES];
    for (note, hz) in frequencies.iter_mut().enumerate() {
        *hz = 445.0 * ((note as f64 - 69.0) / 12.0).exp2();
    }
    let targets = KeyTargets::from_notes(&frequencies);
    let base = build(model(), FS, &settings, Some(&targets), Some(&notes), None);
    let on_top = build(
        model(),
        FS,
        &settings,
        Some(&targets),
        Some(&notes),
        Some(&edits),
    );
    for (mode, i) in bank_modes(model(), &base, key, FS) {
        if mode.string_idx != 1 || on_top.muted[i] {
            continue;
        }
        let moved_cents =
            1200.0 * (freq_of(on_top.theta[i], FS) / freq_of(base.theta[i], FS)).log2();
        assert!(
            (moved_cents - f64::from(cents)).abs() < 1e-9,
            "on top of the tuning: partial {} moved by {moved_cents} cents",
            mode.partial
        );
    }
}

#[test]
fn string_sustain_and_release_scale_only_their_string() {
    const FS: f64 = 48_000.0;
    let key = 39; // C4 = MIDI 60
    let settings = Settings {
        sustain: 2.0,
        release: 2.0,
        ..Settings::default()
    };
    let mut notes = NoteEdits::default();
    assert!(notes.set(60, NoteField::Sustain, 2.0));
    assert!(notes.set(60, NoteField::Release, 2.0));
    let plain = build(model(), FS, &settings, None, Some(&notes), None);

    let mut strings = StringEdits::default();
    assert!(strings.set(60, 1, StringField::Sustain, 2.0));
    assert!(strings.set(60, 1, StringField::Release, 2.0));
    let edited = build(model(), FS, &settings, None, Some(&notes), Some(&strings));

    for (mode, i) in bank_modes(model(), &plain, key, FS) {
        // only the decay rates change, never the frequency or the bridge gain
        assert_eq!(edited.theta[i], plain.theta[i]);
        assert_eq!(edited.gamma[i], plain.gamma[i]);
        // the whole key keeps instrument x note; the second string adds its own factor
        let string_factor = if mode.string_idx == 1 { 8.0 } else { 4.0 };
        let want_int = mode.sigma_int / string_factor;
        let want_damped = mode.sigma_damped / string_factor;
        assert!(
            (edited.sigma_int[i] - want_int).abs() <= 1e-12 * want_int,
            "partial {} of string {}: sigma_int {} instead of {want_int}",
            mode.partial,
            mode.string_idx,
            edited.sigma_int[i]
        );
        assert!(
            (edited.sigma_damped[i] - want_damped).abs() <= 1e-12 * want_damped,
            "partial {} of string {}: sigma_damped {} instead of {want_damped}",
            mode.partial,
            mode.string_idx,
            edited.sigma_damped[i]
        );
    }
    for k in 0..KEYS {
        if k != key {
            assert_untouched(&plain, &edited, k, "another key");
        }
    }
}

#[test]
fn string_release_clamps_at_the_free_rate() {
    const FS: f64 = 48_000.0;
    let key = 39; // C4 = MIDI 60
    let settings = Settings {
        release: 4.0,
        ..Settings::default()
    };
    let mut notes = NoteEdits::default();
    assert!(notes.set(60, NoteField::Release, 4.0));
    let mut strings = StringEdits::default();
    assert!(strings.set(60, 1, StringField::Release, 4.0));
    let edited = build(model(), FS, &settings, None, Some(&notes), Some(&strings));

    let mut clamped = 0;
    for (mode, i) in bank_modes(model(), &edited, key, FS) {
        // sustain is neutral, so sigma_int keeps the raw value
        let want_int = mode.sigma_int;
        assert!(
            (edited.sigma_int[i] - want_int).abs() <= 1e-12 * want_int,
            "sigma_int {} instead of {want_int}",
            edited.sigma_int[i]
        );
        // release: 4 x 4 x 4 = 64, clamped at sigma_int
        let want_damped = (mode.sigma_damped / 64.0).max(want_int);
        assert!(
            (edited.sigma_damped[i] - want_damped).abs() <= 1e-12 * want_damped,
            "partial {} of string {}: sigma_damped {} instead of {want_damped}",
            mode.partial,
            mode.string_idx,
            edited.sigma_damped[i]
        );
        if mode.string_idx == 1 && mode.sigma_damped / 64.0 < want_int {
            clamped += 1;
        }
    }
    assert!(
        clamped > 0,
        "no mode of C4's second string reaches the clamp"
    );
}

#[test]
fn string_inharmonicity_moves_only_partials_above_the_first() {
    const FS: f64 = 48_000.0;
    let key = 27; // C3 = MIDI 48, three strings
    let mut edits = StringEdits::default();
    assert!(edits.set(48, 0, StringField::Inharmonicity, 2.0));

    // the fitted curve: B of the key
    let settings = Settings::default();
    let plain = build(model(), FS, &settings, None, None, None);
    let edited = build(model(), FS, &settings, None, None, Some(&edits));
    let b = model()
        .log10_b
        .expect("the committed model fits log10_B")
        .map(|log10_b| 10f64.powf(log10_b));

    for (mode, i) in bank_modes(model(), &plain, key, FS) {
        assert!(!plain.muted[i] && !edited.muted[i], "no mode of C3 mutes");
        if mode.string_idx != 0 {
            assert_eq!(edited.theta[i], plain.theta[i], "another string moved");
            continue;
        }
        let moved = if mode.partial == 1 {
            1.0
        } else {
            inharmonicity_ratio(b[key], 2.0, f64::from(mode.partial))
        };
        let ratio = freq_of(edited.theta[i], FS) / freq_of(plain.theta[i], FS);
        assert!(
            (ratio - moved).abs() <= 1e-9 * moved,
            "partial {} moved by {ratio} instead of {moved}",
            mode.partial
        );
    }
    for k in 0..KEYS {
        if k != key {
            assert_untouched(&plain, &edited, k, "another key");
        }
    }

    // without the fitted curve, B is inferred from f2 / (2 f1) of that string
    let inferred = model_without_fitted_b();
    let plain_wo = build(&inferred, FS, &settings, None, None, None);
    let edited_wo = build(&inferred, FS, &settings, None, None, Some(&edits));
    let partial = |string: u8, pol: u8, n: u16| {
        inferred.keys[key]
            .modes
            .iter()
            .find(|m| m.string_idx == string && m.pol_idx == pol && m.partial == n)
            .map(|m| m.freq_hz)
    };
    let f1 = partial(0, 0, 1).expect("partial 1");
    let f2 = partial(0, 0, 2).expect("partial 2");
    let r2 = (f2 / (2.0 * f1)).powi(2);
    assert!(1.0 < r2 && r2 < 4.0, "C3's first string has no B to infer");
    let b_inferred = ((r2 - 1.0) / (4.0 - r2)).max(0.0);
    assert!(b_inferred > 0.0, "the inferred B is zero");

    for (mode, i) in bank_modes(&inferred, &plain_wo, key, FS) {
        if mode.string_idx != 0 || mode.partial == 1 {
            assert_eq!(edited_wo.theta[i], plain_wo.theta[i]);
            continue;
        }
        let want = inharmonicity_ratio(b_inferred, 2.0, f64::from(mode.partial));
        let ratio = freq_of(edited_wo.theta[i], FS) / freq_of(plain_wo.theta[i], FS);
        // The polarisation the inference reads is not fixed by the specification; the two
        // polarisations of the same string agree on B to 0.1 %, so does this check.
        assert!(
            (ratio - want).abs() <= 1e-3 * want,
            "partial {} moved by {ratio} instead of {want}",
            mode.partial
        );
    }
}

#[test]
fn bridge_and_polarisation_coupling_scale_the_right_polarisations() {
    const FS: f64 = 48_000.0;
    let key = 39; // C4 = MIDI 60
    let string = 2;
    let settings = Settings::default();
    let plain = build(model(), FS, &settings, None, None, None);

    let mut bridge = StringEdits::default();
    assert!(bridge.set(60, string, StringField::BridgeCoupling, 2.0));
    let bridge_set = build(model(), FS, &settings, None, None, Some(&bridge));

    let mut pol = StringEdits::default();
    assert!(pol.set(60, string, StringField::PolarisationCoupling, 3.0));
    let pol_set = build(model(), FS, &settings, None, None, Some(&pol));

    let mut both = bridge.clone();
    assert!(both.set(60, string, StringField::PolarisationCoupling, 3.0));
    let both_set = build(model(), FS, &settings, None, None, Some(&both));

    let mut seen = [0, 0];
    for (mode, i) in bank_modes(model(), &plain, key, FS) {
        seen[usize::from(mode.pol_idx == 1)] += 1;
        let factors = if mode.pol_idx == 1 {
            [2.0, 3.0, 6.0]
        } else {
            [2.0, 1.0, 2.0]
        };
        for (set, want) in [
            (&bridge_set, factors[0]),
            (&pol_set, factors[1]),
            (&both_set, factors[2]),
        ] {
            assert_eq!(set.theta[i], plain.theta[i], "a coupling moved a frequency");
            if mode.string_idx != string {
                assert_eq!(set.gamma[i], plain.gamma[i], "another string changed");
                continue;
            }
            let plain_gamma = f64::from(plain.gamma[i]);
            let gamma = f64::from(set.gamma[i]);
            if plain_gamma == 0.0 {
                assert_eq!(gamma, 0.0);
            } else {
                assert!(
                    (gamma / plain_gamma - want).abs() <= 1e-6 * want,
                    "pol {}: gamma {} instead of {want} x {plain_gamma}",
                    mode.pol_idx,
                    gamma
                );
            }
        }
    }
    assert!(seen[0] > 0 && seen[1] > 0, "C4 has no two polarisations");
    for set in [&bridge_set, &pol_set, &both_set] {
        for k in 0..KEYS {
            if k != key {
                assert_untouched(&plain, set, k, "another key");
            }
        }
    }
}

#[test]
fn extreme_edits_mute_in_place_and_keep_the_layout() {
    // The committed model's highest mode is 18 kHz, so only a low rate brings modes near
    // 0.49 fs, where a whole-semitone detune pushes them over.
    const FS: f64 = 38_000.0;
    let settings = Settings::default();
    let plain = build(model(), FS, &settings, None, None, None);

    let mut edits = StringEdits::default();
    for midi in FIRST_MIDI..=108 {
        for string in 0..MAX_STRINGS {
            assert!(edits.set(midi, string as u8, StringField::Detune, 100.0));
        }
    }
    let edited = build(model(), FS, &settings, None, None, Some(&edits));

    // the layout does not move: same spans, same total, and a mode whose detuned frequency
    // reaches 0.49 fs is muted in place, never a mode below it
    assert_eq!(plain.spans, edited.spans);
    assert_eq!(plain.n_modes, edited.n_modes);
    assert_eq!(plain.total, edited.total);
    let mut crossing = 0;
    for k in 0..KEYS {
        for (_mode, i) in bank_modes(model(), &plain, k, FS) {
            assert!(!plain.muted[i], "a mode of the plain build is muted");
            let hz = freq_of(plain.theta[i], FS);
            if hz * 2f64.powf(100.0 / 1200.0) >= 0.49 * FS {
                crossing += 1;
                assert!(edited.muted[i], "a mode at {hz} Hz was not muted in place");
                assert_eq!(edited.a_free[i], 0.0, "muted but not zeroed");
                assert_eq!(edited.gamma[i], 0.0, "muted but not zeroed");
                assert_eq!(edited.theta[i], 0.0, "muted but not zeroed");
            } else {
                assert!(!edited.muted[i], "a mode at {hz} Hz below the limit muted");
            }
        }
    }
    assert!(
        crossing > 0,
        "no mode crosses 0.49 fs; the test checks nothing"
    );

    // Inharmonicity alone mutes too: A3's top partials stretch past the limit.
    let mut stretched = StringEdits::default();
    for string in 0..MAX_STRINGS {
        assert!(stretched.set(57, string as u8, StringField::Inharmonicity, 4.0));
    }
    let stretched_set = build(model(), FS, &settings, None, None, Some(&stretched));
    assert_eq!(plain.spans, stretched_set.spans);
    assert_eq!(plain.total, stretched_set.total);
    let mut stretched_muted = 0;
    for (mode, i) in bank_modes(model(), &plain, 36, FS) {
        // A3 = MIDI 57, key 36; the first partial never mutes
        if mode.partial > 1 && stretched_set.muted[i] {
            assert!(!plain.muted[i]);
            assert_eq!(stretched_set.a_free[i], 0.0);
            assert_eq!(stretched_set.gamma[i], 0.0);
            stretched_muted += 1;
        }
    }
    assert!(stretched_muted > 0, "inharmonicity muted nothing of A3");
    for k in 0..KEYS {
        if k != 36 {
            assert_untouched(&plain, &stretched_set, k, "another key");
        }
    }
}

#[test]
fn coefficients_stay_contractive_under_extreme_string_edits() {
    let mut edits = StringEdits::default();
    for midi in FIRST_MIDI..=108 {
        for string in 0..MAX_STRINGS {
            for field in StringField::ALL {
                let value = if field == StringField::Detune {
                    100.0
                } else {
                    4.0
                };
                assert!(edits.set(midi, string as u8, field, value));
            }
        }
    }
    for settings in [
        Settings::default(),
        Settings {
            sustain: 4.0,
            release: 4.0,
            ..Settings::default()
        },
    ] {
        let set = build(model(), 44_100.0, &settings, None, None, Some(&edits));
        for i in 0..set.total {
            let free = 1.0 + 2.0 * f64::from(set.a_free[i])
                - f64::from(set.two_theta[i]) * f64::from(set.b_free[i]);
            assert!(free <= 1.0, "free mode {i}: determinant {free}");
            let damped = 1.0 + 2.0 * f64::from(set.a_damped[i])
                - f64::from(set.two_theta[i]) * f64::from(set.b_damped[i]);
            assert!(damped <= 1.0, "damped mode {i}: determinant {damped}");
        }
    }
}

// -----------------------------------------------------------------------------------------
// The engine
// -----------------------------------------------------------------------------------------

/// Strings and soundboard only: no knock and no mechanical noises.
fn string_model() -> PhysicalModelData {
    let mut m = model().clone();
    m.attack = None;
    m.noises = None;
    m
}

fn string_engine(rate: f64) -> PianoEngine {
    let mut e = PianoEngine::from_physical(string_model());
    e.prepare(rate, 512);
    e
}

/// A string engine activated at the settings `setup` requests (applied during `activate`).
fn configured(rate: f64, setup: impl FnOnce(&SettingsRequests)) -> PianoEngine {
    let requests = Arc::new(SettingsRequests::default());
    setup(&requests);
    let mut e = string_engine(rate);
    e.activate(rate, requests).expect("activate");
    e
}

fn note_on(key: u8, midi_velocity: f32) -> Event {
    Event::NoteOn {
        key,
        velocity: midi_velocity / 127.0,
    }
}

fn samples(rate: f64, seconds: f64) -> usize {
    (rate * seconds).round() as usize
}

/// Renders `len` samples in blocks of `block`, applying events at their samples; everything
/// on the "audio thread" runs with allocation forbidden.
fn render_with(
    e: &mut PianoEngine,
    block: usize,
    len: usize,
    events: &[(usize, Event)],
    segmented: bool,
) -> Stereo {
    let (mut left, mut right) = (vec![0.0; len], vec![0.0; len]);
    let mut next = 0;
    let mut pos = 0;
    while pos < len {
        let end = (pos + block).min(len);
        let mut start = pos;
        assert_no_alloc(|| {
            if segmented {
                e.begin_block();
            }
            while next < events.len() && events[next].0 < end {
                let at = events[next].0.max(start);
                if segmented {
                    e.render_segment(&mut left[start..at], &mut right[start..at]);
                } else {
                    e.render(&mut left[start..at], &mut right[start..at]);
                }
                e.event(events[next].1);
                start = at;
                next += 1;
            }
            if segmented {
                e.render_segment(&mut left[start..end], &mut right[start..end]);
            } else {
                e.render(&mut left[start..end], &mut right[start..end]);
            }
        });
        pos = end;
    }
    [left, right]
}

fn render(e: &mut PianoEngine, len: usize, events: &[(usize, Event)]) -> Stereo {
    render_with(e, 256, len, events, false)
}

fn peak(x: &Stereo) -> f32 {
    x.iter().flatten().fold(0.0, |m, v| m.max(v.abs()))
}

fn assert_finite(x: &Stereo, what: &str) {
    assert!(
        x.iter().flatten().all(|v| v.is_finite()),
        "{what}: non-finite sample"
    );
}

fn difference(a: &Stereo, b: &Stereo) -> Stereo {
    [0, 1].map(|c| a[c].iter().zip(&b[c]).map(|(x, y)| x - y).collect())
}

fn rel_error(got: &Stereo, want: &Stereo) -> f32 {
    assert_eq!(got[0].len(), want[0].len());
    let pk = peak(want);
    assert!(pk > 0.0, "reference is silent");
    peak(&difference(got, want)) / pk
}

fn assert_close(got: &Stereo, want: &Stereo, tolerance: f32, what: &str) {
    assert_finite(got, what);
    let err = rel_error(got, want);
    assert!(
        err <= tolerance,
        "{what}: relative error {err:e} > {tolerance:e}"
    );
}

fn max_step(x: &Stereo) -> f32 {
    x.iter()
        .flat_map(|ch| ch.windows(2).map(|w| (w[1] - w[0]).abs()))
        .fold(0.0, f32::max)
}

/// Every field of every string of every key at its extreme: the worst the inspector can do.
fn extreme_string_edits() -> StringEdits {
    let mut edits = StringEdits::default();
    for midi in FIRST_MIDI..=108 {
        for string in 0..MAX_STRINGS {
            for field in StringField::ALL {
                let value = if field == StringField::Detune {
                    100.0
                } else {
                    4.0
                };
                assert!(edits.set(midi, string as u8, field, value));
            }
        }
    }
    edits
}

#[test]
fn live_string_edits_apply_while_ringing() {
    const BLOCK: usize = 96; // 2 ms
    let start = |requests: &Arc<SettingsRequests>| {
        let mut e = string_engine(RATE);
        e.activate(RATE, requests.clone()).expect("activate");
        render_with(
            &mut e,
            BLOCK,
            4800,
            &[(0, note_on(60, 90.0)), (0, note_on(64, 80.0))],
            true,
        );
        e
    };
    let requests = Arc::new(SettingsRequests::default());
    let mut e = start(&requests);
    let mut reference = start(&Arc::new(SettingsRequests::default()));
    let before = render_with(&mut e, BLOCK, 960, &[], true);
    let same = render_with(&mut reference, BLOCK, 960, &[], true);
    assert_close(&before, &same, 1e-4, "before the string edits");

    let mut edits = StringEdits::default();
    assert!(edits.set(60, 1, StringField::Detune, 30.0));
    assert!(edits.set(64, 0, StringField::Sustain, 2.0));
    requests.set_string_edits(&edits);

    // the swap becomes audible within the worker's latency bound
    let began = Instant::now();
    let mut heard: Stereo = [before[0].clone(), before[1].clone()];
    loop {
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "the string edits were never applied"
        );
        sleep(Duration::from_millis(2));
        let got = render_with(&mut e, BLOCK, BLOCK, &[], true);
        let old = render_with(&mut reference, BLOCK, BLOCK, &[], true);
        for channel in 0..2 {
            heard[channel].extend_from_slice(&got[channel]);
        }
        if peak(&difference(&got, &old)) > 1e-4 * peak(&before) {
            break;
        }
    }
    let after = render_with(&mut e, BLOCK, 2400, &[], true);
    for channel in 0..2 {
        heard[channel].extend_from_slice(&after[channel]);
    }
    assert_finite(&heard, "live string edits");
    assert!(
        max_step(&heard) <= 2.0 * max_step(&before),
        "a click at the swap"
    );
    assert!(peak(&after) > 0.0, "the ringing chord was lost");
}

#[test]
fn all_88_keys_with_extreme_string_edits_stay_bounded() {
    let single = peak(&render(
        &mut string_engine(RATE),
        samples(RATE, 0.1),
        &[(0, note_on(60, 127.0))],
    ));
    let mut forte = vec![(0, Event::Sustain(1.0))];
    forte.extend((0..KEYS).map(|k| (0, note_on(FIRST_MIDI + k as u8, 127.0))));
    for rate in [44_100.0, RATE] {
        let mut e = configured(rate, |r| {
            r.set_sustain(4.0);
            r.set_release(4.0);
            r.set_string_edits(&extreme_string_edits());
        });
        let out = render(&mut e, samples(rate, 0.8), &forte);
        assert_finite(&out, "88 keys with extreme string edits");
        assert!(peak(&out) > 0.0, "silent at {rate}");
        assert!(
            peak(&out) < 200.0 * single,
            "{rate}: peak {} against a single note {single}",
            peak(&out)
        );
    }
}
