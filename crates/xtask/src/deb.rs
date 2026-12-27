//! Debian `.deb` package staging and building (T-113 D1–D6).

use crate::needed::DEB_RECOMMENDS;
use crate::package::days_in_month;
use crate::version::{display_version, release_parts};
use std::error::Error;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// All PNG icon sizes shipped under `release/icon/icon-<n>.png` (T-113 D4).
pub const ICON_SIZES: &[u32] = &[16, 32, 48, 64, 128, 256, 512, 1024];

pub const DEB_PACKAGE: &str = "mathstruct-instruments";
pub const MAINTAINER: &str = "Daniel Boigk <dn.boigk@gmail.com>";

/// Map a release platform string to its Debian architecture name.
pub fn deb_arch(platform: &str) -> Result<&'static str, String> {
    match platform {
        "linux-x86_64" => Ok("amd64"),
        "linux-aarch64" => Ok("arm64"),
        _ => Err(format!("unsupported Debian package platform: {platform}")),
    }
}

/// Filename of the `.deb` package for `version` and `deb_arch`.
pub fn deb_filename(version: &str, deb_arch: &str) -> String {
    format!("{DEB_PACKAGE}_{}_{deb_arch}.deb", display_version(version))
}

/// Render `DEBIAN/control`.
pub fn render_control(
    version: &str,
    deb_arch: &str,
    installed_size_kib: u64,
    depends: &[String],
    recommends: &[&str],
) -> String {
    let version = display_version(version);
    let depends = depends.join(", ");
    let recommends = recommends.join(", ");
    format!(
        "Package: {DEB_PACKAGE}\n\
         Version: {version}\n\
         Architecture: {deb_arch}\n\
         Maintainer: {MAINTAINER}\n\
         Installed-Size: {installed_size_kib}\n\
         Section: sound\n\
         Priority: optional\n\
         Homepage: https://github.com/MathStruct/Instruments\n\
         Depends: {depends}\n\
         Recommends: {recommends}\n\
         Description: Physically modelled software instruments (CLAP, VST3 and standalone)\n\
         \x20Instruments provides physically modelled software instruments as a CLAP\n\
         \x20plugin (/usr/lib/clap), a VST3 plugin (/usr/lib/vst3) and the\n\
         \x20instruments-standalone desktop and headless application.\n\
         \x20.\n\
         \x20The first instrument is a modal grand piano fitted to the Salamander\n\
         \x20Grand Piano with presets, microtuning and an interactive editor. The\n\
         \x20second is a small pipe organ of physically modelled pipes. Two electric\n\
         \x20organs follow: a tonewheel organ with a rotary speaker, and combo organs\n\
         \x20with drawbars or tabs, computed from their circuits. An electric piano\n\
         \x20has struck tines or reeds, computed from published values and recordings.\n"
    )
}

/// Days since 1970-01-01 (Howard Hinnant's civil-to-days algorithm).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = month as i64;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Render a Debian native changelog entry (`usr/share/doc/mathstruct-instruments/changelog.gz`)
/// with a valid RFC 2822 weekday matching the `YYYYMMDD` release date.
pub fn render_changelog(version: &str) -> Result<String, String> {
    const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];

    let version = display_version(version);
    let (year, month, day) = if let Some((date, _)) = release_parts(version) {
        let date: u32 = date
            .parse()
            .map_err(|_| format!("invalid date in version {version:?}"))?;
        let (y, m, d) = (date / 10_000, date / 100 % 100, date % 100);
        if y == 0 || !days_in_month(y, m).is_some_and(|last| (1..=last).contains(&d)) {
            return Err(format!("invalid calendar date in version {version:?}"));
        }
        (y as i64, m, d)
    } else {
        (1970, 1, 1)
    };
    let weekday = WEEKDAYS[(days_from_civil(year, month, day) + 4).rem_euclid(7) as usize];
    let month_name = MONTHS[(month - 1) as usize];
    Ok(format!(
        "{DEB_PACKAGE} ({version}) unstable; urgency=medium\n\
         \n\
         \x20 * Release {version}.\n\
         \n\
         \x20-- {MAINTAINER}  {weekday}, {day:02} {month_name} {year:04} 00:00:00 +0000\n"
    ))
}

