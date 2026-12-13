//! Version strings shown in release artifacts and user interfaces.

/// Display a date-based Cargo version as `YYYYMMDD.N`.
pub fn display_version(cargo: &str) -> &str {
    cargo
        .strip_suffix(".0")
        .filter(|tag| release_parts(tag).is_some())
        .unwrap_or(cargo)
}

/// The displayed version of this build.
pub fn version() -> &'static str {
    display_version(env!("CARGO_PKG_VERSION"))
}

/// Split a release tag by shape. Calendar validation belongs to the release tool.
pub(crate) fn release_parts(tag: &str) -> Option<(&str, &str)> {
    let (date, counter) = tag.split_once('.')?;
    (date.len() == 8
        && date.bytes().all(|byte| byte.is_ascii_digit())
        && matches!(counter.as_bytes().first(), Some(b'1'..=b'9'))
        && counter.bytes().all(|byte| byte.is_ascii_digit()))
    .then_some((date, counter))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_date_versions_without_the_patch() {
        for (cargo, display) in [
            ("20261212.1.0", "20261212.1"),
            ("20261212.12.0", "20261212.12"),
            ("0.1.0", "0.1.0"),
            ("20261212.1.1", "20261212.1.1"),
            ("2026121.1.0", "2026121.1.0"),
            ("202612120.1.0", "202612120.1.0"),
            ("20261212.0.0", "20261212.0.0"),
            ("20261212.01.0", "20261212.01.0"),
        ] {
            assert_eq!(display_version(cargo), display);
        }
        assert_eq!(version(), display_version(env!("CARGO_PKG_VERSION")));
    }
}
