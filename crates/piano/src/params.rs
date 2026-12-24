use crate::PianoEngine;
use crate::dsp::{
    EngineRateCap, MAX_STRINGS, NoteEdits, NoteField, PedalSettings, PhantomKeyCap, QualityLevel,
    QualityProfile, QualitySettings, Settings, SettingsRequests, StringEdits, StringField,
    SympatheticRate,
};
use crate::model_file::{FIRST_MIDI, KEYS, PianoModelV8};
use instruments_params::{
    Class, EditLimits, NoteRecord, ParamCell, ParamDesc, ParamStore, ParamTable, Scale,
    StringRecord,
};
use std::sync::Arc;

use crate::tuning::ScalaSlot;

/// The note and string limits of piano state and presets.
pub const EDIT_LIMITS: EditLimits = EditLimits {
    first_note: FIRST_MIDI,
    last_note: FIRST_MIDI + KEYS as u8 - 1,
    strings_per_note: MAX_STRINGS as u8,
    note_records: KEYS as u16 * 16,
    string_records: KEYS as u16 * MAX_STRINGS as u16 * 16,
};

pub const GAIN: usize = 0;
pub const SUSTAIN: usize = 1;
pub const A4: usize = 2;
pub const VELOCITY_CURVE: usize = 3;
pub const TUNING: usize = 4;
pub const STRETCH: usize = 5;
pub const TEMPERAMENT: usize = 6;
pub const ROOT: usize = 7;
pub const HARDEST_TOUCH: usize = 8;
pub const MTS: usize = 9;
pub const BRIGHTNESS: usize = 10;
pub const RELEASE: usize = 11;
pub const CONTACT: usize = 12;
pub const HALF_PEDAL_START: usize = 13;
pub const HALF_PEDAL_END: usize = 14;
pub const SOFT_DEPTH: usize = 15;
pub const SYMPATHETIC: usize = 16;
pub const RELEASE_NOISE: usize = 17;
pub const PEDAL_NOISE: usize = 18;
pub const QUALITY_LEVEL: usize = 19;
pub const PARTIAL_FMAX_HZ: usize = 20;
pub const CULL_DB: usize = 21;
pub const SEPARATE_STRING_PARTIALS: usize = 22;
pub const SECOND_POLARISATION_PARTIALS: usize = 23;
pub const SYMPATHETIC_PARTIALS: usize = 24;
pub const SYMPATHETIC_FMAX_HZ: usize = 25;
pub const SYMPATHETIC_RATE: usize = 26;
pub const PHANTOM_MAX_KEY: usize = 27;
pub const ENGINE_RATE_CAP: usize = 28;
pub const ADAPTIVE_QUALITY: usize = 29;
pub const ROOM: usize = 30;
pub const ROOM_LEVEL: usize = 31;
pub const ROOM_ENGINE: usize = 32;
pub const STRIKE_VARIATION: usize = 33;
pub const PARAM_COUNT: usize = 34;

// IDs are stable forever. Hosts store automation and state by id.
pub const GAIN_ID: u32 = 1;
pub const SUSTAIN_ID: u32 = 2;
pub const A4_ID: u32 = 3;
pub const VELOCITY_CURVE_ID: u32 = 4;
pub const TUNING_ID: u32 = 5;
pub const STRETCH_ID: u32 = 6;
pub const TEMPERAMENT_ID: u32 = 7;
pub const ROOT_ID: u32 = 8;
pub const HARDEST_TOUCH_ID: u32 = 9;
pub const MTS_ID: u32 = 10;
pub const BRIGHTNESS_ID: u32 = 11;
pub const RELEASE_ID: u32 = 12;
pub const CONTACT_ID: u32 = 13;
pub const HALF_PEDAL_START_ID: u32 = 14;
pub const HALF_PEDAL_END_ID: u32 = 15;
pub const SOFT_DEPTH_ID: u32 = 16;
pub const SYMPATHETIC_ID: u32 = 17;
pub const RELEASE_NOISE_ID: u32 = 18;
pub const PEDAL_NOISE_ID: u32 = 19;
pub const ROOM_ID: u32 = 31;
pub const ROOM_LEVEL_ID: u32 = 32;
pub const ROOM_ENGINE_ID: u32 = 33;
pub const STRIKE_VARIATION_ID: u32 = 34;
pub const LEGACY_STATE: &[&[u32]] = &[&[GAIN_ID], &[GAIN_ID, SUSTAIN_ID, A4_ID]];

pub const GAIN_MIN_DB: f32 = -60.0;
pub const GAIN_MAX_DB: f32 = 6.0;
/// Headroom for dense playing, the demos' level (T-111 D1).
pub const GAIN_DEFAULT_DB: f32 = -6.0;