fn dep5_body(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let end = lines
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .map_or(0, |idx| idx + 1);
    let mut out = String::new();
    for line in &lines[..end] {
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            out.push_str(" .\n");
        } else {
            out.push(' ');
            out.push_str(trimmed);
            out.push('\n');
        }
    }
    out
}

/// Render Debian machine-readable `copyright` (DEP-5) from the repository's licence files.
pub fn render_copyright(root: &Path, has_third_party: bool) -> Result<String, String> {
    let mit =
        fs::read_to_string(root.join("LICENSE")).map_err(|e| format!("reading LICENSE: {e}"))?;
    let mit_body = mit
        .strip_prefix("MIT License\n\n")
        .or_else(|| mit.strip_prefix("MIT License\r\n\r\n"))
        .unwrap_or(&mit);

    let ofl_raw = fs::read_to_string(root.join("crates/gui/assets/fonts/OFL-NotoMusic.txt"))
        .map_err(|e| format!("reading OFL-NotoMusic.txt: {e}"))?;
    let ofl_start = ofl_raw
        .find("SIL OPEN FONT LICENSE Version 1.1")
        .ok_or("SIL OPEN FONT LICENSE header missing from OFL-NotoMusic.txt")?;
    let ofl_body = &ofl_raw[ofl_start..];

    let hack_raw = fs::read_to_string(root.join("crates/gui/assets/fonts/egui-Hack-Regular.txt"))
        .map_err(|e| format!("reading egui-Hack-Regular.txt: {e}"))?;
    let vera_start = hack_raw
        .find("BITSTREAM VERA LICENSE")
        .ok_or("BITSTREAM VERA LICENSE missing from egui-Hack-Regular.txt")?;
    let vera_body = &hack_raw[vera_start..];

    let third_party_note = if has_third_party {
        format!(
            "Statically linked third-party Rust crates (MIT, Apache-2.0, BSD, ISC, Zlib,\n\
             \x20MPL-2.0, Unicode-3.0, BSL-1.0, CC0-1.0, Unlicense, 0BSD, Ubuntu-font-1.0)\n\
             \x20are listed in /usr/share/doc/{DEB_PACKAGE}/THIRD-PARTY-LICENSES.txt."
        )
    } else {
        format!(
            "See /usr/share/doc/{DEB_PACKAGE}/NOTICE for embedded model, font and\n\
             \x20VST3 wrapper attributions."
        )
    };

    Ok(format!(
        "Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/\n\
         Upstream-Name: Instruments\n\
         Upstream-Contact: {MAINTAINER}\n\
         Source: https://github.com/MathStruct/Instruments\n\
         \n\
         Files: *\n\
         Copyright: 2026 Daniel Boigk\n\
         \x20          2010 Google Corporation (Liberation Serif digitized data)\n\
         \x20          2012 Red Hat, Inc. (Liberation Serif)\n\
         \x20          2022 The Noto Project Authors (Noto Music)\n\
         \x20          2021-2026 LXGW (LXGW WenKai Screen)\n\
         \x20          2020 The Klee Project Authors (Klee)\n\
         \x20          2018 Source Foundry Authors (Hack)\n\
         \x20          2003 Bitstream, Inc. (Bitstream Vera)\n\
         \x20          2024-2025 blepfx (clap-wrapper-rs)\n\
         \x20          2022 defiantnerd (clap-wrapper)\n\
         \x20          2025 Steinberg Media Technologies GmbH (VST3 SDK 3.8.0)\n\
         \x20          2021 Alexandre BIQUE (CLAP)\n\
         \x20          2018 Steffen Schümann (ghc::filesystem)\n\
         License: Expat and CC-BY-4.0 and OFL-1.1 and Bitstream-Vera\n\
         Comment: The CLAP plugin, VST3 plugin and standalone binaries compile in\n\
         \x20the Salamander-derived piano model parameters (CC-BY-4.0, fitted from\n\
         \x20\"Salamander Grand Piano V3\" by Alexander Holm, CC-BY-3.0, no recordings\n\
         \x20included), those of the Warm Tine Piano (CC-BY-4.0, fitted from \"jRhodes3d\"\n\
         \x20by Jeff Learman, CC-BY-4.0, no recordings included) and the editor fonts (OFL-1.1, Expat, Bitstream-Vera).\n\
         \x20{third_party_note}\n\
         \n\
         Files: models/piano/* models/electric-piano/tine-piano-fitted/*\n\
         Copyright: 2026 Daniel Boigk\n\
         License: CC-BY-4.0\n\
         \n\
         Files: crates/gui/assets/fonts/OFL-*\n\
         Copyright: 2010 Google Corporation\n\
         \x20          2012 Red Hat, Inc.\n\
         \x20          2022 The Noto Project Authors\n\
         \x20          2021-2026 LXGW\n\
         \x20          2020 The Klee Project Authors\n\
         License: OFL-1.1\n\
         \n\
         Files: crates/gui/assets/fonts/egui-Hack-Regular.txt\n\
         Copyright: 2018 Source Foundry Authors\n\
         \x20          2003 Bitstream, Inc.\n\
         License: Expat and Bitstream-Vera\n\
         \n\
         Files: crates/gui/assets/fonts/egui-egui-icons.txt\n\
         Copyright: emoji-icon-font authors (https://github.com/jslegers/emoji-icon-font)\n\
         License: Expat\n\
         \n\
         License: Expat\n\
         {}\n\
         License: CC-BY-4.0\n\
         \x20Creative Commons Attribution 4.0 International (CC BY 4.0).\n\
         \x20.\n\
         \x20The compiled-in piano model was fitted from \"Salamander Grand Piano V3\"\n\
         \x20by Alexander Holm (CC BY 3.0, https://sfzinstruments.github.io/pianos/salamander).\n\
         \x20Fitting changed the source material into model parameters; no recordings\n\
         \x20are included. The Warm Tine Piano was fitted in the same way from \"jRhodes3d\"\n\
         \x20by Jeff Learman (CC BY 4.0,\n\
         \x20https://github.com/sfzinstruments/jlearman.jRhodes3d). Full licence text: https://creativecommons.org/licenses/by/4.0/\n\
         \n\
         License: OFL-1.1\n\
         {}\n\
         License: Bitstream-Vera\n\
         {}",
        dep5_body(mit_body),
        dep5_body(ofl_body),
        dep5_body(vera_body),
    ))
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> io::Result<()> {
    Ok(())
}

fn copy_with_mode(src: &Path, dst: &Path, mode: u32) -> io::Result<()> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(src, dst)?;
    set_mode(dst, mode)
}

