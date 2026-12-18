// Ortak: Windows kaynak dosyasını (simge + sürüm bilgisi) OUT_DIR içinde üretip derler.
// build.rs dosyalarından `include!` ile kullanılır.
fn embed_windows_resource(icon: &std::path::Path, version: &str, description: &str, internal: &str, original: &str) {
    let parts: Vec<u32> = version.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    let (a, b, c) = (parts.first().copied().unwrap_or(0), parts.get(1).copied().unwrap_or(0), parts.get(2).copied().unwrap_or(0));
    let icon = std::fs::canonicalize(icon).expect("simge dosyası bulunamadı");
    let icon = icon.display().to_string().trim_start_matches(r"\\?\").replace('\\', "\\\\");
    let rc = format!(
        r#"#pragma code_page(65001)
1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {a},{b},{c},0
PRODUCTVERSION {a},{b},{c},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "041F04B0"
    BEGIN
      VALUE "CompanyName", "Gezgin Fare"
      VALUE "FileDescription", "{description}"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "{internal}"
      VALUE "OriginalFilename", "{original}"
      VALUE "ProductName", "Gezgin Fare"
      VALUE "ProductVersion", "{version}"
      VALUE "LegalCopyright", "Gezgin Fare"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x041F, 1200
  END
END
"#
    );
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join(format!("{internal}.rc"));
    std::fs::write(&out, rc).unwrap();
    embed_resource::compile(&out, embed_resource::NONE).manifest_optional().unwrap();
}
