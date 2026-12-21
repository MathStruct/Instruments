//! AUR `-bin` `PKGBUILD` and `.SRCINFO` generation (T-113 D1–D6).

use crate::needed::{ARCH_OPTDEPENDS, arch_depends};
use crate::version::display_version;
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::Write;
use std::fs;
use std::path::PathBuf;

const PKGNAME: &str = "mathstruct-instruments-bin";
const PKGDESC: &str = "Physically modelled software instruments (CLAP, VST3 and standalone app)";
const URL: &str = "https://github.com/MathStruct/Instruments";
const LICENSES: &[&str] = &["MIT", "CC-BY-4.0", "OFL-1.1", "Bitstream-Vera"];
const PROVIDES: &[&str] = &["mathstruct-instruments"];
const CONFLICTS: &[&str] = &["mathstruct-instruments"];
const OPTIONS: &[&str] = &["!strip", "!debug"];

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn validate_version(version: &str) -> Result<&str, String> {
    let version = display_version(version);
    if version.is_empty()
        || !version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_')
    {
        return Err(format!("invalid Arch pkgver {version:?}"));
    }
    Ok(version)
}

fn quote_bash_array(items: &[&str]) -> String {
    items
        .iter()
        .map(|item| format!("'{item}'"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Parse a GNU `sha256sum` file into a map of filename -> 64-char lowercase hex digest.
pub fn parse_sha256sums(contents: &str) -> Result<BTreeMap<String, String>, String> {
    let mut map = BTreeMap::new();
    for (idx, raw_line) in contents.lines().enumerate() {
        let line = raw_line.trim_end_matches('\r');
        if line.trim().is_empty() {
            continue;
        }
        let line_no = idx + 1;
        let Some((digest, rest)) = line.split_once(' ') else {
            return Err(format!(
                "SHA256SUMS line {line_no}: expected '<hash>  <file>'"
            ));
        };
        if !is_sha256_hex(digest) {
            return Err(format!(
                "SHA256SUMS line {line_no}: invalid SHA-256 digest {digest:?}"
            ));
        }
        let rest = rest
            .strip_prefix(' ')
            .or_else(|| rest.strip_prefix('*'))
            .ok_or_else(|| format!("SHA256SUMS line {line_no}: expected two spaces or ' *'"))?;
        let name = rest.strip_prefix("./").unwrap_or(rest);
        if name.is_empty()
            || name == "."
            || name == ".."
            || name.contains('/')
            || name.contains('\\')
            || name.bytes().any(|b| b.is_ascii_control())
        {
            return Err(format!(
                "SHA256SUMS line {line_no}: invalid archive filename {rest:?}"
            ));
        }
        let digest = digest.to_ascii_lowercase();
        if let Some(prev) = map.insert(name.to_string(), digest.clone())
            && prev != digest
        {
            return Err(format!(
                "SHA256SUMS line {line_no}: conflicting digests for {name:?}"
            ));
        }
    }
    Ok(map)
}

/// Fill `release/arch/PKGBUILD.in` with shared package metadata, dependencies, and archive
/// SHA-256 digests so `PKGBUILD` and `.SRCINFO` share one single source of truth.
pub fn render_pkgbuild(
    template: &str,
    version: &str,
    sha_x86_64: &str,
    sha_aarch64: &str,
    depends: &[&str],
    optdepends: &[(&str, &str)],
) -> Result<String, String> {
    let version = validate_version(version)?;
    if !is_sha256_hex(sha_x86_64) {
        return Err(format!("invalid x86_64 SHA-256 digest {sha_x86_64:?}"));
    }
    if !is_sha256_hex(sha_aarch64) {
        return Err(format!("invalid aarch64 SHA-256 digest {sha_aarch64:?}"));
    }
    let sha_x86_64 = sha_x86_64.to_ascii_lowercase();
    let sha_aarch64 = sha_aarch64.to_ascii_lowercase();

    let depends_str = quote_bash_array(depends);
    let license_str = quote_bash_array(LICENSES);
    let provides_str = quote_bash_array(PROVIDES);
    let conflicts_str = quote_bash_array(CONFLICTS);
    let options_str = quote_bash_array(OPTIONS);
    let optdepends_str = optdepends
        .iter()
        .map(|(pkg, desc)| format!("    '{pkg}: {desc}'"))
        .collect::<Vec<_>>()
        .join("\n");

    let replacements = [
        ("@PKGNAME@", PKGNAME),
        ("@VERSION@", version),
        ("@PKGDESC@", PKGDESC),
        ("@URL@", URL),
        ("@LICENSE@", license_str.as_str()),
        ("@DEPENDS@", depends_str.as_str()),
        ("@OPTDEPENDS@", optdepends_str.as_str()),
        ("@PROVIDES@", provides_str.as_str()),
        ("@CONFLICTS@", conflicts_str.as_str()),
        ("@OPTIONS@", options_str.as_str()),
        ("@SHA256_X86_64@", sha_x86_64.as_str()),
        ("@SHA256_AARCH64@", sha_aarch64.as_str()),
    ];

    let mut rendered = template.to_string();
    for (token, value) in replacements {
        rendered = rendered.replace(token, value);
    }
    for (token, _) in replacements {
        if rendered.contains(token) {
            return Err(format!("unreplaced placeholder {token} in PKGBUILD"));
        }
    }
    Ok(rendered)
}

/// Render the `.SRCINFO` corresponding to `release/arch/PKGBUILD.in` in exact
/// `makepkg --printsrcinfo` field order.
pub fn render_srcinfo(
    version: &str,
    sha_x86_64: &str,
    sha_aarch64: &str,
    depends: &[&str],
    optdepends: &[(&str, &str)],
) -> Result<String, String> {
    let version = validate_version(version)?;
    if !is_sha256_hex(sha_x86_64) {
        return Err(format!("invalid x86_64 SHA-256 digest {sha_x86_64:?}"));
    }
    if !is_sha256_hex(sha_aarch64) {
        return Err(format!("invalid aarch64 SHA-256 digest {sha_aarch64:?}"));
    }
    let sha_x86_64 = sha_x86_64.to_ascii_lowercase();
    let sha_aarch64 = sha_aarch64.to_ascii_lowercase();

    let mut out = String::new();
    writeln!(out, "pkgbase = {PKGNAME}").unwrap();
    writeln!(out, "\tpkgdesc = {PKGDESC}").unwrap();
    writeln!(out, "\tpkgver = {version}").unwrap();
    writeln!(out, "\tpkgrel = 1").unwrap();
    writeln!(out, "\turl = {URL}").unwrap();
    writeln!(out, "\tarch = x86_64").unwrap();
    writeln!(out, "\tarch = aarch64").unwrap();
    for lic in LICENSES {
        writeln!(out, "\tlicense = {lic}").unwrap();
    }
    for dep in depends {
        writeln!(out, "\tdepends = {dep}").unwrap();
    }
    for (pkg, desc) in optdepends {
        writeln!(out, "\toptdepends = {pkg}: {desc}").unwrap();
    }
    for p in PROVIDES {
        writeln!(out, "\tprovides = {p}").unwrap();
    }
    for c in CONFLICTS {
        writeln!(out, "\tconflicts = {c}").unwrap();
    }
    for opt in OPTIONS {
        writeln!(out, "\toptions = {opt}").unwrap();
    }
    writeln!(
        out,
        "\tsource_x86_64 = {URL}/releases/download/{version}/Instruments-{version}-linux-x86_64.tar.gz"
    )
    .unwrap();
    writeln!(out, "\tsha256sums_x86_64 = {sha_x86_64}").unwrap();
    writeln!(
        out,
        "\tsource_aarch64 = {URL}/releases/download/{version}/Instruments-{version}-linux-aarch64.tar.gz"
    )
    .unwrap();
    writeln!(out, "\tsha256sums_aarch64 = {sha_aarch64}").unwrap();
    writeln!(out).unwrap();
    writeln!(out, "pkgname = {PKGNAME}").unwrap();
    Ok(out)
}

/// CLI entry point for `cargo xtask aur --sha256sums FILE [--version VERSION] [--out DIR]`.
pub fn generate_aur(args: &[String]) -> Result<PathBuf, Box<dyn Error>> {
    let mut sha256sums_path: Option<PathBuf> = None;
    let mut version = display_version(env!("CARGO_PKG_VERSION")).to_string();
    let mut out_dir: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--sha256sums" => {
                i += 1;
                let value = args.get(i).ok_or_else(crate::usage)?;
                sha256sums_path = Some(PathBuf::from(value));
            }
            "--version" => {
                i += 1;
                let value = args.get(i).ok_or_else(crate::usage)?;
                version = display_version(value).to_string();
            }
            "--out" => {
                i += 1;
                let value = args.get(i).ok_or_else(crate::usage)?;
                out_dir = Some(PathBuf::from(value));
            }
            _ => return Err(crate::usage().into()),
        }
        i += 1;
    }

    let sha256sums_path = sha256sums_path.ok_or_else(crate::usage)?;
    let root = crate::workspace_root();
    let out_dir = out_dir.unwrap_or_else(|| crate::target_dir(&root).join("package/aur"));

    let sums_text = fs::read_to_string(&sha256sums_path)
        .map_err(|e| format!("reading {}: {e}", sha256sums_path.display()))?;
    let sums = parse_sha256sums(&sums_text)?;

    let x86_archive = format!("Instruments-{version}-linux-x86_64.tar.gz");
    let arm_archive = format!("Instruments-{version}-linux-aarch64.tar.gz");
    let sha_x86_64 = sums
        .get(&x86_archive)
        .ok_or_else(|| format!("missing {x86_archive} in {}", sha256sums_path.display()))?;
    let sha_aarch64 = sums
        .get(&arm_archive)
        .ok_or_else(|| format!("missing {arm_archive} in {}", sha256sums_path.display()))?;

    let template = fs::read_to_string(root.join("release/arch/PKGBUILD.in"))?;
    let depends = arch_depends();
    let pkgbuild = render_pkgbuild(
        &template,
        &version,
        sha_x86_64,
        sha_aarch64,
        &depends,
        ARCH_OPTDEPENDS,
    )?;
    let srcinfo = render_srcinfo(&version, sha_x86_64, sha_aarch64, &depends, ARCH_OPTDEPENDS)?;

    fs::create_dir_all(&out_dir)?;
    fs::write(out_dir.join("PKGBUILD"), pkgbuild)?;
    fs::write(out_dir.join(".SRCINFO"), srcinfo)?;
    Ok(out_dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::needed::{ARCH_OPTDEPENDS, arch_depends};
    use std::process::Command;

    const SHA_X86: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const SHA_ARM: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

    #[test]
    fn parses_sha256sums_and_rejects_malformed_traversal_and_control_chars() {
        let input = format!(
            "{SHA_X86}  Instruments-20261216.2-linux-x86_64.tar.gz\n\
             {SHA_X86}  ./Instruments-20261216.2-linux-x86_64.tar.gz\n\
             {SHA_ARM} *./Instruments-20261216.2-linux-aarch64.tar.gz\n\n"
        );
        let parsed = parse_sha256sums(&input).unwrap();
        assert_eq!(
            parsed
                .get("Instruments-20261216.2-linux-x86_64.tar.gz")
                .map(String::as_str),
            Some(SHA_X86)
        );
        assert_eq!(
            parsed
                .get("Instruments-20261216.2-linux-aarch64.tar.gz")
                .map(String::as_str),
            Some(SHA_ARM)
        );

        for bad in [
            "not-a-hash  Instruments-20261216.2-linux-x86_64.tar.gz\n",
            &format!("{SHA_X86} \n"),
            &format!("{SHA_X86}  .\n"),
            &format!("{SHA_X86}  ..\n"),
            &format!("{SHA_X86}  ../evil.tar.gz\n"),
            &format!("{SHA_X86}  dir/file.tar.gz\n"),
            &format!("{SHA_X86}  dir\\file.tar.gz\n"),
            &format!("{SHA_X86}  file\tname.tar.gz\n"),
            &format!(
                "{SHA_X86}  Instruments-20261216.2-linux-x86_64.tar.gz\n\
                 {SHA_ARM}  Instruments-20261216.2-linux-x86_64.tar.gz\n"
            ),
        ] {
            assert!(parse_sha256sums(bad).is_err(), "expected error for {bad:?}");
        }
    }

    #[test]
    fn renders_pkgbuild_and_srcinfo_with_no_leftover_placeholders() {
        let template =
            fs::read_to_string(crate::workspace_root().join("release/arch/PKGBUILD.in")).unwrap();
        let deps = arch_depends();
        let pkgbuild = render_pkgbuild(
            &template,
            "20261216.2.0",
            SHA_X86,
            SHA_ARM,
            &deps,
            ARCH_OPTDEPENDS,
        )
        .unwrap();
        for token in [
            "@PKGNAME@",
            "@VERSION@",
            "@PKGDESC@",
            "@URL@",
            "@LICENSE@",
            "@DEPENDS@",
            "@OPTDEPENDS@",
            "@PROVIDES@",
            "@CONFLICTS@",
            "@OPTIONS@",
            "@SHA256_X86_64@",
            "@SHA256_AARCH64@",
        ] {
            assert!(
                !pkgbuild.contains(token),
                "unreplaced placeholder {token}:\n{pkgbuild}"
            );
        }
        assert!(pkgbuild.contains("pkgname=mathstruct-instruments-bin\n"));
        assert!(pkgbuild.contains("pkgver=20261216.2\n"));
        assert!(pkgbuild.contains("license=('MIT' 'CC-BY-4.0' 'OFL-1.1' 'Bitstream-Vera')\n"));
        assert!(pkgbuild.contains(&format!("sha256sums_x86_64=('{SHA_X86}')\n")));
        assert!(pkgbuild.contains(&format!("sha256sums_aarch64=('{SHA_ARM}')\n")));
        assert!(pkgbuild.contains("'gcc-libs'"));
        assert!(pkgbuild.contains("'alsa-lib'"));
        assert!(pkgbuild.contains("'hicolor-icon-theme'"));

        let srcinfo =
            render_srcinfo("20261216.2.0", SHA_X86, SHA_ARM, &deps, ARCH_OPTDEPENDS).unwrap();
        assert!(srcinfo.contains("pkgbase = mathstruct-instruments-bin\n"));
        assert!(srcinfo.contains("\tpkgver = 20261216.2\n"));
        assert!(srcinfo.contains("\tlicense = Bitstream-Vera\n"));
        assert!(srcinfo.contains("\tarch = x86_64\n\tarch = aarch64\n"));
        assert!(srcinfo.contains(&format!(
            "\tsource_x86_64 = https://github.com/MathStruct/Instruments/releases/download/20261216.2/Instruments-20261216.2-linux-x86_64.tar.gz\n\
             \tsha256sums_x86_64 = {SHA_X86}\n"
        )));
        assert!(srcinfo.contains(&format!(
            "\tsource_aarch64 = https://github.com/MathStruct/Instruments/releases/download/20261216.2/Instruments-20261216.2-linux-aarch64.tar.gz\n\
             \tsha256sums_aarch64 = {SHA_ARM}\n"
        )));
        assert!(srcinfo.ends_with("\npkgname = mathstruct-instruments-bin\n"));

        // When makepkg is installed (e.g. Arch Linux), verify exact parity with `makepkg --printsrcinfo`.
        if Command::new("makepkg").arg("--version").output().is_ok() {
            let tmp = tempfile::tempdir().unwrap();
            fs::write(tmp.path().join("PKGBUILD"), &pkgbuild).unwrap();
            let out = Command::new("makepkg")
                .current_dir(tmp.path())
                .arg("--printsrcinfo")
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "makepkg --printsrcinfo failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let actual: String = String::from_utf8(out.stdout)
                .unwrap()
                .lines()
                .filter(|line| !line.starts_with('#'))
                .collect::<Vec<_>>()
                .join("\n")
                + "\n";
            assert_eq!(srcinfo, actual);
        }
    }

    #[test]
    fn generate_aur_writes_pkgbuild_and_srcinfo_from_sha256sums() {
        let dir = tempfile::tempdir().unwrap();
        let sums = dir.path().join("SHA256SUMS");
        let out = dir.path().join("aur");
        fs::write(
            &sums,
            format!(
                "{SHA_X86}  Instruments-20261216.2-linux-x86_64.tar.gz\n\
                 {SHA_ARM}  Instruments-20261216.2-linux-aarch64.tar.gz\n"
            ),
        )
        .unwrap();

        let args = vec![
            "--sha256sums".into(),
            sums.to_string_lossy().into_owned(),
            "--version".into(),
            "20261216.2".into(),
            "--out".into(),
            out.to_string_lossy().into_owned(),
        ];
        let written = generate_aur(&args).unwrap();
        assert_eq!(written, out);
        assert!(out.join("PKGBUILD").is_file());
        assert!(out.join(".SRCINFO").is_file());
    }
}
