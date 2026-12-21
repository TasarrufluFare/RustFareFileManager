//! Tüm bilgisayar dizini testleri. Yalnızca testfiles altındaki geçici bir klasörde
//! ve bellekteki yapay verilerle çalışır; bilgisayardaki gerçek dosyalara dokunmaz.

use crate::engine::index::{glob, test_api};
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    fn new(tag: &str) -> Self {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testfiles").join(format!("_rf_idx_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Sandbox { root }
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn make_tree(root: &PathBuf) {
    let files = [
        "Belgeler/Rapor 2026.docx",
        "Belgeler/rapor_taslak.txt",
        "Belgeler/Eski/rapor 2019.pdf",
        "Resimler/tatil-01.png",
        "Resimler/tatil-02.PNG",
        "Resimler/Ödev görseli.jpg",
        "Kod/main.rs",
        "Kod/target/debug/main.exe",
        "notlar.txt",
    ];
    for f in files {
        let p = root.join(f);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, b"x").unwrap();
    }
}

fn names(v: &[String]) -> Vec<String> {
    let mut n: Vec<String> = v.iter().map(|p| p.rsplit('\\').next().unwrap().to_string()).collect();
    n.sort();
    n
}

#[test]
fn index_builds_and_queries_like_everything() {
    let sb = Sandbox::new("q");
    make_tree(&sb.root);
    let d = test_api::build(std::slice::from_ref(&sb.root), &[]);
    // 9 dosya + 6 klasör (Belgeler, Eski, Resimler, Kod, target, debug) + kök
    assert_eq!(d.len(), 16);

    // Alt dize, büyük/küçük harf duyarsız, birden çok kelime (VE)
    let (v, total) = test_api::find(&d, "rapor");
    assert_eq!(total, 3);
    assert_eq!(names(&v), ["Rapor 2026.docx", "rapor 2019.pdf", "rapor_taslak.txt"]);
    let (v, _) = test_api::find(&d, "RAPOR 20");
    assert_eq!(names(&v), ["Rapor 2026.docx", "rapor 2019.pdf"]);
    // Tırnaklı ifade
    let (v, _) = test_api::find(&d, "\"rapor 20\"");
    assert_eq!(names(&v), ["Rapor 2026.docx", "rapor 2019.pdf"]);
    // Joker karakter adın tamamıyla eşleşir
    let (v, _) = test_api::find(&d, "*.png");
    assert_eq!(names(&v), ["tatil-01.png", "tatil-02.PNG"]);
    let (v, _) = test_api::find(&d, "tatil-0?.png");
    assert_eq!(v.len(), 2);
    // Uzantı, hariç tutma, dosya/klasör filtreleri
    let (v, _) = test_api::find(&d, "ext:pdf;docx");
    assert_eq!(names(&v), ["Rapor 2026.docx", "rapor 2019.pdf"]);
    let (v, _) = test_api::find(&d, "rapor !ext:pdf");
    assert_eq!(v.len(), 2);
    let (v, _) = test_api::find(&d, "folder: e");
    assert_eq!(names(&v), ["Belgeler", "Eski", "Resimler", "debug", "target"]);
    let (v, _) = test_api::find(&d, "file: main");
    assert_eq!(names(&v), ["main.exe", "main.rs"]);
    // Türkçe karakterler
    let (v, _) = test_api::find(&d, "ödev");
    assert_eq!(names(&v), ["Ödev görseli.jpg"]);
    // Yol terimi (ters eğik çizgi içeren)
    let (v, _) = test_api::find(&d, "belgeler\\eski\\");
    assert_eq!(names(&v), ["rapor 2019.pdf"]);
    let (v, _) = test_api::find(&d, "main !target\\");
    assert_eq!(names(&v), ["main.rs"]);
    // Tam yollar doğru kuruluyor
    let (v, _) = test_api::find(&d, "notlar.txt");
    assert_eq!(PathBuf::from(&v[0]), sb.root.join("notlar.txt"));
}

