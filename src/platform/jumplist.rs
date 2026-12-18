//! Görev çubuğu atlama listesi (görev çubuğundaki RustFare simgesine sağ tıklayınca):
//! Dosya Gezgini'ndeki gibi "Sabitlenmiş" ve "Sık kullanılanlar" klasörleri ile
//! "Yeni pencere" görevi.
//!
//! Öğeler RustFare'i klasör yoluyla açan kısayollardır; uygulama zaten açıksa tek
//! örnek iletimi sayesinde klasör mevcut pencerede açılır.

use std::path::{Path, PathBuf};

use windows::core::{Interface, PCWSTR};
use windows::Win32::Storage::EnhancedStorage::PKEY_Title;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VT_LPWSTR;
use windows::Win32::UI::Shell::Common::{IObjectArray, IObjectCollection};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::*;

use crate::platform::win::wide;

/// Atlama listesi uygulama kimliği. Normalde Windows'un exe yolundan türettiği varsayılan
/// kullanılır (görev çubuğuna sabitlenen simgeyle eşleşir). Testlerde
/// `RUSTFARE_JUMPLIST_APPID` ile ayrı bir kimlik verilir ve test sonunda silinir.
pub fn test_app_id() -> Option<String> {
    std::env::var("RUSTFARE_JUMPLIST_APPID").ok().filter(|s| !s.is_empty())
}

fn err(e: windows::core::Error) -> String {
    e.message().to_string()
}

/// Bir klasör için başlık: sürücü kökünde "C:\", diğerlerinde klasör adı.
pub fn title_of(p: &Path) -> String {
    match p.file_name() {
        Some(n) => n.to_string_lossy().to_string(),
        None => p.display().to_string(),
    }
}

fn quote(p: &Path) -> String {
    // Sondaki ters eğik çizgi kapanış tırnağını kaçırmasın (C:\ → "C:\\").
    let s = p.display().to_string();
    if s.ends_with('\\') { format!("\"{s}\\\"") } else { format!("\"{s}\"") }
}

fn unquote(args: &str) -> PathBuf {
    let s = args.trim().trim_matches('"');
    let s = if s.ends_with("\\\\") { &s[..s.len() - 1] } else { s };
    PathBuf::from(s)
}

unsafe fn make_link(exe: &Path, args: &str, title: &str, tip: &str, icon: (&str, i32)) -> Result<IShellLinkW, String> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(err)?;
        let we = wide(exe.as_os_str());
        link.SetPath(PCWSTR(we.as_ptr())).map_err(err)?;
        let wa = wide(args);
        link.SetArguments(PCWSTR(wa.as_ptr())).map_err(err)?;
        let wt = wide(tip);
        let _ = link.SetDescription(PCWSTR(wt.as_ptr()));
        let wi = wide(icon.0);
        let _ = link.SetIconLocation(PCWSTR(wi.as_ptr()), icon.1);
        // Atlama listesinde görünen ad PKEY_Title özelliğinden gelir.
        let ps: IPropertyStore = link.cast().map_err(err)?;
        // InitPropVariantFromString karşılığı: dizeyi CoTaskMem ile kopyala, sonra PropVariantClear.
        let wtitle = wide(title);
        let dup = SHStrDupW(PCWSTR(wtitle.as_ptr())).map_err(err)?;
        let mut pv = PROPVARIANT::default();
        {
            let inner = &mut *pv.Anonymous.Anonymous;
            inner.vt = VT_LPWSTR;
            inner.Anonymous.pwszVal = dup;
        }
        let r = ps.SetValue(&PKEY_Title, &pv);
        let _ = windows::Win32::System::Com::StructuredStorage::PropVariantClear(&mut pv);
        r.map_err(err)?;
        ps.Commit().map_err(err)?;
        Ok(link)
    }
}

