//! What both organs are made of. Ohms, farads, henries, volts, hertz.
//!
//! *Documented* values are read from the makers' circuit diagrams, *derived* ones calculated from
//! them, *estimated* ones are neither. Sources (page C-001 of the vault):
//!
//! - Drawbars: Thomas/Vox service manual for the V301H, figures 13 (filters), 20 (generator) and 23
//!   (vibrato); key wiring from N. Dickinson's schedule for the Continental 300.
//! - Tabs: Farfisa *Compact*, drawings SE-10 to SE-15, SE-26 to SE-28 and SE-35.

/// Which organ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    /// Four drawbars for the footages and two for the tone colours.
    Drawbars,
    /// Tabs for the voices, a bass section and a booster with a knee lever.
    Tabs,
}

/// Keys of the manual, C to C.
pub const KEYS: usize = 49;
/// Keys of the bass section of [`Model::Tabs`].
pub const BASS_KEYS: usize = 12;
/// Pitches of the generators, in semitones from [`LOWEST_HZ`].
pub const PITCHES: usize = 84;
/// 16′ of the lowest key: C2 (documented: 110 Hz for the A above it).
pub const LOWEST_HZ: f64 = 65.406_391_325_149_66;

/// Semitones over 16′ and busbar of the drawbar organ's seven contacts per key (documented):
/// 16′, 8′, 4′ and the mixture of 2⅔′, 2′, 1⅗′ and 1′.
pub const RANKS: [(usize, usize); 7] =
    [(0, 0), (12, 1), (24, 2), (31, 3), (36, 3), (40, 3), (48, 3)];

/// The pitch that a contact of the drawbar organ gets (documented): above the highest note there
/// is nothing, but the C that would follow in the 2′ and the 1′ is wired to the highest C there is.
pub fn drawbar_pitch(key: usize, rank: usize) -> Option<usize> {
    match key + RANKS[rank].0 {
        84 if key.is_multiple_of(12) => Some(72),
        p => (p < PITCHES).then_some(p),
    }
}

/// Resistance between a generator and a key contact of the drawbar organ (estimated: the diagrams
/// at hand leave it out).
pub const DRAWBAR_ISOLATOR: f64 = 100e3;
/// The same in the tab organ (documented).
pub const TAB_ISOLATOR: f64 = 47e3;

/// Resistor in front of the smoothing capacitor of each divider (documented).
pub const SMOOTHING_OHM: f64 = 10e3;
/// Resistance of the collector circuit while the transistor is off: of a divider (derived from
/// 2.7 kΩ and twice 4.7 kΩ) and of the oscillator (documented).
pub const COLLECTOR_OHM: [f64; 2] = [6.4e3, 5.6e3];
/// Swing of a divider's collector against the oscillator's (derived: 0.635 for the resistors just
/// named, 0.84 for the load of the other transistor's base).
pub const DIVIDER_SWING: f64 = 0.53;

/// Smoothing capacitor in nanofarads (documented). `octave` 6 is the oscillator, C8 in the figure.
pub fn smoothing_nf(note: usize, octave: usize) -> f64 {
    const OSCILLATOR: [f64; 12] = [3.3, 3.3, 2.7, 2.7, 2.2, 2.2, 1.8, 1.8, 1.8, 1.8, 1.5, 1.5];
    const DIVIDERS: [[f64; 3]; 6] = [
        [100.0, 100.0, 68.0],
        [47.0, 47.0, 33.0],
        [22.0, 22.0, 15.0],
        [15.0, 10.0, 6.8],
        [6.8, 4.7, 3.3],
        [4.7, 2.2, 1.5],
    ];
    if octave == 6 {
        OSCILLATOR[note]
    } else {
        DIVIDERS[octave][note / 4]
    }
}

/// Timing capacitors of the tab organ's dividers in nanofarads (documented), first divider first.
pub const TIMING_NF: [[f64; 5]; 12] = [
    [3.3, 6.6, 13.6, 28.0, 54.0],
    [6.5, 13.4, 27.0, 52.0, 104.0],
    [6.0, 12.0, 25.0, 50.0, 98.0],
    [5.7, 11.3, 23.0, 46.0, 92.0],
    [5.5, 11.0, 22.0, 43.0, 84.0],
    [5.0, 10.0, 21.0, 41.0, 82.0],
    [4.6, 9.2, 18.0, 37.0, 74.0],
    [4.3, 8.6, 18.0, 36.0, 72.0],
    [3.8, 8.2, 17.0, 35.0, 69.0],
    [3.6, 7.8, 16.0, 33.0, 64.0],
    [3.4, 7.2, 16.0, 29.0, 59.0],
    [3.1, 6.2, 13.5, 28.0, 56.0],
];
/// Resistor that discharges them (documented).
pub const TIMING_OHM: f64 = 150e3;
/// Peak to peak voltage of a generator's output in the tab organ (documented).
pub const TAB_VOLTS: f64 = 4.0;

