//! The parameters of both organs (C-003). They have ids in common for what they have in common.

use instruments_params::{Class, ParamCell, ParamDesc, ParamTable, Scale};

use crate::{Event, Setting, Tab};

/// Index of the gain in both tables.
pub const GAIN: usize = 0;

const SWITCH: &[&str] = &["Off", "On"];

const fn knob(
    id: u32,
    name: &'static str,
    key: &'static str,
    short: &'static str,
    group: &'static str,
    description: &'static str,
    default: f32,
) -> ParamDesc {
    ParamDesc {
        id,
        name,
        key,
        short,
        description,
        group,
        unit: "",
        labels: &[],
        min: 0.0,
        max: 1.0,
        default,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 2,
        automatable: true,
    }
}

const fn percent(
    id: u32,
    name: &'static str,
    key: &'static str,
    short: &'static str,
    group: &'static str,
    description: &'static str,
    default: f32,
) -> ParamDesc {
    ParamDesc {
        max: 100.0,
        unit: "%",
        decimals: 0,
        ..knob(id, name, key, short, group, description, default)
    }
}

#[allow(clippy::too_many_arguments)]
const fn choice(
    id: u32,
    name: &'static str,
    key: &'static str,
    short: &'static str,
    group: &'static str,
    description: &'static str,
    labels: &'static [&'static str],
    default: f32,
) -> ParamDesc {
    ParamDesc {
        max: (labels.len() - 1) as f32,
        labels,
        decimals: 0,
        ..knob(id, name, key, short, group, description, default)
    }
}

/// A value to experiment with. Most take effect at once and can click, so hosts may not automate
/// them unless the table says otherwise.
const fn expert(
    id: u32,
    name: &'static str,
    key: &'static str,
    short: &'static str,
    group: &'static str,
    description: &'static str,
    setting: Setting,
) -> ParamDesc {
    let (min, max) = setting.range();
    ParamDesc {
        min,
        max,
        class: Class::Recompute,
        automatable: false,
        ..knob(
            id,
            name,
            key,
            short,
            group,
            description,
            setting.default_value(),
        )
    }
}

