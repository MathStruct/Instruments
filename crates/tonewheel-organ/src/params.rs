//! The organ's parameters (H-005): what is on the console, the speaker, and on a page of its own
//! every [`Setting`] to experiment with.

use instruments_params::{Class, ParamCell, ParamDesc, ParamTable, Scale};

use crate::model::PRESETS;
use crate::{Event, Manual, Preset, Setting, Vibrato};

pub const GAIN: usize = 0;
pub const A4: usize = 1;
pub const UPPER: usize = 2;
pub const LOWER: usize = 11;
pub const PEDALS: usize = 20;
pub const PERCUSSION: usize = 22;
pub const VIBRATO: usize = 26;
pub const VIBRATO_UPPER: usize = 27;
pub const VIBRATO_LOWER: usize = 28;
pub const EXPRESSION: usize = 29;
pub const DRIVE_INDEX: usize = 30;
pub const CLICK_INDEX: usize = 31;
pub const AGE: usize = 32;
pub const NOISE: usize = 33;
pub const ROTARY: usize = 34;
pub const ROTARY_SPEED: usize = 35;
pub const ROTARY_BRAKE: usize = 36;
pub const BALANCE: usize = 37;
pub const MIC_DISTANCE: usize = 38;
pub const MIC_SPREAD: usize = 39;
pub const MOTOR: usize = 40;
pub const PRESET_UPPER: usize = 41;
pub const PRESET_LOWER: usize = 42;
pub const FIRST_SETTING: usize = 43;
pub const PARAM_COUNT: usize = FIRST_SETTING + Setting::ALL.len();

const SWITCH: &[&str] = &["Off", "On"];
const PRESET_KEYS: [[&str; 11]; 2] = [preset_labels(0), preset_labels(1)];

/// The drawbars, silence, then the nine fixed tones.
const fn preset_labels(manual: usize) -> [&'static str; 11] {
    let mut out = ["Drawbars", "Cancel", "", "", "", "", "", "", "", "", ""];
    let mut i = 0;
    while i < 9 {
        out[i + 2] = PRESETS[manual][i].1;
        i += 1;
    }
    out
}

const VIBRATOS: [Vibrato; 6] = [
    Vibrato::V1,
    Vibrato::V2,
    Vibrato::V3,
    Vibrato::C1,
    Vibrato::C2,
    Vibrato::C3,
];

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

