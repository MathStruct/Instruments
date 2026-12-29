use super::{
    BUNDLE_NAME, PLUGIN_PACKAGE, VST3_PACKAGE, library_file, make_clap, make_vst3, target_dir,
    workspace_root,
};
use crate::version::{display_version, release_parts};
use std::env;
use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const APP: &str = "instruments-standalone";
/// The built-in models that need their licence and attribution beside them, and the folder for it.
pub const LICENSED_MODELS: [(&str, &str); 2] = [
    ("piano-model", "models/piano/salamander-c5/2026-12-18"),
    (
        "warm-tine-piano-model",
        "models/electric-piano/tine-piano-fitted/2026-12-27",
    ),
];

pub fn check_tag(tag: &str, version: &str, today: u32) -> Result<(), String> {
    let (date, _) = release_parts(tag).ok_or_else(|| {
        format!("tag {tag:?} must use YYYYMMDD.N with a positive counter and no leading zero")
    })?;
    let date: u32 = date.parse().expect("eight ASCII digits");
    let (year, month, day) = (date / 10_000, date / 100 % 100, date % 100);
    if year == 0
        || !days_in_month(year, month).is_some_and(|last_day| (1..=last_day).contains(&day))
    {
        return Err(format!("tag {tag:?} has an invalid Gregorian date"));
    }
    if date > today {
        return Err(format!(
            "tag {tag:?} is dated in the future (today in UTC is {today:08})"
        ));
    }
    let expected = display_version(version);
    if tag != expected {
        return Err(format!(
            "tag {tag:?} must match workspace version {expected:?}"
        ));
    }
    Ok(())
}

pub(crate) fn days_in_month(year: u32, month: u32) -> Option<u32> {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => Some(31),
        4 | 6 | 9 | 11 => Some(30),
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => {
            Some(29)
        }
        2 => Some(28),
        _ => None,
    }
}

pub fn today_utc() -> Result<u32, String> {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("cannot determine today's UTC date: {error}"))?;
    date_from_unix_days(elapsed.as_secs() / 86_400)
}

fn date_from_unix_days(days: u64) -> Result<u32, String> {
    // Every 400 consecutive Gregorian years have 146,097 days.
    let year = 1970 + (days / 146_097) * 400;
    if year > 9999 {
        return Err("today's UTC year exceeds four digits".into());
    }
    let mut days = (days % 146_097) as u32;
    for year in year as u32..=9999 {
        for month in 1..=12 {
            let length = days_in_month(year, month).expect("month in 1..=12");
            if days < length {
                return Ok(year * 10_000 + month * 100 + days + 1);
            }
            days -= length;
        }
    }
    Err("today's UTC year exceeds four digits".into())
}

fn next_counter(today: u32, tags: &str) -> Result<u64, String> {
    let date = format!("{today:08}");
    let mut largest = 0;
    for tag in tags.lines() {
        if let Some((tag_date, counter)) = release_parts(tag)
            && tag_date == date
        {
            let counter: u64 = counter
                .parse()
                .map_err(|_| format!("counter in tag {tag:?} exceeds Cargo's version range"))?;
            largest = largest.max(counter);
        }
    }
    largest
        .checked_add(1)
        .ok_or_else(|| format!("no Cargo version counter remains for {date}"))
}

fn replace_workspace_version(manifest: &str, version: &str) -> Result<String, String> {
    let mut in_workspace_package = false;
    let mut count = 0;
    let mut updated = String::with_capacity(manifest.len());
    for line in manifest.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with('[') {
            let heading = trimmed.split('#').next().unwrap_or_default().trim_end();
            in_workspace_package = heading == "[workspace.package]";
        }
        if in_workspace_package
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == "version"
        {
            count += 1;
            let quoted = value.trim_start();
            let Some((_, rest)) = quoted.strip_prefix('"').and_then(|s| s.split_once('"')) else {
                return Err(
                    "expected a quoted version in [workspace.package] in Cargo.toml".into(),
                );
            };
            if !rest.trim().is_empty() && !rest.trim_start().starts_with('#') {
                return Err(
                    "expected one version string on its own line in [workspace.package]".into(),
                );
            }
            let prefix = line.len() - quoted.len();
            updated.push_str(&line[..prefix]);
            updated.push('"');
            updated.push_str(version);
            updated.push('"');
            updated.push_str(rest);
        } else {
            updated.push_str(line);
        }
    }
    if count != 1 {
        return Err(format!(
            "expected one version line in [workspace.package] in Cargo.toml, found {count}"
        ));
    }
    Ok(updated)
}