pub const DESCRIPTIONS: [ParamDesc; PARAM_COUNT] = [
    ParamDesc {
        id: GAIN_ID,
        name: "Gain",
        key: "gain",
        short: "Gain",
        description: "Sets the output level from -60 to +6 dB.",
        group: "Output",
        unit: "dB",
        labels: &[],
        min: GAIN_MIN_DB,
        max: GAIN_MAX_DB,
        default: GAIN_DEFAULT_DB,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 1,
        automatable: true,
    },
    ParamDesc {
        id: SUSTAIN_ID,
        name: "String sustain",
        key: "sustain",
        short: "String sustain",
        description: "Scales how long the strings ring with their dampers lifted, from a quarter to four times the modelled decay time.",
        group: "Strings",
        unit: "×",
        labels: &[],
        min: Settings::SUSTAIN_MIN,
        max: Settings::SUSTAIN_MAX,
        default: Settings::SUSTAIN_DEFAULT,
        scale: Scale::Log,
        class: Class::Recompute,
        decimals: 2,
        automatable: true,
    },
    ParamDesc {
        id: A4_ID,
        name: "A4",
        key: "a4",
        short: "A4",
        description: "Sets the reference pitch of A above middle C from 415 to 466 Hz. An active MTS-ESP master or a Scala keyboard mapping supplies its own reference.",
        group: "Tuning",
        unit: "Hz",
        labels: &[],
        min: Settings::A4_MIN,
        max: Settings::A4_MAX,
        default: Settings::A4_DEFAULT,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 2,
        automatable: true,
    },
    ParamDesc {
        id: VELOCITY_CURVE_ID,
        name: "Velocity curve",
        key: "velocity_curve",
        short: "Velocity curve",
        description: "Shapes how strongly the hammer strikes for each MIDI velocity. Negative values soften the strike and positive values harden it, from -100 to +100 percent.",
        group: "Hammer",
        unit: "%",
        labels: &[],
        min: -100.0,
        max: 100.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: TUNING_ID,
        name: "Tuning",
        key: "tuning",
        short: "Tuning",
        description: "Choose the model's recorded tuning, a stretch calculated from string stiffness, or a Scala scale.",
        group: "Tuning",
        unit: "",
        // T-049 D4: *Scala* appended, so saved indices keep their meaning.
        labels: &["Recorded", "Stretched from B", "Scala"],
        min: Settings::TUNING_MIN as f32,
        max: Settings::TUNING_MAX as f32,
        default: Settings::TUNING_DEFAULT as f32,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: STRETCH_ID,
        name: "Stretch",
        key: "stretch",
        short: "Stretch",
        description: "Sets the amount of stiffness-based tuning stretch from zero to twice the calculated stretch. It applies in Stretched from B mode when the model includes a stiffness curve.",
        group: "Tuning",
        unit: "%",
        labels: &[],
        min: Settings::STRETCH_MIN,
        max: Settings::STRETCH_MAX,
        default: Settings::STRETCH_DEFAULT,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: TEMPERAMENT_ID,
        name: "Temperament",
        key: "temperament",
        short: "Temperament",
        description: "Adds the intervals of equal temperament or one of six historical temperaments to the piano tuning.",
        group: "Tuning",
        unit: "",
        labels: &[
            "Equal",
            "Pythagorean",
            "¼-comma meantone",
            "Werckmeister III",
            "Kirnberger III",
            "Vallotti",
            "Young (1799)",
        ],
        min: Settings::TEMPERAMENT_MIN as f32,
        max: Settings::TEMPERAMENT_MAX as f32,
        default: Settings::TEMPERAMENT_DEFAULT as f32,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: ROOT_ID,
        name: "Root",
        key: "root",
        short: "Root",
        description: "Sets the starting pitch class of the temperament to any of the twelve chromatic notes.",
        group: "Tuning",
        unit: "",
        labels: &[
            "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
        ],
        min: Settings::ROOT_MIN as f32,
        max: Settings::ROOT_MAX as f32,
        default: Settings::ROOT_DEFAULT as f32,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    // T-050 D2: the input MIDI velocity that strikes as hard as the loudest key press; the input
    // range below it is stretched to the full range (`audio::shape_velocity`). Appended so that
    // index = id − 1 stays true; the editor shows it beside the Velocity curve (same group).
    ParamDesc {
        id: HARDEST_TOUCH_ID,
        name: "Hardest touch",
        key: "hardest_touch",
        short: "Hardest touch",
        description: "Sets the MIDI velocity that first reaches the strongest strike, from 64 to 127. Velocities above it strike at full strength.",
        group: "Hammer",
        unit: "",
        labels: &[],
        min: 64.0,
        max: 127.0,
        default: 127.0,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 0,
        automatable: true,
    },
    // T-049 D4: follow an MTS-ESP master when one is connected; it then overrides the other
    // tuning controls. Appended (index = id − 1); the editor shows it on the Edit tab.
    ParamDesc {
        id: MTS_ID,
        name: "MTS-ESP",
        key: "mts_esp",
        short: "MTS-ESP",
        description: "Turn external tuning on or off. With MTS-ESP on, a connected master supplies the note pitches and can filter notes.",
        group: "Microtuning",
        unit: "",
        labels: &["Off", "On"],
        min: 0.0,
        max: 1.0,
        default: 1.0,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    // T-047 D3: the instrument-wide counterparts of the note fields *Brightness*, *Release*
    // and *Hammer contact*, in the group *Voicing* of the inspector's Instrument scope.
    ParamDesc {
        id: BRIGHTNESS_ID,
        name: "Brightness",
        key: "brightness",
        short: "Brightness",
        description: "Adjusts strike brightness from -6 to +6 dB. The measured model tilts the spectrum per octave of partial number, and the physical model changes hammer felt stiffness.",
        group: "Voicing",
        unit: "dB/oct",
        labels: &[],
        min: Settings::BRIGHTNESS_MIN,
        max: Settings::BRIGHTNESS_MAX,
        default: Settings::BRIGHTNESS_DEFAULT,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 2,
        automatable: true,
    },
    ParamDesc {
        id: RELEASE_ID,
        name: "Release",
        key: "release",
        short: "Release",
        description: "Scales the decay time when the damper is down, from a quarter to four times the modelled time. It cannot exceed the undamped decay time.",
        group: "Voicing",
        unit: "×",
        labels: &[],
        min: Settings::RELEASE_MIN,
        max: Settings::RELEASE_MAX,
        default: Settings::RELEASE_DEFAULT,
        scale: Scale::Log,
        class: Class::Recompute,
        decimals: 2,
        automatable: true,
    },
    // D3 proposed `AtStrike`; it goes through the coefficients like the note field (the
    // contact factor is read at the strike from the current set), so `Recompute`.
    ParamDesc {
        id: CONTACT_ID,
        name: "Hammer contact",
        key: "hammer_contact",
        short: "Hammer contact",
        description: "Scales hammer contact from half to twice the modelled setting. The measured model changes contact time directly, and the physical model changes felt stiffness. Shorter contact brightens the strike.",
        group: "Voicing",
        unit: "×",
        labels: &[],
        min: Settings::CONTACT_MIN,
        max: Settings::CONTACT_MAX,
        default: Settings::CONTACT_DEFAULT,
        scale: Scale::Log,
        class: Class::Recompute,
        decimals: 2,
        automatable: true,
    },
    // T-010 D1: the sustain pedal's half-pedal zone, in percent of its travel: below the
    // start the dampers rest on the strings, above the end they are lifted. Placeholders (no
    // shippable recording shows half-pedalling), applied by the audio thread per block.
    ParamDesc {
        id: HALF_PEDAL_START_ID,
        name: "Half-pedal start",
        key: "half_pedal_start",
        short: "Half-pedal start",
        description: "Sets one boundary of the sustain pedal's half-pedal zone, from zero to full travel. The lower boundary is where the dampers start to lift.",
        group: "Resonance & noises",
        unit: "%",
        labels: &[],
        min: 0.0,
        max: 100.0,
        default: PedalSettings::HALF_START_DEFAULT * 100.0,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: HALF_PEDAL_END_ID,
        name: "Half-pedal end",
        key: "half_pedal_end",
        short: "Half-pedal end",
        description: "Sets one boundary of the sustain pedal's half-pedal zone, from zero to full travel. The higher boundary is where the dampers fully lift.",
        group: "Resonance & noises",
        unit: "%",
        labels: &[],
        min: 0.0,
        max: 100.0,
        default: PedalSettings::HALF_END_DEFAULT * 100.0,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 0,
        automatable: true,
    },
    // T-010 D4: how much quieter a strike with the soft pedal fully down is; it strikes at the
    // velocity of that level, so also with its duller timbre. A placeholder like the zone.
    ParamDesc {
        id: SOFT_DEPTH_ID,
        name: "Soft pedal depth",
        key: "soft_pedal_depth",
        short: "Soft pedal",
        description: "Sets how much the fully pressed soft pedal reduces the strike, from 0 to 12 dB.",
        group: "Resonance & noises",
        unit: "dB",
        labels: &[],
        min: 0.0,
        max: PedalSettings::SOFT_DEPTH_MAX,
        default: PedalSettings::SOFT_DEPTH_DEFAULT,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 1,
        automatable: true,
    },
    ParamDesc {
        id: SYMPATHETIC_ID,
        name: "Sympathetic resonance",
        key: "sympathetic_resonance",
        short: "Resonance",
        description: "Controls how strongly vibrating strings excite other undamped strings, from off at zero to twice the standard coupling at 200 percent. Active coupling adds CPU work.",
        group: "Resonance & noises",
        unit: "%",
        labels: &[],
        min: PianoEngine::SYMPATHETIC_MIN * 100.0,
        max: PianoEngine::SYMPATHETIC_MAX * 100.0,
        default: PianoEngine::SYMPATHETIC_DEFAULT * 100.0,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: RELEASE_NOISE_ID,
        name: "Key release noise",
        key: "key_release_noise",
        short: "Release noise",
        description: "Sets the level of the mechanical sound when a key is released, from silent at zero to twice the standard amplitude at 200 percent.",
        group: "Resonance & noises",
        unit: "%",
        labels: &[],
        min: PianoEngine::RELEASE_NOISE_MIN * 100.0,
        max: PianoEngine::RELEASE_NOISE_MAX * 100.0,
        default: PianoEngine::RELEASE_NOISE_DEFAULT * 100.0,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: PEDAL_NOISE_ID,
        name: "Pedal noise",
        key: "pedal_noise",
        short: "Pedal noise",
        description: "Sets the level of the mechanical sustain pedal sounds, from silent at zero to twice the standard amplitude at 200 percent.",
        group: "Resonance & noises",
        unit: "%",
        labels: &[],
        min: PianoEngine::PEDAL_NOISE_MIN * 100.0,
        max: PianoEngine::PEDAL_NOISE_MAX * 100.0,
        default: PianoEngine::PEDAL_NOISE_DEFAULT * 100.0,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 20,
        name: "Quality",
        key: "quality",
        short: "Quality",
        description: "Choose Ultra, High, Medium, Low, or Custom. Lower presets reduce CPU use with fewer or cheaper resonators, and Custom exposes the individual cost settings.",
        group: "Quality",
        unit: "",
        labels: &["Ultra", "High", "Medium", "Low", "Custom"],
        min: 0.,
        max: 4.,
        default: 0.,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 21,
        name: "Partial cap",
        key: "partial_cap",
        short: "Partial cap",
        description: "Limits resonator frequencies to a ceiling from 2 to 20 kHz. A lower ceiling saves CPU by omitting high partials.",
        group: "Quality",
        unit: "Hz",
        labels: &[],
        min: 2000.,
        max: 20000.,
        default: 20000.,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 22,
        name: "Cull threshold",
        key: "cull_threshold",
        short: "Cull threshold",
        description: "Stops processing quiet trailing groups of resonators below a threshold from -100 to -60 dB relative to the note's peak. Raising the threshold saves CPU sooner in the decay.",
        group: "Quality",
        unit: "dB",
        labels: &[],
        min: -100.,
        max: -60.,
        default: -100.,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 1,
        automatable: true,
    },
    ParamDesc {
        id: 23,
        name: "Separate strings",
        key: "separate_strings",
        short: "Separate strings",
        description: "Keeps individual strings separate through partial 0 to 64, with zero folding them all and 64 keeping them all separate. More separate strings use more CPU.",
        group: "Quality",
        unit: "",
        labels: &[],
        min: 0.,
        max: 64.,
        default: 64.,
        scale: Scale::Integer,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 24,
        name: "Second polarisation",
        key: "second_polarisation",
        short: "2nd polarisation",
        description: "Keeps a second vibration direction through partial 0 to 64, with zero using one direction throughout and 64 preserving both where modelled. Keeping more partials separate uses more CPU.",
        group: "Quality",
        unit: "",
        labels: &[],
        min: 0.,
        max: 64.,
        default: 64.,
        scale: Scale::Integer,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 25,
        name: "Sympathetic partials",
        key: "sympathetic_partials",
        short: "Coupled partials",
        description: "Lets the lowest 0 to 16 partials participate in sympathetic resonance. More participating partials use more CPU.",
        group: "Quality",
        unit: "",
        labels: &[],
        min: 0.,
        max: 16.,
        default: 16.,
        scale: Scale::Integer,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 26,
        name: "Sympathetic cap",
        key: "sympathetic_cap",
        short: "Resonance cap",
        description: "Sets the highest frequency eligible for sympathetic coupling, from 500 Hz to 4 kHz. A lower cap reduces coupling work.",
        group: "Quality",
        unit: "Hz",
        labels: &[],
        min: 500.,
        max: 4000.,
        default: 4000.,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 27,
        name: "Sympathetic rate",
        key: "sympathetic_rate",
        short: "Resonance rate",
        description: "Runs sympathetic modes in the measured model at the full engine rate or, when the frequency cap is low enough, at one quarter of it to save CPU.",
        group: "Quality",
        unit: "",
        labels: &["Full", "¼ rate"],
        min: 0.,
        max: 1.,
        default: 0.,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 28,
        name: "Phantom max key",
        key: "phantom_max_key",
        short: "Phantom limit",
        description: "Turns off phantom partials in the physical model or enables them through A1, C3, or C4. Enabling them on more keys can use more CPU.",
        group: "Quality",
        unit: "",
        labels: &["Off", "A1", "C3", "C4"],
        min: 0.,
        max: 3.,
        default: 3.,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 29,
        name: "Engine rate cap",
        key: "engine_rate_cap",
        short: "Rate cap",
        description: "Choose Off to use the host sample rate, or choose 96 or 48 kHz to ask the engine to reduce higher host rates. Rendering at a reduced rate can save CPU.",
        group: "Quality",
        unit: "",
        labels: &["Off", "96 kHz", "48 kHz"],
        min: 0.,
        max: 2.,
        default: 0.,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 30,
        name: "Adaptive quality",
        key: "adaptive_quality",
        short: "Adaptive quality",
        description: "Turns automatic load-based culling on or off. When enabled, it skips quiet resonators sooner under high CPU load and restores the normal threshold as load falls.",
        group: "Quality",
        unit: "",
        labels: &["Off", "On"],
        min: 0.,
        max: 1.,
        default: 0.,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: ROOM_ID,
        name: "Room",
        key: "room",
        short: "Room",
        description: "Turn the modelled room on or off. The Salamander piano already carries the colour of the hall where it was recorded, and this adds a second room. Turning it on uses more CPU.",
        group: "Room",
        unit: "",
        labels: &["Off", "On"],
        min: 0.,
        max: 1.,
        default: 0.,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: ROOM_LEVEL_ID,
        name: "Room level",
        key: "room_level",
        short: "Room level",
        description: "Sets the level of the modelled room return from -24 to +12 dB.",
        group: "Room",
        unit: "dB",
        labels: &[],
        min: -24.,
        max: 12.,
        default: 0.,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 1,
        automatable: true,
    },
    ParamDesc {
        id: ROOM_ENGINE_ID,
        name: "Room engine",
        key: "room_engine",
        short: "Room engine",
        description: "Chooses how the room is computed. Convolution plays the modelled room response in full detail. SSM approximates it with a network of delays, which spreads the CPU load evenly and has slightly less bass.",
        group: "Quality",
        unit: "",
        labels: &["Convolution", "SSM"],
        min: 0.,
        max: 1.,
        default: 0.,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: STRIKE_VARIATION_ID,
        name: "Strike variation",
        key: "strike_variation",
        short: "Variation",
        description: "Sets how much equal strikes differ in strength and colour. 100 percent is the difference measured on real pianos, zero makes them identical.",
        group: "Resonance & noises",
        unit: "%",
        labels: &[],
        min: PianoEngine::STRIKE_VARIATION_MIN * 100.0,
        max: PianoEngine::STRIKE_VARIATION_MAX * 100.0,
        default: 100.0,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 0,
        automatable: true,
    },
];
pub const PARAMETERS: ParamTable = ParamTable::new(&DESCRIPTIONS);

/// T-047 D1: the per-note fields, offsets on top of the fit that compose with the instrument
/// value (D2). Ids are stable forever (state `NOTE`, presets `[notes]`): id = the
/// [`NoteField`]'s index + 1. Not host parameters; the table only lends them metadata.
pub const NOTE_FIELD_DESCRIPTIONS: [ParamDesc; NoteField::COUNT] = [
    ParamDesc {
        id: 1,
        name: "Tune",
        key: "tune",
        short: "Tune",
        description: "Shifts all partials of this note by -100 to +100 cents on top of the instrument tuning. The change can be heard while the note rings.",
        group: "Note",
        unit: "cents",
        labels: &[],
        min: -100.0,
        max: 100.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 1,
        automatable: false,
    },
    ParamDesc {
        id: 2,
        name: "Level",
        key: "level",
        short: "Level",
        description: "Changes this note's strike level at every velocity by -24 to +12 dB. It takes effect on the next strike.",
        group: "Note",
        unit: "dB",
        labels: &[],
        min: -24.0,
        max: 12.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 1,
        automatable: false,
    },
    ParamDesc {
        id: 3,
        name: "Brightness",
        key: "brightness",
        short: "Brightness",
        description: "Adds -6 to +6 dB to this note's strike brightness. The measured model tilts the spectrum and the physical model changes hammer felt stiffness on the next strike.",
        group: "Note",
        unit: "dB/oct",
        labels: &[],
        min: -6.0,
        max: 6.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 2,
        automatable: false,
    },
    ParamDesc {
        id: 4,
        name: "Sustain",
        key: "sustain",
        short: "Sustain",
        description: "Scales this note's undamped decay time from a quarter to four times the inherited value. The change can be heard while the note rings.",
        group: "Note",
        unit: "×",
        labels: &[],
        min: 0.25,
        max: 4.0,
        default: 1.0,
        scale: Scale::Log,
        class: Class::Recompute,
        decimals: 2,
        automatable: false,
    },
    ParamDesc {
        id: 5,
        name: "Release",
        key: "release",
        short: "Release",
        description: "Scales this note's damped decay time from a quarter to four times the inherited value. The change can be heard while the note rings.",
        group: "Note",
        unit: "×",
        labels: &[],
        min: 0.25,
        max: 4.0,
        default: 1.0,
        scale: Scale::Log,
        class: Class::Recompute,
        decimals: 2,
        automatable: false,
    },
    ParamDesc {
        id: 6,
        name: "Hammer contact",
        key: "hammer_contact",
        short: "Hammer contact",
        description: "Scales this note's hammer contact time from half to twice the inherited value. Shorter contact brightens the next strike.",
        group: "Note",
        unit: "×",
        labels: &[],
        min: 0.5,
        max: 2.0,
        default: 1.0,
        scale: Scale::Log,
        class: Class::Recompute,
        decimals: 2,
        automatable: false,
    },
    ParamDesc {
        id: 7,
        name: "Hammer mass",
        key: "hammer_mass",
        short: "Hammer mass",
        description: "Scales this note's physical hammer mass.",
        group: "Note",
        unit: "×",
        labels: &[],
        min: 0.5,
        max: 2.0,
        default: 1.0,
        scale: Scale::Log,
        class: Class::Recompute,
        decimals: 2,
        automatable: false,
    },
    ParamDesc {
        id: 8,
        name: "Felt stiffness",
        key: "felt_stiffness",
        short: "Felt stiffness",
        description: "Scales this note's felt stiffness after brightness and hammer contact.",
        group: "Note",
        unit: "×",
        labels: &[],
        min: 0.25,
        max: 4.0,
        default: 1.0,
        scale: Scale::Log,
        class: Class::Recompute,
        decimals: 2,
        automatable: false,
    },
    ParamDesc {
        id: 9,
        name: "Felt exponent",
        key: "felt_exponent",
        short: "Felt exponent",
        description: "Changes the felt exponent while preserving force at the reference compression.",
        group: "Note",
        unit: "",
        labels: &[],
        min: -1.0,
        max: 1.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 2,
        automatable: false,
    },
    ParamDesc {
        id: 10,
        name: "Strike position",
        key: "strike_position",
        short: "Strike position",
        description: "Scales the position of the strike along the string.",
        group: "Note",
        unit: "×",
        labels: &[],
        min: 0.5,
        max: 2.0,
        default: 1.0,
        scale: Scale::Log,
        class: Class::Recompute,
        decimals: 2,
        automatable: false,
    },
    ParamDesc {
        id: 11,
        name: "Hammer width",
        key: "hammer_width",
        short: "Hammer width",
        description: "Scales the width of the hammer contact along the string.",
        group: "Note",
        unit: "×",
        labels: &[],
        min: 0.0,
        max: 3.0,
        default: 1.0,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 2,
        automatable: false,
    },
];
pub const NOTE_FIELDS: ParamTable = ParamTable::new(&NOTE_FIELD_DESCRIPTIONS);

/// The description of a note field.
pub fn note_desc(field: NoteField) -> &'static ParamDesc {
    &NOTE_FIELDS.entries()[field as usize]
}

/// The instrument parameter a note field composes with (D2), if it has one as a parameter;
/// *Tune* and *Level* inherit from the tuning controls and *Gain* instead (D3).
pub fn instrument_index(field: NoteField) -> Option<usize> {
    match field {
        NoteField::Sustain => Some(SUSTAIN),
        NoteField::Brightness => Some(BRIGHTNESS),
        NoteField::Release => Some(RELEASE),
        NoteField::Contact => Some(CONTACT),
        _ => None,
    }
}

/// The records of every override, for state and presets (D5).
pub fn note_records(edits: &NoteEdits) -> Vec<NoteRecord> {
    edits
        .iter()
        .map(|(midi, field, value)| NoteRecord {
            midi,
            field: note_desc(field).id as u16,
            value,
        })
        .collect()
}

/// The edits saved records describe, values clamped to their field's range, and how many
/// records named no key, no field or no number (dropped, D5). The last record of a field wins.
pub fn note_edits_from(records: &[NoteRecord]) -> (NoteEdits, usize) {
    let mut edits = NoteEdits::default();
    let mut dropped = 0;
    for record in records {
        let field = NoteField::ALL
            .into_iter()
            .find(|&field| note_desc(field).id == u32::from(record.field));
        match field {
            Some(field)
                if record.value.is_finite()
                    && edits.set(record.midi, field, note_desc(field).clamp(record.value)) => {}
            _ => dropped += 1,
        }
    }
    (edits, dropped)
}

pub const STRING_FIELD_DESCRIPTIONS: [ParamDesc; StringField::COUNT] = [
    ParamDesc {
        id: 1,
        name: "Detune",
        key: "detune",
        short: "Detune",
        description: "Shifts every mode of this string by -100 to +100 cents. The change can be heard while the string rings.",
        group: "Tuning & unison",
        ..NOTE_FIELD_DESCRIPTIONS[NoteField::Tune as usize]
    },
    ParamDesc {
        id: 2,
        name: "Sustain",
        key: "sustain",
        short: "Sustain",
        description: "Scales this string's undamped decay time from a quarter to four times the inherited value.",
        group: "Losses & decay",
        ..NOTE_FIELD_DESCRIPTIONS[NoteField::Sustain as usize]
    },
    ParamDesc {
        id: 3,
        name: "Release",
        key: "release",
        short: "Release",
        description: "Scales this string's damped decay time from a quarter to four times the inherited value, limited to its undamped decay time.",
        group: "Losses & decay",
        ..NOTE_FIELD_DESCRIPTIONS[NoteField::Release as usize]
    },
    ParamDesc {
        id: 4,
        name: "Inharmonicity",
        key: "inharmonicity",
        short: "Inharmonicity",
        description: "Scales this string's fitted stiffness from a quarter to four times the fitted value. It shifts the upper partials while leaving the fundamental fixed.",
        group: "Dispersion",
        ..NOTE_FIELD_DESCRIPTIONS[NoteField::Sustain as usize]
    },
    ParamDesc {
        id: 5,
        name: "Bridge coupling",
        key: "bridge_coupling",
        short: "Bridge coupling",
        description: "Scales the bridge coupling of this string in both vibration directions from a quarter to four times the fitted value. This changes energy transfer while the string rings.",
        group: "Coupling",
        ..NOTE_FIELD_DESCRIPTIONS[NoteField::Sustain as usize]
    },
    ParamDesc {
        id: 6,
        name: "Polarisation coupling",
        key: "polarisation_coupling",
        short: "Polarisation",
        description: "Scales the horizontal bridge coupling of this string relative to the vertical coupling, from a quarter to four times the fitted ratio. This changes the sound as the string rings.",
        group: "Coupling",
        ..NOTE_FIELD_DESCRIPTIONS[NoteField::Sustain as usize]
    },
];
pub const STRING_FIELDS: ParamTable = ParamTable::new(&STRING_FIELD_DESCRIPTIONS);
pub fn string_desc(field: StringField) -> &'static ParamDesc {
    &STRING_FIELD_DESCRIPTIONS[field as usize]
}