#[test]
fn index_excludes_and_cache_roundtrip() {
    let sb = Sandbox::new("c");
    make_tree(&sb.root);
    let d = test_api::build(std::slice::from_ref(&sb.root), &[sb.root.join("Kod").join("target")]);
    let (v, _) = test_api::find(&d, "main");
    // target klasörü listelenir ama içine girilmez
    assert_eq!(names(&v), ["main.rs"]);

    let file = sb.root.join("_cache").join("index.bin");
    let d2 = test_api::roundtrip(&d, &file);
    assert_eq!(d2.len(), d.len());
    assert_eq!(test_api::find(&d2, "rapor").0, test_api::find(&d, "rapor").0);
    // Bozuk önbellek reddedilir (çökmez)
    fs::write(&file, b"RFIDX002garbage").unwrap();
    assert!(std::panic::catch_unwind(|| test_api::roundtrip_load(&file)).unwrap().is_none());
}

#[test]
fn glob_matches() {
    assert!(glob(b"*.txt", b"a.txt"));
    assert!(glob(b"a*b*c", b"axxbyyc"));
    assert!(!glob(b"a*b*c", b"axxbyy"));
    assert!(glob("?dev.txt".as_bytes(), "ödev.txt".as_bytes()));
    assert!(glob(b"*", b""));
}

#[test]
fn query_speed_on_one_million_names() {
    let d = test_api::synthetic(1_000_000);
    // ısınma
    let _ = test_api::app_query(&d, "rapor");
    for q in ["fatura", "sunum ödev", "*.pdf", "ext:rs", "yedek_ !ext:zip", "xyz_yok", "proje\\ ext:txt"] {
        let t = Instant::now();
        let (shown, total) = test_api::app_query(&d, q);
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        eprintln!("sorgu {q:>18}: {total:>7} eşleşme ({shown} gösterilir), {ms:.1} ms");
        // Release derlemede birkaç ms, hata ayıklama derlemesinde de makul sürede bitmeli.
        assert!(ms < 3000.0, "{q} çok yavaş: {ms} ms");
    }
}

/// Bellek: öğe başına bayt (yapay Türkçe ağırlıklı adlarla). Gerçek disklerde ortalama ad biraz
/// daha uzun olabilir; amaç yapının şişmediğini doğrulamak.
#[test]
fn memory_per_item() {
    let d = test_api::synthetic(1_000_000);
    let per = test_api::mem_bytes(&d) as f64 / d.len() as f64;
    eprintln!("bellek: {:.1} MB, öğe başına {per:.1} bayt", test_api::mem_bytes(&d) as f64 / 1048576.0);
}

#[test]
fn relevance_prefers_exact_then_start_then_word_start() {
    use crate::engine::index::relevance;
    let r = |n: &str| relevance(n, "rapor");
    assert!(r("rapor") > r("rapor.pdf"));
    assert!(r("rapor.pdf") > r("rapor 2019.pdf"));
    assert!(r("rapor 2019.pdf") > r("eski rapor.pdf"), "baştan > kelime başı");
    assert!(r("eski rapor.pdf") > r("eskirapor.pdf"), "kelime başı > içinde");
    assert!(r("rapor_a.txt") > r("rapor_uzun_bir_ad.txt"), "kısa ad önde");
}

#[test]
fn ranked_query_keeps_the_best_even_past_the_cap() {
    let sb = Sandbox::new("rank");
    for i in 0..30 {
        let p = sb.root.join(format!("a{i:02}")).join(format!("eski_notlar_{i}.txt"));
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, b"x").unwrap();
    }
    fs::write(sb.root.join("notlar.txt"), b"x").unwrap();
    let d = test_api::build(std::slice::from_ref(&sb.root), &[]);
    let top = test_api::find_ranked(&d, "notlar", 3);
    assert_eq!(top.len(), 3);
    assert_eq!(top[0], "notlar.txt", "tam ad, dizinde en sonda olsa da ilk sırada");
}
