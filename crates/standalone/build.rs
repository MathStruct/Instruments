//! Gives `instruments-standalone.exe` the 𝄞 icon (`release/icon/Instruments.ico`, made by
//! `release/icon/build.sh`). Other platforms have no icon in an executable.

fn main() {
    web_assets();
    const ICON: &str = "../../release/icon/Instruments.ico";
    println!("cargo:rerun-if-changed={ICON}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon(ICON);
        resource
            .compile()
            .expect("compile the Windows resource with the icon");
    }
}

fn web_assets() {
    use std::{env, fs, io::Write, path::PathBuf};
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let font = "../gui/assets/fonts/InstrumentsKaiSC-Subset.ttf";
    println!("cargo:rerun-if-changed={font}");
    let bytes = fs::read(font).unwrap();
    let hash = bytes.iter().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    }) & 0xffffffffffff;
    let mut gzip = flate2::write::GzEncoder::new(
        fs::File::create(out.join("cjk.ttf.gz")).unwrap(),
        flate2::Compression::best(),
    );
    gzip.write_all(&bytes).unwrap();
    gzip.finish().unwrap();
    let mut code = format!(
        "const FONT:&str=\"/assets/InstrumentsKaiSC-Subset.{hash:012x}.ttf\";\nconst BUNDLE:&[(&str,&[u8])]=&["
    );
    println!("cargo:rerun-if-env-changed=INSTRUMENTS_WEB_DIR");
    if let Some(dir) = env::var_os("INSTRUMENTS_WEB_DIR") {
        let dir = PathBuf::from(dir);
        let dir = if dir.is_absolute() {
            dir
        } else {
            PathBuf::from("../..").join(dir)
        };
        let manifest = dir.join("manifest.json");
        println!("cargo:rerun-if-changed={}", manifest.display());
        if manifest.exists() {
            let root = dir.canonicalize().unwrap();
            let files: Vec<String> = serde_json::from_slice(&fs::read(manifest).unwrap()).unwrap();
            for file in files {
                assert!(
                    file == "index.html"
                        || file
                            .strip_prefix("assets/")
                            .is_some_and(|s| !s.contains(['/', '\\']) && !s.starts_with('.'))
                );
                let path = root.join(format!("{file}.gz")).canonicalize().unwrap();
                assert!(path.starts_with(&root));
                println!("cargo:rerun-if-changed={}", path.display());
                code.push_str(&format!("({file:?},include_bytes!({path:?})),"));
            }
        }
    }
    code.push_str("];");
    fs::write(out.join("web_assets.rs"), code).unwrap();
}
