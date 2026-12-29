//! What the manifests of all instruments share: where a model comes from and how its golden
//! vectors are compared.

use std::io::Read;
use std::path::Path;

use serde::Deserialize;

use crate::{Error, GOLDEN_FILE, MANIFEST_FILE, Result, invalid};

/// Enforce the discovery limit again at selection time, even if a file changed.
pub fn read_manifest(dir: &Path) -> Result<String> {
    const LIMIT: u64 = 256 * 1024;
    let path = dir.join(MANIFEST_FILE);
    if !path
        .metadata()
        .map_err(|source| Error::Io {
            path: path.clone(),
            source,
        })?
        .is_file()
    {
        return invalid!("Missing manifest.toml");
    }
    let mut bytes = Vec::new();
    std::fs::File::open(&path)
        .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|source| Error::Io { path, source })?;
    if bytes.len() as u64 > LIMIT {
        return invalid!("Manifest exceeds 256 KiB");
    }
    String::from_utf8(bytes).map_err(|_| Error::Invalid("manifest.toml is not UTF-8".into()))
}

/// Has something other than white space.
pub fn nonempty(s: &str) -> bool {
    !s.trim().is_empty()
}

/// A model's name or version: not empty, and short enough to go into a project's state with the
/// parameters.
pub fn is_label(s: &str) -> bool {
    nonempty(s) && s.len() <= 1024
}

/// Finite and above zero.
pub fn finite_pos(x: f64) -> bool {
    x.is_finite() && x > 0.0
}

/// Finite and not negative.
pub fn finite_nonneg(x: f64) -> bool {
    x.is_finite() && x >= 0.0
}

/// One entry of `[[sources]]`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    /// Name of the source.
    pub name: String,
    /// Its licence.
    pub license: String,
    /// Author.
    #[serde(default)]
    pub author: Option<String>,
    /// Where it is.
    #[serde(default)]
    pub url: Option<String>,
    /// Checksum of the data used.
    #[serde(default)]
    pub sha256: Option<String>,
    /// Attribution line.
    #[serde(default)]
    pub attribution: Option<String>,
}

/// `[fit]`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fit {
    /// Git commit of the fitting code.
    pub commit: String,
    /// SHA-256 of `training/Manifest.toml`.
    pub julia_manifest_sha256: String,
    /// Tasks that produced the fit.
    pub tasks: Vec<String>,
    /// Final loss, if one applies.
    #[serde(default)]
    pub loss: Option<f64>,
}

/// `[golden]`: how the golden vectors are compared.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoldenSpec {
    /// Rate of the golden output.
    pub rate_hz: u32,
    /// Length of the golden output.
    pub seconds: f64,
    /// Tolerance: max abs error relative to the output's peak.
    pub max_abs_error_rel_peak: f64,
    /// Block sizes the engine must match at.
    pub block_sizes: Vec<usize>,
}

impl GoldenSpec {
    /// Number of output samples, `round(rate_hz · seconds)`.
    pub fn samples(&self) -> usize {
        (f64::from(self.rate_hz) * self.seconds).round() as usize
    }

    pub fn check(&self) -> Result<()> {
        if self.rate_hz == 0
            || !finite_pos(self.seconds)
            || !finite_pos(self.max_abs_error_rel_peak)
        {
            return invalid!(
                "golden: rate_hz, seconds and max_abs_error_rel_peak must be positive"
            );
        }
        if self.block_sizes.is_empty() || self.block_sizes.contains(&0) {
            return invalid!("golden.block_sizes must be a non-empty list of positive sizes");
        }
        Ok(())
    }
}

impl Fit {
    pub fn check(&self) -> Result<()> {
        if !nonempty(&self.commit) || !nonempty(&self.julia_manifest_sha256) {
            return invalid!("fit.commit and fit.julia_manifest_sha256 must be non-empty");
        }
        if !self.tasks.iter().all(|s| nonempty(s)) {
            return invalid!("fit.tasks entries must be non-empty");
        }
        Ok(())
    }
}

/// A model names its licence and what it was made from (ADR-0007).
pub fn check_sources(license: &str, sources: &[Source]) -> Result<()> {
    if !nonempty(license) {
        return invalid!("license must be non-empty (ADR-0007)");
    }
    if sources.is_empty()
        || !sources
            .iter()
            .all(|s| nonempty(&s.name) && nonempty(&s.license))
    {
        return invalid!(
            "sources must be a non-empty list, each with a name and a licence (ADR-0007)"
        );
    }
    Ok(())
}

/// `dir` has golden vectors exactly when the manifest has a `[golden]` table.
pub fn check_golden_file(dir: &Path, table: bool) -> Result<()> {
    match (table, dir.join(GOLDEN_FILE).is_file()) {
        (true, false) => invalid!("[golden] table without {GOLDEN_FILE}"),
        (false, true) => invalid!("{GOLDEN_FILE} without a [golden] table in the manifest"),
        _ => Ok(()),
    }
}