// Ids are permanent: hosts keep automation and projects by them. The texts' keys share one
// catalogue with the other instruments', hence the prefix.
const fn describe(id: u32) -> ParamDesc {
    match id {
        1 => ParamDesc {
            min: -60.0,
            max: 6.0,
            unit: "dB",
            decimals: 1,
            ..knob(
                1,
                "Gain",
                "combo_gain",
                "Gain",
                "Output",
                "Sets the output level from -60 to +6 dB.",
                0.0,
            )
        },
        2 => ParamDesc {
            min: 415.0,
            max: 466.0,
            unit: "Hz",
            decimals: 1,
            class: Class::Recompute,
            ..knob(
                2,
                "A4",
                "combo_a4",
                "A4",
                "Output",
                "Sets the reference pitch of A above middle C from 415 to 466 Hz.",
                440.0,
            )
        },
        10 => ParamDesc {
            max: 8.0,
            scale: Scale::Integer,
            decimals: 0,
            class: Class::AtStrike,
            ..knob(
                10,
                "Drawbar 16'",
                "combo_drawbar_16",
                "16'",
                "Drawbars",
                "The deepest footage.",
                8.0,
            )
        },
        11 => ParamDesc {
            max: 8.0,
            scale: Scale::Integer,
            decimals: 0,
            class: Class::AtStrike,
            ..knob(
                11,
                "Drawbar 8'",
                "combo_drawbar_8",
                "8'",
                "Drawbars",
                "The written pitch.",
                8.0,
            )
        },
        12 => ParamDesc {
            max: 8.0,
            scale: Scale::Integer,
            decimals: 0,
            class: Class::AtStrike,
            ..knob(
                12,
                "Drawbar 4'",
                "combo_drawbar_4",
                "4'",
                "Drawbars",
                "The octave.",
                8.0,
            )
        },
        13 => ParamDesc {
            max: 8.0,
            scale: Scale::Integer,
            decimals: 0,
            class: Class::AtStrike,
            ..knob(
                13,
                "Drawbar Mixture",
                "combo_drawbar_mixture",
                "Mixture",
                "Drawbars",
                "Several high footages on one drawbar.",
                8.0,
            )
        },
        14 => ParamDesc {
            max: 8.0,
            scale: Scale::Integer,
            decimals: 0,
            class: Class::AtStrike,
            ..knob(
                14,
                "Drawbar Flute",
                "combo_drawbar_flute",
                "Flute",
                "Drawbars",
                "Level of the soft colour, near a sine, for all footages.",
                8.0,
            )
        },
        15 => ParamDesc {
            max: 8.0,
            scale: Scale::Integer,
            decimals: 0,
            class: Class::AtStrike,
            ..knob(
                15,
                "Drawbar Reed",
                "combo_drawbar_reed",
                "Reed",
                "Drawbars",
                "Level of the sharp colour, with all harmonics, for all footages.",
                8.0,
            )
        },
        30 => choice(
            30,
            "Vibrato",
            "combo_vibrato",
            "Vibrato",
            "Vibrato",
            "Lets the pitch of all notes waver together.",
            SWITCH,
            0.0,
        ),
        31 => choice(
            31,
            "Vibrato speed",
            "combo_vibrato_speed",
            "Speed",
            "Vibrato",
            "The tab for a slow or a fast vibrato.",
            &["Slow", "Fast"],
            0.0,
        ),
        32 => choice(
            32,
            "Vibrato depth",
            "combo_vibrato_weight",
            "Depth",
            "Vibrato",
            "The tab for a light or a heavy vibrato.",
            &["Light", "Heavy"],
            1.0,
        ),
        35 => percent(
            35,
            "Volume pedal",
            "combo_pedal",
            "Volume pedal",
            "Expression",
            "The foot pedal for the volume. MIDI controller 11 moves it.",
            100.0,
        ),
        36 => percent(
            36,
            "Knee lever",
            "combo_knee",
            "Knee lever",
            "Expression",
            "Colours the booster's voices from round to sharp. The player moves it with the knee.",
            0.0,
        ),
        37 => percent(
            37,
            "Bass",
            "combo_bass",
            "Bass",
            "Tone",
            "The organ's own bass control.",
            50.0,
        ),
        38 => percent(
            38,
            "Treble",
            "combo_treble",
            "Treble",
            "Tone",
            "The organ's own treble control.",
            50.0,
        ),
        39 => percent(
            39,
            "Bass section level",
            "combo_bass_level",
            "Bass section",
            "Tone",
            "Level of the twelve bass keys, C2 to B2.",
            70.0,
        ),
        40 => choice(
            40,
            "Spring reverb",
            "combo_reverb",
            "Spring reverb",
            "Reverberation",
            "Adds a spring reverberation: a metal box with long springs, as built into larger models.",
            SWITCH,
            0.0,
        ),
        41 => percent(
            41,
            "Reverb depth",
            "combo_reverb_depth",
            "Depth",
            "Reverberation",
            "Sets how much of the reverberation is heard.",
            50.0,
        ),
        42 => choice(
            42,
            "Reverb length",
            "combo_reverb_long",
            "Length",
            "Reverberation",
            "The tab for the reverberation. Long is louder, which makes it seem to last longer.",
            &["Medium", "Long"],
            0.0,
        ),
        50 => choice(
            50,
            "Guitar amplifier",
            "combo_amp",
            "Amplifier",
            "Guitar amplifier",
            "Plays the organ through a valve guitar amplifier and its two speakers instead of its own output.",
            SWITCH,
            0.0,
        ),
        51 => percent(
            51,
            "Amplifier normal",
            "combo_amp_normal",
            "Normal",
            "Guitar amplifier",
            "Volume of the normal channel, which is rounder. The organ plays through both channels.",
            40.0,
        ),
        52 => percent(
            52,
            "Amplifier brilliant",
            "combo_amp_brilliant",
            "Brilliant",
            "Guitar amplifier",
            "Volume of the brilliant channel. Turned up, the amplifier distorts.",
            40.0,
        ),
        53 => percent(
            53,
            "Amplifier bass",
            "combo_amp_bass",
            "Bass",
            "Guitar amplifier",
            "Bass control of the brilliant channel.",
            50.0,
        ),
        54 => percent(
            54,
            "Amplifier treble",
            "combo_amp_treble",
            "Treble",
            "Guitar amplifier",
            "Treble control of the brilliant channel.",
            50.0,
        ),
        55 => percent(
            55,
            "Amplifier cut",
            "combo_amp_cut",
            "Cut",
            "Guitar amplifier",
            "Takes treble away from both channels.",
            30.0,
        ),
        60 => ParamDesc {
            class: Class::AtStrike,
            ..choice(
                60,
                "Bass 16'",
                "combo_tab_bass_16",
                "Bass 16'",
                "Voices",
                "Deep and round.",
                SWITCH,
                0.0,
            )
        },
        61 => ParamDesc {
            class: Class::AtStrike,
            ..choice(
                61,
                "Strings 16'",
                "combo_tab_strings_16",
                "Strings 16'",
                "Voices",
                "Deep and full of harmonics.",
                SWITCH,
                0.0,
            )
        },
        62 => ParamDesc {
            class: Class::AtStrike,
            ..choice(
                62,
                "Flute 8'",
                "combo_tab_flute_8",
                "Flute 8'",
                "Voices",
                "Round, at the written pitch.",
                SWITCH,
                1.0,
            )
        },
        63 => ParamDesc {
            class: Class::AtStrike,
            ..choice(
                63,
                "Oboe 8'",
                "combo_tab_oboe_8",
                "Oboe 8'",
                "Voices",
                "Nasal, at the written pitch.",
                SWITCH,
                0.0,
            )
        },
        64 => ParamDesc {
            class: Class::AtStrike,
            ..choice(
                64,
                "Trumpet 8'",
                "combo_tab_trumpet_8",
                "Trumpet 8'",
                "Voices",
                "Bright and nasal, at the written pitch.",
                SWITCH,
                0.0,
            )
        },
        65 => ParamDesc {
            class: Class::AtStrike,
            ..choice(
                65,
                "Strings 8'",
                "combo_tab_strings_8",
                "Strings 8'",
                "Voices",
                "Full of harmonics, at the written pitch.",
                SWITCH,
                1.0,
            )
        },
        66 => ParamDesc {
            class: Class::AtStrike,
            ..choice(
                66,
                "Flute 4'",
                "combo_tab_flute_4",
                "Flute 4'",
                "Voices",
                "Round, an octave higher.",
                SWITCH,
                0.0,
            )
        },
        67 => ParamDesc {
            class: Class::AtStrike,
            ..choice(
                67,
                "Piccolo 4'",
                "combo_tab_piccolo_4",
                "Piccolo 4'",
                "Voices",
                "Thin and high.",
                SWITCH,
                0.0,
            )
        },
        68 => ParamDesc {
            class: Class::AtStrike,
            ..choice(
                68,
                "Strings 4'",
                "combo_tab_strings_4",
                "Strings 4'",
                "Voices",
                "Full of harmonics, an octave higher.",
                SWITCH,
                0.0,
            )
        },
        69 => ParamDesc {
            class: Class::AtStrike,
            ..choice(
                69,
                "Booster",
                "combo_tab_booster",
                "Booster",
                "Booster",
                "Replaces the voices by the three booster footages, which the knee lever colours.",
                SWITCH,
                0.0,
            )
        },
        70 => ParamDesc {
            class: Class::AtStrike,
            ..choice(
                70,
                "Booster 16'",
                "combo_tab_booster_16",
                "Booster 16'",
                "Booster",
                "The booster's deep footage.",
                SWITCH,
                0.0,
            )
        },
        71 => ParamDesc {
            class: Class::AtStrike,
            ..choice(
                71,
                "Booster 8'",
                "combo_tab_booster_8",
                "Booster 8'",
                "Booster",
                "The booster's footage at the written pitch.",
                SWITCH,
                0.0,
            )
        },
        72 => ParamDesc {
            class: Class::AtStrike,
            ..choice(
                72,
                "Booster 4'",
                "combo_tab_booster_4",
                "Booster 4'",
                "Booster",
                "The booster's high footage.",
                SWITCH,
                0.0,
            )
        },
        73 => ParamDesc {
            class: Class::AtStrike,
            ..choice(
                73,
                "All booster",
                "combo_tab_all_booster",
                "All booster",
                "Booster",
                "Gives the booster a fixed bright colour instead of the knee lever's.",
                SWITCH,
                0.0,
            )
        },
        100 => expert(
            100,
            "Oscillator tuning",
            "combo_tuning",
            "Tuning",
            "Generator",
            "How far the twelve oscillators are out of tune, as a factor.",
            Setting::Tuning,
        ),
        101 => ParamDesc {
            class: Class::Smoothed,
            automatable: true,
            ..expert(
                101,
                "Vibrato rate factor",
                "combo_vibrato_rate",
                "Vibrato rate",
                "Generator",
                "Speed of the vibrato, as a factor: the trimmer inside the organ.",
                Setting::VibratoRate,
            )
        },
        102 => ParamDesc {
            class: Class::Smoothed,
            automatable: true,
            ..expert(
                102,
                "Vibrato depth factor",
                "combo_vibrato_depth",
                "Vibrato depth",
                "Generator",
                "Depth of the vibrato, as a factor.",
                Setting::VibratoDepth,
            )
        },
        103 => ParamDesc {
            class: Class::AtStrike,
            automatable: true,
            ..expert(
                103,
                "Contact spread",
                "combo_contact_spread",
                "Contact spread",
                "Circuit",
                "Time between a key's contacts, as a factor. For the next key.",
                Setting::ContactSpread,
            )
        },
        104 => expert(
            104,
            "Isolating resistors",
            "combo_isolator",
            "Isolators",
            "Circuit",
            "Resistors between the generators and the key contacts, as a factor. With small ones, chords load the circuit more.",
            Setting::Isolator,
        ),
        105 => expert(
            105,
            "Coil loss",
            "combo_coil_loss",
            "Coil loss",
            "Circuit",
            "Loss of the coils in the voices, as a factor. Less makes oboe and trumpet more nasal.",
            Setting::CoilLoss,
        ),
        106 => ParamDesc {
            scale: Scale::Log,
            unit: "kΩ",
            decimals: 1,
            ..expert(
                106,
                "Trumpet resistor",
                "combo_trumpet_resistor",
                "Trumpet resistor",
                "Circuit",
                "Resistor in the trumpet's filter. The maker's drawings have 4.7 and 47 kilohms.",
                Setting::TrumpetResistor,
            )
        },
        107 => expert(
            107,
            "Spring ring",
            "combo_spring_ring",
            "Spring ring",
            "Springs",
            "How long the springs ring, as a factor.",
            Setting::SpringRing,
        ),
        108 => expert(
            108,
            "Spring speed",
            "combo_spring_speed",
            "Spring speed",
            "Springs",
            "How fast the waves run along the springs, as a factor.",
            Setting::SpringSpeed,
        ),
        109 => expert(
            109,
            "Amplifier input",
            "combo_amp_input",
            "Input",
            "Amplifier circuit",
            "Level from the organ into the guitar amplifier, as a factor.",
            Setting::AmpInput,
        ),
        110 => expert(
            110,
            "Amplifier sag",
            "combo_amp_sag",
            "Sag",
            "Amplifier circuit",
            "How far the amplifier's supply gives way when it is loud, as a factor.",
            Setting::AmpSag,
        ),
        111 => ParamDesc {
            class: Class::Smoothed,
            automatable: true,
            ..expert(
                111,
                "Speaker share",
                "combo_speaker",
                "Speaker",
                "Amplifier circuit",
                "From the signal at the speaker terminals, 0, to the sound of the speakers, 1.",
                Setting::Speaker,
            )
        },
        _ => panic!("no such parameter"),
    }
}