pub fn release_version() -> Result<(), String> {
    let today = today_utc()?;
    let root = workspace_root();
    let tags = Command::new("git")
        .current_dir(&root)
        .args(["tag", "--list"])
        .output()
        .map_err(|error| format!("running git tag --list: {error}"))?;
    if !tags.status.success() {
        return Err(format!(
            "git tag --list failed ({}): {}",
            tags.status,
            String::from_utf8_lossy(&tags.stderr).trim_end()
        ));
    }
    let counter = next_counter(today, &String::from_utf8_lossy(&tags.stdout))?;
    let tag = format!("{today:08}.{counter}");
    let path = root.join("Cargo.toml");
    let original =
        fs::read_to_string(&path).map_err(|error| format!("reading Cargo.toml: {error}"))?;
    let updated = replace_workspace_version(&original, &format!("{tag}.0"))?;
    fs::write(&path, updated).map_err(|error| format!("writing Cargo.toml: {error}"))?;
    let mut cargo = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    if let Err(error) = run(cargo.current_dir(&root).args(["update", "--workspace"])) {
        fs::write(&path, original)
            .map_err(|restore| format!("{error}; restoring Cargo.toml failed: {restore}"))?;
        return Err(error.to_string());
    }
    println!(
        "Release tag: {tag}\n\
         git add Cargo.toml Cargo.lock\n\
         git commit -m \"Release {tag}\"\n\
         git tag {tag}\n\
         git push\n\
         git push origin {tag}"
    );
    Ok(())
}

pub(super) fn platform_name(os: &str, arch: &str) -> Result<&'static str, String> {
    match (os, arch) {
        ("linux", "x86_64") => Ok("linux-x86_64"),
        ("linux", "aarch64") => Ok("linux-aarch64"),
        ("windows", "x86_64") => Ok("windows-x86_64"),
        ("macos", "aarch64" | "x86_64") => Ok("macos-universal"),
        _ => Err(format!("unsupported release platform: {os}-{arch}")),
    }
}

fn package_names(version: &str, platform: &str) -> (String, String) {
    let version = display_version(version);
    let dir = format!("{BUNDLE_NAME}-{version}-{platform}");
    let extension = if platform.starts_with("linux-") {
        "tar.gz"
    } else {
        "zip"
    };
    let archive = format!("{dir}.{extension}");
    (dir, archive)
}

fn run(cmd: &mut Command) -> io::Result<()> {
    let status = cmd
        .status()
        .map_err(|e| io::Error::other(format!("{cmd:?}: {e}")))?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("{cmd:?}: {status}")))
    }
}

/// The standalone's features in a Linux archive (T-112 D1): PulseAudio is pure Rust and
/// reaches PipeWire through its PulseAudio server, JACK is loaded at run time. cpal's native
/// PipeWire host would make the archive need libpipewire ≥ 0.3.53 to start at all (the
/// ubuntu-22.04 builder has 0.3.48); the Nix package and the dev shell have it.
pub(crate) const LINUX_APP_FEATURES: &str = "window,pulseaudio,jack";

fn build(root: &Path, target: Option<&str>) -> io::Result<PathBuf> {
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let linux = cfg!(target_os = "linux");
    let mut packages = vec!["-p", PLUGIN_PACKAGE, "-p", VST3_PACKAGE];
    if !linux {
        packages.extend(["-p", APP]);
    }
    let mut builds = vec![packages];
    if linux {
        builds.push(vec![
            "-p",
            APP,
            "--no-default-features",
            "--features",
            LINUX_APP_FEATURES,
        ]);
    }
    let mut dir = target_dir(root);
    if let Some(target) = target {
        dir.push(target);
    }
    for args in builds {
        let mut cmd = Command::new(&cargo);
        cmd.current_dir(root)
            .args(["build", "--release", "--locked"])
            .args(args);
        if let Some(target) = target {
            cmd.args(["--target", target]);
        }
        run(&mut cmd)?;
    }
    Ok(dir.join("release"))
}