pub fn string_counts(model: &PianoModelV8) -> Option<[u8; KEYS]> {
    model
        .physical()
        .map(|p| std::array::from_fn(|k| p.n_strings().at(&[k])))
}

pub fn string_records(edits: &StringEdits) -> Vec<StringRecord> {
    edits
        .iter()
        .map(|(midi, string, field, value)| StringRecord {
            midi,
            string,
            field: string_desc(field).id as u16,
            value,
        })
        .collect()
}

/// The edits saved records describe, values clamped to their field's range, and how many
/// records named no key, no field or no number (dropped, D5). The last record of a field wins.
pub fn string_edits_from(
    records: &[StringRecord],
    counts: Option<&[u8; KEYS]>,
) -> (StringEdits, usize) {
    let mut edits = StringEdits::default();
    let Some(counts) = counts else {
        return (edits, records.len());
    };
    let mut dropped = 0;
    for record in records {
        let field = StringField::ALL
            .into_iter()
            .find(|&field| string_desc(field).id == u32::from(record.field));
        match field {
            Some(field)
                if record.value.is_finite()
                    && (21..=108).contains(&record.midi)
                    && record.string < counts[usize::from(record.midi - 21)]
                    && edits.set(
                        record.midi,
                        record.string,
                        field,
                        string_desc(field).clamp(record.value),
                    ) => {}
            _ => dropped += 1,
        }
    }
    (edits, dropped)
}

