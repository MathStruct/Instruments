//! The instrument's constants, with where each comes from.
//!
//! *Documented*: from the instrument's literature. *Measured by others*: one published unit.
//! *Service manual*: "Hammond Organ Service Manual" HO-495, consoles, restored scan on the Internet
//! Archive (item HSM4952016); the parts' names are those of figure 24, amplifier AO-28.
//! *Estimate*: chosen for plausibility, to be replaced by a measurement (H-004).
//! *CC0 note*: measured on one recording in the public domain, a note of an M-100 from its line
//! output (Freesound 244711 by Olichite), see the task H-004.

/// Sounding wheels of a console generator, numbered 1 to 91 from C1 (documented).
pub const WHEELS: usize = 91;
pub const MANUAL_KEYS: usize = 61;
pub const PEDAL_KEYS: usize = 25;
pub const DRAWBARS: usize = 9;

/// Shaft speed at 60 Hz mains, in revolutions per second (documented).
pub const SHAFT_HZ: f64 = 20.0;

/// Driving over driven teeth for C, C#, … B (documented). For E the literature has both 103/100 and
/// 69/67; two recorded organs have the second, within 10 of the 145 millionths between them.
pub const GEARS: [(u32, u32); 12] = [
    (85, 104),
    (71, 82),
    (67, 73),
    (105, 108),
    (69, 67),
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
/// Documented (service manual, "Frequencies used in manuals", columns A and E): wheels above 91
/// fold back by octaves, and the manuals do not use wheels 1–12, so the lowest octave's 16′ repeats
/// the 8′.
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

/// The seven wheels under pedal `0..=24` (service manual, "Frequencies used in pedal switches",
/// columns 1, 2, 4, 6, 8, 9 and 11, the ones of a B-3): harmonics 1, 3, 2, 4, 6, 8 and 12. The
/// second contact repeats the octave on the lowest seven pedals and is not connected on the next
/// five.
pub fn pedal_wheels(key: usize) -> [Option<u8>; 7] {
    let at = |semitones: usize| Some((1 + key + semitones) as u8);
    let third = match key {
        0..7 => at(12),
        7..12 => None,
        _ => at(19),
    };
    [at(0), third, at(12), at(24), at(31), at(36), at(43)]
}

/// What the wheels of [`pedal_wheels`] give on the 16′ and the 8′ pedal drawbar. Solved from the
/// network of the service manual (pedal circuits, figure 11: 5, 5, 10, 20, 470, 470 and 10 Ω),
/// for a key circuit of 22 ohms ("equivalent key circuit resistor" R50). Estimates in it: the choke, 20 mH, taken at 46 Hz, and the
/// transformer's load, the one of [`BUS_LOAD`].
pub const PEDAL_MIX: [[f32; 7]; 2] = [
    [0.63, 0.28, 0.26, 0.26, 0.02, 0.02, 0.02],
    [0.02, 0.01, 0.48, 0.48, 0.63, 0.63, 0.32],
];

/// Resistance in ohms of the wire between a manual contact and its wheel, per drawbar from the
/// lowest key up, each with the number of keys that have it: C. Meyer's scheme of console manuals,
/// which agrees with the wires of one organ of 1946 (K. Zissis' tables) at 545 of 549 contacts.
const KEY_WIRES: [&[(f32, usize)]; DRAWBARS] = [
    &[
        (100., 10),
        (50., 6),
        (34., 8),
        (24., 12),
        (15., 12),
        (10., 13),
    ],
    &[(34., 14), (24., 24), (15., 12), (10., 11)],
    &[(50., 15), (34., 8), (24., 14), (15., 12), (10., 12)],
    &[(34., 13), (24., 26), (34., 22)],
    &[(10., 12), (15., 8), (24., 20), (34., 12), (50., 9)],
    &[(10., 11), (15., 9), (24., 21), (34., 14), (50., 6)],
    &[(15., 18), (24., 24), (34., 9), (50., 10)],
    &[(24., 43), (34., 5), (50., 13)],
    &[(24., 43), (50., 18)],
];
/// The most frequent wire: conductances are given in units of this one's.
pub const WIRE_UNIT_OHM: f32 = 24.0;
/// Resistance of a wheel's circuit from number 44 up, where transformers and filters begin.
/// Derived: five tables of three organs, measured through 24 ohms, are 1.3 to 2.6 dB lower there
/// than the open generator, the wire and the preamplifier give; below 44 they are not.
pub const FILTER_OHM: f32 = 6.0;

/// Resistance in ohms of the wire of a manual contact.
pub fn key_wire_ohm(key: usize, drawbar: usize) -> f32 {
    let mut left = key;
    for &(ohm, keys) in KEY_WIRES[drawbar] {
        if left < keys {
            return ohm;
        }
        left -= keys;
    }
    unreachable!("key out of range")
}

/// Conductance from a wheel through the wire of a manual contact, in units of 24 ohms.
pub fn contact_conductance(key: usize, drawbar: usize) -> f32 {
    let filter = if wheel_for(key, drawbar) > 43 {
        FILTER_OHM
    } else {
        0.0
    };
    WIRE_UNIT_OHM / (key_wire_ohm(key, drawbar) + filter)
}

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

/// Load of a busbar in units of [`WIRE_UNIT_OHM`]'s conductance (estimate: 0.6 ohms): ten such
/// contacts on one busbar give 1.7 dB less per contact than one.
pub const BUS_LOAD: f32 = 40.0;

/// Level in decibels of `wheel` on its open wire, relative to wheels 25–36.
///
/// From 13 up the median of ten consoles whose filter capacitors are sound (generator voltages
/// collected by K. Zissis, published by C. Meyer), as straight lines through these points.
/// The standard deviation between organs is up to 2.6 dB above 48 and below 1 dB under it.
///
/// The twelve pedal wheels give five times the open voltage but lose it under load, so theirs are
/// from the service manual's Table V, divided by the preamplifier's response. The same table is no
/// measure of the wheels from 44 up: it was taken without key wires, and the busbar loads them.
pub fn wheel_db(wheel: u8) -> f32 {
    const POINTS: [(f32, f32); 9] = [
        (13.0, 2.4),
        (25.0, 0.0),
        (36.0, 0.0),
        (48.0, 1.5),
        (54.0, 1.9),
        (61.0, 4.1),
        (67.0, 5.1),
        (84.0, 5.0),
        (91.0, 4.5),
    ];
    let w = f32::from(wheel);
    if wheel < 13 {
        return -1.19 * (w - 22.0) / 12.0;
    }
    line(&POINTS, w)
}

/// What old wax capacitors do to the level of `wheel`, in decibels: the median of eight consoles
/// that have them against the ten of [`wheel_db`]. Single organs differ by 3 to 5 dB from it.
pub fn old_capacitors_db(wheel: u8) -> f32 {
    const POINTS: [(f32, f32); 5] = [
        (48.0, 0.0),
        (54.0, -4.5),
        (61.0, -6.5),
        (82.0, -7.0),
        (91.0, -4.0),
    ];
    line(&POINTS, f32::from(wheel))
}

/// Straight lines through `points`, level outside them.
fn line(points: &[(f32, f32)], x: f32) -> f32 {
    let x = x.clamp(points[0].0, points[points.len() - 1].0);
    let k = points[1..points.len() - 1]
        .iter()
        .take_while(|p| p.0 < x)
        .count();
    let ((x0, y0), (x1, y1)) = (points[k], points[k + 1]);
    y0 + (y1 - y0) * (x - x0) / (x1 - x0)
}

/// Largest deviation of one wheel in decibels: the scatter of Table V around a line. Within one
/// of the ten consoles of [`wheel_db`] it is about the same.
pub const WHEEL_SCATTER_DB: f32 = 1.9;

/// Second harmonic of a wheel, relative to its fundamental (estimate, inside the published −25 to
/// −45 dB; the CC0 note allows at most −35 dB).
pub const WHEEL_H2: f32 = 0.014;
/// CC0 note: wheel 68 has -62 dB at the organ's output, with about 5 dB for the fall of a
/// preamplifier from 1.6 to 4.7 kHz. One wheel only.
pub const WHEEL_H3: f32 = 0.0014;
/// Third harmonic of the pedal wheels 1–12, which are cut with a complex profile (estimate).
pub const PEDAL_WHEEL_H3: f32 = 0.2;
/// Largest amplitude modulation and phase modulation (radians) of a wheel at its own rotation
/// rate, whatever its number of teeth: twice the means of the two wheels that the CC0 note
/// resolves (0.7 and 1.4 %, 0.039 and 0.010 rad), taken as evenly distributed.
pub const ECCENTRICITY: (f32, f32) = (0.021, 0.049);
/// Leakage of one neighbour in decibels for a clean and a worn organ (estimate, inside the
/// published −35 to −60 dB; the CC0 note has a median of −53 dB).
pub const LEAK_DB: (f32, f32) = (-56.0, -38.0);

/// Key contacts. From Moro, McPherson and Sandler, "Dynamic temporal behaviour of the keyboard
/// action on the Hammond organ and its perceptual significance", J. Acoust. Soc. Am. 142 (2017),
/// CC BY 4.0: a C-3 of 1967; values read from their figures 4 to 7.
///
/// Where the contacts 16′ to 1′ touch, over the range [`CONTACT_RANGE_M`] of the key's travel:
/// figure 6, mean of three presses below 0.45 m/s. The first and last are the same on all eight
/// keys they measured.
pub const CONTACT_ORDER: [f32; DRAWBARS] = [1.0, 0.90, 0.71, 0.68, 0.37, 0.52, 0.91, 0.69, 0.0];
/// The contact that closes first on their lower manual, 2′. The rest of its order is an estimate:
/// that of the upper manual with this one and the 1′ exchanged.
pub const LOWER_FIRST: usize = 5;
pub const CONTACT_RANGE_M: f32 = 1.33e-3;
/// Differences between keys as a part of the range (estimate: "additional variations").
pub const CONTACT_SCATTER: f32 = 0.08;
/// Slowest and fastest key in metres per second, for a speed of 0 and 1. Measured presses reach
/// from 0.03 to 1.75; both touches overlap from 0.17 to 0.67. The scale between is geometric
/// (estimate).
pub const KEY_SPEED: (f32, f32) = (0.15, 1.7);

pub fn key_speed(speed: f32) -> f32 {
    KEY_SPEED.0 * (KEY_SPEED.1 / KEY_SPEED.0).powf(speed.clamp(0.0, 1.0))
}

/// Median time in seconds for which one contact bounces: figure 7(b), without late bounces.
pub fn bounce_s(metres_per_second: f32) -> f32 {
    (1.2e-3 + 4.5e-3 * metres_per_second).min(3e-3)
}
/// Spread of single contacts around it, as a factor of 1 ± this (figure 5).
pub const BOUNCE_SCATTER: f32 = 0.4;

/// Chance that the key's rebound shakes a contact loose again, for the outer contacts (16′, 5⅓′,
/// 1⅓′ and 1′) and the inner ones. White keys only. An estimate that follows the
/// text and figure 7(b): it begins near 0.3 m/s, and above 1.2 m/s most contacts do it.
pub fn late_chance(metres_per_second: f32) -> [f32; 2] {
    let v = metres_per_second;
    [
        ((v - 0.3) / 1.2).clamp(0.0, 0.8),
        ((v - 1.0) / 0.4).clamp(0.0, 0.7),
    ]
}
/// Key travel from the first contact to the keybed: 10 mm less 4 mm (figures 5 and 6).
pub const CONTACT_TO_BED_M: f32 = 6e-3;

/// Percussion: C31 discharges through R58, with R57 beside it when fast, to the voltage at which
/// the control tube is adjusted to go silent (service manual).
const PERCUSSION_C31: f64 = 0.33e-6;
const PERCUSSION_R57: f64 = 1.5e6;
const PERCUSSION_R58: f64 = 4.7e6;
pub const PERCUSSION_TAU_SLOW: f64 = PERCUSSION_C31 * PERCUSSION_R58;
pub const PERCUSSION_TAU_FAST: f64 =
    PERCUSSION_C31 * PERCUSSION_R57 * PERCUSSION_R58 / (PERCUSSION_R57 + PERCUSSION_R58);
/// C31 charges through R55 and R56 (service manual).
pub const PERCUSSION_RECHARGE: f64 = PERCUSSION_C31 * (82e3 + 22e3);
/// Fast percussion starts "about 50 %" louder (service manual).
pub const PERCUSSION_FAST_LEVEL: f32 = 1.5;
/// Level against a drawbar at 8 at 500 Hz, for the volume tablet at normal (estimate: the
/// transformers' ratios are not published) and soft: half, as the L-100's service manual demands
/// (3 to 5.5 V and 1.5 to 2.8 V at the speakers).
pub const PERCUSSION_NORMAL: f32 = 1.4;
pub const PERCUSSION_SOFT: f32 = 0.7;
/// Drawbars while percussion is on at normal volume (estimate. Documented is that R1 lowers them so
/// that the manuals balance; its printed 3.9 MΩ would take them down by more than 20 dB).
pub const PERCUSSION_DUCK: f32 = 0.71;
/// The coupling of the percussion to the second stage: R62, R63, and C32 to C35 (service manual).
pub const PERCUSSION_R: [f64; 2] = [100e3, 390e3];
pub const PERCUSSION_C: [f64; 4] = [390e-12, 3.3e-9, 1e-9, 150e-12];

/// Preamplifier AO-28 (service manual): feedback of the first stage without vibrato (R5, R4, C2)
/// and with (R14 + R15, R13, C7), in ohms and farads.
pub const PRE_DRY: (f64, f64, f64) = (10e6, 1.8e6, 39e-12);
pub const PRE_VIBRATO: (f64, f64, f64) = (12.7e6, 4.7e6, 24e-12);
/// At its input: R3 beside R2, and C1.
pub const PRE_GRID: f64 = 270e3 * 1e6 / (270e3 + 1e6);
pub const PRE_INPUT_C: f64 = 470e-12;
/// Resistance of the source, derived: the one with which both channels have the gains printed on
/// the schematic, 27 and 30 at 130 Hz. From a busbar to the output four consoles fall by 7 to 8 dB
/// between 0.9 and 5 kHz (levels collected by K. Zissis, published by C. Meyer); with this value it
/// is 8.4 dB, from a low resistance 1 dB.
pub const PRE_SOURCE: f64 = 227e3;
/// Gain of the first valve without feedback (estimate; it matters little).
pub const PRE_LOOP: f64 = 150.0;
/// Between the stages: R9, R10 and C6.
pub const PRE_MIX_R: [f64; 2] = [820e3, 3.9e6];
pub const PRE_MIX_C: f64 = 30e-12;
/// Second stage: C15, R27, and its printed gain.
pub const PRE_FEEDBACK_C: f64 = 51e-12;
pub const PRE_SECOND_GRID: f64 = 1.8e6;
pub const PRE_SECOND_GAIN: f64 = 75.0;
pub const PRE_REFERENCE_HZ: f64 = 130.0;
/// Tone control (service manual): the potentiometer R40, below it R41 and C25 to ground. The last
/// valve's grid is at the potentiometer's tap.
pub const TONE_POT: f64 = 300e3;
pub const TONE_R: f64 = 100e3;
pub const TONE_C: f64 = 1e-9;

/// Scanner rotation in hertz at nominal shaft speed (service manual: 412 revolutions per
/// minute).
pub const SCANNER_HZ: f64 = 412.0 / 60.0;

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

/// One rotor of the rotary speaker.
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
    /// Split between the weakly and the strongly directed band, in hertz.
    pub beam_hz: f64,
    /// Level behind the rotor relative to in front, for the two bands. For the horn read from
    /// figure 13 of Smith, Serafin, Abel and Berners, "Doppler simulation and the Leslie",
    /// DAFx-02 (one horn of a model 600 in the free field, without its cabinet); for the drum an
    /// estimate.
    pub back: [f32; 2],
}

