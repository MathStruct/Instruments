//! The piano model the plugin plays: the committed `salamander-c5` model, compiled into the
//! plugin (T-009 D1) and parsed once per process (D2).

use std::sync::{Arc, OnceLock};

use crate::model_file::PianoModelV8;

/// The model directory, relative to this file.
macro_rules! model_dir {
    () => {
        "../../../models/piano/salamander-c5/2026-12-16/"
    };
}

const MANIFEST: &str = include_str!(concat!(model_dir!(), "manifest.toml"));
pub(crate) const TENSORS: &[u8] = include_bytes!(concat!(model_dir!(), "model.safetensors"));

/// The parsed and validated model. Parsed on the first call (main thread, `new_shared`); an
/// invalid model fails the plugin's instantiation, with the cause on stderr for the host's log.
pub fn model() -> Result<&'static PianoModelV8, &'static str> {
    shared().map(Arc::as_ref)
}
pub(crate) fn shared() -> Result<&'static Arc<PianoModelV8>, &'static str> {
    static MODEL: OnceLock<Option<Arc<PianoModelV8>>> = OnceLock::new();
    MODEL
        .get_or_init(|| {
            PianoModelV8::from_bytes(MANIFEST, TENSORS)
                .inspect_err(|e| {
                    eprintln!("Instruments Piano: the built-in piano model is invalid: {e}")
                })
                .ok()
                .map(Arc::new)
        })
        .as_ref()
        .ok_or("The built-in piano model is invalid")
}

/// The attribution the model's licence asks for (CC BY): "<model> (<licence>), fitted from
/// <source attribution>; …".
pub fn attribution(model: &PianoModelV8) -> String {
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