fn write_with_mode(dst: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(dst, bytes)?;
    set_mode(dst, mode)
}

fn gzip_max_no_name(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut child = Command::new("gzip")
        .args(["-9", "-n", "-c"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("running gzip: {e}"))?;
    child
        .stdin
        .take()
        .expect("stdin piped")
        .write_all(data)
        .map_err(|e| format!("writing to gzip: {e}"))?;
    let output = child
        .wait_with_output()
        .map_err(|e| format!("waiting for gzip: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "gzip failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim_end()
        ));
    }
    Ok(output.stdout)
}

fn collect_files_and_normalize_dirs(
    root: &Path,
    dir: &Path,
    files: &mut Vec<PathBuf>,
) -> io::Result<()> {
    set_mode(dir, 0o755)?;
    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            collect_files_and_normalize_dirs(root, &path, files)?;
        } else {
            let rel = path
                .strip_prefix(root)
                .map_err(io::Error::other)?
                .to_path_buf();
            files.push(rel);
        }
    }
    Ok(())
}

fn compute_md5sums(stage: &Path, rel_files: &[PathBuf]) -> Result<String, String> {
    let mut cmd = Command::new("md5sum");
    cmd.current_dir(stage);
    for rel in rel_files {
        cmd.arg(rel);
    }
    let output = cmd.output().map_err(|e| format!("running md5sum: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "md5sum failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim_end()
        ));
    }
    String::from_utf8(output.stdout).map_err(|e| format!("non-UTF-8 md5sum output: {e}"))
}

