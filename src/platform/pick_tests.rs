//! Dosya seçici testleri. Gerçek Windows pencereleri, kullanıcının ekranında hiçbir şey görünmesin diye
//! ayrı bir masaüstünde (`CreateDesktopW`) açılır; fare ve klavye kullanılmaz.

use super::*;
use windows::core::{w, Interface, PWSTR};
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;

#[link(name = "user32")]
extern "system" {
    fn CreateDesktopW(name: PCWSTR, dev: PCWSTR, mode: usize, flags: u32, access: u32, sa: usize) -> isize;
    fn SetThreadDesktop(d: isize) -> i32;
}

#[test]
fn filter_patterns() {
    let f = |s| parse_filter(s).exts;
    assert_eq!(f("Resimler (*.PNG;*.jpg)"), [".png", ".jpg"]);
    assert_eq!(f("Arşiv (eski) (*.tar.gz, *.zip)"), [".tar.gz", ".zip"]);
    for all in ["Tüm dosyalar (*.*)", "Tümü (*)", "Resimler", "Karışık (*.txt;rapor?.*)", "Belge (2024)", ""] {
        assert!(f(all).is_empty(), "{all}");
    }
}

#[test]
fn filter_matching() {
    let e = parse_filter("x (*.txt;*.tar.gz)").exts;
    assert!(matches(&e, "NOT.TXT") && matches(&e, "a.tar.gz"));
    assert!(!matches(&e, "a.gz") && !matches(&e, "txt"));
    assert!(matches(&[], "her şey"));
}

#[test]
fn names_are_quoted_only_for_multiple_files() {
    let f = [PathBuf::from(r"C:\a\x y.txt"), PathBuf::from(r"D:\Ödev.pdf")];
    assert_eq!(names_text(&f[..1]), r"C:\a\x y.txt");
    assert_eq!(names_text(&f), r#""C:\a\x y.txt" "D:\Ödev.pdf""#);
}

/// Gizli masaüstünde bir pencere açar, `act` ile sürer; seçilen yolları döndürür (`None` = iptal).
fn drive(desk: isize, opts: FILEOPENDIALOGOPTIONS, act: impl FnOnce(HWND, bool) + Send + 'static) -> Option<Vec<PathBuf>> {
    let (tx, rx) = std::sync::mpsc::channel();
    let shown = std::thread::spawn(move || unsafe {
        assert_ne!(SetThreadDesktop(desk), 0);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        tx.send(GetCurrentThreadId()).unwrap();
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).unwrap();
        d.SetOptions(FOS_FORCEFILESYSTEM | FOS_DONTADDTORECENT | opts).unwrap();
        if !opts.contains(FOS_PICKFOLDERS) {
            let f = [
                COMDLG_FILTERSPEC { pszName: w!("Hepsi (*.*)"), pszSpec: w!("*.*") },
                COMDLG_FILTERSPEC { pszName: w!("Metin (*.txt;*.md)"), pszSpec: w!("*.txt;*.md") },
            ];
            d.SetFileTypes(&f).unwrap();
            d.SetFileTypeIndex(2).unwrap();
        }
        d.Show(None).ok()?;
        let items = d.cast::<IFileOpenDialog>().unwrap().GetResults().unwrap();
        let path = |i| {
            let p: PWSTR = items.GetItemAt(i).unwrap().GetDisplayName(SIGDN_FILESYSPATH).unwrap();
            PathBuf::from(p.to_string().unwrap())
        };
        Some((0..items.GetCount().unwrap()).map(path).collect())
    });
    let tid = rx.recv().unwrap();
    std::thread::spawn(move || unsafe {
        assert_ne!(SetThreadDesktop(desk), 0);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        unsafe extern "system" fn cb(h: HWND, l: LPARAM) -> windows::core::BOOL {
            if class_of(h) == "#32770" && visible(h.0 as isize) {
                unsafe { *(l.0 as *mut isize) = h.0 as isize };
            }
            true.into()
        }
        let mut dlg = 0isize;
        let t = Instant::now();
        // Gizlendikten sonra liste UI Automation'da görünmez: önce okunur (`Stage::Probe` gibi).
        let multi = loop {
            if let Some(m) = Some(dlg).filter(|d| *d != 0).and_then(|d| read_multi(hw(d))) {
                break m;
            }
            assert!(t.elapsed() < Duration::from_secs(20), "pencere açılmadı");
            std::thread::sleep(Duration::from_millis(30));
            let _ = EnumThreadWindows(tid, Some(cb), LPARAM(&mut dlg as *mut isize as isize));
        };
        let _ = ShowWindow(hw(dlg), SW_HIDE);
        act(hw(dlg), multi);
    })
    .join()
    .unwrap();
    shown.join().unwrap()
}

