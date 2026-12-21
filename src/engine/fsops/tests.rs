//! Dosya işlemleri testleri.
//!
//! GÜVENLİK: Tüm testler YALNIZCA `testfiles/` klasörü içinde, her test için
//! oluşturulan geçici bir alt klasörde (`testfiles/_rf_test_*`) çalışır.
//! Testler `testfiles` içindeki özgün dosyaları kopyalayarak kullanır, özgünleri
//! değiştirmez, ve iş bitince geçici klasörü siler.

use super::*;
use std::path::{Path, PathBuf};

fn testfiles() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testfiles")
}

/// testfiles içinde, test adına özel boş bir kum havuzu.
struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    fn new(name: &str) -> Self {
        let root = testfiles().join(format!("_rf_test_{name}"));
        assert!(is_inside(&root, &testfiles()), "kum havuzu testfiles dışında olamaz");
        if root.exists() {
            fs::remove_dir_all(&root).unwrap();
        }
        fs::create_dir_all(&root).unwrap();
        Sandbox { root }
    }

    /// Özgün test dosyalarını (test_1.txt, test_2.pptx, test_3/, test_4.png) kum havuzuna kopyalar.
    fn with_originals(name: &str) -> Self {
        let sb = Self::new(name);
        for n in ["test_1.txt", "test_2.pptx", "test_4.png"] {
            copy_or_empty(n, &sb.root.join(n));
        }
        fs::create_dir_all(sb.root.join("test_3")).unwrap();
        sb
    }

    fn p(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        if is_inside(&self.root, &testfiles()) {
            let _ = remove_any(&self.root);
        }
    }
}

