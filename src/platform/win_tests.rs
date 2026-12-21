//! Windows kabuk entegrasyonu testleri.
//!
//! GÜVENLİK: Yalnızca `testfiles/_rf_wtest_*` altındaki, özgün test dosyalarının
//! kopyalarıyla çalışır. Pano ve Geri Dönüşüm Kutusu testleri sistem durumunu
//! etkilediği için `#[ignore]` ile işaretlidir: `cargo test -- --ignored` ile çalışır.

use std::fs;
use std::path::PathBuf;

use crate::engine::{fsops, jobs};
use crate::platform::win;

fn testfiles() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testfiles")
}

struct Sandbox(PathBuf);

impl Sandbox {
    fn new(name: &str) -> Self {
        let root = testfiles().join(format!("_rf_wtest_{name}"));
        assert!(fsops::is_inside(&root, &testfiles()));
        let _ = fsops::remove_any(&root);
        fs::create_dir_all(&root).unwrap();
        for n in ["test_1.txt", "test_2.pptx", "test_4.png"] {
            crate::engine::fsops::tests::copy_or_empty(n, &root.join(n));
        }
        fs::create_dir_all(root.join("test_3")).unwrap();
        Sandbox(root)
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        if fsops::is_inside(&self.0, &testfiles()) {
            let _ = fsops::remove_any(&self.0);
        }
    }
}

#[test]
fn type_names_and_icons() {
    win::com_init_sta();
    let sb = Sandbox::new("icons");
    assert!(!win::type_name("txt", false).is_empty());
    assert!(!win::type_name("", true).is_empty());
    let (w, h, px) = win::ext_icon("txt", false, true).expect("uzantı simgesi");
    assert!(w > 0 && h > 0 && px.len() == w * h * 4);
    let (w, h, _) = win::shell_image(&sb.0.join("test_4.png"), 96, false).expect("küçük resim");
    assert!(w > 0 && h > 0);
    let (w, _, _) = win::shell_image(&sb.0.join("test_3"), 32, true).expect("klasör simgesi");
    assert!(w > 0);
}

#[test]
fn shortcut_and_attributes() {
    win::com_init_sta();
    let sb = Sandbox::new("lnk");
    let lnk = sb.0.join("test_4 - Kısayol.lnk");
    win::create_shortcut(&sb.0.join("test_4.png"), &lnk).unwrap();
    assert!(lnk.exists());
    // "Dosya konumunu aç" için kısayol hedefi çözülebilmeli
    assert!(fsops::same_path(&win::resolve_shortcut(&lnk).unwrap(), &sb.0.join("test_4.png")));
    // Son kullanılanlar süzgeci: gerçek dosya evet; silinmiş dosya, protokol ve göreli yol hayır
    assert!(win::recent_target_ok(&sb.0.join("test_4.png")));
    assert!(!win::recent_target_ok(&sb.0.join("olmayan_dosya.txt")));
    assert!(!win::recent_target_ok(std::path::Path::new("ms-photos:viewer")));
    assert!(!win::recent_target_ok(std::path::Path::new("ms-photosspareprocess-viewer (6)")));
    assert!(win::recent_target_ok(std::path::Path::new(r"\\sunucu\paylasim\dosya.txt")));
    let f = sb.0.join("test_1.txt");
    win::set_attributes(&f, fsops::ATTR_HIDDEN | fsops::ATTR_READONLY).unwrap();
    let e = fsops::entry_from_path(&f).unwrap();
    assert!(e.hidden() && e.readonly());
    win::set_attributes(&f, 0).unwrap();
    let e = fsops::entry_from_path(&f).unwrap();
    assert!(!e.hidden() && !e.readonly());
}

#[test]
fn drives_listed() {
    let d = win::drives();
    assert!(!d.is_empty());
}