/// Whether a tuning control has no effect at the moment (T-049 D4, D5); the editor greys it.
/// `mts_following`: *MTS-ESP* is on and a master is connected.
pub fn is_inactive(
    index: usize,
    cells: &[ParamCell],
    mts_following: bool,
    scala_has_mapping: bool,
) -> bool {
    is_inactive_with(
        index,
        |i| cells[i].value(),
        mts_following,
        scala_has_mapping,
    )
}

pub fn is_inactive_with(
    index: usize,
    value: impl Fn(usize) -> f32,
    mts_following: bool,
    scala_has_mapping: bool,
) -> bool {
    disabled_reason(index, value, mts_following, scala_has_mapping, None, false).is_some()
}
/// Context shared by the generic editor and the instrument. Without a loaded
/// model the legacy editor applies only the global quality and tuning rules.
pub fn disabled_reason(
    index: usize,
    value: impl Fn(usize) -> f32,
    mts: bool,
    mapping: bool,
    model: Option<&PianoModelV8>,
    offline: bool,
) -> Option<&'static str> {
    let scala = value(TUNING) as usize == Settings::TUNING_SCALA;
    let manifest = model.map(PianoModelV8::manifest);
    let quality = QualityLevel::from_index(value(QUALITY_LEVEL) as usize);
    let reason = match index {
        QUALITY_LEVEL..=ADAPTIVE_QUALITY if offline => "reason.offline_reference",
        PARTIAL_FMAX_HZ..=ADAPTIVE_QUALITY if quality != QualityLevel::Custom => {
            "reason.quality_not_custom"
        }
        SYMPATHETIC
            if !offline
                && (quality == QualityLevel::Low
                    || (quality == QualityLevel::Custom && value(SYMPATHETIC_PARTIALS) < 0.5)) =>
        {
            "reason.sympathetic_off"
        }
        SYMPATHETIC_FMAX_HZ | SYMPATHETIC_RATE
            if value(SYMPATHETIC_PARTIALS) < 0.5 || value(SYMPATHETIC) <= 0. =>
        {
            "reason.sympathetic_off"
        }
        A4 | TUNING | STRETCH | TEMPERAMENT | ROOT if mts => "reason.mts_active",
        A4 if scala && mapping => "reason.scala_active",
        STRETCH | TEMPERAMENT | ROOT if scala => "reason.scala_active",
        STRETCH if model.is_some() && value(TUNING) as usize != Settings::TUNING_STRETCHED => {
            "reason.stretch_mode_required"
        }
        STRETCH if model.is_some_and(|m| !m.curves().contains_key("log10_B")) => {
            "reason.no_stiffness_curve"
        }
        ROOT if model.is_some() && value(TEMPERAMENT) == 0. => "reason.equal_temperament",
        BRIGHTNESS | CONTACT if !offline && manifest.is_some_and(|m| m.format_version == 11) => {
            "reason.precomputed_pulse"
        }
        ROOM_LEVEL | ROOM_ENGINE if model.is_some() && value(ROOM) < 0.5 => "reason.room_off",
        RELEASE_NOISE | PEDAL_NOISE if manifest.is_some_and(|m| m.noises.is_none()) => {
            "reason.no_mechanical_noises"
        }
        SECOND_POLARISATION_PARTIALS | PHANTOM_MAX_KEY
            if manifest.is_some_and(|m| !m.is_physical()) =>
        {
            "reason.requires_physical_model"
        }
        PHANTOM_MAX_KEY
            if manifest.is_some_and(|m| m.physical().is_some_and(|p| p.phantom.is_none())) =>
        {
            "reason.no_phantom_partials"
        }
        SEPARATE_STRING_PARTIALS if manifest.is_some_and(|m| m.max_strings <= 1) => {
            "reason.requires_multi_string"
        }
        SOFT_DEPTH | SYMPATHETIC_RATE if manifest.is_some_and(|m| m.is_physical()) => {
            "reason.requires_measured_model"
        }
        _ => return None,
    };
    Some(reason)
}
pub fn param_index(id: u32) -> Option<usize> {
    PARAMETERS.index(id)
}

