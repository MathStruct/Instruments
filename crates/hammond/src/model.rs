//! The instrument's constants, with where each comes from.
//!
//! *Documented*: from the instrument's literature. *Measured by others*: one published unit.
//! *Estimate*: chosen for plausibility, to be replaced by a measurement (H-004). Nothing here was
//! fitted to a recording.

/// Sounding wheels of a console generator, numbered 1 to 91 from C1 (documented).
pub const WHEELS: usize = 91;
pub const MANUAL_KEYS: usize = 61;
pub const PEDAL_KEYS: usize = 25;
pub const DRAWBARS: usize = 9;

/// Shaft speed at 60 Hz mains, in revolutions per second (documented).
pub const SHAFT_HZ: f64 = 20.0;

/// Driving over driven teeth for C, C#, … B (documented).
pub const GEARS: [(u32, u32); 12] = [
    (85, 104),
    (71, 82),
    (67, 73),
    (105, 108),
    (103, 100),
    (84, 77),
    (74, 64),
    (98, 80),
    (96, 74),
    (88, 64),
    (67, 46),
    (108, 70),
];

/// The gear (0 = C) and tooth count of wheel `1..=91`. The top seven wheels have 192 teeth and
/// run on the gear a fifth below (documented).
pub fn gear_and_teeth(wheel: u8) -> (usize, u32) {
    let i = usize::from(wheel) - 1;
    assert!(i < WHEELS, "wheel out of range");
    if i >= 84 {
        (i - 84 + 5, 192)
    } else {
        (i % 12, 2 << (i / 12))
    }
}

/// Frequency of wheel `1..=91` at nominal shaft speed, in hertz.
pub fn wheel_hz(wheel: u8) -> f64 {
    let (gear, teeth) = gear_and_teeth(wheel);
    let (a, b) = GEARS[gear];
    SHAFT_HZ * f64::from(a) / f64::from(b) * f64::from(teeth)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Manual {
    Upper,
    Lower,
}

/// The nine drawbars in console order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Footage {
    F16,
    F5_1_3,
    F8,
    F4,
    F2_2_3,
    F2,
    F1_3_5,
    F1_1_3,
    F1,
}

/// Semitones above the 8′ (documented).
pub const OFFSETS: [i32; DRAWBARS] = [-12, 7, 0, 12, 19, 24, 28, 31, 36];

/// The wheel under a manual key (`0` = C2 … `60` = C7) and drawbar.
///
/// Documented: wheels above 91 fold back by octaves, and the manuals do not use wheels 1–12, so
/// the lowest octave's 16′ repeats the 8′. Two published entries are checked in the tests: the
/// lowest C's 16′ is wheel 13, the top G's 1′ is wheel 80.
pub fn wheel_for(key: usize, drawbar: usize) -> u8 {
    let mut wheel = 13 + key as i32 + OFFSETS[drawbar];
    while wheel > WHEELS as i32 {
        wheel -= 12;
    }
    while wheel < 13 {
        wheel += 12;
    }
    wheel as u8
}

/// Each pedal drawbar is a fixed mixture: semitones above wheel `1 + key`, and weight (estimate).
pub const PEDAL_MIX: [[(u8, f32); 4]; 2] = [
    [(0, 1.0), (12, 0.35), (19, 0.2), (24, 0.12)],
    [(12, 1.0), (24, 0.35), (31, 0.15), (36, 0.1)],
];

/// Gain of drawbar position `0.0..=8.0`: 3 dB per step (documented as approximate), 0 is off.
/// Between 0 and 1 it is linear, so that a continuous control has no jump.
pub fn drawbar_gain(position: f32) -> f32 {
    let p = position.clamp(0.0, 8.0);
    if p < 1.0 {
        p * 10f32.powf(-21.0 / 20.0)
    } else {
        10f32.powf((p - 8.0) * 3.0 / 20.0)
    }
}

/// Load of a busbar in units of one contact's conductance (estimate): ten contacts on one busbar
/// give 1.7 dB less per contact than one.
pub const BUS_LOAD: f32 = 40.0;

