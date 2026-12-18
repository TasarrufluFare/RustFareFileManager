//! RustFare dosya motoru ile Windows kabuk motorunun (Windows Gezgini'nin kullandığı
//! IFileOperation ve kabuk listeleme) hız karşılaştırması.
//!
//! GÜVENLİK: Yalnızca `testfiles` altındaki bir ölçüm klasöründe çalışır.
//!
//!   cargo run --release --example bench -- <testfiles\_bench> [tekrar]

#[allow(dead_code)]
#[path = "../src/engine/fsops.rs"]
mod fsops;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Storage::EnhancedStorage::{PKEY_DateModified, PKEY_ItemTypeText, PKEY_Size};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;

fn wide(p: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    p.as_os_str().encode_wide().chain(Some(0)).collect()
}

fn shell_item(p: &Path) -> IShellItem {
    let w = wide(p);
    unsafe { SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None).expect("shell item") }
}

// ---------------------------------------------------------------------------
// Windows kabuk motoru (Gezgin)

/// Gezgin'in ayrıntılar görünümünün yaptığı gibi: klasörü kabuk üzerinden listele
/// ve her öğe için Ad, Boyut, Değiştirme tarihi, Tür sütunlarını al.
fn shell_list(dir: &Path) -> usize {
    unsafe {
        let folder = shell_item(dir);
        let en: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems).unwrap();
        let mut n = 0;
        loop {
            let mut buf: [Option<IShellItem>; 64] = std::array::from_fn(|_| None);
            let mut got = 0u32;
            let _ = en.Next(&mut buf, Some(&mut got));
            if got == 0 {
                break;
            }
            for it in buf.iter().take(got as usize).flatten() {
                let it2: IShellItem2 = windows::core::Interface::cast(it).unwrap();
                if let Ok(name) = it2.GetDisplayName(SIGDN_NORMALDISPLAY) {
                    CoTaskMemFree(Some(name.0 as _));
                }
                let _ = it2.GetUInt64(&PKEY_Size);
                let _ = it2.GetFileTime(&PKEY_DateModified);
                if let Ok(t) = it2.GetString(&PKEY_ItemTypeText) {
                    CoTaskMemFree(Some(t.0 as _));
                }
                n += 1;
            }
        }
        let _ = PWSTR::null();
        n
    }
}

fn shell_op() -> IFileOperation {
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL).unwrap();
        // Sessiz: arayüz yok, onay yok; FOF_ALLOWUNDO olmadan silme kalıcıdır.
        op.SetOperationFlags(FOF_NO_UI).unwrap();
        op
    }
}

fn shell_copy(src: &Path, dest_dir: &Path) {
    unsafe {
        let op = shell_op();
        op.CopyItem(&shell_item(src), &shell_item(dest_dir), PCWSTR::null(), None).unwrap();
        op.PerformOperations().unwrap();
    }
}

fn shell_delete(p: &Path) {
    unsafe {
        let op = shell_op();
        op.DeleteItem(&shell_item(p), None).unwrap();
        op.PerformOperations().unwrap();
    }
}

// ---------------------------------------------------------------------------
// RustFare motoru

fn rf_list(dir: &Path) -> usize {
    let mut v = fsops::read_dir(dir).unwrap();
    fsops::sort_entries_ext(&mut v, fsops::SortKey::Name, true, true, &|e| e.ext.clone());
    v.len()
}

fn rf_copy(src: &Path, dest_dir: &Path) {
    let p = fsops::Progress::default();
    let (plan, errs) = fsops::plan_transfer(&[src.to_path_buf()], dest_dir, fsops::TransferMode::Copy, fsops::Conflict::Replace);
    assert!(errs.is_empty());
    let out = fsops::transfer(&plan, fsops::TransferMode::Copy, fsops::Conflict::Replace, &p);
    assert!(out.errors.is_empty(), "{:?}", out.errors);
}

fn rf_delete(p: &Path) {
    fsops::remove_any(p).unwrap();
}

fn rf_search(dir: &Path, q: &str) -> usize {
    let h = fsops::spawn_search(dir.to_path_buf(), q.to_string(), || {});
    while !h.done.load(std::sync::atomic::Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(1));
    }
    let n = h.results.lock().unwrap().len();
    n
}

// ---------------------------------------------------------------------------