/// Part of the period for which a divider of the tab organ is high; `None` is the oscillator.
///
/// Derived: a transistor stays off for ln 2 · R · C, and the next pulse from above ends the period.
/// With the capacitors of the factory's table all 60 dividers come out between 0.63 and 0.78, and
/// for the note A the printed voltages say 0.66 to 0.75.
pub fn pulse_width(pitch: usize) -> Option<f64> {
    let (note, octave) = (pitch % 12, pitch / 12);
    // The oscillator of C is an octave higher and has a sixth divider, of unknown timing.
    let below = (if note == 0 { 6 } else { 5usize }).checked_sub(octave)?;
    let nf = match below {
        0 => return None,
        6 => 2.0 * TIMING_NF[0][4],
        d => TIMING_NF[note][d - 1],
    };
    Some(core::f64::consts::LN_2 * TIMING_OHM * nf * 1e-9 * pitch_hz(pitch))
}

pub fn pitch_hz(pitch: usize) -> f64 {
    LOWEST_HZ * 2f64.powf(pitch as f64 / 12.0)
}

/// Vibrato in hertz: slow and fast. Derived from the phase-shift oscillators with their trimmers
/// in the middle; the trimmers reach from 4.5 to 6.5 Hz (drawbars), 5.5 to 7.9 and 6.8 to 8.3 Hz
/// (tabs). The drawbar organ has one speed only.
pub fn vibrato_hz(model: Model, fast: bool) -> f64 {
    match (model, fast) {
        (Model::Drawbars, _) => 5.4,
        (Model::Tabs, false) => 6.4,
        (Model::Tabs, true) => 7.3,
    }
}

/// Vibrato in cents to each side (estimated). In the tab organ *light* is to *heavy* as the
/// printed voltages, 1.9 to 3 (documented). The drawbar organ has one depth only.
pub fn vibrato_cents(model: Model, heavy: bool) -> f64 {
    match (model, heavy) {
        (Model::Drawbars, _) => 20.0,
        (Model::Tabs, true) => 25.0,
        (Model::Tabs, false) => 25.0 * 1.9 / 3.0,
    }
}

/// How far the twelve oscillators are out of tune, in cents to each side (estimated).
pub const TUNING_CENTS: f64 = 1.5;

/// Time in which the last contact of a key follows the first, in seconds, for the slowest and the
/// fastest key (estimated).
pub const CONTACT_SPREAD_S: [f32; 2] = [0.006, 0.0008];
/// Time in which a contact goes from open to closed (estimated).
pub const CONTACT_EDGE_S: f64 = 0.000_25;

/// The tab organ's tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Tab {
    Bass16,
    Strings16,
    Flute8,
    Oboe8,
    Trumpet8,
    Strings8,
    Flute4,
    Piccolo4,
    Strings4,
    /// Replaces the voices above by the three footages below, coloured with the knee lever.
    Booster,
    Booster16,
    Booster8,
    Booster4,
    /// With the booster: a fixed bright colour instead of the knee lever's.
    AllBooster,
}

impl Tab {
    pub const ALL: [Tab; 14] = [
        Tab::Bass16,
        Tab::Strings16,
        Tab::Flute8,
        Tab::Oboe8,
        Tab::Trumpet8,
        Tab::Strings8,
        Tab::Flute4,
        Tab::Piccolo4,
        Tab::Strings4,
        Tab::Booster,
        Tab::Booster16,
        Tab::Booster8,
        Tab::Booster4,
        Tab::AllBooster,
    ];
}

/// Which tabs are down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TabSet(u16);

impl TabSet {
    pub fn with(self, tab: Tab, down: bool) -> Self {
        let bit = 1 << tab as u8;
        Self(if down { self.0 | bit } else { self.0 & !bit })
    }

    pub fn has(self, tab: Tab) -> bool {
        self.0 & (1 << tab as u8) != 0
    }

    pub fn any(self, tabs: &[Tab]) -> bool {
        tabs.iter().any(|&t| self.has(t))
    }

    /// Whether the busbars of 16′, 8′ and 4′ are connected (documented): a voice brings its
    /// footage, and then every voice that is down sounds with it.
    pub fn footages(self) -> [bool; 3] {
        use Tab::*;
        if self.has(Booster) {
            [Booster16, Booster8, Booster4].map(|t| self.has(t))
        } else {
            [
                self.any(&[Bass16, Strings16]),
                self.any(&[Flute8, Oboe8, Trumpet8, Strings8]),
                self.any(&[Flute4, Piccolo4, Strings4]),
            ]
        }
    }
}
