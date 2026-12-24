//! The organ's parameters (Spec 005): stops, couplers, wind, tuning and room.

use instruments_params::{Class, ParamCell, ParamDesc, ParamTable, Scale};

use crate::dsp::Settings;
use crate::keys::{Division, MANUAL_KEYS};

/// A drawstop: one or more ranks of pipes on one keyboard.
#[derive(Clone, Copy, Debug)]
pub struct Stop {
    /// The stop's name in the model file.
    pub rank: &'static str,
    /// The label on the knob.
    pub name: &'static str,
    pub division: Division,
}

pub const STOPS: [Stop; 15] = [
    Stop {
        rank: "great_principal_8",
        name: "Principal 8'",
        division: Division::Great,
    },
    Stop {
        rank: "great_gedackt_8",
        name: "Gedackt 8'",
        division: Division::Great,
    },
    Stop {
        rank: "great_octave_4",
        name: "Octave 4'",
        division: Division::Great,
    },
    Stop {
        rank: "great_quint_2_2_3",
        name: "Quint 2 2/3'",
        division: Division::Great,
    },
    Stop {
        rank: "great_superoctave_2",
        name: "Superoctave 2'",
        division: Division::Great,
    },
    Stop {
        rank: "great_mixture_3",
        name: "Mixture III",
        division: Division::Great,
    },
    Stop {
        rank: "great_trumpet_8",
        name: "Trumpet 8'",
        division: Division::Great,
    },
    Stop {
        rank: "swell_flute_8",
        name: "Flute 8'",
        division: Division::Swell,
    },
    Stop {
        rank: "swell_salicional_8",
        name: "Salicional 8'",
        division: Division::Swell,
    },
    Stop {
        rank: "swell_celeste_8",
        name: "Voix céleste 8'",
        division: Division::Swell,
    },
    Stop {
        rank: "swell_flute_4",
        name: "Flute 4'",
        division: Division::Swell,
    },
    Stop {
        rank: "swell_oboe_8",
        name: "Oboe 8'",
        division: Division::Swell,
    },
    Stop {
        rank: "pedal_subbass_16",
        name: "Subbass 16'",
        division: Division::Pedal,
    },
    Stop {
        rank: "pedal_octave_8",
        name: "Octave bass 8'",
        division: Division::Pedal,
    },
    Stop {
        rank: "pedal_posaune_16",
        name: "Posaune 16'",
        division: Division::Pedal,
    },
];
pub const COUPLERS: usize = 3;

pub const GAIN: usize = 0;
pub const FIRST_STOP: usize = 1;
pub const FIRST_COUPLER: usize = 16;
pub const EXPRESSION: usize = 19;
pub const TREMULANT: usize = 20;
pub const TREMULANT_RATE: usize = 21;
pub const TREMULANT_DEPTH: usize = 22;
pub const WIND: usize = 23;
pub const TOUCH: usize = 24;
pub const BREATH: usize = 25;
pub const SPREAD: usize = 26;
pub const A4: usize = 27;
pub const TEMPERAMENT: usize = 28;
pub const ROOT: usize = 29;
pub const ROOM: usize = 30;
pub const ROOM_LEVEL: usize = 31;
/// Whether the organ follows an MTS-ESP master.
pub const MTS: usize = 32;
pub const PARAM_COUNT: usize = 33;

const SWITCH: &[&str] = &["Off", "On"];
const TEMPERAMENT_LABELS: &[&str] = &[
    "Equal",
    "¼-comma meantone",
    "Werckmeister III",
    "Kirnberger III",
    "Vallotti",
];
const ROOT_LABELS: &[&str] = &[
    "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
];

/// Deviations from equal temperament in cents, C first at 0. The same tables as the piano's
/// (T-018, with the sources).
const TEMPERAMENTS: [[f64; 12]; 5] = [
    [0.0; 12],
    [
        0.0, -24.0, -6.8, 10.3, -13.7, 3.4, -20.5, -3.4, -27.4, -10.3, 6.8, -17.1,
    ],
    [
        0.0, -9.8, -7.8, -5.9, -9.8, -2.0, -11.7, -3.9, -7.8, -11.7, -3.9, -7.8,
    ],
    [
        0.0, -9.8, -6.8, -5.9, -13.7, -2.0, -9.8, -3.4, -7.8, -10.3, -3.9, -11.7,
    ],
    [
        0.0, -5.865, -3.910, -1.955, -7.820, 1.955, -7.820, -1.955, -3.910, -5.865, 0.0, -9.775,
    ],
];