pub const HORN: Rotor = Rotor {
    slow_hz: 48.0 / 60.0,
    fast_hz: 400.0 / 60.0,
    accelerate_s: 0.9 / 3.0,
    decelerate_s: 1.0 / 3.0,
    radius: 0.15,
    beam_hz: 1_100.0,
    back: [0.62, 0.47],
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

/// Crossover of the rotary speaker in hertz (documented).
pub const CROSSOVER_HZ: f64 = 800.0;
/// Speed of sound in metres per second at 20 °C.
pub const SOUND_SPEED: f32 = 343.0;

/// What the preset keys C♯ to A of each manual give, as drawbar positions, and the tone's name
/// (documented: table IV of the service manual, the panel as the factory wired it).
pub const PRESETS: [[([u8; DRAWBARS], &str); 9]; 2] = [
    [
        ([0, 0, 5, 3, 2, 0, 0, 0, 0], "Stopped flute"),
        ([0, 0, 4, 4, 3, 2, 0, 0, 0], "Dulciana"),
        ([0, 0, 8, 7, 4, 0, 0, 0, 0], "French horn"),
        ([0, 0, 4, 5, 4, 4, 2, 2, 2], "Salicional"),
        ([0, 0, 5, 4, 0, 3, 0, 0, 0], "Flutes 8' and 4'"),
        ([0, 0, 4, 6, 7, 5, 3, 0, 0], "Oboe horn"),
        ([0, 0, 5, 6, 4, 4, 3, 2, 0], "Swell diapason"),
        ([0, 0, 6, 8, 7, 6, 5, 4, 0], "Trumpet"),
        ([3, 2, 7, 6, 4, 5, 2, 2, 2], "Full swell"),
    ],
    [
        ([0, 0, 4, 5, 4, 5, 4, 4, 0], "Cello"),
        ([0, 0, 4, 4, 2, 3, 2, 2, 0], "Flute and strings"),
        ([0, 0, 7, 3, 7, 3, 4, 3, 0], "Clarinet"),
        ([0, 0, 4, 5, 4, 4, 2, 2, 0], "Diapason, gamba"),
        ([0, 0, 6, 6, 4, 4, 3, 2, 2], "Great, no reeds"),
        ([0, 0, 5, 6, 4, 2, 2, 0, 0], "Open diapason"),
        ([0, 0, 6, 8, 4, 5, 4, 3, 3], "Full great"),
        ([0, 0, 8, 0, 3, 0, 0, 0, 0], "Tibia clausa"),
        ([4, 2, 7, 8, 6, 6, 2, 4, 4], "Full great 16'"),
    ],
];

/// The motors (service manual 5-12 and the generator's motor pages; documented): the starting motor
/// is held on for about 8 seconds and turns the shaft to slightly more than synchronous speed; then
/// the synchronous motor takes over and holds it there.
pub const START_S: f64 = 8.0;
/// How far above synchronous speed the starting motor alone would get, as a part (estimated).
pub const START_ABOVE: f64 = 0.02;
/// Switched off, the shaft loses speed with this time constant in seconds, and friction that does
/// not depend on speed brings it to rest (both estimated).
pub const COAST_S: f64 = 1.5;
pub const COAST_FRICTION: f64 = 0.1;

/// Contacts that are bad at *contact wear* 1, as a part of all; and for a bad one at each stroke:
/// the chance that it does not close, how late it can be in seconds, and how much longer it bounces
/// (all estimated).
pub const BAD_CONTACTS: f32 = 0.15;
pub const BAD_MISSES: f32 = 0.4;
pub const BAD_LATE_S: f32 = 0.03;
pub const BAD_BOUNCE: f32 = 3.0;