/// Özgün dosyayı kopyalar; kullanıcı yeniden adlandırdıysa boş bir eşdeğer oluşturur.
pub(crate) fn copy_or_empty(name: &str, dst: &Path) {
    let src = testfiles().join(name);
    if src.exists() {
        fs::copy(src, dst).unwrap();
    } else if name.ends_with(".png") {
        // PNG yoksa küçük geçerli bir PNG yaz (1x1 piksel).
        const PNG: [u8; 67] = [
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1,
            8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0, 1, 0, 0, 5,
            0, 1, 0x0D, 0x0A, 0x2D, 0xB4, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        fs::write(dst, PNG).unwrap();
    } else {
        fs::write(dst, b"").unwrap();
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    v.sort();
    v
}

#[test]
fn testfiles_folder_exists() {
    assert!(testfiles().is_dir(), "testfiles klasörü bulunamadı");
}

#[test]
fn list_directory() {
    let sb = Sandbox::with_originals("list");
    let mut v = read_dir(&sb.root).unwrap();
    sort_entries(&mut v, SortKey::Name, true, &|e| e.ext.clone());
    let n: Vec<_> = v.iter().map(|e| e.name.as_str()).collect();
    // klasörler önce
    assert_eq!(n, ["test_3", "test_1.txt", "test_2.pptx", "test_4.png"]);
    let png = v.iter().find(|e| e.name == "test_4.png").unwrap();
    assert_eq!(png.size, fs::metadata(sb.p("test_4.png")).unwrap().len());
    assert_eq!(png.ext, "png");
    assert!(v.iter().find(|e| e.name == "test_3").unwrap().is_dir);
    // Azalan sıralama: klasörler sona
    sort_entries(&mut v, SortKey::Name, false, &|e| e.ext.clone());
    assert_eq!(v.last().unwrap().name, "test_3");
    // Boyuta göre
    sort_entries(&mut v, SortKey::Size, false, &|e| e.ext.clone());
    assert_eq!(v[0].name, "test_4.png");
}

#[test]
fn natural_sort() {
    let mut v = vec!["dosya10", "Dosya2", "dosya1", "a"];
    v.sort_by(|a, b| natural_cmp(a, b));
    assert_eq!(v, ["a", "dosya1", "Dosya2", "dosya10"]);
}

#[test]
fn create_new_folder_and_file_unique_names() {
    let sb = Sandbox::new("create");
    let a = create_new(&sb.root, "Yeni klasör", true).unwrap();
    let b = create_new(&sb.root, "Yeni klasör", true).unwrap();
    assert_eq!(a.file_name().unwrap(), "Yeni klasör");
    assert_eq!(b.file_name().unwrap(), "Yeni klasör (2)");
    let f1 = create_new(&sb.root, "Yeni Metin Belgesi.txt", false).unwrap();
    let f2 = create_new(&sb.root, "Yeni Metin Belgesi.txt", false).unwrap();
    assert_eq!(f2.file_name().unwrap(), "Yeni Metin Belgesi (2).txt");
    assert!(f1.is_file() && a.is_dir() && b.is_dir());
}

#[test]
fn rename_and_validation() {
    let sb = Sandbox::with_originals("rename");
    let to = rename(&sb.p("test_1.txt"), "yeni_ad.txt").unwrap();
    assert!(to.exists() && !sb.p("test_1.txt").exists());
    // Çakışma
    assert!(rename(&to, "test_2.pptx").is_err());
    // Geçersiz karakterler ve ayrılmış adlar
    assert!(rename(&to, "a<b.txt").is_err());
    assert!(rename(&to, "CON.txt").is_err());
    assert!(validate_name("").is_err());
    assert!(validate_name("normal ad.txt").is_ok());
    // Yalnızca büyük/küçük harf değişikliği izinli
    let up = rename(&to, "YENI_AD.txt").unwrap();
    assert_eq!(up.file_name().unwrap(), "YENI_AD.txt");
}

#[test]
fn batch_rename_like_explorer() {
    let sb = Sandbox::with_originals("batch");
    let paths = vec![sb.p("test_1.txt"), sb.p("test_2.pptx")];
    let (done, errs) = batch_rename(&paths, "Rapor");
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(done.len(), 2);
    assert!(sb.p("Rapor (1).txt").exists());
    assert!(sb.p("Rapor (2).pptx").exists());
}

#[test]
fn copy_into_same_folder_makes_kopya() {
    let sb = Sandbox::with_originals("copysame");
    let p = Progress::new();
    let (plan, errs) = plan_transfer(&[sb.p("test_1.txt"), sb.p("test_3")], &sb.root, TransferMode::Copy, Conflict::KeepBoth);
    assert!(errs.is_empty());
    let out = transfer(&plan, TransferMode::Copy, Conflict::KeepBoth, &p);
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    assert!(sb.p("test_1 - Kopya.txt").exists());
    assert!(sb.p("test_3 - Kopya").is_dir());
    // İkinci kez
    let (plan, _) = plan_transfer(&[sb.p("test_1.txt")], &sb.root, TransferMode::Copy, Conflict::KeepBoth);
    transfer(&plan, TransferMode::Copy, Conflict::KeepBoth, &p);
    assert!(sb.p("test_1 - Kopya (2).txt").exists());
}

#[test]
fn copy_and_move_between_folders_with_conflicts() {
    let sb = Sandbox::with_originals("transfer");
    let dest = sb.p("test_3");
    let p = Progress::new();

    // Kopyala
    let src = vec![sb.p("test_4.png"), sb.p("test_1.txt")];
    let (plan, _) = plan_transfer(&src, &dest, TransferMode::Copy, Conflict::KeepBoth);
    let out = transfer(&plan, TransferMode::Copy, Conflict::KeepBoth, &p);
    assert!(out.errors.is_empty());
    assert_eq!(fs::read(dest.join("test_4.png")).unwrap(), fs::read(sb.p("test_4.png")).unwrap());
    assert!(sb.p("test_4.png").exists(), "kopyalama kaynağı silmemeli");
    assert!(p.fraction() > 0.99);

    // Çakışma: İkisini de sakla
    let (plan, _) = plan_transfer(&[sb.p("test_4.png")], &dest, TransferMode::Copy, Conflict::KeepBoth);
    transfer(&plan, TransferMode::Copy, Conflict::KeepBoth, &Progress::new());
    assert!(dest.join("test_4 (2).png").exists());

    // Çakışma: Atla
    fs::write(sb.p("test_1.txt"), b"yeni icerik").unwrap();
    let (plan, _) = plan_transfer(&[sb.p("test_1.txt")], &dest, TransferMode::Copy, Conflict::Skip);
    assert!(plan.iter().all(|(_, d)| d.is_none()));
    assert_eq!(fs::read(dest.join("test_1.txt")).unwrap(), b"");

    // Çakışma: Değiştir
    let (plan, _) = plan_transfer(&[sb.p("test_1.txt")], &dest, TransferMode::Copy, Conflict::Replace);
    transfer(&plan, TransferMode::Copy, Conflict::Replace, &Progress::new());
    assert_eq!(fs::read(dest.join("test_1.txt")).unwrap(), b"yeni icerik");

    // Taşı
    let (plan, _) = plan_transfer(&[sb.p("test_2.pptx")], &dest, TransferMode::Move, Conflict::KeepBoth);
    let out = transfer(&plan, TransferMode::Move, Conflict::KeepBoth, &Progress::new());
    assert!(out.errors.is_empty());
    assert!(!sb.p("test_2.pptx").exists());
    assert!(dest.join("test_2.pptx").exists());
    assert_eq!(out.done[0].1, dest.join("test_2.pptx"));
}

#[test]
fn cannot_copy_folder_into_itself() {
    let sb = Sandbox::with_originals("self");
    let (plan, errs) = plan_transfer(&[sb.p("test_3")], &sb.p("test_3"), TransferMode::Move, Conflict::KeepBoth);
    assert!(plan.is_empty());
    assert_eq!(errs.len(), 1);
    fs::create_dir(sb.p("test_3/alt")).unwrap();
    let (plan, errs) = plan_transfer(&[sb.p("test_3")], &sb.p("test_3/alt"), TransferMode::Copy, Conflict::KeepBoth);
    assert!(plan.is_empty() && errs.len() == 1);
}

#[test]
fn move_merges_folders() {
    let sb = Sandbox::new("merge");
    fs::create_dir_all(sb.p("a/klasor/ic")).unwrap();
    fs::write(sb.p("a/klasor/x.txt"), "x").unwrap();
    fs::write(sb.p("a/klasor/ic/y.txt"), "y").unwrap();
    fs::create_dir_all(sb.p("b/klasor")).unwrap();
    fs::write(sb.p("b/klasor/z.txt"), "z").unwrap();
    let (plan, _) = plan_transfer(&[sb.p("a/klasor")], &sb.p("b"), TransferMode::Move, Conflict::Replace);
    let out = transfer(&plan, TransferMode::Move, Conflict::Replace, &Progress::new());
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    assert_eq!(names(&sb.p("b/klasor")), ["ic", "x.txt", "z.txt"]);
    assert!(sb.p("b/klasor/ic/y.txt").exists());
    assert!(!sb.p("a/klasor").exists());
}

#[test]
fn permanent_delete_including_readonly() {
    let sb = Sandbox::with_originals("delete");
    let f = sb.p("test_1.txt");
    let mut perm = fs::metadata(&f).unwrap().permissions();
    perm.set_readonly(true);
    fs::set_permissions(&f, perm).unwrap();
    fs::write(sb.p("test_3/ic.txt"), "x").unwrap();
    let errs = delete_permanently(&[f.clone(), sb.p("test_3")], &Progress::new());
    assert!(errs.is_empty(), "{errs:?}");
    assert!(!f.exists() && !sb.p("test_3").exists());
}

#[test]
fn zip_roundtrip() {
    let sb = Sandbox::with_originals("zip");
    fs::write(sb.p("test_3/ic.txt"), "merhaba").unwrap();
    let zip = sb.p("arsiv.zip");
    compress_zip(&[sb.p("test_4.png"), sb.p("test_3")], &zip, &Progress::new()).unwrap();
    assert!(zip.exists());
    let out = sb.p("cikti");
    extract_zip(&zip, &out, &Progress::new()).unwrap();
    assert_eq!(fs::read(out.join("test_4.png")).unwrap(), fs::read(sb.p("test_4.png")).unwrap());
    assert_eq!(fs::read_to_string(out.join("test_3/ic.txt")).unwrap(), "merhaba");
}

#[test]
fn search_finds_matches() {
    let sb = Sandbox::with_originals("search");
    fs::write(sb.p("test_3/derin_test.txt"), "").unwrap();
    let h = spawn_search(sb.root.clone(), "test_*.txt".into(), || {});
    while !h.done.load(AO::Relaxed) {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let mut r: Vec<String> = h.results.lock().unwrap().iter().map(|e| e.name.clone()).collect();
    r.sort();
    assert_eq!(r, ["test_1.txt"]);
    let h = spawn_search(sb.root.clone(), "test".into(), || {});
    while !h.done.load(AO::Relaxed) {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(h.results.lock().unwrap().len(), 5);
    assert!(query_matches("rapor 2024", "Yıllık Rapor 2024.docx"));
    assert!(!query_matches("rapor 2025", "Yıllık Rapor 2024.docx"));
    assert!(wildcard_match("*.png", "test_4.PNG"));
    assert!(wildcard_match("t?st_?.*", "test_4.png"));
}

#[test]
fn tree_stats_counts() {
    let sb = Sandbox::with_originals("stats");
    fs::write(sb.p("test_3/a.txt"), "12345").unwrap();
    let (bytes, files, dirs) = tree_stats(&sb.root, None);
    let png = fs::metadata(sb.p("test_4.png")).unwrap().len();
    assert_eq!(files, 4);
    assert_eq!(dirs, 1);
    assert_eq!(bytes, png + 5);
}

#[test]
fn formatting() {
    assert_eq!(format_kb(0), "0 KB");
    assert_eq!(format_kb(299_132), "293 KB");
    assert_eq!(format_kb(5_000_000), "4.883 KB");
    assert_eq!(format_size(512), "512 bayt");
    assert_eq!(format_size(299_132), "292 KB");
    assert_eq!(format_size(1_288_490_189), "1,20 GB");
    assert_eq!(group_thousands(1234567), "1.234.567");
}

#[test]
fn text_preview() {
    let sb = Sandbox::with_originals("preview");
    fs::write(sb.p("test_1.txt"), "Merhaba dünya").unwrap();
    assert_eq!(read_text_preview(&sb.p("test_1.txt"), 1024).unwrap(), "Merhaba dünya");
    assert!(read_text_preview(&sb.p("test_4.png"), 1024).is_none());
}

#[test]
fn path_helpers() {
    assert!(is_inside(Path::new("C:\\a\\b"), Path::new("C:\\A")));
    assert!(!is_inside(Path::new("C:\\ab"), Path::new("C:\\a")));
    assert!(same_path(Path::new("C:\\A\\"), Path::new("c:\\a")));
}

#[test]
fn date_groups_like_explorer() {
    use chrono::{Duration, NaiveDate, TimeZone};
    let today = NaiveDate::from_ymd_opt(2026, 12, 16).unwrap(); // Çarşamba
    let t = |d: NaiveDate| Some(SystemTime::from(chrono::Local.from_local_datetime(&d.and_hms_opt(12, 0, 0).unwrap()).unwrap()));
    let cat = |days: i64| date_category(t(today - Duration::days(days)), today);
    assert_eq!(cat(0).1, "Bugün");
    assert_eq!(cat(1).1, "Dün");
    assert_eq!(cat(2).1, "Bu hafta başlarında"); // Pazartesi
    assert_eq!(cat(3).1, "Geçen hafta"); // Pazar
    assert_eq!(cat(9).1, "Geçen hafta");
    assert_eq!(cat(10).1, "Bu ay başlarında");
    assert_eq!(cat(20).1, "Geçen ay");
    assert_eq!(cat(60).1, "Bu yıl başlarında");
    assert_eq!(cat(400).1, "Çok uzun zaman önce");
    assert_eq!(date_category(None, today).1, "Belirtilmemiş");
    // Ocak'ta "geçen ay" Aralık'tır
    let jan = NaiveDate::from_ymd_opt(2027, 1, 20).unwrap();
    assert_eq!(date_category(t(NaiveDate::from_ymd_opt(2026, 12, 25).unwrap()), jan).1, "Geçen ay");
}

#[test]
fn copy_jobs_put_big_first_and_spread_small_over_folders() {
    let j = |dst: &str, size: u64| CopyJob { src: PathBuf::new(), dst: PathBuf::from(dst), size, top: 0 };
    let jobs = vec![j(r"a\1", 1), j(r"a\2", 1), j(r"a\3", 1), j(r"b\1", 1), j(r"big\x", 9 << 20), j(r"big\y", 20 << 20)];
    let order: Vec<String> = order_jobs(jobs).iter().map(|j| j.dst.to_string_lossy().into_owned()).collect();
    assert_eq!(order, [r"big\y", r"big\x", r"a\1", r"b\1", r"a\2", r"a\3"]);
}

#[test]
fn parallel_copy_of_a_tree_keeps_every_file_and_the_skip_rule() {
    let sb = Sandbox::new("paralel");
    for d in 0..6 {
        for f in 0..40 {
            let p = sb.p(&format!("kaynak/k{d}/f{f}.txt"));
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, format!("{d}-{f}")).unwrap();
        }
    }
    fs::create_dir_all(sb.p("hedef/kaynak/k0")).unwrap();
    fs::write(sb.p("hedef/kaynak/k0/f0.txt"), "eski").unwrap();
    let (plan, _) = plan_transfer(&[sb.p("kaynak")], &sb.p("hedef"), TransferMode::Copy, Conflict::Skip);
    let p = Progress::new();
    let out = transfer(&plan, TransferMode::Copy, Conflict::Skip, &p);
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    assert_eq!(tree_stats(&sb.p("hedef/kaynak"), None).1, 240);
    assert_eq!(fs::read_to_string(sb.p("hedef/kaynak/k5/f39.txt")).unwrap(), "5-39");
    assert_eq!(fs::read_to_string(sb.p("hedef/kaynak/k0/f0.txt")).unwrap(), "eski", "Atla: var olan dosyaya dokunulmaz");
    assert_eq!(p.fraction(), 1.0);
}

#[test]
fn archives_are_known_and_extract_with_windows_tar() {
    assert!(is_archive("a.7z") && is_archive("a.rar") && is_archive("a.tar.gz") && is_archive("a.zip"));
    assert!(!is_archive("a.txt") && !is_archive("a.svgz"));
    assert_eq!(archive_stem("Yedek.tar.gz"), "Yedek");
    assert_eq!(archive_stem("Yedek.7z"), "Yedek");
    let sb = Sandbox::new("arsiv");
    let src = sb.p("kaynak");
    fs::create_dir_all(src.join("alt")).unwrap();
    fs::write(src.join("a.txt"), "merhaba").unwrap();
    fs::write(src.join("alt").join("b.txt"), "iki").unwrap();
    let tar = PathBuf::from(std::env::var("SystemRoot").unwrap()).join("System32").join("tar.exe");
    for (name, args) in [("d.7z", vec!["--format", "7zip", "-cf"]), ("d.tar.gz", vec!["-czf"])] {
        let st = std::process::Command::new(&tar).args(&args).arg(sb.p(name)).args(["a.txt", "alt"]).current_dir(&src).status().unwrap();
        assert!(st.success(), "{name} oluşturulamadı");
        let dest = sb.p(&format!("cikti_{name}"));
        extract_with_tar(&sb.p(name), &dest).unwrap();
        assert_eq!(fs::read_to_string(dest.join("alt").join("b.txt")).unwrap(), "iki", "{name}");
    }
    assert!(extract_with_tar(&sb.p("yok.7z"), &sb.p("bos")).is_err());
}

#[test]
fn compare_lists_finds_missing_and_changed_items() {
    let sb = Sandbox::new("karsilastir");
    let (a, b) = (sb.p("a"), sb.p("b"));
    for d in [&a, &b] {
        fs::create_dir_all(d.join("ortak_klasor")).unwrap();
        fs::write(d.join("ayni.txt"), "x").unwrap();
    }
    fs::write(a.join("yalniz_a.txt"), "x").unwrap();
    fs::write(a.join("farkli.txt"), "kisa").unwrap();
    fs::write(b.join("FARKLI.txt"), "daha uzun").unwrap();
    // aynı içerik ve zaman: "ayni.txt" iki tarafta aynı zamanı alsın
    let t = fs::metadata(a.join("ayni.txt")).unwrap().modified().unwrap();
    fs::File::options().write(true).open(b.join("ayni.txt")).unwrap().set_modified(t).unwrap();
    let (da, db) = compare_lists(&read_dir(&a).unwrap(), &read_dir(&b).unwrap());
    let names = |v: Vec<PathBuf>| {
        let mut n: Vec<String> = v.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        n.sort();
        n
    };
    assert_eq!(names(da), ["farkli.txt", "yalniz_a.txt"]);
    assert_eq!(names(db), ["FARKLI.txt"], "ad büyük/küçük harf duyarsız eşleşir; klasörler ve aynı dosya seçilmez");
}
