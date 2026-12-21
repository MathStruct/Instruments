//! Maps ELF `NEEDED` shared-library entries of the Linux release binaries to
//! Debian and Arch package dependencies and checks glibc/ELF portability (T-113 D5).

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

/// Minimum glibc baseline targeted by the Linux release archives (Ubuntu 22.04, T-023 D1 / T-113 D2).
pub const MIN_GLIBC_VERSION: (u32, u32) = (2, 35);

/// Hand-maintained mapping from ELF `NEEDED` soname to `(debian_dep, arch_dep)`.
/// Libraries loaded at run time (`dlopen`) must never appear here: they belong in
/// `DEB_RECOMMENDS` / `ARCH_OPTDEPENDS` so headless installs keep working (T-113 D5).
const KNOWN_NEEDED: &[(&str, &str, &str)] = &[
    ("libc.so.6", "libc6", "glibc"),
    ("libm.so.6", "libc6", "glibc"),
    ("libdl.so.2", "libc6", "glibc"),
    ("libpthread.so.0", "libc6", "glibc"),
    ("librt.so.1", "libc6", "glibc"),
    ("ld-linux-x86-64.so.2", "libc6", "glibc"),
    ("ld-linux-aarch64.so.1", "libc6", "glibc"),
    ("libgcc_s.so.1", "libgcc-s1", "gcc-libs"),
    ("libstdc++.so.6", "libstdc++6", "gcc-libs"),
    ("libasound.so.2", "libasound2t64 | libasound2", "alsa-lib"),
];

/// Per-binary expected `NEEDED` contract: `(required, optional_glibc_compat)`.
/// `optional_glibc_compat` covers arch-specific dynamic linkers and legacy glibc sub-libraries
/// merged into `libc.so.6` since glibc 2.34.
const CLAP_REQUIRED_NEEDED: &[&str] = &["libgcc_s.so.1", "libm.so.6", "libc.so.6"];
const VST3_REQUIRED_NEEDED: &[&str] =
    &["libstdc++.so.6", "libgcc_s.so.1", "libm.so.6", "libc.so.6"];
const STANDALONE_REQUIRED_NEEDED: &[&str] =
    &["libasound.so.2", "libgcc_s.so.1", "libm.so.6", "libc.so.6"];
const OPTIONAL_GLIBC_NEEDED: &[&str] = &[
    "ld-linux-x86-64.so.2",
    "ld-linux-aarch64.so.1",
    "libdl.so.2",
    "libpthread.so.0",
    "librt.so.1",
];

/// Expected Debian hard dependencies at the baseline glibc 2.35.
pub const EXPECTED_DEB_DEPENDS: &[&str] = &[
    "libc6 (>= 2.35)",
    "libgcc-s1",
    "libstdc++6",
    "libasound2t64 | libasound2",
];

/// Expected Arch hard dependencies derived from the release binaries' `NEEDED` entries.
/// Uses `gcc-libs` so the PKGBUILD resolves cleanly on both x86_64 Arch (where `gcc-libs`
/// pulls `libgcc` and `libstdc++`) and Arch Linux ARM (`aarch64`).
pub const EXPECTED_ARCH_ELF_DEPENDS: &[&str] = &["glibc", "gcc-libs", "alsa-lib"];

/// Non-ELF Arch runtime dependency required for `/usr/share/icons/hicolor/`.
pub const ARCH_DATA_DEPENDS: &[&str] = &["hicolor-icon-theme"];

/// Libraries loaded at run time (OpenGL, Wayland, X11, xkbcommon, JACK) and the hicolor icon
/// directory theme: Debian `Recommends` so the package installs cleanly on headless machines
/// (T-113 D5).
pub const DEB_RECOMMENDS: &[&str] = &[
    "libgl1",
    "libwayland-client0",
    "libx11-6",
    "libxcursor1",
    "libxi6",
    "libxrandr2",
    "libxkbcommon0",
    "libjack-jackd2-0 | libjack0",
    "hicolor-icon-theme",
];