#[test]
fn hidden_windows_dialog_returns_the_choice() {
    let desk = unsafe { CreateDesktopW(w!("GezginFareTest"), PCWSTR::null(), 0, 0, 0x1000_0000, 0) };
    assert_ne!(desk, 0);
    // "testfiles/_rf_*" kuralı (AGENTS.md).
    let root = std::env::current_dir().unwrap().join("testfiles").join("_rf_pick");
    let sub = root.join("alt klasör");
    std::fs::create_dir_all(&sub).unwrap();
    let (a, b) = (root.join("a b.txt"), sub.join("Ödev.png"));
    std::fs::write(&a, "x").unwrap();
    std::fs::write(&b, "x").unwrap();

    std::thread::scope(|s| {
        let one = s.spawn(|| {
            let f = a.clone();
            drive(desk, FILEOPENDIALOGOPTIONS(0), move |d, multi| {
                assert_eq!((shape(d), multi), (Some((true, false)), false));
                let (f2, cur) = read_filters(d);
                assert_eq!((f2.len(), cur), (2, 1));
                assert_eq!(f2[1].exts, [".txt", ".md"]);
                assert!(reachable(d) && submit_files(d, &[f]));
            })
        });
        let many = s.spawn(|| {
            let f = [a.clone(), b.clone()];
            drive(desk, FOS_ALLOWMULTISELECT, move |d, multi| {
                assert!(multi);
                assert!(submit_files(d, &f));
            })
        });
        let folder = s.spawn(|| {
            let f = sub.clone();
            drive(desk, FOS_PICKFOLDERS, move |d, _| {
                assert_eq!(shape(d), Some((true, true)));
                assert!(submit_folder(d, &f));
            })
        });
        let cancel = s.spawn(|| drive(desk, FILEOPENDIALOGOPTIONS(0), |d, _| assert!(submit_cancel(d))));
        assert_eq!(one.join().unwrap(), Some(vec![a.clone()]));
        assert_eq!(many.join().unwrap(), Some(vec![a.clone(), b.clone()]));
        assert_eq!(folder.join().unwrap(), Some(vec![sub.clone()]));
        assert_eq!(cancel.join().unwrap(), None);
    });
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn guard_restores_the_dialog_when_the_app_is_gone() {
    let desk = unsafe { CreateDesktopW(w!("GezginFareTest"), PCWSTR::null(), 0, 0, 0x1000_0000, 0) };
    let r = drive(desk, FILEOPENDIALOGOPTIONS(0), |d, _| {
        assert!(veil(d) && veiled(d) && !visible(d.0 as isize));
        // Hemen biten bir süreç, çöken Gezgin Fare'nin yerini tutar.
        let mut c = std::process::Command::new("cmd").args(["/c", "exit"]).creation_flags(0x0800_0000).spawn().unwrap();
        c.wait().unwrap();
        guard(c.id(), d.0 as isize);
        let t = Instant::now();
        while !visible(d.0 as isize) && t.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(visible(d.0 as isize) && !veiled(d));
        assert!(submit_cancel(d));
    });
    assert_eq!(r, None);
}
