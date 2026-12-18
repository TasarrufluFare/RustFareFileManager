// Exe'ye simge ve sürüm bilgisi gömer (Windows kaynak dosyası).
include!("assets/resource.rs");

fn main() {
    println!("cargo:rerun-if-changed=assets/rustfare.ico");
    println!("cargo:rerun-if-changed=assets/resource.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    embed_windows_resource(
        std::path::Path::new("assets/rustfare.ico"),
        env!("CARGO_PKG_VERSION"),
        "Gezgin Fare",
        "rustfare",
        "rustfare.exe",
    );
}