fn folder_icon(p: &Path) -> (&'static str, i32) {
    if p.parent().is_none() {
        ("%SystemRoot%\\System32\\imageres.dll", 27) // sürücü
    } else {
        ("%SystemRoot%\\System32\\imageres.dll", 3) // klasör
    }
}

/// Sonuç: kullanıcının atlama listesinden kaldırdığı klasörler.
pub struct Outcome {
    pub removed: Vec<PathBuf>,
    pub categories_ok: bool,
}

/// Atlama listesini yeniden yazar. `pinned` ve `frequent` klasör yollarıdır.
/// `enabled` false ise klasör kategorileri olmadan yalnızca görevler yazılır.
pub fn update(pinned: &[PathBuf], frequent: &[PathBuf], enabled: bool) -> Result<Outcome, String> {
    update_for(test_app_id().as_deref(), pinned, frequent, enabled)
}

fn update_for(app_id: Option<&str>, pinned: &[PathBuf], frequent: &[PathBuf], enabled: bool) -> Result<Outcome, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    unsafe {
        let list: ICustomDestinationList = CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER).map_err(err)?;
        let appid = app_id.map(wide);
        if let Some(id) = &appid {
            list.SetAppID(PCWSTR(id.as_ptr())).map_err(err)?;
        }
        let mut slots = 0u32;
        let removed: IObjectArray = list.BeginList(&mut slots).map_err(err)?;
        // Kullanıcının listeden kaldırdıkları yeniden eklenemez (eklenirse kategori reddedilir).
        let mut removed_paths = Vec::new();
        for i in 0..removed.GetCount().unwrap_or(0) {
            if let Ok(link) = removed.GetAt::<IShellLinkW>(i) {
                let mut buf = [0u16; 2048];
                if link.GetArguments(&mut buf).is_ok() {
                    let s = crate::platform::win::from_wide(&buf);
                    if !s.starts_with("--") {
                        removed_paths.push(unquote(&s));
                    }
                }
            }
        }
        let is_removed = |p: &Path| removed_paths.iter().any(|r| crate::engine::fsops::same_path(r, p));
        let mut categories_ok = true;
        if enabled {
            let cap = (slots as usize).max(10);
            for (name, items, max) in [("Sabitlenmiş", pinned, 20usize), ("Sık kullanılanlar", frequent, cap)] {
                let coll: IObjectCollection = CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER).map_err(err)?;
                let mut n = 0;
                for p in items.iter().filter(|p| !is_removed(p)).take(max) {
                    if let Ok(link) = make_link(&exe, &quote(p), &title_of(p), &p.display().to_string(), folder_icon(p)) {
                        if coll.AddObject(&link).is_ok() {
                            n += 1;
                        }
                    }
                }
                if n > 0 {
                    let arr: IObjectArray = coll.cast().map_err(err)?;
                    let wn = wide(name);
                    // Windows'ta "Atlama listelerinde son açılan öğeleri göster" kapalıysa
                    // özel kategoriler reddedilir; görevler yine de yazılır.
                    if list.AppendCategory(PCWSTR(wn.as_ptr()), &arr).is_err() {
                        categories_ok = false;
                    }
                }
            }
        }
        let tasks: IObjectCollection = CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER).map_err(err)?;
        if let Ok(link) = make_link(&exe, "--new-window", "Yeni pencere", "Yeni bir Gezgin Fare penceresi açar", (&exe.display().to_string(), 0)) {
            let _ = tasks.AddObject(&link);
        }
        let arr: IObjectArray = tasks.cast().map_err(err)?;
        let _ = list.AddUserTasks(&arr);
        list.CommitList().map_err(err)?;
        Ok(Outcome { removed: removed_paths, categories_ok })
    }
}

