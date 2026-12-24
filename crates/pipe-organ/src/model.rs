//! The built-in organ: the committed `small-organ` model, compiled in and parsed once.

use std::sync::{Arc, OnceLock};

use crate::model_file::OrganModel;

macro_rules! model_dir {
    () => {
        "../../../models/pipe-organ/small-organ/2026-12-23/"
    };
}

const MANIFEST: &str = include_str!(concat!(model_dir!(), "manifest.toml"));
pub(crate) const TENSORS: &[u8] = include_bytes!(concat!(model_dir!(), "model.safetensors"));

/// The parsed and validated model. Call off the audio thread.
pub fn model() -> Result<&'static Arc<OrganModel>, String> {
    static MODEL: OnceLock<Result<Arc<OrganModel>, String>> = OnceLock::new();
    MODEL
        .get_or_init(|| {
            OrganModel::from_bytes(MANIFEST, TENSORS)
                .map(Arc::new)
                .map_err(|e| format!("The built-in organ model is invalid: {e}"))
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// What the model is and what it was made from.
pub fn attribution(model: &OrganModel) -> String {
    let m = &model.manifest;
    let sources: Vec<_> = m.sources.iter().map(|s| s.name.as_str()).collect();
    format!(
        "Model {} {} ({}), designed from published physics, without recordings: {}",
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
    fn the_built_in_model_parses_and_covers_every_stop() {
        let m = model().unwrap();
        assert_eq!(m.manifest.name, "small-organ");
        for stop in crate::params::STOPS {
            assert!(
                m.manifest.ranks.iter().any(|r| r.stop == stop.rank),
                "{}",
                stop.rank
            );
        }
        for rank in &m.manifest.ranks {
            assert!(
                crate::params::STOPS.iter().any(|s| s.rank == rank.stop),
                "{}",
                rank.stop
            );
        }
        assert!(attribution(m).contains("MIT"));
    }

    #[test]
    fn a_damaged_model_is_refused() {
        assert!(OrganModel::from_bytes(MANIFEST, &TENSORS[..TENSORS.len() / 2]).is_err());
        let other = MANIFEST.replace("\"jet_travel\"", "\"jet_time\"");
        assert!(OrganModel::from_bytes(&other, TENSORS).is_err());
        let other = MANIFEST.replacen("shape = [2, 142, 17]", "shape = [2, 143, 17]", 1);
        assert!(OrganModel::from_bytes(&other, TENSORS).is_err());
        let other = MANIFEST.replacen("license = \"MIT\"", "license = \"\"", 1);
        assert!(OrganModel::from_bytes(&other, TENSORS).is_err());
        let other = MANIFEST.replacen("pipes = 56", "pipes = 57", 1);
        assert!(OrganModel::from_bytes(&other, TENSORS).is_err());
    }
}