pub struct SharedParams {
    pub store: ParamStore,
    pub recompute: Arc<SettingsRequests>,
    /// The loaded Scala tuning (T-049).
    pub scala: ScalaSlot,
}

impl Default for SharedParams {
    fn default() -> Self {
        Self {
            store: ParamStore::new(PARAMETERS),
            recompute: Arc::new(SettingsRequests::default()),
            scala: ScalaSlot::default(),
        }
    }
}

impl SharedParams {
    /// Refreshes the worker mailbox from the applied store, including on activation and
    /// after a concurrent state load and audio callback crossed while updating the mailbox.
    pub fn sync_recompute(&self) {
        let cells = self.store.cells();
        let settings = Settings {
            quality: QualitySettings {
                level: QualityLevel::from_index(cells[QUALITY_LEVEL].applied_value() as usize),
                custom: QualityProfile {
                    partial_fmax_hz: cells[PARTIAL_FMAX_HZ].applied_value(),
                    cull_db: cells[CULL_DB].applied_value(),
                    separate_string_partials: cells[SEPARATE_STRING_PARTIALS]
                        .applied_value()
                        .round() as u16,
                    second_polarisation_partials: cells[SECOND_POLARISATION_PARTIALS]
                        .applied_value()
                        .round() as u16,
                    sympathetic_partials: cells[SYMPATHETIC_PARTIALS].applied_value().round()
                        as u16,
                    sympathetic_fmax_hz: cells[SYMPATHETIC_FMAX_HZ].applied_value(),
                    sympathetic_rate: SympatheticRate::from_index(
                        cells[SYMPATHETIC_RATE].applied_value() as usize,
                    ),
                    phantom_max_key: PhantomKeyCap::from_index(
                        cells[PHANTOM_MAX_KEY].applied_value() as usize,
                    ),
                    engine_rate_cap: EngineRateCap::from_index(
                        cells[ENGINE_RATE_CAP].applied_value() as usize,
                    ),
                    adaptive_quality: cells[ADAPTIVE_QUALITY].applied_value() >= 0.5,
                    ..QualityProfile::ULTRA
                },
            },
            sustain: cells[SUSTAIN].applied_value(),
            a4_hz: cells[A4].applied_value(),
            tuning: cells[TUNING].applied_value() as usize,
            stretch: cells[STRETCH].applied_value(),
            temperament: cells[TEMPERAMENT].applied_value() as usize,
            root: cells[ROOT].applied_value() as usize,
            mts: cells[MTS].applied_value() >= 0.5,
            brightness: cells[BRIGHTNESS].applied_value(),
            release: cells[RELEASE].applied_value(),
            contact: cells[CONTACT].applied_value(),
        };
        if self.recompute.settings() != settings {
            self.recompute.request(settings);
        }
    }