/// Libraries loaded at run time: Arch `optdepends` (T-113 D5).
pub const ARCH_OPTDEPENDS: &[(&str, &str)] = &[
    (
        "libglvnd",
        "OpenGL support for the plugin editor and standalone window",
    ),
    ("wayland", "Wayland support for the standalone window"),
    (
        "libx11",
        "X11 support for the plugin editor and standalone window",
    ),
    ("libxcursor", "X11 cursor support for the standalone window"),
    ("libxi", "X11 input support for the standalone window"),
    (
        "libxrandr",
        "X11 monitor/DPI detection for the standalone window",
    ),
    (
        "libxkbcommon",
        "keyboard handling for the standalone window",
    ),
    ("jack", "JACK audio output for the standalone app"),
    (
        "pipewire-pulse",
        "PipeWire audio output via PulseAudio protocol",
    ),
];

#[derive(Debug, PartialEq, Eq)]
pub struct MappedDependencies {
    pub deb_depends: Vec<String>,
    pub arch_elf_depends: Vec<String>,
    pub max_glibc: (u32, u32),
}

/// All Arch `depends` entries (ELF-derived dependencies plus `hicolor-icon-theme`).
pub fn arch_depends() -> Vec<&'static str> {
    let mut deps = EXPECTED_ARCH_ELF_DEPENDS.to_vec();
    deps.extend_from_slice(ARCH_DATA_DEPENDS);
    deps
}

/// Format the Debian `libc6` dependency for the highest required `GLIBC` symbol version,
/// floored at `MIN_GLIBC_VERSION` (`2.35`).
pub fn libc_dep_for_max_glibc(max_glibc: (u32, u32)) -> String {
    let (major, minor) = max_glibc.max(MIN_GLIBC_VERSION);
    format!("libc6 (>= {major}.{minor})")
}

/// Extract every `NEEDED` shared-library soname from `readelf -d` stdout.
pub fn parse_readelf_needed(output: &str) -> Result<Vec<String>, String> {
    let mut libs = Vec::new();
    for line in output.lines() {
        if !line.contains("(NEEDED)") {
            continue;
        }
        let Some((_, rest)) = line.split_once("Shared library:") else {
            return Err(format!("malformed readelf NEEDED line: {line:?}"));
        };
        let rest = rest.trim();
        let Some(inner) = rest.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
            return Err(format!("malformed readelf NEEDED library token: {line:?}"));
        };
        if inner.is_empty() || inner.chars().any(char::is_whitespace) {
            return Err(format!("invalid readelf NEEDED library name: {line:?}"));
        }
        libs.push(inner.to_string());
    }
    if libs.is_empty() {
        return Err("readelf -d output contained no NEEDED shared libraries".into());
    }
    Ok(libs)
}

/// Extract any `RPATH` / `RUNPATH` entries from `readelf -d --wide` stdout.
pub fn parse_elf_runpath(output: &str) -> Vec<String> {
    let mut paths = Vec::new();
    for line in output.lines() {
        if !(line.contains("(RPATH)") || line.contains("(RUNPATH)")) {
            continue;
        }
        if let Some((_, rest)) = line.split_once('[')
            && let Some((val, _)) = rest.split_once(']')
        {
            paths.push(val.to_string());
        }
    }
    paths
}

/// Extract the highest non-weak required `GLIBC_<major>.<minor>` version from
/// `readelf -V --wide` `.gnu.version_r` output.
pub fn parse_max_glibc_version(output: &str) -> Result<(u32, u32), String> {
    let mut in_verneed = false;
    let mut max_ver: Option<(u32, u32)> = None;
    for line in output.lines() {
        if line.starts_with("Version needs section '.gnu.version_r'") {
            in_verneed = true;
            continue;
        }
        if !in_verneed {
            continue;
        }
        if line.starts_with("Version ") && !line.contains(".gnu.version_r") {
            break;
        }
        let Some((_, after_name)) = line.split_once("Name:") else {
            continue;
        };
        if line.contains("Flags: WEAK") {
            continue;
        }
        let Some(token) = after_name.split_whitespace().next() else {
            continue;
        };
        let Some(ver_str) = token.strip_prefix("GLIBC_") else {
            continue;
        };
        let mut parts = ver_str.split('.');
        let Some(major) = parts.next().and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        let Some(minor) = parts.next().and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        let ver = (major, minor);
        max_ver = Some(max_ver.map_or(ver, |cur| cur.max(ver)));
    }
    max_ver.ok_or_else(|| "readelf -V output contained no non-weak GLIBC_ version needs".into())
}