/// The temperament moved to `root`, with A unchanged, so that A4 keeps its reference pitch.
fn temperament(index: usize, root: usize) -> [f64; 12] {
    let table = &TEMPERAMENTS[index.min(TEMPERAMENTS.len() - 1)];
    let at = |class: usize| table[(class + 12 - root % 12) % 12];
    std::array::from_fn(|class| at(class) - at(9))
}

// The texts' keys share one catalogue with the piano's, hence the prefix where both instruments
// have a control of that name with other words. IDs are stable forever. Hosts store automation and state by id.
const DESCRIPTIONS: [ParamDesc; PARAM_COUNT] = [
    ParamDesc {
        id: 1,
        name: "Gain",
        key: "pipe_organ_gain",
        short: "Gain",
        description: "Sets the output level from -60 to +6 dB.",
        group: "Output",
        unit: "dB",
        labels: &[],
        min: -60.0,
        max: 6.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 1,
        automatable: true,
    },
    ParamDesc {
        id: 10,
        name: "Great Principal 8'",
        key: "great_principal_8",
        short: "Principal 8'",
        description: "The foundation of the Great: open metal pipes of medium width.",
        group: "Great",
        unit: "",
        labels: SWITCH,
        min: 0.0,
        max: 1.0,
        default: 1.0,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 11,
        name: "Great Gedackt 8'",
        key: "great_gedackt_8",
        short: "Gedackt 8'",
        description: "Stopped pipes: soft and hollow, without even harmonics.",
        group: "Great",
        unit: "",
        labels: SWITCH,
        min: 0.0,
        max: 1.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 12,
        name: "Great Octave 4'",
        key: "great_octave_4",
        short: "Octave 4'",
        description: "Principal pipes an octave higher.",
        group: "Great",
        unit: "",
        labels: SWITCH,
        min: 0.0,
        max: 1.0,
        default: 1.0,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 13,
        name: "Great Quint 2 2/3'",
        key: "great_quint",
        short: "Quint 2 2/3'",
        description: "Principal pipes a twelfth higher: they colour the 8' sound.",
        group: "Great",
        unit: "",
        labels: SWITCH,
        min: 0.0,
        max: 1.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 14,
        name: "Great Superoctave 2'",
        key: "great_superoctave_2",
        short: "Superoctave 2'",
        description: "Principal pipes two octaves higher.",
        group: "Great",
        unit: "",
        labels: SWITCH,
        min: 0.0,
        max: 1.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 15,
        name: "Great Mixture III",
        key: "great_mixture",
        short: "Mixture III",
        description: "Three small principal ranks per key in octaves and fifths. They repeat an octave lower as the keys rise.",
        group: "Great",
        unit: "",
        labels: SWITCH,
        min: 0.0,
        max: 1.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 16,
        name: "Great Trumpet 8'",
        key: "great_trumpet_8",
        short: "Trumpet 8'",
        description: "Reed pipes with wide conical resonators: loud and bright.",
        group: "Great",
        unit: "",
        labels: SWITCH,
        min: 0.0,
        max: 1.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 17,
        name: "Swell Flute 8'",
        key: "swell_flute_8",
        short: "Flute 8'",
        description: "Wide open pipes: round and soft.",
        group: "Swell",
        unit: "",
        labels: SWITCH,
        min: 0.0,
        max: 1.0,
        default: 1.0,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 18,
        name: "Swell Salicional 8'",
        key: "swell_salicional_8",
        short: "Salicional 8'",
        description: "Narrow open pipes with a string-like tone.",
        group: "Swell",
        unit: "",
        labels: SWITCH,
        min: 0.0,
        max: 1.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 19,
        name: "Swell Voix céleste 8'",
        key: "swell_celeste_8",
        short: "Voix céleste 8'",
        description: "A second string rank tuned 9 cents sharp. With the Salicional it beats slowly.",
        group: "Swell",
        unit: "",
        labels: SWITCH,
        min: 0.0,
        max: 1.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 20,
        name: "Swell Flute 4'",
        key: "swell_flute_4",
        short: "Flute 4'",
        description: "Flute pipes an octave higher.",
        group: "Swell",
        unit: "",
        labels: SWITCH,
        min: 0.0,
        max: 1.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 21,
        name: "Swell Oboe 8'",
        key: "swell_oboe_8",
        short: "Oboe 8'",
        description: "Reed pipes with narrow conical resonators: softer and more nasal than the trumpet.",
        group: "Swell",
        unit: "",
        labels: SWITCH,
        min: 0.0,
        max: 1.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 22,
        name: "Pedal Subbass 16'",
        key: "pedal_subbass_16",
        short: "Subbass 16'",
        description: "Large stopped pipes an octave below the written pitch.",
        group: "Pedal",
        unit: "",
        labels: SWITCH,
        min: 0.0,
        max: 1.0,
        default: 1.0,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 23,
        name: "Pedal Octave bass 8'",
        key: "pedal_octave_bass_8",
        short: "Octave bass 8'",
        description: "Principal pipes at the written pitch.",
        group: "Pedal",
        unit: "",
        labels: SWITCH,
        min: 0.0,
        max: 1.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 24,
        name: "Pedal Posaune 16'",
        key: "pedal_posaune_16",
        short: "Posaune 16'",
        description: "Reed pipes an octave below the written pitch.",
        group: "Pedal",
        unit: "",
        labels: SWITCH,
        min: 0.0,
        max: 1.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 30,
        name: "Swell to Great",
        key: "swell_to_great",
        short: "Swell to Great",
        description: "Keys of the Great also play the Swell's stops.",
        group: "Couplers",
        unit: "",
        labels: SWITCH,
        min: 0.0,
        max: 1.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 31,
        name: "Great to Pedal",
        key: "great_to_pedal",
        short: "Great to Pedal",
        description: "Keys of the Pedal also play the Great's stops.",
        group: "Couplers",
        unit: "",
        labels: SWITCH,
        min: 0.0,
        max: 1.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 32,
        name: "Swell to Pedal",
        key: "swell_to_pedal",
        short: "Swell to Pedal",
        description: "Keys of the Pedal also play the Swell's stops.",
        group: "Couplers",
        unit: "",
        labels: SWITCH,
        min: 0.0,
        max: 1.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 40,
        name: "Swell expression",
        key: "expression",
        short: "Swell box",
        description: "Opens the shutters of the box around the Swell's pipes. Closed, the Swell is softer and duller. The expression pedal (MIDI controller 11) moves it.",
        group: "Expression",
        unit: "%",
        labels: &[],
        min: 0.0,
        max: 100.0,
        default: 100.0,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 41,
        name: "Tremulant",
        key: "tremulant",
        short: "Tremulant",
        description: "Lets the Swell's wind pulse, so that its pipes tremble in loudness and a little in pitch.",
        group: "Expression",
        unit: "",
        labels: SWITCH,
        min: 0.0,
        max: 1.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 42,
        name: "Tremulant rate",
        key: "tremulant_rate",
        short: "Tremulant rate",
        description: "Sets how often the tremulant pulses.",
        group: "Expression",
        unit: "Hz",
        labels: &[],
        min: 3.0,
        max: 8.0,
        default: 5.5,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 1,
        automatable: true,
    },
    ParamDesc {
        id: 43,
        name: "Tremulant depth",
        key: "tremulant_depth",
        short: "Tremulant depth",
        description: "Sets how strongly the tremulant pulses. 100 % swings the wind pressure by 15 % each way.",
        group: "Expression",
        unit: "%",
        labels: &[],
        min: 0.0,
        max: 100.0,
        default: 60.0,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 50,
        name: "Wind flexibility",
        key: "wind",
        short: "Wind flexibility",
        description: "Sets how far the wind pressure gives way when many pipes speak at once. 0 % is a rigid modern wind.",
        group: "Wind",
        unit: "%",
        labels: &[],
        min: 0.0,
        max: 100.0,
        default: 30.0,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 51,
        name: "Touch",
        key: "touch",
        short: "Touch",
        description: "Sets how much a slow key opens its valve more slowly. At 0 % every key opens alike.",
        group: "Wind",
        unit: "%",
        labels: &[],
        min: 0.0,
        max: 100.0,
        default: 50.0,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 52,
        name: "Breath noise",
        key: "breath",
        short: "Breath noise",
        description: "Scales the noise of the wind in the flue pipes' mouths. At 0 % the pipes still speak, but without the noise.",
        group: "Pipes",
        unit: "%",
        labels: &[],
        min: 0.0,
        max: 200.0,
        default: 100.0,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 53,
        name: "Detuning",
        key: "detuning",
        short: "Detuning",
        description: "Sets the largest random deviation of each pipe from its pitch. A freshly tuned organ is within about one cent.",
        group: "Pipes",
        unit: "ct",
        labels: &[],
        min: 0.0,
        max: 10.0,
        default: 1.0,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 1,
        automatable: true,
    },
    ParamDesc {
        id: 2,
        name: "A4",
        key: "pipe_organ_a4",
        short: "A4",
        description: "Sets the reference pitch of A above middle C from 415 to 466 Hz.",
        group: "Tuning",
        unit: "Hz",
        labels: &[],
        min: 415.0,
        max: 466.0,
        default: 440.0,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 1,
        automatable: true,
    },
    ParamDesc {
        id: 3,
        name: "Temperament",
        key: "pipe_organ_temperament",
        short: "Temperament",
        description: "Selects how the octave is divided. The historical temperaments make common keys purer and remote keys harsher.",
        group: "Tuning",
        unit: "",
        labels: TEMPERAMENT_LABELS,
        min: 0.0,
        max: 4.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 4,
        name: "Temperament root",
        key: "pipe_organ_root",
        short: "Root",
        description: "Selects the key the historical temperaments start from.",
        group: "Tuning",
        unit: "",
        labels: ROOT_LABELS,
        min: 0.0,
        max: 11.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 60,
        name: "Room",
        key: "pipe_organ_room",
        short: "Room",
        description: "Places the organ in a small church. Off, it sounds without any reverberation, for a reverberation of your own.",
        group: "Room",
        unit: "",
        labels: SWITCH,
        min: 0.0,
        max: 1.0,
        default: 1.0,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 61,
        name: "Room level",
        key: "pipe_organ_room_level",
        short: "Room level",
        description: "Sets the level of the reverberation.",
        group: "Room",
        unit: "dB",
        labels: &[],
        min: -24.0,
        max: 12.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 1,
        automatable: true,
    },
    // Text and key are the piano's, so that they share its translations.
    ParamDesc {
        id: 5,
        name: "MTS-ESP",
        key: "mts_esp",
        short: "MTS-ESP",
        description: "Turn external tuning on or off. With MTS-ESP on, a connected master supplies the note pitches and can filter notes.",
        group: "Tuning",
        unit: "",
        labels: SWITCH,
        min: 0.0,
        max: 1.0,
        default: 1.0,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
];

pub const PARAMETERS: ParamTable = ParamTable::new(&DESCRIPTIONS);

/// Reads the engine's settings from the parameter cells, in the organ's own tuning. Real-time safe.
pub fn settings(cells: &[ParamCell]) -> Settings {
    let value = |i: usize| cells[i].applied_value();
    let on = |i: usize| value(i) >= 0.5;
    Settings {
        stops: std::array::from_fn(|i| on(FIRST_STOP + i)),
        couplers: std::array::from_fn(|i| on(FIRST_COUPLER + i)),
        expression: value(EXPRESSION) / 100.0,
        tremulant: on(TREMULANT),
        tremulant_hz: value(TREMULANT_RATE),
        tremulant_depth: value(TREMULANT_DEPTH) / 100.0,
        flexibility: value(WIND) / 100.0,
        touch: value(TOUCH) / 100.0,
        breath: value(BREATH) / 100.0,
        spread: value(SPREAD),
        a4: f64::from(value(A4)),
        temperament: temperament(value(TEMPERAMENT) as usize, value(ROOT) as usize),
        notes: [0.0; MANUAL_KEYS],
        room: on(ROOM),
        room_level: ROOM_GAIN * instruments_dsp::db_to_gain(value(ROOM_LEVEL)),
    }
}

/// The reverberation's energy relative to the direct sound at *Room level* 0 dB, as a linear
/// gain. Voicing: a seat near the organ, where pipes and room are about equally loud.
const ROOM_GAIN: f32 = 0.8;

impl Default for Settings {
    fn default() -> Self {
        settings(instruments_params::ParamStore::new(PARAMETERS).cells())
    }
}

/// Every text the editor shows, for the catalogue, without the one it shares with the piano.
pub fn text_pairs() -> impl Iterator<Item = (String, &'static str)> {
    DESCRIPTIONS
        .iter()
        .filter(|desc| desc.key != "mts_esp")
        .flat_map(|desc| desc.text_pairs("param"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_and_parameters_are_in_the_same_order() {
        for (stop, desc) in STOPS.iter().zip(&DESCRIPTIONS[FIRST_STOP..]) {
            assert_eq!(stop.name, desc.short);
            assert_eq!(stop.division.name(), desc.group);
        }
        assert_eq!(DESCRIPTIONS[FIRST_COUPLER].key, "swell_to_great");
        assert_eq!(DESCRIPTIONS[FIRST_COUPLER + 1].key, "great_to_pedal");
        assert_eq!(DESCRIPTIONS[FIRST_COUPLER + 2].key, "swell_to_pedal");
    }

    #[test]
    fn a_temperament_keeps_a_and_follows_its_root() {
        for t in 0..TEMPERAMENTS.len() {
            for root in 0..12 {
                assert_eq!(temperament(t, root)[9], 0.0);
            }
        }
        // ¼-comma meantone on C: C to E is a pure third, 386.3 cents (tables are rounded).
        let m = temperament(1, 0);
        assert!((400.0 + m[4] - m[0] - 386.3).abs() < 0.1);
        let d = temperament(1, 2);
        assert!((400.0 + d[6] - d[2] - 386.3).abs() < 0.1, "on D: D to F#");
    }
}