    pub fn update_recompute(&self, index: usize) {
        let value = self.store.cells()[index].applied_value();
        match index {
            SUSTAIN => self.recompute.set_sustain(value),
            A4 => self.recompute.set_a4_hz(value),
            TUNING => self.recompute.set_tuning(value as usize),
            STRETCH => self.recompute.set_stretch(value),
            TEMPERAMENT => self.recompute.set_temperament(value as usize),
            ROOT => self.recompute.set_root(value as usize),
            MTS => self.recompute.set_mts(value >= 0.5),
            BRIGHTNESS => self.recompute.set_brightness(value),
            RELEASE => self.recompute.set_release(value),
            CONTACT => self.recompute.set_contact(value),
            QUALITY_LEVEL => self.recompute.set_quality_level(value as usize),
            PARTIAL_FMAX_HZ => self.recompute.set_partial_fmax_hz(value),
            CULL_DB => self.recompute.set_cull_db(value),
            SEPARATE_STRING_PARTIALS => self
                .recompute
                .set_separate_string_partials(value.round() as u16),
            SECOND_POLARISATION_PARTIALS => self
                .recompute
                .set_second_polarisation_partials(value.round() as u16),
            SYMPATHETIC_PARTIALS => self
                .recompute
                .set_sympathetic_partials(value.round() as u16),
            SYMPATHETIC_FMAX_HZ => self.recompute.set_sympathetic_fmax_hz(value),
            SYMPATHETIC_RATE => self.recompute.set_sympathetic_rate(value as usize),
            PHANTOM_MAX_KEY => self.recompute.set_phantom_max_key(value as usize),
            ENGINE_RATE_CAP => self.recompute.set_engine_rate_cap(value as usize),
            ADAPTIVE_QUALITY => self.recompute.set_adaptive_quality(value >= 0.5),

            _ => {}
        }
    }
}

