use std::{
    ffi::CStr,
    path::{Path, PathBuf},
};

use instruments_instrument::{Instrument, presets as shared};
use instruments_params::{ModelId, PresetMetadata, Snapshot};
pub use shared::{
    ApplyReport, FactoryPreset, UserPresetScan, latin1, preset_slug, resolve_user_path,
};

use crate::params::{
    SharedParams, note_edits_from, note_records, string_counts, string_edits_from, string_records,
};
use crate::{Piano, model_file::PianoModelV8, tuning};

pub const FACTORY_PRESETS: &[(&CStr, &str)] = &[
    (c"default", include_str!("../presets/default.inpiano")),
    (
        c"baroque-pitch",
        include_str!("../presets/baroque-pitch.inpiano"),
    ),
    (
        c"long-sustain",
        include_str!("../presets/long-sustain.inpiano"),
    ),
    (
        c"werckmeister-iii",
        include_str!("../presets/werckmeister-iii.inpiano"),
    ),
];

pub fn default_export_path(dir: &Path, name: &str) -> PathBuf {
    shared::default_export_path(&Piano::INFO, dir, name)
}

pub fn normalize_preset_path(path: &Path) -> PathBuf {
    shared::normalize_preset_path(&Piano::INFO, path)
}

pub fn user_preset_directory() -> Option<PathBuf> {
    shared::user_preset_directory(&Piano::INFO)
}

pub fn factory_presets() -> Vec<FactoryPreset> {
    shared::factory_presets::<Piano>()
}

pub fn list_user_presets(dir: &Path) -> UserPresetScan {
    shared::list_user_presets::<Piano>(dir)
}

pub fn read_preset_file(path: &Path) -> Result<(Snapshot, PresetMetadata), String> {
    shared::read_preset_file::<Piano>(path).map_err(|error| error.to_string())
}

pub fn write_preset_file(
    path: &Path,
    snapshot: &Snapshot,
    metadata: &PresetMetadata,
) -> Result<(), String> {
    shared::write_preset_file::<Piano>(path, snapshot, metadata).map_err(|error| error.to_string())
}

pub fn read_factory_preset(key: &CStr) -> Result<(Snapshot, PresetMetadata), String> {
    shared::read_factory_preset::<Piano>(key).map_err(|error| error.to_string())
}

pub fn export_snapshot(params: &SharedParams, model: &PianoModelV8) -> Snapshot {
    let manifest = model.manifest();
    export_snapshot_with_id(
        params,
        ModelId {
            name: manifest.name.clone(),
            version: manifest.model_version.clone(),
        },
    )
}

pub fn export_snapshot_with_id(params: &SharedParams, model: ModelId) -> Snapshot {
    let mut snapshot = params.store.snapshot(Some(model));
    snapshot.tuning = params.scala.files();
    snapshot.notes = note_records(&params.recompute.note_edits());
    snapshot.strings = string_records(&params.recompute.string_edits());
    snapshot
}

pub fn apply_snapshot(
    params: &SharedParams,
    model: &PianoModelV8,
    snapshot: &Snapshot,
) -> Result<(ApplyReport, Vec<String>), String> {
    let mut warnings = Vec::new();
    if let Some(files) = &snapshot.tuning {
        tuning::parse(files)?;
    }
    params
        .scala
        .install(&params.recompute, snapshot.tuning.clone())
        .expect("parsed above");
    params.store.apply_snapshot(snapshot);
    params.sync_recompute();
    // T-047 D6: a load replaces every note edit (none saved = none after loading)
    let (edits, dropped) = note_edits_from(&snapshot.notes);
    params.recompute.set_note_edits(&edits);
    let (strings, dropped_strings) =
        string_edits_from(&snapshot.strings, string_counts(model).as_ref());
    params.recompute.set_string_edits(&strings);
    if params.stretch_unavailable(model) {
        warnings.push(crate::params::STRETCH_WARNING.into());
    }
    let current = model.manifest();
    let mut model_mismatch = None;
    if let Some(saved) = &snapshot.model
        && (saved.name != current.name || saved.version != current.model_version)
    {
        model_mismatch = Some((
            saved.clone(),
            ModelId {
                name: current.name.clone(),
                version: current.model_version.clone(),
            },
        ));
        // Debug formatting quotes and escapes the identities, including newlines and NULs.
        warnings.push(format!(
            "Instruments Piano settings use model {:?} {:?}. The loaded model is {:?} {:?}.",
            saved.name, saved.version, current.name, current.model_version,
        ));
        let kept_strings = strings.iter().count();
        if kept_strings > 0 {
            warnings.push(format!("Instruments Piano: {kept_strings} string edits were made with model {:?} {:?}; they are kept.", saved.name,saved.version));
        }
        let kept = edits.iter().count();
        if kept > 0 {
            warnings.push(format!(
                    "Instruments Piano: {kept} note edits were made with model {:?} {:?}; they are kept.",
                    saved.name, saved.version,
                ));
        }
    }
    if dropped_strings > 0 {
        warnings.push(format!("Instruments Piano: {dropped_strings} string edits target no string on this model, no field or no number and were dropped."));
    }
    if dropped > 0 {
        warnings.push(format!(
                "Instruments Piano: {dropped} note edits name no key, no field or no number and were dropped."
            ));
    }
    Ok((
        ApplyReport {
            model_mismatch,
            kept_note_edits: edits.iter().count(),
            kept_string_edits: strings.iter().count(),
            dropped_note_edits: dropped,
            dropped_string_edits: dropped_strings,
        },
        warnings,
    ))
}