/// Nine detents, as on the console; the level glides from one to the next.
const fn drawbar(
    id: u32,
    name: &'static str,
    key: &'static str,
    short: &'static str,
    group: &'static str,
    description: &'static str,
    default: f32,
) -> ParamDesc {
    ParamDesc {
        max: 8.0,
        scale: Scale::Integer,
        decimals: 0,
        ..knob(id, name, key, short, group, description, default)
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
const DESCRIPTIONS: [ParamDesc; PARAM_COUNT] = [
    ParamDesc {
        min: -60.0,
        max: 6.0,
        unit: "dB",
        decimals: 1,
        ..knob(
            1,
            "Gain",
            "tonewheel_gain",
            "Gain",
            "Output",
            "Sets the output level from -60 to +6 dB.",
            0.0,
        )
    },
    ParamDesc {
        min: 415.0,
        max: 466.0,
        unit: "Hz",
        decimals: 1,
        class: Class::Recompute,
        ..knob(
            2,
            "A4",
            "tonewheel_a4",
            "A4",
            "Output",
            "Sets the reference pitch of A above middle C from 415 to 466 Hz: the speed of the shaft that turns all wheels.",
            440.0,
        )
    },
    drawbar(
        10,
        "Upper 16'",
        "tonewheel_upper_16",
        "16'",
        "Upper manual",
        "Level of the sub-octave on the upper manual, in nine steps.",
        8.0,
    ),
    drawbar(
        11,
        "Upper 5 1/3'",
        "tonewheel_upper_5_1_3",
        "5 1/3'",
        "Upper manual",
        "Level of the fifth above the 8' on the upper manual, in nine steps.",
        8.0,
    ),
    drawbar(
        12,
        "Upper 8'",
        "tonewheel_upper_8",
        "8'",
        "Upper manual",
        "Level of the written pitch on the upper manual, in nine steps.",
        8.0,
    ),
    drawbar(
        13,
        "Upper 4'",
        "tonewheel_upper_4",
        "4'",
        "Upper manual",
        "Level of the octave on the upper manual, in nine steps.",
        0.0,
    ),
    drawbar(
        14,
        "Upper 2 2/3'",
        "tonewheel_upper_2_2_3",
        "2 2/3'",
        "Upper manual",
        "Level of the twelfth on the upper manual, in nine steps.",
        0.0,
    ),
    drawbar(
        15,
        "Upper 2'",
        "tonewheel_upper_2",
        "2'",
        "Upper manual",
        "Level of two octaves up on the upper manual, in nine steps.",
        0.0,
    ),
    drawbar(
        16,
        "Upper 1 3/5'",
        "tonewheel_upper_1_3_5",
        "1 3/5'",
        "Upper manual",
        "Level of two octaves and a third up on the upper manual, in nine steps.",
        0.0,
    ),
    drawbar(
        17,
        "Upper 1 1/3'",
        "tonewheel_upper_1_1_3",
        "1 1/3'",
        "Upper manual",
        "Level of two octaves and a fifth up on the upper manual, in nine steps.",
        0.0,
    ),
    drawbar(
        18,
        "Upper 1'",
        "tonewheel_upper_1",
        "1'",
        "Upper manual",
        "Level of three octaves up on the upper manual, in nine steps.",
        0.0,
    ),
    drawbar(
        20,
        "Lower 16'",
        "tonewheel_lower_16",
        "16'",
        "Lower manual",
        "Level of the sub-octave on the lower manual, in nine steps.",
        8.0,
    ),
    drawbar(
        21,
        "Lower 5 1/3'",
        "tonewheel_lower_5_1_3",
        "5 1/3'",
        "Lower manual",
        "Level of the fifth above the 8' on the lower manual, in nine steps.",
        0.0,
    ),
    drawbar(
        22,
        "Lower 8'",
        "tonewheel_lower_8",
        "8'",
        "Lower manual",
        "Level of the written pitch on the lower manual, in nine steps.",
        8.0,
    ),
    drawbar(
        23,
        "Lower 4'",
        "tonewheel_lower_4",
        "4'",
        "Lower manual",
        "Level of the octave on the lower manual, in nine steps.",
        0.0,
    ),
    drawbar(
        24,
        "Lower 2 2/3'",
        "tonewheel_lower_2_2_3",
        "2 2/3'",
        "Lower manual",
        "Level of the twelfth on the lower manual, in nine steps.",
        0.0,
    ),
    drawbar(
        25,
        "Lower 2'",
        "tonewheel_lower_2",
        "2'",
        "Lower manual",
        "Level of two octaves up on the lower manual, in nine steps.",
        0.0,
    ),
    drawbar(
        26,
        "Lower 1 3/5'",
        "tonewheel_lower_1_3_5",
        "1 3/5'",
        "Lower manual",
        "Level of two octaves and a third up on the lower manual, in nine steps.",
        0.0,
    ),
    drawbar(
        27,
        "Lower 1 1/3'",
        "tonewheel_lower_1_1_3",
        "1 1/3'",
        "Lower manual",
        "Level of two octaves and a fifth up on the lower manual, in nine steps.",
        0.0,
    ),
    drawbar(
        28,
        "Lower 1'",
        "tonewheel_lower_1",
        "1'",
        "Lower manual",
        "Level of three octaves up on the lower manual, in nine steps.",
        0.0,
    ),
    drawbar(
        30,
        "Pedal 16'",
        "tonewheel_pedal_16",
        "16'",
        "Pedals",
        "Level of the pedals' deep drawbar.",
        6.0,
    ),
    drawbar(
        31,
        "Pedal 8'",
        "tonewheel_pedal_8",
        "8'",
        "Pedals",
        "Level of the pedals' upper drawbar.",
        4.0,
    ),
    choice(
        40,
        "Percussion",
        "tonewheel_percussion",
        "Percussion",
        "Percussion",
        "Adds a short tone at the start of notes on the upper manual. It sounds again only after all keys were up.",
        SWITCH,
        0.0,
    ),
    choice(
        41,
        "Percussion volume",
        "tonewheel_percussion_volume",
        "Volume",
        "Percussion",
        "Normal is louder and turns the upper drawbars down a little, as in the original.",
        &["Normal", "Soft"],
        0.0,
    ),
    choice(
        42,
        "Percussion decay",
        "tonewheel_percussion_decay",
        "Decay",
        "Percussion",
        "Sets how quickly the percussion dies away.",
        &["Slow", "Fast"],
        1.0,
    ),
    choice(
        43,
        "Percussion harmonic",
        "tonewheel_percussion_harmonic",
        "Harmonic",
        "Percussion",
        "Second sounds an octave above the note, third a twelfth.",
        &["Second", "Third"],
        1.0,
    ),
    choice(
        50,
        "Vibrato type",
        "tonewheel_vibrato",
        "Type",
        "Vibrato",
        "V1 to V3 are vibratos of growing depth. C1 to C3 mix in the still sound, which makes a chorus.",
        &["V1", "V2", "V3", "C1", "C2", "C3"],
        5.0,
    ),
    choice(
        51,
        "Vibrato upper",
        "tonewheel_vibrato_upper",
        "Upper manual",
        "Vibrato",
        "Sends the upper manual through the vibrato.",
        SWITCH,
        0.0,
    ),
    choice(
        52,
        "Vibrato lower",
        "tonewheel_vibrato_lower",
        "Lower manual",
        "Vibrato",
        "Sends the lower manual and the pedals through the vibrato.",
        SWITCH,
        0.0,
    ),
    percent(
        60,
        "Expression",
        "tonewheel_expression",
        "Expression",
        "Expression",
        "The volume pedal. Closed, the middle goes down more than bass and treble. MIDI controller 11 moves it.",
        100.0,
    ),
    percent(
        61,
        "Drive",
        "tonewheel_drive",
        "Drive",
        "Expression",
        "Drives the speaker's valve amplifier from clean to heavily overdriven.",
        27.0,
    ),
    percent(
        62,
        "Key click",
        "tonewheel_click",
        "Key click",
        "Expression",
        "Sets how much of the key contacts' click is heard.",
        100.0,
    ),
    percent(
        63,
        "Age",
        "tonewheel_age",
        "Age",
        "Expression",
        "Leakage between the wheels: from freshly serviced to worn.",
        30.0,
    ),
    percent(
        64,
        "Noise",
        "tonewheel_noise",
        "Noise",
        "Expression",
        "Hum and hiss of the amplifiers. They sound without a key, too.",
        30.0,
    ),
    choice(
        70,
        "Rotary speaker",
        "tonewheel_rotary",
        "Speaker",
        "Rotary speaker",
        "Plays through the speaker cabinet with its turning horn and drum. Off, the organ's line output is heard.",
        SWITCH,
        1.0,
    ),
    choice(
        71,
        "Rotary speed",
        "tonewheel_rotary_speed",
        "Speed",
        "Rotary speaker",
        "Horn and drum take different times to change speed. The sustain pedal (MIDI controller 64) changes it, too.",
        &["Slow", "Fast"],
        0.0,
    ),
    choice(
        72,
        "Rotary brake",
        "tonewheel_rotary_brake",
        "Brake",
        "Rotary speaker",
        "Stops horn and drum whatever the speed switch says.",
        SWITCH,
        0.0,
    ),
    ParamDesc {
        min: -100.0,
        ..percent(
            73,
            "Rotary balance",
            "tonewheel_rotary_balance",
            "Balance",
            "Rotary speaker",
            "From the drum alone (-100 %) to the horn alone (100 %).",
            0.0,
        )
    },
    ParamDesc {
        min: 0.3,
        max: 1.5,
        unit: "m",
        decimals: 2,
        ..knob(
            74,
            "Microphone distance",
            "tonewheel_mic_distance",
            "Mic distance",
            "Rotary speaker",
            "Distance of both microphones from the rotors' axis. Near, the rotation is stronger.",
            0.45,
        )
    },
    percent(
        75,
        "Microphone spread",
        "tonewheel_mic_spread",
        "Mic spread",
        "Rotary speaker",
        "From both microphones in front to one on each side.",
        70.0,
    ),
    choice(
        65,
        "Motor",
        "tonewheel_motor",
        "Motor",
        "Output",
        "Turns the wheels. Switched off, all notes sink and fade as the wheels run down; switched on, they rise again in about 8 seconds.",
        SWITCH,
        1.0,
    ),
    choice(
        66,
        "Upper preset",
        "tonewheel_upper_preset",
        "Upper",
        "Preset keys",
        "The upper manual's preset key: its drawbars, silence, or one of nine fixed tones as the factory set them. The percussion needs the drawbars.",
        &PRESET_KEYS[0],
        0.0,
    ),
    choice(
        67,
        "Lower preset",
        "tonewheel_lower_preset",
        "Lower",
        "Preset keys",
        "The lower manual's preset key: its drawbars, silence, or one of nine fixed tones as the factory set them.",
        &PRESET_KEYS[1],
        0.0,
    ),
    ParamDesc {
        class: Class::Smoothed,
        automatable: true,
        ..expert(
            100,
            "Tone",
            "tonewheel_tone",
            "Tone",
            "Expression",
            "The preamplifier's tone control: 1 is bright, 0 dark.",
            Setting::Tone,
        )
    },
    ParamDesc {
        scale: Scale::Log,
        unit: "kΩ",
        decimals: 1,
        ..expert(
            101,
            "Preamp source",
            "tonewheel_preamp_source",
            "Preamp source",
            "Amplifier",
            "Resistance from which the preamplifier is fed. Lower is brighter.",
            Setting::PreampSource,
        )
    },
    expert(
        102,
        "Wheel scatter",
        "tonewheel_wheel_scatter",
        "Wheel scatter",
        "Generator",
        "How much the wheels differ in level, as a factor.",
        Setting::WheelScatter,
    ),
    expert(
        103,
        "Old capacitors",
        "tonewheel_old_capacitors",
        "Old capacitors",
        "Generator",
        "State of the generator's capacitors: 0 is sound, 1 are old wax ones, which darken it.",
        Setting::OldCapacitors,
    ),
    expert(
        104,
        "Drawbar taper",
        "tonewheel_taper",
        "Taper",
        "Generator",
        "How much the wires of the key contacts differ, which balances the drawbars over the keyboard.",
        Setting::Taper,
    ),
    expert(
        105,
        "Second harmonic",
        "tonewheel_second_harmonic",
        "2nd harmonic",
        "Generator",
        "Second harmonic of the wheels, as a factor.",
        Setting::SecondHarmonic,
    ),
    expert(
        106,
        "Third harmonic",
        "tonewheel_third_harmonic",
        "3rd harmonic",
        "Generator",
        "Third harmonic of the wheels, as a factor.",
        Setting::ThirdHarmonic,
    ),
    expert(
        107,
        "Pedal harmonic",
        "tonewheel_pedal_harmonic",
        "Pedal harmonic",
        "Generator",
        "Third harmonic of the twelve lowest wheels, which only the pedals play, as a factor.",
        Setting::PedalHarmonic,
    ),
    expert(
        108,
        "Wheel wobble",
        "tonewheel_wobble",
        "Wobble",
        "Generator",
        "How much the wheels run untrue, as a factor.",
        Setting::Wobble,
    ),
    ParamDesc {
        scale: Scale::Log,
        decimals: 0,
        ..expert(
            109,
            "Busbar load",
            "tonewheel_bus_load",
            "Busbar load",
            "Contacts",
            "Load of a busbar in units of one contact. With a small one, chords give way more.",
            Setting::BusLoad,
        )
    },
    ParamDesc {
        class: Class::AtStrike,
        automatable: true,
        ..expert(
            110,
            "Contact spread",
            "tonewheel_contact_spread",
            "Contact spread",
            "Contacts",
            "Time between a key's nine contacts, as a factor. For the next key.",
            Setting::ContactSpread,
        )
    },
    ParamDesc {
        class: Class::AtStrike,
        automatable: true,
        ..expert(
            111,
            "Contact bounce",
            "tonewheel_bounce",
            "Bounce",
            "Contacts",
            "How long the contacts bounce, as a factor. For the next key.",
            Setting::Bounce,
        )
    },
    ParamDesc {
        class: Class::AtStrike,
        automatable: true,
        ..expert(
            112,
            "Key rebound",
            "tonewheel_rebound",
            "Rebound",
            "Contacts",
            "How often the keybed shakes a contact loose again, as a factor. For the next key.",
            Setting::Rebound,
        )
    },
    ParamDesc {
        class: Class::Smoothed,
        automatable: true,
        ..expert(
            113,
            "Percussion level",
            "tonewheel_percussion_level",
            "Level",
            "Percussion circuit",
            "Level of the percussion, as a factor.",
            Setting::PercussionLevel,
        )
    },
    expert(
        114,
        "Percussion length",
        "tonewheel_percussion_length",
        "Length",
        "Percussion circuit",
        "Length of the percussion, as a factor.",
        Setting::PercussionLength,
    ),
    ParamDesc {
        class: Class::Smoothed,
        automatable: true,
        ..expert(
            115,
            "Percussion duck",
            "tonewheel_percussion_duck",
            "Drawbars with it",
            "Percussion circuit",
            "Gain of the upper drawbars while the percussion is on at normal volume.",
            Setting::PercussionDuck,
        )
    },
    expert(
        116,
        "Valve bias",
        "tonewheel_valve_bias",
        "Valve bias",
        "Amplifier",
        "Asymmetry of the valves, which makes even harmonics, as a factor.",
        Setting::ValveBias,
    ),
    expert(
        117,
        "Amplifier sag",
        "tonewheel_sag",
        "Sag",
        "Amplifier",
        "How far the speaker amplifier's supply gives way when it is loud, as a factor.",
        Setting::Sag,
    ),
    expert(
        118,
        "Rotor directivity",
        "tonewheel_directivity",
        "Directivity",
        "Cabinet",
        "How strongly horn and drum beam, as a factor. At 0 they sound alike in all directions.",
        Setting::Directivity,
    ),
    expert(
        119,
        "Rotor radius",
        "tonewheel_rotor_radius",
        "Rotor radius",
        "Cabinet",
        "Radius of the rotors, as a factor. It sets how far the pitch moves.",
        Setting::RotorRadius,
    ),
    expert(
        120,
        "Rotor inertia",
        "tonewheel_rotor_inertia",
        "Rotor inertia",
        "Cabinet",
        "Time in which the rotors change speed, as a factor.",
        Setting::RotorInertia,
    ),
    expert(
        121,
        "Cabinet walls",
        "tonewheel_walls",
        "Cabinet walls",
        "Cabinet",
        "Reflections from the cabinet's walls, as a factor.",
        Setting::Walls,
    ),
    expert(
        122,
        "Motor time",
        "tonewheel_motor_time",
        "Motor time",
        "Generator",
        "Time in which the motor starts the wheels and in which they run down, as a factor.",
        Setting::MotorTime,
    ),
    ParamDesc {
        class: Class::AtStrike,
        automatable: true,
        ..expert(
            123,
            "Contact wear",
            "tonewheel_contact_wear",
            "Contact wear",
            "Contacts",
            "Oxidised and bent contacts: 0 none, 1 many. They miss, come late and crackle, always the same ones. For the next key.",
            Setting::ContactWear,
        )
    },
];

/// The settings in the order of their parameters.
const SETTINGS: [Setting; Setting::ALL.len()] = [
    Setting::Tone,
    Setting::PreampSource,
    Setting::WheelScatter,
    Setting::OldCapacitors,
    Setting::Taper,
    Setting::SecondHarmonic,
    Setting::ThirdHarmonic,
    Setting::PedalHarmonic,
    Setting::Wobble,
    Setting::BusLoad,
    Setting::ContactSpread,
    Setting::Bounce,
    Setting::Rebound,
    Setting::PercussionLevel,
    Setting::PercussionLength,
    Setting::PercussionDuck,
    Setting::ValveBias,
    Setting::Sag,
    Setting::Directivity,
    Setting::RotorRadius,
    Setting::RotorInertia,
    Setting::Walls,
    Setting::MotorTime,
    Setting::ContactWear,
];

pub const PARAMETERS: ParamTable = ParamTable::new(&DESCRIPTIONS);

/// What parameter `index` tells the engine, given all parameters. `None` for the gain, which the
/// front end smooths and sends itself, and for the rotary speed, where the pedal has a say.
pub(crate) fn event(cells: &[ParamCell], index: usize) -> Option<Event> {
    let value = |i: usize| cells[i].applied_value();
    let on = |i: usize| value(i) >= 0.5;
    let x = value(index);
    Some(match index {
        A4 => Event::Tune(1200.0 * (x / 440.0).log2()),
        UPPER..LOWER => Event::Drawbar {
            manual: Manual::Upper,
            index: (index - UPPER) as u8,
            position: x,
        },
        LOWER..PEDALS => Event::Drawbar {
            manual: Manual::Lower,
            index: (index - LOWER) as u8,
            position: x,
        },
        PEDALS..PERCUSSION => Event::PedalDrawbar {
            index: (index - PEDALS) as u8,
            position: x,
        },
        PERCUSSION..VIBRATO => Event::Percussion {
            on: on(PERCUSSION),
            soft: on(PERCUSSION + 1),
            fast: on(PERCUSSION + 2),
            third: on(PERCUSSION + 3),
        },
        VIBRATO => Event::Vibrato(VIBRATOS[(x as usize).min(VIBRATOS.len() - 1)]),
        VIBRATO_UPPER => Event::VibratoOn {
            manual: Manual::Upper,
            on: on(index),
        },
        VIBRATO_LOWER => Event::VibratoOn {
            manual: Manual::Lower,
            on: on(index),
        },
        EXPRESSION => Event::Expression(x / 100.0),
        DRIVE_INDEX => Event::Drive(x / 100.0),
        CLICK_INDEX => Event::Click(x / 100.0),
        AGE => Event::Age(x / 100.0),
        NOISE => Event::Noise(x / 100.0),
        ROTARY => Event::RotaryOn(on(index)),
        MOTOR => Event::Motor(on(index)),
        PRESET_UPPER | PRESET_LOWER => Event::Preset {
            manual: if index == PRESET_UPPER {
                Manual::Upper
            } else {
                Manual::Lower
            },
            preset: match x.round() as u8 {
                0 => Preset::Drawbars,
                1 => Preset::Cancel,
                key => Preset::Fixed(key - 2),
            },
        },
        BALANCE => Event::RotaryBalance(x / 100.0),
        MIC_DISTANCE => Event::MicDistance(x),
        MIC_SPREAD => Event::MicSpread(x / 100.0),
        FIRST_SETTING.. => Event::Set(*SETTINGS.get(index - FIRST_SETTING)?, x),
        _ => return None,
    })
}

/// Every text the editor shows, for the catalogue.
pub fn text_pairs() -> impl Iterator<Item = (String, &'static str)> {
    DESCRIPTIONS
        .iter()
        .flat_map(|desc| desc.text_pairs("param"))
}