#[test]
#[ignore = "sistem panosunu değiştirir"]
fn clipboard_roundtrip() {
    let sb = Sandbox::new("clip");
    let files = vec![sb.0.join("test_1.txt"), sb.0.join("test_3")];
    win::clipboard_set_files(&files, true).unwrap();
    let (got, cut) = win::clipboard_get_files().unwrap();
    assert_eq!(got, files);
    assert!(cut);
    win::clipboard_set_files(&files[..1], false).unwrap();
    let (got, cut) = win::clipboard_get_files().unwrap();
    assert_eq!(got.len(), 1);
    assert!(!cut);
    win::clipboard_clear();
    assert!(!win::clipboard_has_files());
}

#[test]
#[ignore = "Geri Dönüşüm Kutusu'nu kullanır (yalnızca test kopyası)"]
fn recycle_and_restore() {
    let sb = Sandbox::new("trash");
    let f = sb.0.join("test_2.pptx");
    let out = jobs::do_trash(vec![f.clone()])(&fsops::Progress::default());
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    assert!(!f.exists());
    let (restored, errs) = jobs::restore_paths(&[f.clone()]);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(restored.len(), 1);
    assert!(f.exists());
}

#[test]
fn namespace_nav_items() {
    // Salt okunur: gezinti bölmesi ad alanı öğelerini okur (OneDrive, Ağ, Linux...).
    let items = win::nav_namespace_items();
    for n in &items {
        println!("NAV {:?} | {} | fs={}", n.kind, n.title, n.fs.is_some());
    }
    assert!(items.iter().any(|n| n.kind == win::NavKind::Network), "Ağ öğesi bulunamadı");
    // Sanal klasör listeleme: Ağ ve (varsa) Linux kökleri yalnızca sayılır.
    for n in items.iter().filter(|n| matches!(n.kind, win::NavKind::Linux | win::NavKind::Network)) {
        let r = win::shell_children(&n.parse);
        match r {
            Ok(v) => println!("CHILDREN {:?}: {} öğe, dosya sistemi yolu olan: {}", n.kind, v.len(), v.iter().filter(|c| c.fs.is_some()).count()),
            Err(e) => println!("CHILDREN {:?}: hata {e}", n.kind),
        }
    }
}

#[test]
fn default_file_manager_registry_roundtrip() {
    // GÜVENLİK: Gerçek "Software\Classes" yerine ayrı bir test anahtarı kullanılır.
    let base = "Software\\RustFare_Test\\Classes";
    let exe = PathBuf::from("C:\\Test\\rustfare.exe");
    // Önceden başka bir dosya yöneticisi kayıtlı: kapatınca onun değeri birebir geri gelmeli.
    win::reg_set_for_test(base, "Directory\\shell", None, "otherfm");
    win::set_default_file_manager(base, &exe).unwrap();
    assert_eq!(win::default_file_manager_exe(base), Some(exe.clone()));
    win::set_default_file_manager(base, &exe).unwrap(); // ikinci kez: yedek bozulmamalı
    win::unset_default_file_manager(base);
    assert_eq!(win::default_file_manager_exe(base), None);
    assert_eq!(win::reg_get_for_test(base, "Directory\\shell", None).as_deref(), Some("otherfm"));
    assert_eq!(win::reg_get_for_test(base, "Drive\\shell", None), None, "önceden yoktu, yok kalmalı");
    assert_eq!(win::reg_get_for_test(base, "RustFare.DefaultFmBackup", Some("Directory")), None, "yedek temizlenir");
    win::reg_delete_tree("Software", "RustFare_Test");
    // Gerçek ayar bu testten etkilenmemeli (okuma yalnızca).
    let _ = win::default_file_manager_exe(win::DEFAULT_FM_BASE);
}

