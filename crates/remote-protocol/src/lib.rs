//! Versioned JSON messages shared by the standalone server and browser editor.
#![deny(unsafe_code)]
use instruments_params::midi_map::{InvertedPedals, Pedal};
use instruments_params::{Class, ParamDesc, Scale};
use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 6;
/// A bit for each key code, 0 to 255. Codes up to 127 are MIDI keys; an instrument with several
/// keyboards names the keys of the others with the codes above (ADR-0011).
pub type KeySet = [u64; 4];
pub const MAX_MESSAGE_BYTES: usize = 262_144;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ScaleWire {
    Linear,
    Integer,
    Log,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ClassWire {
    Smoothed,
    AtStrike,
    Recompute,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ParamSpec {
    pub id: u32,
    pub name: String,
    pub key: String,
    pub short: String,
    pub description: String,
    pub group: String,
    pub unit: String,
    pub labels: Vec<String>,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub scale: ScaleWire,
    pub class: ClassWire,
    pub decimals: usize,
    pub automatable: bool,
}

impl ParamSpec {
    pub fn from_desc(desc: &ParamDesc) -> Self {
        Self {
            id: desc.id,
            name: desc.name.into(),
            key: desc.key.into(),
            short: desc.short.into(),
            description: desc.description.into(),
            group: desc.group.into(),
            unit: desc.unit.into(),
            labels: desc.labels.iter().copied().map(String::from).collect(),
            min: desc.min,
            max: desc.max,
            default: desc.default,
            scale: match desc.scale {
                Scale::Linear => ScaleWire::Linear,
                Scale::Integer => ScaleWire::Integer,
                Scale::Log => ScaleWire::Log,
            },
            class: match desc.class {
                Class::Smoothed => ClassWire::Smoothed,
                Class::AtStrike => ClassWire::AtStrike,
                Class::Recompute => ClassWire::Recompute,
            },
            decimals: desc.decimals,
            automatable: desc.automatable,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PedalWire {
    Sustain,
    Sostenuto,
    Soft,
}

impl From<Pedal> for PedalWire {
    fn from(pedal: Pedal) -> Self {
        match pedal {
            Pedal::Sustain => Self::Sustain,
            Pedal::Sostenuto => Self::Sostenuto,
            Pedal::Soft => Self::Soft,
        }
    }
}

impl From<PedalWire> for Pedal {
    fn from(pedal: PedalWire) -> Self {
        match pedal {
            PedalWire::Sustain => Self::Sustain,
            PedalWire::Sostenuto => Self::Sostenuto,
            PedalWire::Soft => Self::Soft,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct ParamValue {
    pub id: u32,
    pub value: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct NoteEditWire {
    pub note: u8,
    pub field: u32,
    pub value: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct StringEditWire {
    pub note: u8,
    pub string: u8,
    pub field: u32,
    pub value: f32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct PianoInit {
    pub undamped: [u64; 2],
    pub string_counts: Option<Vec<u8>>,
    pub note_edits: Vec<NoteEditWire>,
    pub string_edits: Vec<StringEditWire>,
    pub mts_has_master: bool,
    pub mts_scale_name: Option<String>,
    pub scala_name: Option<String>,
    pub scala_description: String,
    pub scala_has_mapping: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
#[allow(
    clippy::large_enum_variant,
    reason = "SetSetup is rare and parsed once per message; boxing would only obscure the wire type"
)]
pub enum ClientMessage {
    GetPhysicalValues {
        note: u8,
    },
    SelectModel {
        key: String,
    },
    AssignAbSlot {
        is_b: bool,
        key: String,
    },
    ToggleAb,
    RescanModels,
    Pair {
        code: String,
    },
    SetParam {
        id: u32,
        value: f32,
    },
    GestureBegin {
        id: u32,
    },
    GestureEnd {
        id: u32,
    },
    SetTranspose {
        transpose: i8,
    },
    /// Turn a pedal's polarity round (T-143, protocol 6).
    SetPedalInverted {
        pedal: PedalWire,
        inverted: bool,
    },
    SetNoteEdits {
        edits: Vec<NoteEditWire>,
    },
    SetStringEdits {
        edits: Vec<StringEditWire>,
    },
    /// `key` is a key code, see [`KeySet`].
    NoteOn {
        key: u8,
        velocity: u8,
    },
    NoteOff {
        key: u8,
    },
    ReleaseAllNotes,
    /// The standalone's *Setup* page (T-112 C, protocol 3): paired clients only.
    GetSetup,
    SetSetup {
        base: setup::SetupChoice,
        choice: setup::SetupChoice,
    },
}

// Missing means unchanged. An explicit JSON null clears a previously selected scale.
fn present_name<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(d).map(Some)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
#[allow(
    clippy::large_enum_variant,
    reason = "Keep the one-time Hello payload directly constructible by both peers"
)]
pub enum ServerMessage {
    PhysicalValues {
        note: u8,
        /// Serialized piano readout snapshot. The protocol is shared by non-piano clients.
        values: serde_json::Value,
    },
    ModelsChanged {
        models: ModelsStateWire,
        title: String,
        attribution: String,
        piano_init: Option<PianoInit>,
        disabled_reasons: Vec<(u32, String)>,
    },
    DisabledReasonsChanged {
        disabled_reasons: Vec<(u32, String)>,
    },
    Hello {
        models: ModelsStateWire,
        disabled_reasons: Vec<(u32, String)>,
        protocol_version: u32,
        instrument_id: String,
        instrument_name: String,
        title: String,
        attribution: String,
        paired: bool,
        params: Vec<ParamSpec>,
        values: Vec<ParamValue>,
        transpose: i8,
        /// Sustain, sostenuto, soft. The default lets a page read an older server's greeting
        /// and tell that the versions differ.
        #[serde(default)]
        inverted_pedals: InvertedPedals,
        piano: Option<PianoInit>,
        cjk_font_url: Option<String>,
    },
    Paired {
        ok: bool,
        error: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        rate_limited: bool,
    },
    ParamChanged {
        id: u32,
        value: f32,
    },
    ParamsChanged {
        values: Vec<ParamValue>,
    },
    TransposeChanged {
        transpose: i8,
    },
    InvertedPedalsChanged {
        inverted_pedals: InvertedPedals,
    },
    PianoEditsChanged {
        note_edits: Option<Vec<NoteEditWire>>,
        string_edits: Option<Vec<StringEditWire>>,
        mts_has_master: Option<bool>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present_name"
        )]
        mts_scale_name: Option<Option<String>>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present_name"
        )]
        scala_name: Option<Option<String>>,
        scala_description: Option<String>,
        scala_has_mapping: Option<bool>,
    },
    Telemetry {
        active_voices: u32,
        active_partials: u32,
        latency_samples: u32,
        sample_rate_hz: u32,
        cpu_load_percent: f32,
        held: KeySet,
        sounding: KeySet,
        sustain: u8,
        sostenuto: bool,
        soft: u8,
        peaks: [f32; 2],
        /// Turns per second of a rotary speaker's horn and drum, for an instrument with one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rotor_hz: Option<[f32; 2]>,
    },
    Error {
        code: String,
        message: String,
    },
    /// The *Setup* page's state, the answer to `GetSetup` and `SetSetup` (paired clients).
    SetupChanged {
        setup: setup::SetupWire,
    },
}

pub fn normalize_pairing_code(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_ascii_whitespace() && *c != '-')
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn round_trip<T: Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug>(
        message: T,
    ) {
        let json = serde_json::to_string(&message).unwrap();
        assert_eq!(serde_json::from_str::<T>(&json).unwrap(), message);
    }
    const NOTE: NoteEditWire = NoteEditWire {
        note: 60,
        field: 4,
        value: 0.25,
    };
    const STRING: StringEditWire = StringEditWire {
        note: 60,
        string: 1,
        field: 3,
        value: 1.5,
    };
    #[test]
    fn full_string_edit_message_fits() {
        let msg = ClientMessage::SetStringEdits {
            edits: vec![
                StringEditWire {
                    value: f32::MIN,
                    ..STRING
                };
                88 * 3 * 6
            ],
        };
        assert!(serde_json::to_vec(&msg).unwrap().len() < MAX_MESSAGE_BYTES);
    }
    #[test]
    fn client_messages() {
        use ClientMessage::*;
        for msg in [
            SelectModel { key: "one".into() },
            AssignAbSlot {
                key: "two".into(),
                is_b: true,
            },
            ToggleAb,
            RescanModels,
            Pair {
                code: "1234".into(),
            },
            SetParam { id: 42, value: 0.5 },
            GestureBegin { id: 42 },
            GestureEnd { id: 42 },
            SetTranspose { transpose: -3 },
            SetPedalInverted {
                pedal: PedalWire::Sostenuto,
                inverted: true,
            },
            SetNoteEdits { edits: vec![NOTE] },
            SetStringEdits {
                edits: vec![STRING],
            },
            NoteOn {
                key: 60,
                velocity: 127,
            },
            NoteOff { key: 60 },
            ReleaseAllNotes,
        ] {
            round_trip(msg);
        }
    }
    #[test]
    fn server_messages_and_descriptor() {
        use ServerMessage::*;
        let desc = ParamDesc {
            id: 1,
            name: "Mode",
            key: "mode",
            short: "M",
            description: "Choose mode",
            group: "Group",
            unit: "",
            labels: &["Off", "On"],
            min: 0.,
            max: 1.,
            default: 1.,
            scale: Scale::Integer,
            class: Class::AtStrike,
            decimals: 0,
            automatable: true,
        };
        let spec = ParamSpec::from_desc(&desc);
        assert_eq!(spec.labels, desc.labels);
        assert_eq!(spec.class, ClassWire::AtStrike);
        assert_eq!(spec.scale, ScaleWire::Integer);
        assert_eq!(spec.key, desc.key);
        let value = ParamValue { id: 1, value: 1. };
        for msg in [
            ModelsChanged {
                title: "Piano · Grand".into(),
                models: ModelsStateWire {
                    status: ModelSwitchStatusWire::Fallback("lost".into(), "current".into()),
                    models: vec![ModelEntryWire::default()],
                    ..Default::default()
                },
                attribution: "credit".into(),
                piano_init: None,
                disabled_reasons: vec![],
            },
            DisabledReasonsChanged {
                disabled_reasons: vec![(3, "reason.room_off".into())],
            },
            Hello {
                models: Default::default(),
                disabled_reasons: vec![],
                protocol_version: PROTOCOL_VERSION,
                instrument_id: "piano".into(),
                instrument_name: "Piano".into(),
                title: "Title".into(),
                attribution: String::new(),
                paired: false,
                params: vec![spec],
                values: vec![value],
                transpose: 0,
                inverted_pedals: [true, false, false],
                piano: Some(PianoInit {
                    undamped: [u64::MAX, 0],
                    ..Default::default()
                }),
                cjk_font_url: Some("/font.ttf".into()),
            },
            Paired {
                ok: true,
                error: None,
                rate_limited: false,
            },
            Paired {
                ok: false,
                error: Some("Wait".into()),
                rate_limited: true,
            },
            ParamChanged { id: 1, value: 0. },
            ParamsChanged {
                values: vec![value],
            },
            TransposeChanged { transpose: -12 },
            InvertedPedalsChanged {
                inverted_pedals: [false, true, false],
            },
            PianoEditsChanged {
                note_edits: Some(vec![NOTE]),
                string_edits: Some(vec![STRING]),
                mts_has_master: Some(false),
                mts_scale_name: Some(None),
                scala_name: None,
                scala_description: None,
                scala_has_mapping: None,
            },
            Telemetry {
                active_voices: 0,
                active_partials: 0,
                latency_samples: 0,
                sample_rate_hz: 48000,
                cpu_load_percent: 0.,
                held: [u64::MAX, 1, 0, 1],
                sounding: [0, 1, 0, 0],
                sustain: 50,
                sostenuto: true,
                soft: 10,
                peaks: [0.1, 0.2],
                rotor_hz: Some([6.6, 5.7]),
            },
            Error {
                code: "bad_code".into(),
                message: "Invalid code".into(),
            },
        ] {
            round_trip(msg);
        }
    }
    #[test]
    fn pairing_code() {
        assert_eq!(normalize_pairing_code(" 0A-\t3\r\n4 "), "0A34 ");
    }
    #[test]
    fn invalid_json() {
        for json in [
            "{",
            r#"{"type":"unknown"}"#,
            r#"{"type":"note_on","key":256,"velocity":1}"#,
            r#"{"type":"set_param","id":2}"#,
        ] {
            assert!(serde_json::from_str::<ClientMessage>(json).is_err());
            assert!(serde_json::from_str::<ServerMessage>(json).is_err());
        }
    }
}

mod models;
pub mod setup;
pub use models::*;