/// Stage the D4 tree from an already-staged Linux archive directory and build the `.deb`
/// with `dpkg-deb -Zxz --root-owner-group --build`.
pub fn build_deb(
    root: &Path,
    archive_stage: &Path,
    out_dir: &Path,
    version: &str,
    platform: &str,
    depends: &[String],
) -> Result<PathBuf, Box<dyn Error>> {
    let arch = deb_arch(platform)?;
    let vst3_arch = match platform {
        "linux-x86_64" => "x86_64-linux",
        "linux-aarch64" => "aarch64-linux",
        _ => return Err(format!("unsupported Linux platform: {platform}").into()),
    };

    let stage = out_dir.join(format!("deb-stage-{arch}"));
    let deb_path = out_dir.join(deb_filename(version, arch));
    if stage.exists() {
        fs::remove_dir_all(&stage)?;
    }
    if deb_path.exists() {
        fs::remove_file(&deb_path)?;
    }

    // D4 binary and plugin paths: shared libraries use 0644 (lintian shared-library-is-executable).
    copy_with_mode(
        &archive_stage.join("instruments-standalone"),
        &stage.join("usr/bin/instruments-standalone"),
        0o755,
    )?;
    copy_with_mode(
        &archive_stage.join("Instruments.clap"),
        &stage.join("usr/lib/clap/Instruments.clap"),
        0o644,
    )?;
    let vst3_rel = format!("Instruments.vst3/Contents/{vst3_arch}/Instruments.so");
    copy_with_mode(
        &archive_stage.join(&vst3_rel),
        &stage.join("usr/lib/vst3").join(&vst3_rel),
        0o644,
    )?;
    copy_with_mode(
        &archive_stage.join("instruments-standalone.desktop"),
        &stage.join("usr/share/applications/instruments-standalone.desktop"),
        0o644,
    )?;

    for size in ICON_SIZES {
        copy_with_mode(
            &archive_stage.join(format!("icons/{size}x{size}/instruments.png")),
            &stage.join(format!(
                "usr/share/icons/hicolor/{size}x{size}/apps/instruments.png"
            )),
            0o644,
        )?;
    }

    let doc = stage.join(format!("usr/share/doc/{DEB_PACKAGE}"));
    let third_party = archive_stage.join("THIRD-PARTY-LICENSES.txt");
    let has_third_party = third_party.is_file();
    let copyright = render_copyright(root, has_third_party)?;
    write_with_mode(&doc.join("copyright"), copyright.as_bytes(), 0o644)?;
    let changelog = render_changelog(version)?;
    let changelog_gz = gzip_max_no_name(changelog.as_bytes())?;
    write_with_mode(&doc.join("changelog.gz"), &changelog_gz, 0o644)?;
    copy_with_mode(&archive_stage.join("NOTICE"), &doc.join("NOTICE"), 0o644)?;

    if has_third_party {
        copy_with_mode(&third_party, &doc.join("THIRD-PARTY-LICENSES.txt"), 0o644)?;
    }

    for (folder, _) in crate::package::LICENSED_MODELS {
        let folder = Path::new("licenses").join(folder);
        for file in ["LICENSE", "ATTRIBUTION.md"] {
            let file = folder.join(file);
            copy_with_mode(&archive_stage.join(&file), &doc.join(&file), 0o644)?;
        }
    }
    let fonts_src = archive_stage.join("licenses/fonts");
    let mut font_entries: Vec<_> = fs::read_dir(&fonts_src)?.collect::<io::Result<Vec<_>>>()?;
    font_entries.sort_by_key(|e| e.file_name());
    for entry in font_entries {
        if entry.path().is_file() {
            copy_with_mode(
                &entry.path(),
                &doc.join("licenses/fonts").join(entry.file_name()),
                0o644,
            )?;
        }
    }

    let mut installed_files = Vec::new();
    collect_files_and_normalize_dirs(&stage, &stage.join("usr"), &mut installed_files)?;
    let mut total_bytes = 0u64;
    for rel in &installed_files {
        total_bytes += fs::metadata(stage.join(rel))?.len();
    }
    let installed_size_kib = total_bytes.div_ceil(1024).max(1);

    let debian_dir = stage.join("DEBIAN");
    fs::create_dir_all(&debian_dir)?;
    set_mode(&stage, 0o755)?;
    set_mode(&debian_dir, 0o755)?;

    let md5sums = compute_md5sums(&stage, &installed_files)?;
    write_with_mode(&debian_dir.join("md5sums"), md5sums.as_bytes(), 0o644)?;
    let control = render_control(version, arch, installed_size_kib, depends, DEB_RECOMMENDS);
    write_with_mode(&debian_dir.join("control"), control.as_bytes(), 0o644)?;

    let status = Command::new("dpkg-deb")
        .args(["-Zxz", "--root-owner-group", "--build"])
        .arg(&stage)
        .arg(&deb_path)
        .status()
        .map_err(|e| format!("running dpkg-deb: {e}"))?;
    if !status.success() {
        return Err(format!("dpkg-deb failed ({status})").into());
    }
    fs::remove_dir_all(&stage)?;
    Ok(deb_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::needed::{DEB_RECOMMENDS, EXPECTED_DEB_DEPENDS};

    #[test]
    fn maps_linux_platforms_to_debian_architectures_and_filenames() {
        assert_eq!(deb_arch("linux-x86_64").unwrap(), "amd64");
        assert_eq!(deb_arch("linux-aarch64").unwrap(), "arm64");
        assert!(deb_arch("windows-x86_64").is_err());
        assert!(deb_arch("macos-universal").is_err());

        assert_eq!(
            deb_filename("20261216.2.0", "amd64"),
            "mathstruct-instruments_20261216.2_amd64.deb"
        );
        assert_eq!(
            deb_filename("20261216.2.0", "arm64"),
            "mathstruct-instruments_20261216.2_arm64.deb"
        );
    }

    #[test]
    fn renders_valid_debian_control_file() {
        let deps: Vec<String> = EXPECTED_DEB_DEPENDS
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let control = render_control("20261216.2.0", "amd64", 42000, &deps, DEB_RECOMMENDS);
        assert!(control.contains("Package: mathstruct-instruments\n"));
        assert!(control.contains("Version: 20261216.2\n"));
        assert!(control.contains("Architecture: amd64\n"));
        assert!(control.contains("Section: sound\n"));
        assert!(control.contains("Priority: optional\n"));
        assert!(control.contains("Installed-Size: 42000\n"));
        assert!(control.contains(&format!("Maintainer: {MAINTAINER}\n")));
        assert!(control.contains("Homepage: https://github.com/MathStruct/Instruments\n"));
        assert!(control.contains(
            "Depends: libc6 (>= 2.35), libgcc-s1, libstdc++6, libasound2t64 | libasound2\n"
        ));
        assert!(control.contains(
            "Recommends: libgl1, libwayland-client0, libx11-6, libxcursor1, libxi6, libxrandr2, libxkbcommon0, libjack-jackd2-0 | libjack0, hicolor-icon-theme\n"
        ));
        assert!(control.contains("Description: "));
        assert!(control.contains("\n Instruments provides "));
        assert!(control.contains("\n .\n The first instrument "));
        assert!(!control.contains("\n  ."));
        assert!(control.ends_with('\n'));
    }

    #[test]
    fn renders_native_changelog_with_exact_rfc2822_weekday_and_rejects_bad_dates() {
        let log = render_changelog("20261216.2.0").unwrap();
        assert!(log.starts_with("mathstruct-instruments (20261216.2) unstable; urgency=medium\n"));
        assert!(
            log.contains("-- Daniel Boigk <dn.boigk@gmail.com>  Wed, 16 Dec 2026 00:00:00 +0000\n"),
            "{log}"
        );

        let leap = render_changelog("20280229.1.0").unwrap();
        assert!(leap.contains("Tue, 29 Feb 2028 00:00:00 +0000\n"), "{leap}");

        let dev = render_changelog("0.1.0").unwrap();
        assert!(dev.starts_with("mathstruct-instruments (0.1.0) unstable; urgency=medium\n"));

        for invalid in [
            "20260230.1.0",
            "20260231.1.0",
            "20250229.1.0",
            "20260431.1.0",
        ] {
            assert!(
                render_changelog(invalid).is_err(),
                "expected error for {invalid}"
            );
        }
    }

    #[test]
    fn renders_dep5_copyright_covering_code_model_and_fonts() {
        let copyright = render_copyright(&crate::workspace_root(), true).unwrap();
        assert!(copyright.starts_with(
            "Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/\n"
        ));
        assert!(copyright.contains("Upstream-Name: Instruments\n"));
        assert!(copyright.contains("Source: https://github.com/MathStruct/Instruments\n"));
        assert!(copyright.contains("Copyright: 2026 Daniel Boigk"));
        assert!(
            copyright.contains("License: Expat and CC-BY-4.0 and OFL-1.1 and Bitstream-Vera\n")
        );
        assert!(copyright.contains("\nLicense: Expat\n"));
        assert!(copyright.contains("\nLicense: CC-BY-4.0\n"));
        assert!(copyright.contains("\nLicense: OFL-1.1\n"));
        assert!(copyright.contains("\nLicense: Bitstream-Vera\n"));
        assert!(copyright.contains("Salamander Grand Piano"));
        assert!(copyright.contains("jRhodes3d") && copyright.contains("Jeff Learman"));
        assert!(copyright.contains("Liberation Serif"));
        assert!(copyright.contains("LXGW"));
        assert!(copyright.contains("THIRD-PARTY-LICENSES.txt"));

        let without_tp = render_copyright(&crate::workspace_root(), false).unwrap();
        assert!(!without_tp.contains("THIRD-PARTY-LICENSES.txt"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn builds_deb_with_d4_paths_permissions_md5sums_and_deterministic_changelog() {
        if Command::new("dpkg-deb").arg("--version").output().is_err() {
            panic!("dpkg-deb must be on PATH (run inside `nix develop`)");
        }
        let dir = tempfile::tempdir().unwrap();
        let archive_stage = dir.path().join("stage");
        let out_dir = dir.path().join("out");
        fs::create_dir_all(archive_stage.join("Instruments.vst3/Contents/x86_64-linux")).unwrap();
        fs::create_dir_all(archive_stage.join("licenses/fonts")).unwrap();
        fs::create_dir_all(&out_dir).unwrap();

        fs::write(archive_stage.join("instruments-standalone"), b"app").unwrap();
        fs::write(archive_stage.join("Instruments.clap"), b"clap").unwrap();
        fs::write(
            archive_stage.join("Instruments.vst3/Contents/x86_64-linux/Instruments.so"),
            b"vst3",
        )
        .unwrap();
        fs::write(
            archive_stage.join("instruments-standalone.desktop"),
            b"[Desktop Entry]\nName=Instruments Piano\n",
        )
        .unwrap();
        for size in ICON_SIZES {
            let icon_dst = archive_stage.join(format!("icons/{size}x{size}/instruments.png"));
            fs::create_dir_all(icon_dst.parent().unwrap()).unwrap();
            fs::copy(
                crate::workspace_root().join(format!("release/icon/icon-{size}.png")),
                icon_dst,
            )
            .unwrap();
        }
        fs::write(archive_stage.join("NOTICE"), b"notice").unwrap();
        fs::write(archive_stage.join("THIRD-PARTY-LICENSES.txt"), b"third").unwrap();
        for (folder, _) in crate::package::LICENSED_MODELS {
            let folder = archive_stage.join("licenses").join(folder);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("LICENSE"), b"ccby").unwrap();
            fs::write(folder.join("ATTRIBUTION.md"), b"attr").unwrap();
        }
        fs::write(
            archive_stage.join("licenses/fonts/OFL-NotoMusic.txt"),
            b"ofl",
        )
        .unwrap();

        let deps: Vec<String> = EXPECTED_DEB_DEPENDS
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let deb = build_deb(
            &crate::workspace_root(),
            &archive_stage,
            &out_dir,
            "20261216.2.0",
            "linux-x86_64",
            &deps,
        )
        .unwrap();
        assert_eq!(
            deb.file_name().unwrap(),
            "mathstruct-instruments_20261216.2_amd64.deb"
        );
        assert!(deb.is_file());

        let contents = Command::new("dpkg-deb")
            .args(["-c"])
            .arg(&deb)
            .output()
            .unwrap();
        assert!(contents.status.success());
        let listing = String::from_utf8(contents.stdout).unwrap();
        for expected in [
            "./usr/bin/instruments-standalone",
            "./usr/lib/clap/Instruments.clap",
            "./usr/lib/vst3/Instruments.vst3/Contents/x86_64-linux/Instruments.so",
            "./usr/share/applications/instruments-standalone.desktop",
            "./usr/share/doc/mathstruct-instruments/copyright",
            "./usr/share/doc/mathstruct-instruments/changelog.gz",
            "./usr/share/doc/mathstruct-instruments/NOTICE",
            "./usr/share/doc/mathstruct-instruments/THIRD-PARTY-LICENSES.txt",
            "./usr/share/doc/mathstruct-instruments/licenses/piano-model/LICENSE",
            "./usr/share/doc/mathstruct-instruments/licenses/warm-tine-piano-model/ATTRIBUTION.md",
            "./usr/share/doc/mathstruct-instruments/licenses/fonts/OFL-NotoMusic.txt",
        ] {
            assert!(
                listing.contains(expected),
                "missing {expected} in:\n{listing}"
            );
        }
        // Check exact permissions and root/root ownership per entry type.
        for line in listing.lines() {
            if line.ends_with('/') {
                assert!(
                    line.starts_with("drwxr-xr-x root/root"),
                    "unexpected dir mode/owner: {line}"
                );
            } else if line.ends_with("./usr/bin/instruments-standalone") {
                assert!(
                    line.starts_with("-rwxr-xr-x root/root"),
                    "unexpected bin mode/owner: {line}"
                );
            } else {
                assert!(
                    line.starts_with("-rw-r--r-- root/root"),
                    "unexpected file mode/owner: {line}"
                );
            }
        }
        for size in ICON_SIZES {
            let icon_path = format!("./usr/share/icons/hicolor/{size}x{size}/apps/instruments.png");
            assert!(listing.contains(&icon_path), "missing {icon_path}");
        }

        let info = Command::new("dpkg-deb")
            .args(["-f"])
            .arg(&deb)
            .output()
            .unwrap();
        assert!(info.status.success());
        let meta = String::from_utf8(info.stdout).unwrap();
        assert!(meta.contains("Package: mathstruct-instruments\n"));
        assert!(meta.contains("Version: 20261216.2\n"));
        assert!(meta.contains("Architecture: amd64\n"));
        assert!(meta.contains("Installed-Size: "));
        assert!(meta.contains(
            "Depends: libc6 (>= 2.35), libgcc-s1, libstdc++6, libasound2t64 | libasound2\n"
        ));
        assert!(meta.contains("Recommends: libgl1, "));

        // Verify DEBIAN/md5sums covers every installed file and changelog.gz has no mtime/fname.
        let extracted = dir.path().join("extracted");
        let ctrl = dir.path().join("ctrl");
        assert!(
            Command::new("dpkg-deb")
                .args(["-x"])
                .arg(&deb)
                .arg(&extracted)
                .status()
                .unwrap()
                .success()
        );
        assert!(
            Command::new("dpkg-deb")
                .args(["-e"])
                .arg(&deb)
                .arg(&ctrl)
                .status()
                .unwrap()
                .success()
        );
        let md5sums = fs::read_to_string(ctrl.join("md5sums")).unwrap();
        assert!(md5sums.contains("usr/bin/instruments-standalone\n"));
        assert!(md5sums.contains("usr/lib/clap/Instruments.clap\n"));
        assert!(md5sums.contains("usr/share/doc/mathstruct-instruments/changelog.gz\n"));
        assert!(
            Command::new("md5sum")
                .current_dir(&extracted)
                .args(["-c"])
                .arg(ctrl.join("md5sums"))
                .status()
                .unwrap()
                .success()
        );
        let gz =
            fs::read(extracted.join("usr/share/doc/mathstruct-instruments/changelog.gz")).unwrap();
        assert_eq!(&gz[..2], &[0x1f, 0x8b]);
        assert_eq!(gz[3] & 0x08, 0, "gzip FNAME bit must be 0 (-n)");
        assert_eq!(&gz[4..8], &[0, 0, 0, 0], "gzip MTIME must be 0 (-n)");
    }
}