pub const STRETCH_WARNING: &str =
    "Instruments Piano: model has no curve.log10_B. Using 0% stretch.";

impl SharedParams {
    pub fn stretch_unavailable(&self, model: &PianoModelV8) -> bool {
        self.store.cells()[TUNING].applied_value() as usize == Settings::TUNING_STRETCHED
            && !model.curves().contains_key("log10_B")
    }

    /// The half-pedal zone and the soft pedal's depth from their parameters (T-010 D1, D4).
    pub fn apply_pedal_settings(&self, engine: &mut PianoEngine) {
        let cells = self.store.cells();
        engine.set_pedal_settings(PedalSettings {
            half_start: cells[HALF_PEDAL_START].applied_value() / 100.0,
            half_end: cells[HALF_PEDAL_END].applied_value() / 100.0,
            soft_depth_db: cells[SOFT_DEPTH].applied_value(),
        });
    }

    pub fn apply_sympathetic(&self, engine: &mut PianoEngine) {
        let value = self.store.cells()[SYMPATHETIC].applied_value();
        engine.set_sympathetic_amount(value / 100.0);
    }

    pub fn apply_noises(&self, engine: &mut PianoEngine) {
        let cells = self.store.cells();
        engine.set_release_noise_amount(cells[RELEASE_NOISE].applied_value() / 100.0);
        engine.set_pedal_noise_amount(cells[PEDAL_NOISE].applied_value() / 100.0);
    }