/// Extract the ELF `PT_INTERP` path from `readelf -l --wide` stdout, if present.
pub fn parse_elf_interpreter(output: &str) -> Option<String> {
    for line in output.lines() {
        if let Some((_, rest)) = line.split_once("Requesting program interpreter:")
            && let Some((path, _)) = rest.trim().split_once(']')
        {
            return Some(path.trim().to_string());
        }
    }
    None
}

fn run_readelf(args: &[&str], binary: &Path) -> Result<String, String> {
    let output = Command::new("readelf")
        .args(args)
        .arg(binary)
        .output()
        .map_err(|e| {
            format!(
                "running readelf {} on {}: {e}",
                args.join(" "),
                binary.display()
            )
        })?;
    if !output.status.success() {
        return Err(format!(
            "readelf {} {} failed ({}): {}",
            args.join(" "),
            binary.display(),
            output.status,
            String::from_utf8_lossy(&output.stderr).trim_end()
        ));
    }
    String::from_utf8(output.stdout).map_err(|e| {
        format!(
            "non-UTF-8 readelf {} output for {}: {e}",
            args.join(" "),
            binary.display()
        )
    })
}

/// Run `readelf -d --wide` on `binary` and return its `NEEDED` sonames.
pub fn read_needed(binary: &Path) -> Result<Vec<String>, String> {
    let stdout = run_readelf(&["-d", "--wide"], binary)?;
    parse_readelf_needed(&stdout)
        .map_err(|e| format!("parsing readelf -d for {}: {e}", binary.display()))
}

/// Map `NEEDED` sonames to deduplicated Debian and Arch hard dependencies at `max_glibc`.
/// Fails if any soname is not in the hand-maintained mapping table.
pub fn map_needed(sonames: &[String], max_glibc: (u32, u32)) -> Result<MappedDependencies, String> {
    let present: BTreeSet<&str> = sonames.iter().map(String::as_str).collect();
    let unknown: Vec<&str> = present
        .iter()
        .copied()
        .filter(|lib| !KNOWN_NEEDED.iter().any(|(known, _, _)| known == lib))
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "unmapped ELF NEEDED libraries: {} (inspect linkage or update crates/xtask/src/needed.rs)",
            unknown.join(", ")
        ));
    }

    let libc_dep = libc_dep_for_max_glibc(max_glibc);
    let mut deb_depends = Vec::new();
    let mut arch_elf_depends = Vec::new();
    for &(soname, deb, arch) in KNOWN_NEEDED {
        if !present.contains(soname) {
            continue;
        }
        let deb_val = if deb == "libc6" {
            libc_dep.as_str()
        } else {
            deb
        };
        if !deb_depends.iter().any(|d| d == deb_val) {
            deb_depends.push(deb_val.to_string());
        }
        if !arch_elf_depends.iter().any(|d| d == arch) {
            arch_elf_depends.push(arch.to_string());
        }
    }
    Ok(MappedDependencies {
        deb_depends,
        arch_elf_depends,
        max_glibc,
    })
}

fn verify_binary_needed_set(
    label: &str,
    actual: &[String],
    required: &[&str],
) -> Result<(), String> {
    let actual_set: BTreeSet<&str> = actual.iter().map(String::as_str).collect();
    let missing: Vec<&str> = required
        .iter()
        .copied()
        .filter(|lib| !actual_set.contains(lib))
        .collect();
    let unexpected: Vec<&str> = actual_set
        .iter()
        .copied()
        .filter(|lib| !required.contains(lib) && !OPTIONAL_GLIBC_NEEDED.contains(lib))
        .collect();
    if !missing.is_empty() || !unexpected.is_empty() {
        return Err(format!(
            "{label} NEEDED drifted (missing: {missing:?}, unexpected: {unexpected:?}; actual: {actual:?})"
        ));
    }
    Ok(())
}

