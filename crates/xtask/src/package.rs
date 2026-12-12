use super::{BUNDLE_NAME, PLUGIN_PACKAGE, library_file, make_clap, target_dir, workspace_root};
use std::env;
use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

const APP: &str = "instruments-standalone";
const MODEL: &str = "models/piano/salamander-c5/2026-12-09";

pub fn check_tag(tag: &str, version: &str) -> Result<(), String> {
    let expected = format!("v{version}");
    if tag == expected {
        Ok(())
    } else {
        Err(format!("tag {tag:?} must match {expected:?}"))
    }
}

fn platform_name(os: &str, arch: &str) -> Result<&'static str, String> {
    match (os, arch) {
        ("linux", "x86_64") => Ok("linux-x86_64"),
        ("linux", "aarch64") => Ok("linux-aarch64"),
        ("windows", "x86_64") => Ok("windows-x86_64"),
        ("macos", "aarch64" | "x86_64") => Ok("macos-universal"),
        _ => Err(format!("unsupported release platform: {os}-{arch}")),
    }
}

fn package_names(version: &str, platform: &str) -> (String, String) {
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

fn build(root: &Path, target: Option<&str>) -> io::Result<PathBuf> {
    let mut cmd = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cmd.current_dir(root).args([
        "build",
        "--release",
        "--locked",
        "-p",
        PLUGIN_PACKAGE,
        "-p",
        APP,
    ]);
    let mut dir = target_dir(root);
    if let Some(target) = target {
        cmd.args(["--target", target]);
        dir.push(target);
    }
    run(&mut cmd)?;
    Ok(dir.join("release"))
}

fn stage_binaries(root: &Path, stage: &Path) -> io::Result<()> {
    let lib = library_file(PLUGIN_PACKAGE);
    let app = format!("{APP}{}", env::consts::EXE_SUFFIX);
    let clap = stage.join(format!("{BUNDLE_NAME}.clap"));
    let binary = stage.join(&app);
    if cfg!(target_os = "macos") {
        let intel = build(root, Some("x86_64-apple-darwin"))?;
        let arm = build(root, Some("aarch64-apple-darwin"))?;
        for file in [&lib, &app] {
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
        for path in [binary, clap] {
            run(Command::new("codesign")
                .args(["--force", "--sign", "-"])
                .arg(path))?;
        }
    } else {
        let dir = build(root, None)?;
        make_clap(&dir.join(lib), &clap)?;
        fs::copy(dir.join(app), binary)?;
    }
    Ok(())
}

pub fn package(args: &[String]) -> Result<PathBuf, Box<dyn Error>> {
    let third_party = match args {
        [] => None,
        [flag, file] if flag == "--third-party" => Some(file),
        _ => return Err(super::usage().into()),
    };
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
    stage_binaries(&root, &stage)?;

    for file in ["LICENSE", "NOTICE", "release/INSTALL.txt"] {
        let src = root.join(file);
        fs::copy(&src, stage.join(src.file_name().unwrap()))?;
    }
    if let Some(file) = third_party {
        fs::copy(file, stage.join("THIRD-PARTY-LICENSES.txt"))?;
    } else {
        eprintln!(
            "warning: omitting THIRD-PARTY-LICENSES.txt (supply --third-party FILE for release)"
        );
    }
    let model = stage.join("licenses/piano-model");
    fs::create_dir_all(&model)?;
    for file in ["LICENSE", "ATTRIBUTION.md"] {
        fs::copy(root.join(MODEL).join(file), model.join(file))?;
    }
    stage_font_licences(&root, &stage)?;

    if cfg!(target_os = "macos") {
        run(Command::new("ditto")
            .args(["-c", "-k", "--keepParent"])
            .arg(stage)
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
        run(tar.arg(&archive).arg("-C").arg(out).arg(name))?;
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
    fn release_tag_is_exact() {
        assert!(check_tag("v0.1.0", "0.1.0").is_ok());
        for tag in ["", "0.1.0", "v0.1.1", "v0.1.0-rc1"] {
            let error = check_tag(tag, "0.1.0").unwrap_err();
            assert!(error.contains(&format!("{tag:?}")) && error.contains("v0.1.0"));
        }
    }
}