const fn table<const N: usize>(ids: [u32; N]) -> [ParamDesc; N] {
    let mut all = [describe(1); N];
    let mut i = 0;
    while i < N {
        all[i] = describe(ids[i]);
        i += 1;
    }
    all
}

const DRAWBAR_ROWS: [ParamDesc; 28] = table([
    1, 2, 10, 11, 12, 13, 14, 15, 30, 35, 40, 41, 50, 51, 52, 53, 54, 55, 100, 101, 102, 103, 104,
    107, 108, 109, 110, 111,
]);
const TAB_ROWS: [ParamDesc; 45] = table([
    1, 2, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 30, 31, 32, 35, 36, 37, 38, 39,
    40, 41, 42, 50, 51, 52, 53, 54, 55, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111,
]);

pub const DRAWBAR_PARAMETERS: ParamTable = ParamTable::new(&DRAWBAR_ROWS);
pub const TAB_PARAMETERS: ParamTable = ParamTable::new(&TAB_ROWS);

/// Index of the parameter with this id, which must exist.
pub const fn index(table: ParamTable, id: u32) -> usize {
    let rows = table.entries();
    let mut i = 0;
    while rows[i].id != id {
        i += 1;
    }
    i
}

/// Id of the volume pedal in both tables.
pub const PEDAL_ID: u32 = 35;
/// Switches the vibrato.
pub const VIBRATO_ID: u32 = 30;