fn stage_binaries(root: &Path, stage: &Path, platform: &str) -> io::Result<()> {
    let vst_lib = library_file(VST3_PACKAGE);
    let vst = stage.join(format!("{BUNDLE_NAME}.vst3"));
    let lib = library_file(PLUGIN_PACKAGE);
    let app = format!("{APP}{}", env::consts::EXE_SUFFIX);
    let clap = stage.join(format!("{BUNDLE_NAME}.clap"));
    let binary = stage.join(&app);
    if cfg!(target_os = "macos") {
        let intel = build(root, Some("x86_64-apple-darwin"))?;
        let arm = build(root, Some("aarch64-apple-darwin"))?;
        for file in [&lib, &vst_lib, &app] {
            run(Command::new("lipo")
                .arg("-create")
                .arg(intel.join(file))
                .arg(arm.join(file))
                .arg("-output")
                .arg(stage.join(file)))?;
        }
        let library = stage.join(lib);
        make_clap(&library, &clap)?;
        fs::remove_file(library)?;
        make_vst3(&stage.join(&vst_lib), &vst, platform)?;
        fs::remove_file(stage.join(vst_lib))?;
        for path in [binary, clap, vst] {
            run(Command::new("codesign")
                .args(["--force", "--sign", "-"])
                .arg(path))?;
        }
    } else {
        let dir = build(root, None)?;
        make_clap(&dir.join(lib), &clap)?;
        make_vst3(&dir.join(vst_lib), &vst, platform)?;
        fs::copy(dir.join(app), binary)?;
    }
    Ok(())
}

pub fn package(args: &[String]) -> Result<PathBuf, Box<dyn Error>> {
    let mut third_party: Option<&String> = None;
    let mut check_portable = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--third-party" => {
                i += 1;
                third_party = Some(args.get(i).ok_or_else(super::usage)?);
            }
            "--check-portable" => {
                check_portable = true;
            }
            _ => return Err(super::usage().into()),
        }
        i += 1;
    }
    let platform = platform_name(env::consts::OS, env::consts::ARCH)?;
    let (name, archive_name) = package_names(env!("CARGO_PKG_VERSION"), platform);
    let root = workspace_root();
    let out = target_dir(&root).join("package");
    let stage = out.join(&name);
    let archive = out.join(archive_name);
    if stage.exists() {
        fs::remove_dir_all(&stage)?;
    }
    if archive.exists() {
        fs::remove_file(&archive)?;
    }
    fs::create_dir_all(&stage)?;
    stage_binaries(&root, &stage, platform)?;

    let mut files = vec!["LICENSE", "NOTICE", "release/INSTALL.txt"];
    if cfg!(target_os = "linux") {
        // The standalone in the desktop's menu (T-112 B); installed as INSTALL.txt says.
        files.push("release/linux/instruments-standalone.desktop");
    }
    for file in files {
        let src = root.join(file);
        fs::copy(&src, stage.join(src.file_name().unwrap()))?;
    }
    if cfg!(target_os = "linux") {
        fs::copy(
            root.join("release/icon/icon-256.png"),
            stage.join("instruments.png"),
        )?;
        for size in crate::deb::ICON_SIZES {
            let icon_dst = stage.join(format!("icons/{size}x{size}/instruments.png"));
            fs::create_dir_all(icon_dst.parent().unwrap())?;
            fs::copy(root.join(format!("release/icon/icon-{size}.png")), icon_dst)?;
        }
    }
    if let Some(file) = third_party {
        fs::copy(file, stage.join("THIRD-PARTY-LICENSES.txt"))?;
    } else {
        eprintln!(
            "warning: omitting THIRD-PARTY-LICENSES.txt (supply --third-party FILE for release)"
        );
    }
    for (folder, model) in LICENSED_MODELS {
        let to = stage.join("licenses").join(folder);
        fs::create_dir_all(&to)?;
        for file in ["LICENSE", "ATTRIBUTION.md"] {
            fs::copy(root.join(model).join(file), to.join(file))?;
        }
    }
    stage_font_licences(&root, &stage)?;

    if cfg!(target_os = "macos") {
        run(Command::new("ditto")
            .args(["-c", "-k", "--keepParent"])
            .arg(&stage)
            .arg(&archive))?;
    } else {
        let mut tar = if cfg!(windows) {
            let path = PathBuf::from(env::var_os("SystemRoot").ok_or("missing SystemRoot")?);
            let mut tar = Command::new(path.join("System32/tar.exe"));
            tar.args(["-a", "-c", "-f"]);
            tar
        } else {
            let mut tar = Command::new("tar");
            tar.arg("-czf");
            tar
        };
        run(tar.arg(&archive).arg("-C").arg(&out).arg(&name))?;
    }

    if cfg!(target_os = "linux") {
        let vst3_arch = match platform {
            "linux-x86_64" => "x86_64-linux",
            "linux-aarch64" => "aarch64-linux",
            _ => return Err(format!("unsupported Linux platform: {platform}").into()),
        };
        let clap = stage.join(format!("{BUNDLE_NAME}.clap"));
        let vst3_so = stage.join(format!(
            "{BUNDLE_NAME}.vst3/Contents/{vst3_arch}/{BUNDLE_NAME}.so"
        ));
        let app = stage.join(APP);
        let mapped = crate::needed::verify_release_binaries(&clap, &vst3_so, &app)?;
        let portability =
            crate::needed::check_portability(platform, &clap, &vst3_so, &app, mapped.max_glibc)?;
        if !portability.is_empty() {
            let msg = format!(
                "Linux release binaries are not portable across target distributions:\n  - {}",
                portability.join("\n  - ")
            );
            if check_portable {
                return Err(msg.into());
            }
            eprintln!("warning: {msg}");
        }
        let deb = crate::deb::build_deb(
            &root,
            &stage,
            &out,
            env!("CARGO_PKG_VERSION"),
            platform,
            &mapped.deb_depends,
        )?;
        println!("{}", deb.display());
    }
    Ok(archive)
}

