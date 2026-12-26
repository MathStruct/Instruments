//! The built-in models of the *Electric Piano*, compiled in and parsed once.

use std::sync::{Arc, OnceLock};

use crate::model_file::BarModel;

/// A model of the bundle.
pub(crate) struct BuiltIn {
    /// The name in the product (Spec 006, *Names*).
    pub display_name: &'static str,
    manifest: &'static str,
    pub tensors: &'static [u8],
    parsed: OnceLock<Result<Arc<BarModel>, String>>,
}

macro_rules! built_in {
    ($display_name:literal, $directory:literal) => {
        BuiltIn {
            display_name: $display_name,
            manifest: include_str!(concat!(
                "../../../models/electric-piano/",
                $directory,
                "/manifest.toml"
            )),
            tensors: include_bytes!(concat!(
                "../../../models/electric-piano/",
                $directory,
                "/model.safetensors"
            )),
            parsed: OnceLock::new(),
        }
    };
}

/// The first one plays when nothing else is chosen.
pub(crate) static BUILT_IN: [BuiltIn; 2] = [
    built_in!("Tine Piano", "tine-piano-published/2026-12-26"),
    built_in!("Reed Piano", "reed-piano-published/2026-12-26"),
];

impl BuiltIn {
    /// The parsed and validated model. Call off the audio thread.
    pub fn model(&self) -> Result<&Arc<BarModel>, String> {
        self.parsed
            .get_or_init(|| {
                BarModel::from_bytes(self.manifest, self.tensors)
                    .map(Arc::new)
                    .map_err(|e| format!("The built-in {} is invalid: {e}", self.display_name))
            })
            .as_ref()
            .map_err(Clone::clone)
    }
}

/// What the model is and what it was made from.
pub fn attribution(model: &BarModel) -> String {
    let m = &model.manifest;
    let sources: Vec<_> = m.sources.iter().map(|s| s.name.as_str()).collect();
    format!(
        "Model {} {} ({}). Sources: {}. This project is not affiliated with any maker of electric pianos.",
        m.name,
        m.model_version,
        m.license,
        sources.join("; ")
    )
}
