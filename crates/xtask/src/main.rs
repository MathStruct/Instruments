//! Project tasks that need more than cargo. Run with `cargo xtask <task>`.
//!
//! * `bundle [--release]` — build Instruments.clap and Instruments.vst3 in target/bundled.
//!   On Linux and Windows the CLAP is a shared library, on macOS a bundle directory with
//!   `Contents/{Info.plist,PkgInfo,MacOS/Instruments,Resources/Instruments.icns}`.
//! * `render-demos [--out DIR] [--no-ogg]` — render the dry and room demo set with the release build
//!   of `instruments-demos` to `target/demos/` (WAV, Ogg Vorbis, `listing.md`); publish it with
//!   `scripts/publish-demos.sh`.
//! * `toolbox-bench [--models-dir DIR] [--threads N] [--seconds S] [--update-doc FILE]` — benchmark
//!   all discovered piano models and print (or update) the living modelling-toolbox comparison table.

mod arch;
mod deb;
mod needed;
mod package;
#[path = "../../instrument/src/version.rs"]
mod version;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const VST3_PACKAGE: &str = "instruments-vst3";
const PLUGIN_PACKAGE: &str = "instruments-plugin";
const BUNDLE_NAME: &str = "Instruments";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("check-tag") if args.len() == 2 => package::today_utc()
            .and_then(|today| package::check_tag(&args[1], env!("CARGO_PKG_VERSION"), today)),
        Some("release-version") if args.len() == 1 => package::release_version(),
        Some("package") => package::package(&args[1..])
            .map_err(|e| e.to_string())
            .map(print_path),
        Some("aur") => arch::generate_aur(&args[1..])
            .map_err(|e| e.to_string())
            .map(print_path),
        Some("bundle") => bundle(&args[1..]).map(print_path),
        Some("render-demos") => render_demos(&args[1..]).map(print_path),
        Some("toolbox-bench") => toolbox_bench(&args[1..]),
        _ => Err(usage()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn print_path(path: PathBuf) {
    println!("{}", path.display());
}

fn usage() -> String {
    "usage: cargo xtask bundle [--release]\n       cargo xtask package [--third-party FILE] [--check-portable]\n       cargo xtask aur --sha256sums FILE [--version VERSION] [--out DIR]\n       cargo xtask check-tag TAG\n       cargo xtask release-version\n       cargo xtask render-demos [--out DIR] [--no-ogg]\n       cargo xtask toolbox-bench [--models-dir DIR] [--threads N] [--seconds S] [--update-doc FILE]"
        .into()
}

fn toolbox_bench(args: &[String]) -> Result<(), String> {
    let root = workspace_root();
    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let status = Command::new(cargo)
        .current_dir(&root)
        .args([
            "run",
            "--quiet",
            "--release",
            "--package",
            "instruments-piano",
            "--example",
            "toolbox_bench",
            "--",
        ])
        .args(args)
        .status()
        .map_err(|e| format!("running cargo: {e}"))?;
    if !status.success() {
        return Err("toolbox-bench failed".into());
    }
    Ok(())
}

fn render_demos(args: &[String]) -> Result<PathBuf, String> {
    let root = workspace_root();
    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let status = Command::new(cargo)
        .current_dir(&root)
        .args([
            "run",
            "--quiet",
            "--release",
            "--package",
            "instruments-demos",
            "--",
            "render",
        ])
        .args(args)
        .status()
        .map_err(|e| format!("running cargo: {e}"))?;
    if !status.success() {
        return Err("render-demos failed".into());
    }
    let out = args
        .iter()
        .position(|a| a == "--out")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target/demos"));
    Ok(out)
}

fn bundle(args: &[String]) -> Result<PathBuf, String> {
    let release = match args {
        [] => false,
        [flag] if flag == "--release" => true,
        _ => return Err(usage()),
    };

    let root = workspace_root();
    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let mut build = Command::new(cargo);
    build.current_dir(&root).args([
        "build",
        "--package",
        PLUGIN_PACKAGE,
        "--package",
        VST3_PACKAGE,
    ]);
    if release {
        build.arg("--release");
    }
    let status = build.status().map_err(|e| format!("running cargo: {e}"))?;
    if !status.success() {
        return Err("cargo build failed".into());
    }

    let target = target_dir(&root);
    let profile = if release { "release" } else { "debug" };
    let library = target.join(profile).join(library_file(PLUGIN_PACKAGE));
    if !library.is_file() {
        return Err(format!("built library not found: {}", library.display()));
    }
    let vst3_library = target.join(profile).join(library_file(VST3_PACKAGE));
    if !vst3_library.is_file() {
        return Err(format!(
            "built library not found: {}",
            vst3_library.display()
        ));
    }

    let out_dir = target.join("bundled");
    fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let bundle = out_dir.join(format!("{BUNDLE_NAME}.clap"));
    make_clap(&library, &bundle).map_err(|e| e.to_string())?;
    let vst3 = out_dir.join(format!("{BUNDLE_NAME}.vst3"));
    let platform = package::platform_name(env::consts::OS, env::consts::ARCH)?;
    make_vst3(&vst3_library, &vst3, platform).map_err(|e| e.to_string())?;
    println!("{}", bundle.display());
    Ok(vst3)
}

fn target_dir(root: &Path) -> PathBuf {
    root.join(env::var_os("CARGO_TARGET_DIR").unwrap_or_else(|| "target".into()))
}

fn clear_bundle(bundle: &Path) -> std::io::Result<()> {
    if bundle.is_dir() {
        fs::remove_dir_all(bundle)?;
    } else if bundle.exists() {
        fs::remove_file(bundle)?;
    }

    Ok(())
}

fn make_vst3(library: &Path, bundle: &Path, platform: &str) -> std::io::Result<()> {
    clear_bundle(bundle)?;
    let path = match platform {
        "macos-universal" => {
            return make_macos_bundle(library, bundle, "org.mathstruct.instruments.vst3");
        }
        "linux-x86_64" => "x86_64-linux/Instruments.so",
        "linux-aarch64" => "aarch64-linux/Instruments.so",
        "windows-x86_64" => "x86_64-win/Instruments.vst3",
        _ => return Err(std::io::Error::other("unsupported VST3 platform")),
    };
    let dest = bundle.join("Contents").join(path);
    fs::create_dir_all(dest.parent().unwrap())?;
    fs::copy(library, dest)?;
    Ok(())
}

fn make_clap(library: &Path, bundle: &Path) -> std::io::Result<()> {
    clear_bundle(bundle)?;
    if cfg!(target_os = "macos") {
        make_macos_bundle(library, bundle, "org.mathstruct.instruments")?;
    } else {
        fs::copy(library, bundle)?;
    }
    Ok(())
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("xtask lives in crates/xtask")
        .to_path_buf()
}

/// File name cargo gives a `cdylib` of `package` on this platform.
fn library_file(package: &str) -> String {
    let stem = package.replace('-', "_");
    if cfg!(target_os = "windows") {
        format!("{stem}.dll")
    } else if cfg!(target_os = "macos") {
        format!("lib{stem}.dylib")
    } else {
        format!("lib{stem}.so")
    }
}

fn make_macos_bundle(library: &Path, bundle: &Path, identifier: &str) -> std::io::Result<()> {
    let contents = bundle.join("Contents");
    let macos = contents.join("MacOS");
    fs::create_dir_all(&macos)?;
    fs::copy(library, macos.join(BUNDLE_NAME))?;
    fs::write(contents.join("PkgInfo"), "BNDL????")?;
    // the 𝄞 icon Finder shows for the bundle (release/icon/, made by its build.sh)
    let resources = contents.join("Resources");
    fs::create_dir_all(&resources)?;
    fs::copy(
        workspace_root().join("release/icon/Instruments.icns"),
        resources.join(format!("{BUNDLE_NAME}.icns")),
    )?;
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>English</string>
  <key>CFBundleExecutable</key><string>{name}</string>
  <key>CFBundleIconFile</key><string>{name}.icns</string>
  <key>CFBundleIdentifier</key><string>{identifier}</string>
  <key>CFBundleName</key><string>{name}</string>
  <key>CFBundlePackageType</key><string>BNDL</string>
  <key>CFBundleSignature</key><string>????</string>
  <key>CFBundleShortVersionString</key><string>{version}</string>
  <key>CFBundleVersion</key><string>{version}</string>
</dict>
</plist>
"#,
        name = BUNDLE_NAME,
        version = version::version(),
    );
    fs::write(contents.join("Info.plist"), plist)
}