/// What a parameter tells the engine. `None` for the gain, which the front end smooths and sends
/// itself.
pub(crate) fn event(cell: &ParamCell) -> Option<Event> {
    let x = cell.applied_value();
    let on = x >= 0.5;
    let part = x / 100.0;
    Some(match cell.desc().id {
        2 => Event::Tune(1200.0 * (x / 440.0).log2()),
        id @ 10..16 => Event::Drawbar {
            index: (id - 10) as u8,
            step: x as u8,
        },
        30 => Event::Vibrato(on),
        31 => Event::VibratoFast(on),
        32 => Event::VibratoHeavy(on),
        PEDAL_ID => Event::Pedal(part),
        36 => Event::Knee(part),
        37 => Event::Bass(part),
        38 => Event::Treble(part),
        39 => Event::BassLevel(part),
        40 => Event::Reverb(on),
        41 => Event::ReverbDepth(part),
        42 => Event::ReverbLong(on),
        50 => Event::Amp(on),
        51 => Event::AmpNormal(part),
        52 => Event::AmpBrilliant(part),
        53 => Event::AmpBass(part),
        54 => Event::AmpTreble(part),
        55 => Event::AmpCut(part),
        id @ 60..74 => Event::Tab {
            tab: Tab::ALL[(id - 60) as usize],
            down: on,
        },
        100 => Event::Set(Setting::Tuning, x),
        101 => Event::Set(Setting::VibratoRate, x),
        102 => Event::Set(Setting::VibratoDepth, x),
        103 => Event::Set(Setting::ContactSpread, x),
        104 => Event::Set(Setting::Isolator, x),
        105 => Event::Set(Setting::CoilLoss, x),
        106 => Event::Set(Setting::TrumpetResistor, x),
        107 => Event::Set(Setting::SpringRing, x),
        108 => Event::Set(Setting::SpringSpeed, x),
        109 => Event::Set(Setting::AmpInput, x),
        110 => Event::Set(Setting::AmpSag, x),
        111 => Event::Set(Setting::Speaker, x),
        _ => return None,
    })
}

/// Every text of both organs, each once.
pub fn text_pairs() -> impl Iterator<Item = (String, &'static str)> {
    let own = DRAWBAR_ROWS
        .iter()
        .filter(|row| TAB_ROWS.iter().all(|other| other.id != row.id));
    TAB_ROWS
        .iter()
        .chain(own)
        .flat_map(|desc| desc.text_pairs("param"))
}