/// Inspect the three Linux release binaries (`Instruments.clap`, `Instruments.so`,
/// `instruments-standalone`): verify per-binary `NEEDED` SONAME contracts, map them to
/// Debian and Arch dependencies, and read their highest required `GLIBC` version.
pub fn verify_release_binaries(
    clap: &Path,
    vst3_so: &Path,
    standalone: &Path,
) -> Result<MappedDependencies, String> {
    let clap_needed = read_needed(clap)?;
    let vst3_needed = read_needed(vst3_so)?;
    let app_needed = read_needed(standalone)?;

    verify_binary_needed_set("Instruments.clap", &clap_needed, CLAP_REQUIRED_NEEDED)?;
    verify_binary_needed_set("Instruments.vst3", &vst3_needed, VST3_REQUIRED_NEEDED)?;
    verify_binary_needed_set(
        "instruments-standalone",
        &app_needed,
        STANDALONE_REQUIRED_NEEDED,
    )?;

    let mut max_glibc = (0u32, 0u32);
    for binary in [clap, vst3_so, standalone] {
        let ver_out = run_readelf(&["-V", "--wide"], binary)?;
        let ver =
            parse_max_glibc_version(&ver_out).map_err(|e| format!("{}: {e}", binary.display()))?;
        max_glibc = max_glibc.max(ver);
    }

    let mut all = Vec::new();
    all.extend(clap_needed);
    all.extend(vst3_needed);
    all.extend(app_needed);
    let mapped = map_needed(&all, max_glibc)?;

    let expected_deb_tail: Vec<String> = EXPECTED_DEB_DEPENDS[1..]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    if mapped.deb_depends.len() != EXPECTED_DEB_DEPENDS.len()
        || mapped.deb_depends[0] != libc_dep_for_max_glibc(max_glibc)
        || mapped.deb_depends[1..] != expected_deb_tail
    {
        return Err(format!(
            "Debian NEEDED dependencies drifted: got {:?}, expected [{:?}, {:?}]",
            mapped.deb_depends,
            libc_dep_for_max_glibc(max_glibc),
            expected_deb_tail
        ));
    }

    let expected_arch: Vec<String> = EXPECTED_ARCH_ELF_DEPENDS
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    if mapped.arch_elf_depends != expected_arch {
        return Err(format!(
            "Arch NEEDED dependencies drifted: got {:?}, expected {:?}",
            mapped.arch_elf_depends, expected_arch
        ));
    }
    Ok(mapped)
}