#[test]
fn vst3_release_layouts_replace_stale_bundles() {
    let dir = tempfile::tempdir().unwrap();
    let lib = dir.path().join("library");
    fs::write(&lib, b"plugin").unwrap();
    let bundle = dir.path().join("Instruments.vst3");
    for (platform, path) in [
        ("linux-x86_64", "x86_64-linux/Instruments.so"),
        ("linux-aarch64", "aarch64-linux/Instruments.so"),
        ("windows-x86_64", "x86_64-win/Instruments.vst3"),
        ("macos-universal", "MacOS/Instruments"),
    ] {
        fs::create_dir_all(&bundle).unwrap();
        fs::write(bundle.join("stale"), []).unwrap();
        make_vst3(&lib, &bundle, platform).unwrap();
        assert!(!bundle.join("stale").exists());
        let contents = bundle.join("Contents");
        assert_eq!(fs::read(contents.join(path)).unwrap(), b"plugin");
        if platform == "macos-universal" {
            assert_eq!(fs::read(contents.join("PkgInfo")).unwrap(), b"BNDL????");
            assert!(contents.join("Resources/Instruments.icns").is_file());
            let plist = fs::read_to_string(contents.join("Info.plist")).unwrap();
            for (key, value) in [
                ("Identifier", "org.mathstruct.instruments.vst3"),
                ("Executable", "Instruments"),
                ("PackageType", "BNDL"),
                ("IconFile", "Instruments.icns"),
                ("ShortVersionString", version::version()),
                ("Version", version::version()),
            ] {
                assert!(
                    plist.contains(&format!("<key>CFBundle{key}</key><string>{value}</string>"))
                );
            }
        }
    }
}