fn make_dataset(root: &Path) {
    let list = root.join("liste_10000");
    if !list.exists() {
        fs::create_dir_all(&list).unwrap();
        let data = vec![b'x'; 1024];
        for i in 0..10_000 {
            fs::write(list.join(format!("dosya_{i:05}.txt")), &data).unwrap();
        }
    }
    let small = root.join("kucuk_5000");
    if !small.exists() {
        let data: Vec<u8> = (0..8192u32).map(|i| (i * 31 % 251) as u8).collect();
        for d in 0..50 {
            let dir = small.join(format!("klasor_{d:02}"));
            fs::create_dir_all(&dir).unwrap();
            for f in 0..100 {
                fs::write(dir.join(format!("belge_{f:03}.txt")), &data).unwrap();
            }
        }
    }
    let big = root.join("buyuk");
    if !big.exists() {
        fs::create_dir_all(&big).unwrap();
        let mut f = fs::File::create(big.join("buyuk_512MB.bin")).unwrap();
        let chunk: Vec<u8> = (0..(4 << 20)).map(|i: u32| (i.wrapping_mul(2654435761) >> 24) as u8).collect();
        for _ in 0..128 {
            f.write_all(&chunk).unwrap();
        }
    }
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

fn time(f: impl FnOnce()) -> f64 {
    let t = Instant::now();
    f();
    t.elapsed().as_secs_f64() * 1000.0
}

struct Row {
    name: &'static str,
    rf: f64,
    ex: f64,
}

fn main() {
    let root = PathBuf::from(std::env::args().nth(1).expect("ölçüm klasörü gerekli"));
    let reps: usize = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(5);
    // Güvenlik: yalnızca testfiles altında çalış.
    let canon = root.to_string_lossy().to_lowercase().replace('/', "\\");
    assert!(canon.contains("\\testfiles\\"), "ölçüm klasörü testfiles içinde olmalı");
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    fs::create_dir_all(&root).unwrap();
    eprintln!("Veri seti hazırlanıyor…");
    make_dataset(&root);
    let list = root.join("liste_10000");
    let small = root.join("kucuk_5000");
    let big = root.join("buyuk").join("buyuk_512MB.bin");
    let out_rf = root.join("hedef_rustfare");
    let out_ex = root.join("hedef_gezgin");
    for d in [&out_rf, &out_ex] {
        let _ = fsops::remove_any(d);
        fs::create_dir_all(d).unwrap();
    }

    // Isınma (her iki motor da diski önbelleğe alsın)
    rf_list(&list);
    shell_list(&list);

    let mut rows = Vec::new();
    let mut a = (Vec::new(), Vec::new());
    for i in 0..reps {
        eprintln!("Listeleme {}/{reps}", i + 1);
        if i % 2 == 0 {
            a.0.push(time(|| assert_eq!(rf_list(&list), 10_000)));
            a.1.push(time(|| assert_eq!(shell_list(&list), 10_000)));
        } else {
            a.1.push(time(|| assert_eq!(shell_list(&list), 10_000)));
            a.0.push(time(|| assert_eq!(rf_list(&list), 10_000)));
        }
    }
    rows.push(Row { name: "10.000 dosyalık klasörü listeleme (ad, boyut, tarih, tür)", rf: median(a.0), ex: median(a.1) });

    let mut c = (Vec::new(), Vec::new());
    let mut d = (Vec::new(), Vec::new());
    for i in 0..reps {
        eprintln!("Küçük dosya kopyalama/silme {}/{reps}", i + 1);
        let t_rf = time(|| rf_copy(&small, &out_rf));
        let t_ex = time(|| shell_copy(&small, &out_ex));
        assert_eq!(fsops::tree_stats(&out_rf.join("kucuk_5000"), None).1, 5000);
        assert_eq!(fsops::tree_stats(&out_ex.join("kucuk_5000"), None).1, 5000);
        c.0.push(t_rf);
        c.1.push(t_ex);
        // Silmede çapraz: her motor diğerinin kopyasını silsin ki önbellek durumu eşit olsun
        let (x, y) = if i % 2 == 0 { (out_rf.join("kucuk_5000"), out_ex.join("kucuk_5000")) } else { (out_ex.join("kucuk_5000"), out_rf.join("kucuk_5000")) };
        d.0.push(time(|| rf_delete(&x)));
        d.1.push(time(|| shell_delete(&y)));
        assert!(!x.exists() && !y.exists());
    }
    rows.push(Row { name: "5.000 küçük dosya (8 KB, 50 klasör) kopyalama", rf: median(c.0), ex: median(c.1) });
    rows.push(Row { name: "5.000 küçük dosyayı kalıcı silme", rf: median(d.0), ex: median(d.1) });

    let mut b = (Vec::new(), Vec::new());
    for i in 0..reps.min(3) {
        eprintln!("Büyük dosya kopyalama {}/{}", i + 1, reps.min(3));
        if i % 2 == 0 {
            b.0.push(time(|| rf_copy(&big, &out_rf)));
            b.1.push(time(|| shell_copy(&big, &out_ex)));
        } else {
            b.1.push(time(|| shell_copy(&big, &out_ex)));
            b.0.push(time(|| rf_copy(&big, &out_rf)));
        }
        let _ = fs::remove_file(out_rf.join("buyuk_512MB.bin"));
        let _ = fs::remove_file(out_ex.join("buyuk_512MB.bin"));
    }
    rows.push(Row { name: "512 MB tek dosya kopyalama", rf: median(b.0), ex: median(b.1) });

    let mut s = Vec::new();
    for _ in 0..reps {
        s.push(time(|| assert_eq!(rf_search(&small, "*_007.txt"), 50)));
    }
    let search_ms = median(s);

    for d in [&out_rf, &out_ex] {
        let _ = fsops::remove_any(d);
    }

    println!("| İşlem | RustFare | Windows kabuğu (Gezgin) | Fark |");
    println!("|---|---:|---:|---:|");
    for r in &rows {
        let ratio = r.ex / r.rf;
        let fark = if ratio >= 1.0 { format!("RustFare {ratio:.1}× hızlı") } else { format!("Gezgin {:.1}× hızlı", 1.0 / ratio) };
        println!("| {} | {:.0} ms | {:.0} ms | {} |", r.name, r.rf, r.ex, fark);
    }
    println!("\nRustFare özyinelemeli arama (5.050 öğe içinde \"*_007.txt\"): {search_ms:.0} ms");
}
