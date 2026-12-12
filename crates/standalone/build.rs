//! Gives `instruments-standalone.exe` the 𝄞 icon (`release/icon/Instruments.ico`, made by
//! `release/icon/build.sh`). Other platforms have no icon in an executable.

fn main() {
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