    pub fn apply_strike_variation(&self, engine: &mut PianoEngine) {
        let value = self.store.cells()[STRIKE_VARIATION].applied_value();
        engine.set_strike_variation(value / 100.0);
    }

    pub(crate) fn room_settings(&self) -> (bool, f32) {
        let cells = self.store.cells();
        (
            cells[ROOM].applied_value() >= 0.5,
            cells[ROOM_LEVEL].applied_value(),
        )
    }

    pub fn apply_room(&self, engine: &mut PianoEngine) {
        let (enabled, db) = self.room_settings();
        engine.set_room(enabled, db);
        engine.set_room_engine(self.room_is_ssm());
    }

    pub(crate) fn room_is_ssm(&self) -> bool {
        self.store.cells()[ROOM_ENGINE].applied_value() >= 0.5
    }

    /// Whether the active tuning leaves `key` unmapped (T-049 D4, D5): the MTS-ESP master's
    /// note filter while it is followed, else the Scala mapping's `x` keys.
    pub fn is_filtered(&self, key: u8) -> bool {
        let cells = self.store.cells();
        if cells[MTS].applied_value() >= 0.5
            && let Some(source) = self.recompute.external()
            && source.has_master()
        {
            return source.should_filter_note(key);
        }
        cells[TUNING].applied_value() as usize == Settings::TUNING_SCALA
            && self.scala.is_unmapped(key)
    }
}

/// English editor text for instrument parameters, note fields and string fields.
pub fn text_pairs() -> impl Iterator<Item = (String, &'static str)> {
    [
        ("param", &DESCRIPTIONS[..]),
        ("note", &NOTE_FIELD_DESCRIPTIONS[..]),
        ("string", &STRING_FIELD_DESCRIPTIONS[..]),
    ]
    .into_iter()
    .flat_map(|(namespace, table)| {
        table
            .iter()
            .flat_map(move |desc| desc.text_pairs(namespace))
    })
}

#[cfg(test)]
mod text_tests {
    use super::*;

    #[test]
    fn host_names_are_stable() {
        assert_eq!(
            DESCRIPTIONS.map(|desc| desc.name),
            [
                "Gain",
                "String sustain",
                "A4",
                "Velocity curve",
                "Tuning",
                "Stretch",
                "Temperament",
                "Root",
                "Hardest touch",
                "MTS-ESP",
                "Brightness",
                "Release",
                "Hammer contact",
                "Half-pedal start",
                "Half-pedal end",
                "Soft pedal depth",
                "Sympathetic resonance",
                "Key release noise",
                "Pedal noise",
                "Quality",
                "Partial cap",
                "Cull threshold",
                "Separate strings",
                "Second polarisation",
                "Sympathetic partials",
                "Sympathetic cap",
                "Sympathetic rate",
                "Phantom max key",
                "Engine rate cap",
                "Adaptive quality",
                "Room",
                "Room level",
                "Room engine",
                "Strike variation",
            ]
        );
    }

    #[test]
    fn descriptor_texts_are_valid() {
        for table in [
            &DESCRIPTIONS[..],
            &NOTE_FIELD_DESCRIPTIONS,
            &STRING_FIELD_DESCRIPTIONS,
        ] {
            for desc in table {
                assert!(!desc.key.is_empty());
                assert!(desc.key.bytes().all(|byte| byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || byte == b'_'));
                assert!(
                    (1..=18).contains(&desc.short.chars().count()),
                    "{}",
                    desc.short
                );
                assert!(desc.description.ends_with('.') && !desc.description.contains('{'));
            }
        }
    }
}
