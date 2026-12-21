mod build_licenses;

fn main() {
    // The release builder also targets Windows from a Linux host.
    println!("cargo:rerun-if-changed=build.rs");
    build_licenses::generate();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        const ICON: &str = "assets/icon/aconsole.ico";
        println!("cargo:rerun-if-changed={ICON}");
        winresource::WindowsResource::new()
            .set_icon(ICON)
            .compile()
            .expect("embed the aconsole application icon");
    }
}