fn stage_font_licences(root: &Path, stage: &Path) -> io::Result<()> {
    let fonts = stage.join("licenses/fonts");
    fs::create_dir_all(&fonts)?;
    for entry in fs::read_dir(root.join("crates/gui/assets/fonts"))? {
        let entry = entry?;
        if entry.path().extension().is_some_and(|ext| ext == "txt") {
            fs::copy(entry.path(), fonts.join(entry.file_name()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Nix package installs the same licences; its list is written out in the flake.
    #[test]
    fn the_flake_installs_every_licensed_model() {
        let flake = std::fs::read_to_string(crate::workspace_root().join("flake.nix")).unwrap();
        for (folder, model) in LICENSED_MODELS {
            assert!(
                flake.contains(&format!("{model}/{{LICENSE,ATTRIBUTION.md}}")),
                "{model}"
            );
            assert!(flake.contains(&format!("$licenses/{folder}\n")), "{folder}");
        }
        // Where NOTICE says they are.
        for line in [
            "licenses=$out/share/doc/mathstruct-instruments/licenses\n",
            "install -Dm644 LICENSE NOTICE -t $licenses/..\n",
            "install -Dm644 crates/gui/assets/fonts/*.txt -t $licenses/fonts\n",
        ] {
            assert!(flake.contains(line), "{line}");
        }
    }

    #[test]
    fn package_stages_the_chinese_font_licence() {
        let stage = tempfile::tempdir().unwrap();
        stage_font_licences(&workspace_root(), stage.path()).unwrap();
        let licence =
            fs::read_to_string(stage.path().join("licenses/fonts/OFL-LXGWWenKaiScreen.txt"))
                .unwrap();
        assert!(licence.contains("Copyright 2021-2026 LXGW"));
        assert!(licence.contains("SIL OPEN FONT LICENSE Version 1.1"));
    }

    #[test]
    fn release_platforms_and_archives() {
        for (os, arch, platform, extension) in [
            ("linux", "x86_64", "linux-x86_64", "tar.gz"),
            ("linux", "aarch64", "linux-aarch64", "tar.gz"),
            ("windows", "x86_64", "windows-x86_64", "zip"),
            ("macos", "aarch64", "macos-universal", "zip"),
            ("macos", "x86_64", "macos-universal", "zip"),
        ] {
            assert_eq!(platform_name(os, arch).unwrap(), platform);
            let (dir, archive) = package_names("0.1.0", platform);
            assert_eq!(dir, format!("Instruments-0.1.0-{platform}"));
            assert_eq!(archive, format!("{dir}.{extension}"));
        }
        for (os, arch) in [
            ("windows", "aarch64"),
            ("macos", "arm"),
            ("freebsd", "x86_64"),
        ] {
            assert!(platform_name(os, arch).is_err());
        }
    }

    #[test]
    fn release_archives_use_the_date_version() {
        assert_eq!(
            package_names("20261212.1.0", "linux-x86_64"),
            (
                "Instruments-20261212.1-linux-x86_64".into(),
                "Instruments-20261212.1-linux-x86_64.tar.gz".into()
            )
        );
    }

    #[test]
    fn release_tag_accepts_past_dates_today_and_leap_days() {
        assert!(check_tag("20261212.1", "20261212.1.0", 20261213).is_ok());
        assert!(check_tag("20261213.12", "20261213.12.0", 20261213).is_ok());
        assert!(check_tag("20280229.1", "20280229.1.0", 20280301).is_ok());
        assert!(check_tag("20000229.1", "20000229.1.0", 20261213).is_ok());
    }

    #[test]
    fn release_tag_rejects_malformed_tags() {
        for tag in [
            "",
            "v0.1.0",
            "20261212",
            "20261212.",
            "20261212.0",
            "20261212.01",
            "20261212.1.0",
            " 20261212.1",
            "20261212.1 ",
            "20261212.１",
        ] {
            let error = check_tag(tag, "20261212.1.0", 20261213).unwrap_err();
            assert!(error.contains(&format!("{tag:?}")) && error.contains("YYYYMMDD.N"));
        }
    }

    #[test]
    fn release_tag_rejects_invalid_future_and_mismatched_dates() {
        for (tag, version, reason) in [
            ("20261301.1", "20261301.1.0", "Gregorian"),
            ("20260230.1", "20260230.1.0", "Gregorian"),
            ("20250229.1", "20250229.1.0", "Gregorian"),
            ("19000229.1", "19000229.1.0", "Gregorian"),
            ("00000101.1", "00000101.1.0", "Gregorian"),
            ("20261214.1", "20261214.1.0", "future"),
            ("20261212.1", "20261212.2.0", "20261212.2"),
        ] {
            let error = check_tag(tag, version, 20261213).unwrap_err();
            assert!(error.contains(&format!("{tag:?}")) && error.contains(reason));
        }
    }

    #[test]
    fn next_counter_takes_the_largest_counter_on_that_day() {
        let today = 20261212;
        assert_eq!(next_counter(today, "").unwrap(), 1);
        assert_eq!(next_counter(today, "20261211.14\n20261213.20").unwrap(), 1);
        assert_eq!(
            next_counter(today, "20261212.3\n20261212.1\n20261212.x\n20261212.09").unwrap(),
            4
        );
        assert_eq!(next_counter(today, "20261212.9\n20261212.12").unwrap(), 13);
        assert!(next_counter(today, "20261212.18446744073709551615").is_err());
    }

    #[test]
    fn replaces_only_the_workspace_package_version() {
        let manifest = concat!(
            "[package]\r\nversion = \"9.8.7\"\r\n",
            "[workspace.package] # inherited fields\r\n",
            "  version = \"0.1.0\" # updated for releases\r\n",
            "[workspace.dependencies]\r\nversion = \"1.2.3\"",
        );
        assert_eq!(
            replace_workspace_version(manifest, "20261212.1.0").unwrap(),
            manifest.replace("0.1.0", "20261212.1.0")
        );
        for malformed in [
            "[package]\nversion = \"0.1.0\"",
            "[workspace.package]\n# version = \"0.1.0\"",
            "[workspace.package]\nversion = \"0.1.0\"\nversion = \"0.2.0\"",
        ] {
            assert!(replace_workspace_version(malformed, "20261212.1.0").is_err());
        }
    }

    #[test]
    fn utc_date_conversion_handles_the_epoch_and_leap_days() {
        assert_eq!(date_from_unix_days(0).unwrap(), 19700101);
        assert_eq!(date_from_unix_days(10957).unwrap(), 20000101);
        assert_eq!(date_from_unix_days(11016).unwrap(), 20000229);
        assert_eq!(date_from_unix_days(11017).unwrap(), 20000301);
        assert_eq!(date_from_unix_days(146_097).unwrap(), 23700101);
    }
}