/// Verilen kimliğin atlama listesini siler.
#[cfg(test)]
fn delete_list(id: &str) {
    unsafe {
        if let Ok(list) = CoCreateInstance::<_, ICustomDestinationList>(&DestinationList, None, CLSCTX_INPROC_SERVER) {
            let w = wide(id);
            let _ = list.DeleteList(PCWSTR(w.as_ptr()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frequent_folders_ranked() {
        use crate::gui::app::{frequent_folders, FolderVisit};
        let now = 1_000_000_000i64;
        let mut m = std::collections::HashMap::new();
        let mut add = |p: &str, count, days_ago: i64| {
            m.insert(p.to_lowercase(), FolderVisit { path: PathBuf::from(p), count, last: now - days_ago * 86_400 });
        };
        add(r"C:\Proje", 20, 0);
        add(r"C:\Eski", 30, 120); // çok eski: sönümlenir
        add(r"C:\Bir kez", 1, 0); // tek ziyaret listelenmez
        add(r"C:\Sabit", 50, 0); // sabitlenmiş: hariç
        add(r"C:\Orta", 5, 1);
        let v = frequent_folders(&m, &[PathBuf::from(r"C:\Sabit")], 10, now);
        assert_eq!(v, [r"C:\Proje", r"C:\Orta", r"C:\Eski"].map(PathBuf::from));
    }

    #[test]
    fn quoting_roundtrip() {
        for p in [r"C:\", r"C:\Users\Test\Belgeler", r"\\sunucu\paylasim\Klasör"] {
            assert_eq!(unquote(&quote(Path::new(p))), PathBuf::from(p));
        }
        assert_eq!(title_of(Path::new(r"C:\a\Proje")), "Proje");
        assert_eq!(title_of(Path::new(r"C:\")), r"C:\");
    }

    /// Windows'un atlama listesi deposunda (CustomDestinations) son bir dakikada yazılmış ve
    /// işaret metnini içeren dosya var mı? Yalnızca işaret aranır, başka içerik okunmaz/yazdırılmaz.
    fn store_has(marker: &str) -> bool {
        let Some(appdata) = std::env::var_os("APPDATA") else { return false };
        let dir = PathBuf::from(appdata).join(r"Microsoft\Windows\Recent\CustomDestinations");
        let needle: Vec<u8> = marker.encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
        std::fs::read_dir(dir).into_iter().flatten().flatten().any(|e| {
            let fresh = e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|d| d.as_secs() < 120));
            fresh && std::fs::read(e.path()).is_ok_and(|b| b.windows(needle.len()).any(|w| w == needle.as_slice()))
        })
    }

    /// Ayrı bir test kimliğiyle atlama listesi yazar, Windows deposunda doğrular ve siler.
    /// Kullanıcının RustFare listesine dokunmaz; yalnızca testfiles altındaki yapay klasörleri kullanır.
    #[test]
    #[ignore = "Windows atlama listesi deposuna geçici bir test listesi yazar (sonra siler)"]
    fn jump_list_written_with_test_app_id() {
        crate::platform::win::com_init_sta();
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testfiles").join(format!("_rf_jump_{}", std::process::id()));
        let pinned = root.join("RfJumpSabitIsaret");
        let freq = root.join("RfJumpSikIsaret");
        std::fs::create_dir_all(&pinned).unwrap();
        std::fs::create_dir_all(&freq).unwrap();
        let id = "RustFare.Test.JumpList";
        let o = update_for(Some(id), std::slice::from_ref(&pinned), std::slice::from_ref(&freq), true).unwrap();
        assert!(o.removed.is_empty());
        let ok_cats = o.categories_ok;
        let wrote = store_has("RfJumpSabitIsaret") && store_has("RfJumpSikIsaret");
        let has_task = store_has("--new-window");
        delete_list(id);
        let _ = std::fs::remove_dir_all(&root);
        assert!(has_task, "görev yazılmadı");
        if ok_cats {
            assert!(wrote, "klasör kategorileri depoda bulunamadı");
        } else {
            eprintln!("Not: Windows'ta atlama listesi önerileri kapalı; kategoriler reddedildi.");
        }
        eprintln!("kategoriler yazıldı: {ok_cats}, depoda bulundu: {wrote}");
    }
}
