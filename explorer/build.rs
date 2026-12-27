fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            // Rust generates the export list. COM resolves the two entry points
            // dynamically, and we never ship the import library LNK4104 refers to.
            println!("cargo:rustc-cdylib-link-arg=/IGNORE:4104");
        }
        winresource::WindowsResource::new()
            .set("ProductName", "UltraZip")
            .set("FileDescription", "UltraZip File Explorer commands")
            .set_version_info(winresource::VersionInfo::FILETYPE, 2)
            .compile()
            .expect("compile Explorer resources");
    }
}