#[test]
fn gallery_scans_and_sorts() {
    let sb = Sandbox::new("gallery");
    fs::create_dir_all(sb.0.join("2025/tatil")).unwrap();
    fs::copy(sb.0.join("test_4.png"), sb.0.join("2025/tatil/foto.png")).unwrap();
    fs::write(sb.0.join("2025/video.mp4"), b"").unwrap();
    fs::write(sb.0.join("2025/not.txt"), b"x").unwrap();
    // Eski tarihli bir dosya
    let old = fs::File::options().write(true).open(sb.0.join("2025/tatil/foto.png")).unwrap();
    old.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000)).unwrap();
    drop(old);
    let ctx = eframe::egui::Context::default();
    let mut g = crate::gui::gallery::Gallery::start(vec![sb.0.clone()], &ctx);
    while g.scanning.load(std::sync::atomic::Ordering::Relaxed) {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(g.poll());
    let names: Vec<&str> = g.items.iter().map(|i| i.name.as_str()).collect();
    // test_4.png + video.mp4 (yeni) ... foto.png (2020, en eski) en sonda; .txt hariç
    assert_eq!(names.len(), 3, "{names:?}");
    assert_eq!(*names.last().unwrap(), "foto.png");
    assert!(!names.contains(&"not.txt"));
    let png = g.items.iter().find(|i| i.name == "test_4.png").unwrap();
    assert!(png.dims.is_some_and(|(w, h)| w > 0 && h > 0));
    assert_eq!(g.entries(Some(&sb.0.join("2025"))).len(), 2);
}

#[test]
#[ignore = "kullanıcının OneDrive klasöründe salt okunur durum sayımı (ad yazdırmaz)"]
fn onedrive_state_histogram() {
    com_init();
    let Some(root) = win::nav_namespace_items().into_iter().find(|n| n.kind == win::NavKind::OneDrive).and_then(|n| n.fs) else {
        println!("OneDrive yok");
        return;
    };
    let mut hist: std::collections::BTreeMap<(Option<u32>, String, bool), usize> = Default::default();
    for e in fs::read_dir(&root).unwrap().flatten().take(200) {
        use std::os::windows::fs::MetadataExt;
        let Ok(md) = e.metadata() else { continue };
        let a = md.file_attributes();
        let flags = format!(
            "{}{}{}{}",
            if a & win::ATTR_PINNED != 0 { "P" } else { "-" },
            if a & win::ATTR_UNPINNED != 0 { "U" } else { "-" },
            if a & win::ATTR_RECALL_ON_DATA_ACCESS != 0 { "D" } else { "-" },
            if a & win::ATTR_RECALL_ON_OPEN != 0 { "O" } else { "-" },
        );
        *hist.entry((win::storage_provider_state(&e.path()), flags, md.is_dir())).or_default() += 1;
    }
    for ((st, flags, dir), n) in hist {
        println!("STATE {st:?} attrs={flags} klasör={dir} -> {n} öğe");
    }
}

fn com_init() {
    win::com_init_sta();
}

#[test]
fn icon_fallback_chain_works() {
    // Yedek zincir (Windows 10'da birincil yöntem başarısız olursa kullanılır) tek başına da simge üretmeli.
    win::com_init_sta();
    let dirs = [testfiles(), win::user_folders().first().map(|(_, p)| p.clone()).unwrap()];
    for d in dirs {
        let r = win::shell_image_fallback(&d, 32, true);
        assert!(r.is_some_and(|(w, h, px)| w > 0 && h > 0 && px.len() == w * h * 4), "{}", d.display());
    }
    let home = PathBuf::from("::{679F85CB-0220-4080-B29B-5540CC05AAB6}"); // Windows 10 Hızlı erişim
    println!("hızlı erişim yedek: {}", win::shell_image_fallback(&home, 32, true).is_some());
}

#[test]
fn search_shortcut_carries_args_icon_and_own_app_id() {
    win::com_init_sta();
    let sb = Sandbox::new("ara");
    let lnk = sb.0.join("Gezgin Ara.lnk");
    let exe = std::env::current_exe().unwrap();
    win::create_shortcut_ex(&exe, &lnk, "--search", None, Some(win::SEARCH_APP_ID), "Gezgin Fare ile ara").unwrap();
    let (args, id) = win::shortcut_args_and_app_id(&lnk).expect("kısayol okunamadı");
    assert_eq!(args, "--search");
    assert_eq!(id.as_deref(), Some(win::SEARCH_APP_ID), "ayrı görev çubuğu düğmesi için kendi kimliği olmalı");
    assert!(fsops::same_path(&win::resolve_shortcut(&lnk).unwrap(), &exe));
}
