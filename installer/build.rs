// Kurulum programına simge/sürüm bilgisi gömer ve içine konacak uygulamanın
// (payload/rustfare.zip) hazır olduğunu denetler.
include!("../assets/resource.rs");

fn main() {
    println!("cargo:rerun-if-changed=payload/rustfare.zip");
    println!("cargo:rerun-if-changed=../assets/rustfare.ico");
    println!("cargo:rerun-if-env-changed=RUSTFARE_VERSION");
    if !std::path::Path::new("payload/rustfare.zip").exists() {
        panic!("payload/rustfare.zip yok. Kurulum programını build_setup.ps1 ile derleyin.");
    }
    let v = std::env::var("RUSTFARE_VERSION").unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_string());
    println!("cargo:rustc-env=RUSTFARE_VERSION={v}");
    embed_windows_resource(std::path::Path::new("../assets/rustfare.ico"), &v, "Gezgin Fare Kurulumu", "rustfare-setup", "GezginFare-Setup.exe");
}