/// Second and third harmonic of a wheel, relative to its fundamental (estimate, inside the
/// published −25 to −45 dB).
pub const WHEEL_H2: f32 = 0.014;
pub const WHEEL_H3: f32 = 0.010;
/// Third harmonic of the pedal wheels 1–12, which are cut with a complex profile (estimate).
pub const PEDAL_WHEEL_H3: f32 = 0.2;
/// Amplitude modulation at the rotation rate of wheels with up to 16 teeth (estimate).
pub const ECCENTRICITY: f32 = 0.01;
/// Leakage of one neighbour in decibels for a clean and a worn organ (estimate, inside the
/// published −35 to −60 dB).
pub const LEAK_DB: (f32, f32) = (-56.0, -38.0);

/// Percussion (all estimates; published decays are "0.2–0.3 s" and "about 1 s" to near silence).
pub const PERCUSSION_TAU_FAST: f64 = 0.07;
pub const PERCUSSION_TAU_SLOW: f64 = 0.29;
pub const PERCUSSION_RECHARGE: f64 = 0.02;
pub const PERCUSSION_NORMAL: f32 = 1.4;
pub const PERCUSSION_SOFT: f32 = 0.7;
/// Drawbars while percussion is on at normal volume.
pub const PERCUSSION_DUCK: f32 = 0.71;

/// Scanner rotation in hertz at nominal shaft speed (estimate: published as "about 7 Hz" and, in
/// the paper cited below, "about 6 Hz").
pub const SCANNER_HZ: f64 = 6.87;

/// The vibrato line of a late B-3 (documented: Werner, Dunkel and Germain, "A computational model
/// of the Hammond organ vibrato/chorus using wave digital filters", DAFx-16, tables 1 and 2, from
/// the service manual). Ohms, henries and farads.
pub const LINE_SECTIONS: usize = 18;
pub const LINE_L: f64 = 0.5;
pub const LINE_C: f64 = 4e-9;
/// The last capacitor and the termination.
pub const LINE_C_END: f64 = 1e-9;
pub const LINE_R_END: f64 = 15e3;
/// Upper and lower resistor of the voltage dividers at the first six taps.
pub const LINE_DIVIDERS: [(f64, f64); 6] = [
    (27e3, 68e3),
    (56e3, 150e3),
    (39e3, 150e3),
    (33e3, 180e3),
    (18e3, 180e3),
    (12e3, 180e3),
];
/// In the line's return to ground; shorted for vibrato, open for chorus.
pub const LINE_R_CHORUS: f64 = 22e3;
/// Taps (from 0) at the nine scanner terminals for depths 1 to 3.
pub const LINE_TAPS: [[u8; 9]; 3] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8],
    [0, 1, 2, 4, 6, 8, 10, 11, 12],
    [0, 1, 3, 6, 9, 12, 15, 17, 18],
];

/// One Leslie rotor.
#[derive(Debug, Clone, Copy)]
pub struct Rotor {
    /// Slow and fast speed in hertz (measured by others on one 147: 48/400 and 40/342 rpm).
    pub slow_hz: f64,
    pub fast_hz: f64,
    /// Time constants in seconds: a third of the ramp times measured by others on one 122XB
    /// (horn 0.9 s up, 1.0 s down; drum 5.5 s up, 4.8 s down), read as "95 % reached".
    pub accelerate_s: f64,
    pub decelerate_s: f64,
    /// Radius of the source's path in metres (documented for the horn, estimate for the drum).
    pub radius: f32,
    /// Split between the weakly and the strongly directed band, in hertz (estimate).
    pub beam_hz: f64,
    /// Level behind the rotor relative to in front, for the two bands (estimate).
    pub back: [f32; 2],
}

pub const HORN: Rotor = Rotor {
    slow_hz: 48.0 / 60.0,
    fast_hz: 400.0 / 60.0,
    accelerate_s: 0.9 / 3.0,
    decelerate_s: 1.0 / 3.0,
    radius: 0.15,
    beam_hz: 2_000.0,
    back: [0.5, 0.12],
};

pub const DRUM: Rotor = Rotor {
    slow_hz: 40.0 / 60.0,
    fast_hz: 342.0 / 60.0,
    accelerate_s: 5.5 / 3.0,
    decelerate_s: 4.8 / 3.0,
    radius: 0.18,
    beam_hz: 250.0,
    back: [0.85, 0.35],
};

/// Leslie crossover in hertz (documented).
pub const CROSSOVER_HZ: f64 = 800.0;
/// Speed of sound in metres per second at 20 °C.
pub const SOUND_SPEED: f32 = 343.0;
