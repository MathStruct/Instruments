use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelCapabilitiesWire {
    pub per_note_edits: bool,
    pub per_string_edits: bool,
    pub extended_key_range: bool,
    pub real_una_corda: bool,
    pub sympathetic_resonance: bool,
    pub mechanical_noises: bool,
    pub live_latency_samples: u32,
    pub offline_latency_samples: u32,
    pub live_capable: bool,
    /// Lowest MIDI key and number of keys, where the models of one instrument differ in them.
    #[serde(default)]
    pub key_range: Option<(u8, u8)>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelEntryWire {
    pub key: String,
    pub display_name: String,
    pub version: String,
    pub kind: String,
    pub license: String,
    pub size_bytes: u64,
    pub source: SourceWire,
    pub capabilities: ModelCapabilitiesWire,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceWire {
    #[default]
    BuiltIn,
    User,
    Custom,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelSwitchStatusWire {
    #[default]
    Idle,
    Loading(String),
    Failed(String, String),
    Fallback(String, String),
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelsStateWire {
    pub models: Vec<ModelEntryWire>,
    pub active_key: String,
    pub slot_a: Option<String>,
    pub slot_b: Option<String>,
    pub status: ModelSwitchStatusWire,
    pub warnings: Vec<String>,
    pub user_models_dir: Option<String>,
}
impl ModelsStateWire {
    pub fn active(&self) -> Option<&ModelEntryWire> {
        self.models.iter().find(|m| m.key == self.active_key)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ModelAction {
    Select(String),
    AssignSlotA(String),
    AssignSlotB(String),
    ToggleAb,
    Rescan,
}
impl From<ModelAction> for crate::ClientMessage {
    fn from(a: ModelAction) -> Self {
        match a {
            ModelAction::Select(key) => Self::SelectModel { key },
            ModelAction::AssignSlotA(key) => Self::AssignAbSlot { is_b: false, key },
            ModelAction::AssignSlotB(key) => Self::AssignAbSlot { is_b: true, key },
            ModelAction::ToggleAb => Self::ToggleAb,
            ModelAction::Rescan => Self::RescanModels,
        }
    }
}

#[cfg(feature = "native")]
mod native {
    use super::*;
    use instruments_instrument::{
        Instrument, ModelCatalog, ModelManager, ModelSource, ModelSwitchStatus,
    };
    impl ModelsStateWire {
        pub fn read<I: Instrument>(manager: &ModelManager<I>) -> Self {
            let mut catalog = manager.catalog();
            let active = manager.active_entry();
            let active_key = active.key.clone();
            // The model that plays, also when its folder holds another one by now.
            match catalog.entries.iter_mut().find(|e| e.key == active_key) {
                Some(entry) => *entry = active,
                None => catalog.entries.push(active),
            }
            let (slot_a, slot_b) = manager.ab_slots();
            Self {
                slot_a,
                slot_b,
                active_key,
                user_models_dir: ModelCatalog::user_models_dir(I::INFO.id)
                    .map(|p| p.display().to_string()),
                warnings: catalog
                    .warnings
                    .into_iter()
                    .map(|w| format!("{} · {}", w.path.display(), w.message))
                    .collect(),
                status: match manager.status() {
                    ModelSwitchStatus::Idle => ModelSwitchStatusWire::Idle,
                    ModelSwitchStatus::Loading { target_name, .. } => {
                        ModelSwitchStatusWire::Loading(target_name)
                    }
                    ModelSwitchStatus::Failed {
                        target_name,
                        message,
                        ..
                    } => ModelSwitchStatusWire::Failed(target_name, message),
                    ModelSwitchStatus::Fallback {
                        requested,
                        active_name,
                    } => ModelSwitchStatusWire::Fallback(
                        format!("{} {}", requested.name, requested.version),
                        active_name,
                    ),
                },
                models: catalog
                    .entries
                    .into_iter()
                    .map(|e| {
                        let c = e.capabilities;
                        ModelEntryWire {
                            key: e.key,
                            display_name: e.display_name,
                            version: e.id.version,
                            kind: e.kind_label,
                            license: e.license,
                            size_bytes: e.size_bytes,
                            source: match e.source {
                                ModelSource::Embedded => SourceWire::BuiltIn,
                                ModelSource::UserDir(_) => SourceWire::User,
                                ModelSource::ExplicitPath(_) => SourceWire::Custom,
                            },
                            capabilities: ModelCapabilitiesWire {
                                per_note_edits: c.per_note_edits,
                                per_string_edits: c.per_string_edits,
                                extended_key_range: c.extended_key_range,
                                real_una_corda: c.real_una_corda,
                                sympathetic_resonance: c.sympathetic_resonance,
                                mechanical_noises: c.mechanical_noises,
                                live_latency_samples: c.live_latency_samples,
                                offline_latency_samples: c.offline_latency_samples,
                                live_capable: c.live_capable,
                                key_range: c.key_range,
                            },
                        }
                    })
                    .collect(),
            }
        }
    }
    impl ModelAction {
        pub fn apply<I: Instrument>(
            self,
            m: &ModelManager<I>,
            scan: impl FnOnce() -> ModelCatalog,
        ) -> Result<(), String> {
            let (mut a, mut b) = m.ab_slots();
            match self {
                Self::Select(k) => return m.request_switch(&k),
                Self::ToggleAb => return m.toggle_ab(),
                Self::AssignSlotA(k) => a = Some(k),
                Self::AssignSlotB(k) => b = Some(k),
                Self::Rescan => {
                    m.rescan(scan());
                    return Ok(());
                }
            }
            let catalog = m.catalog();
            if [&a, &b]
                .into_iter()
                .flatten()
                .any(|k| catalog.find_by_key(k).is_none())
            {
                return Err("Unknown model".into());
            }
            m.set_ab_slots(a, b);
            Ok(())
        }
    }
}
