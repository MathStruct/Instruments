//! The piano model the plugin plays: the committed `salamander-c5` model, compiled into the
//! plugin (T-009 D1) and parsed once per process (D2).

use std::sync::OnceLock;

use clack_plugin::prelude::PluginError;
use instruments_model_format::piano::PianoModelV5;

/// The model directory, relative to this file.
macro_rules! model_dir {
    () => {
        "../../../models/piano/salamander-c5/2026-12-07-r2/"
    };
}

const MANIFEST: &str = include_str!(concat!(model_dir!(), "manifest.toml"));
const TENSORS: &[u8] = include_bytes!(concat!(model_dir!(), "model.safetensors"));

/// The parsed and validated model. Parsed on the first call (main thread, `new_shared`); an
/// invalid model fails the plugin's instantiation, with the cause on stderr for the host's log.
pub fn model() -> Result<&'static PianoModelV5, PluginError> {
    static MODEL: OnceLock<Option<PianoModelV5>> = OnceLock::new();
    MODEL
        .get_or_init(|| {
            PianoModelV5::from_bytes(MANIFEST, TENSORS)
                .inspect_err(|e| {
                    eprintln!(
                        "{}: the built-in piano model is invalid: {e}",
                        crate::PLUGIN_NAME
                    )
                })
                .ok()
        })
        .as_ref()
        .ok_or(PluginError::Message("The built-in piano model is invalid"))
}

/// The attribution the model's licence asks for (CC BY): "<model> (<licence>), fitted from
/// <source attribution>; …".
pub fn attribution(model: &PianoModelV5) -> String {
    let m = model.manifest();
    let sources: Vec<String> = m
        .sources
        .iter()
        .map(|s| {
            s.attribution
                .clone()
                .unwrap_or_else(|| format!("{} ({})", s.name, s.license))
        })
        .collect();
    format!(
        "Model {} {} ({}), fitted from {}",
        m.name,
        m.model_version,
        m.license,
        sources.join("; ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_model_parses_and_names_its_source() {
        let m = model().unwrap();
        assert_eq!(m.manifest().name, "salamander-c5");
        let a = attribution(m);
        assert!(a.contains("CC-BY-4.0"), "{a}");
        assert!(
            a.contains("Salamander Grand Piano V3 by Alexander Holm (CC BY 3.0)"),
            "{a}"
        );
    }
}