/// Check whether the three Linux release binaries are portable across target distros
/// (glibc <= 2.35, standard system ELF interpreter, and no RPATH/RUNPATH).
/// Returns a list of portability problems (empty when portable).
pub fn check_portability(
    platform: &str,
    clap: &Path,
    vst3_so: &Path,
    standalone: &Path,
    max_glibc: (u32, u32),
) -> Result<Vec<String>, String> {
    let mut issues = Vec::new();
    if max_glibc > MIN_GLIBC_VERSION {
        issues.push(format!(
            "binaries require GLIBC_{}.{}, exceeding portable baseline GLIBC_{}.{}",
            max_glibc.0, max_glibc.1, MIN_GLIBC_VERSION.0, MIN_GLIBC_VERSION.1
        ));
    }

    let expected_interp = match platform {
        "linux-x86_64" => "/lib64/ld-linux-x86-64.so.2",
        "linux-aarch64" => "/lib/ld-linux-aarch64.so.1",
        _ => return Err(format!("unsupported Linux platform: {platform}")),
    };
    let phdr = run_readelf(&["-l", "--wide"], standalone)?;
    match parse_elf_interpreter(&phdr) {
        Some(interp) if interp == expected_interp => {}
        Some(interp) => issues.push(format!(
            "instruments-standalone requests non-standard ELF interpreter {interp:?} (expected {expected_interp:?})"
        )),
        None => issues.push("instruments-standalone has no ELF PT_INTERP header".into()),
    }

    for (label, binary) in [
        ("Instruments.clap", clap),
        ("Instruments.vst3", vst3_so),
        ("instruments-standalone", standalone),
    ] {
        let dyn_out = run_readelf(&["-d", "--wide"], binary)?;
        let runpaths = parse_elf_runpath(&dyn_out);
        if !runpaths.is_empty() {
            issues.push(format!(
                "{label} contains RPATH/RUNPATH entries: {runpaths:?}"
            ));
        }
    }
    Ok(issues)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_X86_64: &str = r#"
Dynamic section at offset 0x100 contains 25 entries:
  Tag        Type                         Name/Value
 0x0000000000000001 (NEEDED)             Shared library: [libasound.so.2]
 0x0000000000000001 (NEEDED)             Shared library: [libstdc++.so.6]
 0x0000000000000001 (NEEDED)             Shared library: [libgcc_s.so.1]
 0x0000000000000001 (NEEDED)             Shared library: [libm.so.6]
 0x0000000000000001 (NEEDED)             Shared library: [libc.so.6]
 0x0000000000000001 (NEEDED)             Shared library: [ld-linux-x86-64.so.2]
 0x000000000000000c (INIT)               0x1000
"#;

    const SAMPLE_AARCH64: &str = r#"
 0x0000000000000001 (NEEDED)             Shared library: [libasound.so.2]
 0x0000000000000001 (NEEDED)             Shared library: [libstdc++.so.6]
 0x0000000000000001 (NEEDED)             Shared library: [libgcc_s.so.1]
 0x0000000000000001 (NEEDED)             Shared library: [libm.so.6]
 0x0000000000000001 (NEEDED)             Shared library: [libc.so.6]
 0x0000000000000001 (NEEDED)             Shared library: [ld-linux-aarch64.so.1]
"#;

    const SAMPLE_VERNEED: &str = r#"
Version needs section '.gnu.version_r' contains 2 entries:
  000000: Version: 1  File: libm.so.6  Cnt: 2
  0x0010:   Name: GLIBC_2.29  Flags: none  Version: 6
  0x0020:   Name: GLIBC_2.35  Flags: none  Version: 9
  0x0030: Version: 1  File: libc.so.6  Cnt: 2
  0x0040:   Name: GLIBC_2.34  Flags: none  Version: 10
  0x0050:   Name: GLIBC_2.39  Flags: WEAK  Version: 16
"#;

    #[test]
    fn parses_readelf_needed_entries_for_x86_64_and_aarch64() {
        assert_eq!(
            parse_readelf_needed(SAMPLE_X86_64).unwrap(),
            vec![
                "libasound.so.2",
                "libstdc++.so.6",
                "libgcc_s.so.1",
                "libm.so.6",
                "libc.so.6",
                "ld-linux-x86-64.so.2",
            ]
        );
        assert_eq!(
            parse_readelf_needed(SAMPLE_AARCH64).unwrap(),
            vec![
                "libasound.so.2",
                "libstdc++.so.6",
                "libgcc_s.so.1",
                "libm.so.6",
                "libc.so.6",
                "ld-linux-aarch64.so.1",
            ]
        );
    }

    #[test]
    fn maps_known_needed_libraries_and_tracks_glibc_floor() {
        let sonames = parse_readelf_needed(SAMPLE_X86_64).unwrap();
        let mapped = map_needed(&sonames, (2, 34)).unwrap();
        assert_eq!(mapped.deb_depends, EXPECTED_DEB_DEPENDS);
        assert_eq!(mapped.arch_elf_depends, EXPECTED_ARCH_ELF_DEPENDS);

        let higher = map_needed(&sonames, (2, 43)).unwrap();
        assert_eq!(higher.deb_depends[0], "libc6 (>= 2.43)");

        let arm_sonames = parse_readelf_needed(SAMPLE_AARCH64).unwrap();
        assert_eq!(map_needed(&arm_sonames, (2, 34)).unwrap(), mapped);
    }

    #[test]
    fn parses_max_glibc_ignoring_weak_symbols_and_reads_interp_and_runpath() {
        assert_eq!(parse_max_glibc_version(SAMPLE_VERNEED).unwrap(), (2, 35));
        let with_243 = SAMPLE_VERNEED.replace("GLIBC_2.35", "GLIBC_2.43");
        assert_eq!(parse_max_glibc_version(&with_243).unwrap(), (2, 43));
        assert!(parse_max_glibc_version("no version needs").is_err());

        let phdr = "  INTERP  0x318\n      [Requesting program interpreter: /lib64/ld-linux-x86-64.so.2]\n";
        assert_eq!(
            parse_elf_interpreter(phdr).as_deref(),
            Some("/lib64/ld-linux-x86-64.so.2")
        );
        assert_eq!(parse_elf_interpreter("no interp"), None);

        let dyn_out = " 0x000000000000001d (RUNPATH) Library runpath: [/nix/store/abc/lib]\n";
        assert_eq!(parse_elf_runpath(dyn_out), vec!["/nix/store/abc/lib"]);
        assert!(parse_elf_runpath(SAMPLE_X86_64).is_empty());
    }

    #[test]
    fn per_binary_needed_check_catches_cross_binary_leakage() {
        let leaked_clap = vec![
            "libasound.so.2".into(),
            "libgcc_s.so.1".into(),
            "libm.so.6".into(),
            "libc.so.6".into(),
        ];
        assert!(
            verify_binary_needed_set("Instruments.clap", &leaked_clap, CLAP_REQUIRED_NEEDED)
                .is_err()
        );

        let leaked_app = vec![
            "libasound.so.2".into(),
            "libpipewire-0.3.so.0".into(),
            "libgcc_s.so.1".into(),
            "libm.so.6".into(),
            "libc.so.6".into(),
        ];
        assert!(
            verify_binary_needed_set(
                "instruments-standalone",
                &leaked_app,
                STANDALONE_REQUIRED_NEEDED
            )
            .is_err()
        );
    }

    #[test]
    fn rejects_unmapped_needed_libraries() {
        let err = map_needed(
            &[
                "libc.so.6".into(),
                "libpipewire-0.3.so.0".into(),
                "libX11.so.6".into(),
            ],
            (2, 35),
        )
        .unwrap_err();
        assert!(err.contains("libpipewire-0.3.so.0"), "{err}");
        assert!(err.contains("libX11.so.6"), "{err}");
    }

    #[test]
    fn rejects_empty_or_malformed_needed_lines() {
        assert!(parse_readelf_needed("Dynamic section has no NEEDED lines\n").is_err());
        assert!(
            parse_readelf_needed(" 0x0000000000000001 (NEEDED)             Shared library: []\n")
                .is_err()
        );
        assert!(
            parse_readelf_needed(" 0x0000000000000001 (NEEDED)             unexpected format\n")
                .is_err()
        );
    }

    fn parse_json_string_array(mut rest: &str) -> Vec<String> {
        let mut items = Vec::new();
        loop {
            rest = rest.trim_start();
            if rest.starts_with(']') || rest.is_empty() {
                break;
            }
            if let Some(after_comma) = rest.strip_prefix(',') {
                rest = after_comma;
                continue;
            }
            let Some(after_open) = rest.strip_prefix('"') else {
                break;
            };
            let mut value = String::new();
            let mut chars = after_open.char_indices();
            let mut end_idx = None;
            while let Some((idx, ch)) = chars.next() {
                match ch {
                    '\\' => {
                        if let Some((_, esc)) = chars.next() {
                            match esc {
                                '"' => value.push('"'),
                                '\\' => value.push('\\'),
                                '/' => value.push('/'),
                                'n' => value.push('\n'),
                                'r' => value.push('\r'),
                                't' => value.push('\t'),
                                other => value.push(other),
                            }
                        }
                    }
                    '"' => {
                        end_idx = Some(idx + 1);
                        break;
                    }
                    _ => value.push(ch),
                }
            }
            let Some(end) = end_idx else {
                break;
            };
            items.push(value);
            rest = &after_open[end..];
        }
        items
    }

    fn parse_cargo_artifact_path(json_lines: &str, suffix: &str) -> Option<std::path::PathBuf> {
        for line in json_lines.lines() {
            if !line.contains("\"reason\":\"compiler-artifact\"") {
                continue;
            }
            let Some((_, rest)) = line.split_once("\"filenames\":[") else {
                continue;
            };
            for path in parse_json_string_array(rest) {
                if path.ends_with(suffix) {
                    return Some(std::path::PathBuf::from(path));
                }
            }
        }
        None
    }

    #[test]
    fn parses_cargo_artifact_paths_with_commas_brackets_and_escapes() {
        let line = r#"{"reason":"compiler-artifact","filenames":["/tmp/dir,1]/\"quoted\"/instruments-standalone","/tmp/other.d"]}"#;
        assert_eq!(
            parse_cargo_artifact_path(line, "/instruments-standalone").unwrap(),
            std::path::PathBuf::from("/tmp/dir,1]/\"quoted\"/instruments-standalone")
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_release_binaries_needed_match_declared_dependencies() {
        use std::env;

        let root = crate::workspace_root();
        let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());

        // Build the plugin and VST3 cdylibs (default features, shared target/debug).
        let plugins = Command::new(&cargo)
            .current_dir(&root)
            .args([
                "build",
                "--locked",
                "--message-format=json",
                "-p",
                crate::PLUGIN_PACKAGE,
                "-p",
                crate::VST3_PACKAGE,
            ])
            .output()
            .expect("build plugin and vst3");
        assert!(
            plugins.status.success(),
            "building plugin/vst3 failed: {}",
            String::from_utf8_lossy(&plugins.stderr)
        );
        let plugins_json = String::from_utf8(plugins.stdout).unwrap();
        let clap = parse_cargo_artifact_path(
            &plugins_json,
            &format!("/{}", crate::library_file(crate::PLUGIN_PACKAGE)),
        )
        .expect("plugin cdylib artifact path");
        let vst3 = parse_cargo_artifact_path(
            &plugins_json,
            &format!("/{}", crate::library_file(crate::VST3_PACKAGE)),
        )
        .expect("vst3 cdylib artifact path");

        // Build the Linux-archive standalone into an isolated target dir so we never
        // overwrite target/debug/instruments-standalone (used by window_x11) or churn
        // default-feature fingerprints.
        let standalone_target = crate::target_dir(&root).join("needed-check");
        let app_out = Command::new(&cargo)
            .current_dir(&root)
            .args(["build", "--locked", "--message-format=json", "--target-dir"])
            .arg(&standalone_target)
            .args([
                "-p",
                "instruments-standalone",
                "--no-default-features",
                "--features",
                crate::package::LINUX_APP_FEATURES,
            ])
            .output()
            .expect("build Linux archive standalone");
        assert!(
            app_out.status.success(),
            "building standalone failed: {}",
            String::from_utf8_lossy(&app_out.stderr)
        );
        let app_json = String::from_utf8(app_out.stdout).unwrap();
        let app = parse_cargo_artifact_path(&app_json, "/instruments-standalone")
            .expect("standalone bin artifact path");

        let mapped = verify_release_binaries(&clap, &vst3, &app)
            .expect("NEEDED libraries of Linux release binaries must match declared package deps");
        assert_eq!(
            mapped.deb_depends[0],
            libc_dep_for_max_glibc(mapped.max_glibc)
        );
        assert_eq!(&mapped.deb_depends[1..], &EXPECTED_DEB_DEPENDS[1..]);
        assert_eq!(mapped.arch_elf_depends, EXPECTED_ARCH_ELF_DEPENDS);
    }
}
