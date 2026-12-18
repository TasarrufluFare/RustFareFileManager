//! Arka planda çalışma: oturum açılınca penceresiz başlama, sistem tepsisi simgesi ve
//! pencere kapatılınca tepside kalma.
//!
//! Gezgin Fare arka planda çalışırken klasörler anında açılır, başka uygulamaların açtığı
//! Gezgin pencereleri yakalanır ve Aç/Kaydet pencerelerinde Ctrl+G kullanılabilir.
//! Oturum açılışı kaydı: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\GezginFare`
//! = `"…\rustfare.exe" --background` (yalnızca bu kullanıcı; yönetici izni gerekmez).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use windows::core::PCWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::platform::win::{from_wide, wide};

/// Süreç `--background` ile (oturum açılışında) başlatıldı.
pub static STARTED_IN_BACKGROUND: AtomicBool = AtomicBool::new(false);
/// Pencere kapatılınca tepside kalmak yerine gerçekten çık (tepside "Çıkış").
pub static FORCE_EXIT: AtomicBool = AtomicBool::new(false);
static TRAY_WANTED: AtomicBool = AtomicBool::new(false);
static TRAY_STARTED: AtomicBool = AtomicBool::new(false);
static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);

pub const RUN_VALUE: &str = "GezginFare";
const RUN_KEY_DEFAULT: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Oturum açılışı kayıt anahtarı (testlerde `RUSTFARE_RUN_KEY` ile ayrı bir anahtar).
pub fn run_key() -> String {
    std::env::var("RUSTFARE_RUN_KEY").unwrap_or_else(|_| RUN_KEY_DEFAULT.to_string())
}

fn reg_get(key: &str, name: &str) -> Option<String> {
    let k = wide(key);
    let n = wide(name);
    let mut buf = vec![0u16; 2048];
    let mut len = (buf.len() * 2) as u32;
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut len))
            .ok()
            .ok()?;
    }
    Some(from_wide(&buf))
}

/// Oturum açılışında arka planda başlatma kayıtlı mı ve bu exe'yi mi gösteriyor?
pub fn autostart_exe() -> Option<PathBuf> {
    let cmd = reg_get(&run_key(), RUN_VALUE)?;
    let exe = cmd.trim_start().trim_start_matches('"').split('"').next()?.trim().to_string();
    Some(PathBuf::from(exe))
}

pub fn autostart_enabled_for(exe: &Path) -> bool {
    autostart_exe().is_some_and(|p| crate::engine::fsops::same_path(&p, exe))
}

/// Oturum açılışında `exe --background` ile başlatmayı açar/kapatır.
pub fn set_autostart(exe: Option<&Path>) -> Result<(), String> {
    let key = wide(run_key());
    let name = wide(RUN_VALUE);
    unsafe {
        let mut h = HKEY::default();
        let r = RegCreateKeyExW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut h, None);
        if r.is_err() {
            return Err(format!("Başlangıç kaydı açılamadı ({})", r.0));
        }
        let r = match exe {
            Some(exe) => {
                let cmd = format!("\"{}\" --background", exe.display());
                let data: Vec<u8> = cmd.encode_utf16().chain(Some(0)).flat_map(|c| c.to_le_bytes()).collect();
                RegSetValueExW(h, PCWSTR(name.as_ptr()), None, REG_SZ, Some(&data))
            }
            None => {
                let r = RegDeleteValueW(h, PCWSTR(name.as_ptr()));
                if r == ERROR_FILE_NOT_FOUND { ERROR_SUCCESS } else { r }
            }
        };
        let _ = RegCloseKey(h);
        if r.is_err() {
            return Err(format!("Başlangıç kaydı yazılamadı ({})", r.0));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Ana pencereyi göster / gizle

/// Pencere tepsiye indirildi mi?
///
/// Tepsideyken pencere Windows'a gizlenmez (SW_HIDE): eframe/winit gizli pencerede yeniden
/// çizim olayı alamayınca olay döngüsü "sürekli yokla" kipinde kalıp bir çekirdeği %100
/// kullanıyordu. Bunun yerine pencere görünür kalır ama DWM ile görünmez yapılır (cloak) ve
/// araç penceresi stiliyle görev çubuğundan ve Alt+Tab'dan çıkarılır; çizim olayları normal
/// gelir, döngü uyur.
static HIDDEN: AtomicBool = AtomicBool::new(false);

fn set_tray_style(h: HWND, on: bool) -> bool {
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let new = if on { (ex | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize) } else { ex & !(WS_EX_TOOLWINDOW.0 as isize) };
        if new != ex {
            SetWindowLongPtrW(h, GWL_EXSTYLE, new);
            return true;
        }
        false
    }
}

/// Kullanılmayan belleği işletim sistemine geri ver (tepsiye inince; gerektiğinde geri yüklenir).
fn trim_memory() {
    unsafe {
        use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

/// Arka planda başlarken: pencereyi baştan tepside (görünmez) tut. eframe ilk kareden sonra,
/// yerleşim düzeltmesi de sonradan pencereyi gösterebilir: 2 sn boyunca stil korunur.
pub fn start_hidden(hwnd: isize) {
    hide_main();
    std::thread::spawn(move || {
        let h = HWND(hwnd as *mut _);
        let t0 = std::time::Instant::now();
        while HIDDEN.load(Ordering::SeqCst) && t0.elapsed() < std::time::Duration::from_secs(2) {
            crate::platform::win::cloak(hwnd, true);
            if set_tray_style(h, true) {
                unsafe {
                    let _ = ShowWindow(h, SW_HIDE);
                    let _ = ShowWindow(h, SW_SHOWNA);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        if HIDDEN.load(Ordering::SeqCst) {
            trim_memory();
        }
    });
}

/// Tepsideki pencereyi geri getirir (göstermez/öne getirmez). Tepsideyse true.
pub fn unhide() -> bool {
    let h = crate::platform::win::main_hwnd_pub();
    if h.0.is_null() || !HIDDEN.swap(false, Ordering::SeqCst) {
        return false;
    }
    unsafe {
        let _ = ShowWindow(h, SW_HIDE);
        set_tray_style(h, false);
        crate::platform::win::cloak(h.0 as isize, false);
        let _ = ShowWindow(h, SW_SHOW);
    }
    true
}

/// Tepsideki ana pencereyi gösterir ve öne getirir (başka iş parçacıklarından da çağrılabilir).
pub fn show_main() {
    let h = crate::platform::win::main_hwnd_pub();
    if h.0.is_null() {
        return;
    }
    unhide();
    unsafe {
        if !IsWindowVisible(h).as_bool() {
            let _ = ShowWindow(h, SW_SHOW);
        }
    }
    crate::platform::win::bring_main_to_front();
    crate::platform::win::wake_pub();
}

/// Pencereyi tepsiye indirir (görünmez, görev çubuğunda yok, olay döngüsü uyur).
pub fn hide_main() {
    let h = crate::platform::win::main_hwnd_pub();
    if h.0.is_null() {
        return;
    }
    HIDDEN.store(true, Ordering::SeqCst);
    crate::platform::win::cloak(h.0 as isize, true);
    set_tray_style(h, true);
    unsafe {
        // Görev çubuğu düğmesi stil değişince ancak gizle-göster ile kalkar (pencere zaten görünmez).
        let _ = ShowWindow(h, SW_HIDE);
        let _ = ShowWindow(h, SW_SHOWNA);
    }
    trim_memory();
}

pub fn main_visible() -> bool {
    let h = crate::platform::win::main_hwnd_pub();
    !h.0.is_null() && !HIDDEN.load(Ordering::SeqCst) && unsafe { IsWindowVisible(h).as_bool() }
}

/// Uygulamadan gerçekten çık (tepside "Çıkış", kurulum/kaldırma isteği).
pub fn request_exit() {
    FORCE_EXIT.store(true, Ordering::SeqCst);
    if main_visible() {
        let h = crate::platform::win::main_hwnd_pub();
        unsafe {
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    } else {
        // Pencere gizliyken çizim döngüsü çalışmaz; ayarlar gizlenirken kaydedildi.
        remove_icon();
        std::process::exit(0);
    }
}

// ---------------------------------------------------------------------------
// Sistem tepsisi simgesi

const WM_TRAY: u32 = WM_APP + 5;
const WM_TRAY_SYNC: u32 = WM_APP + 6;
const ID_OPEN: usize = 1;
const ID_NEW: usize = 2;
const ID_EXIT: usize = 3;

/// Tepsi simgesini gösterir/kaldırır.
pub fn set_tray(on: bool) {
    TRAY_WANTED.store(on, Ordering::SeqCst);
    if on && !TRAY_STARTED.swap(true, Ordering::SeqCst) {
        let _ = std::thread::Builder::new().name("tray".into()).spawn(|| unsafe { tray_thread() });
        return;
    }
    let h = TRAY_HWND.load(Ordering::SeqCst);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(h as *mut _)), WM_TRAY_SYNC, WPARAM(0), LPARAM(0));
        }
    }
}

fn icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut nid = NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1, ..Default::default() };
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let (cx, cy) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
        if let Ok(icon) = LoadImageW(Some(hinst.into()), PCWSTR(1 as *const u16), IMAGE_ICON, cx, cy, LR_DEFAULTCOLOR) {
            nid.hIcon = HICON(icon.0);
        }
    }
    let tip: Vec<u16> = "Gezgin Fare".encode_utf16().collect();
    nid.szTip[..tip.len()].copy_from_slice(&tip);
    nid
}

fn add_icon(hwnd: HWND) {
    let mut nid = icon_data(hwnd);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
        nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        let _ = Shell_NotifyIconW(NIM_SETVERSION, &nid);
    }
}

pub fn remove_icon() {
    let h = TRAY_HWND.load(Ordering::SeqCst);
    if h != 0 {
        let nid = NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: HWND(h as *mut _), uID: 1, ..Default::default() };
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
    }
}

static TASKBAR_CREATED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static ICON_SHOWN: AtomicBool = AtomicBool::new(false);

fn sync_icon(hwnd: HWND) {
    let want = TRAY_WANTED.load(Ordering::SeqCst);
    if want && !ICON_SHOWN.swap(true, Ordering::SeqCst) {
        add_icon(hwnd);
    } else if !want && ICON_SHOWN.swap(false, Ordering::SeqCst) {
        remove_icon();
    }
}

unsafe extern "system" fn tray_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_TRAY_SYNC {
            sync_icon(hwnd);
            return LRESULT(0);
        }
        let tc = TASKBAR_CREATED.load(Ordering::SeqCst);
        if tc != 0 && msg == tc {
            // Gezgin (görev çubuğu) yeniden başladı: simgeyi yeniden ekle.
            if ICON_SHOWN.load(Ordering::SeqCst) {
                add_icon(hwnd);
            }
            return LRESULT(0);
        }
        if msg == WM_TRAY {
            let ev = (lp.0 & 0xFFFF) as u32;
            match ev {
                x if x == WM_LBUTTONUP || x == NIN_SELECT || x == NIN_SELECT + 1 /* NIN_KEYSELECT */ => show_main(),
                x if x == WM_CONTEXTMENU || x == WM_RBUTTONUP => show_menu(hwnd),
                _ => {}
            }
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

unsafe fn show_menu(hwnd: HWND) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let items = [(ID_OPEN, "Gezgin Fare'yi aç"), (ID_NEW, "Yeni pencere"), (0, ""), (ID_EXIT, "Çıkış")];
        for (id, text) in items {
            if id == 0 {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            } else {
                let w = wide(text);
                let _ = AppendMenuW(menu, MF_STRING, id, PCWSTR(w.as_ptr()));
            }
        }
        let _ = SetMenuDefaultItem(menu, ID_OPEN as u32, 0);
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        // Menü dışına tıklanınca kapanabilmesi için pencere önde olmalı.
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, pt.x, pt.y, hwnd, None);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        match cmd.0 as usize {
            ID_OPEN => show_main(),
            ID_NEW => {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).arg("--new-window").spawn();
                }
            }
            ID_EXIT => request_exit(),
            _ => {}
        }
    }
}

unsafe fn tray_thread() {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let cls = wide("GezginFareTray");
        let wc = WNDCLASSW { lpfnWndProc: Some(tray_proc), hInstance: hinst.into(), lpszClassName: PCWSTR(cls.as_ptr()), ..Default::default() };
        RegisterClassW(&wc);
        let name = wide("TaskbarCreated");
        TASKBAR_CREATED.store(RegisterWindowMessageW(PCWSTR(name.as_ptr())), Ordering::SeqCst);
        let Ok(hwnd) = CreateWindowExW(WINDOW_EX_STYLE(0), PCWSTR(cls.as_ptr()), PCWSTR(cls.as_ptr()), WS_POPUP, 0, 0, 0, 0, None, None, Some(hinst.into()), None) else {
            return;
        };
        TRAY_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
        sync_icon(hwnd);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(test)]
mod tests {
    /// Başlangıç kaydını yalnızca test anahtarında yazar/okur/siler (gerçek Run anahtarına dokunmaz).
    #[test]
    fn autostart_registry_roundtrip_in_test_key() {
        let key = r"Software\RustFare_TestRun\Run";
        // Bu test süreci içinde anahtarı test anahtarına yönlendir.
        unsafe { std::env::set_var("RUSTFARE_RUN_KEY", key) };
        let exe = std::path::PathBuf::from(r"C:\Test\Gezgin Fare\rustfare.exe");
        super::set_autostart(Some(&exe)).unwrap();
        assert!(super::autostart_enabled_for(&exe));
        assert!(!super::autostart_enabled_for(std::path::Path::new(r"C:\Baska\rustfare.exe")));
        super::set_autostart(None).unwrap();
        assert!(super::autostart_exe().is_none());
        super::set_autostart(None).unwrap(); // olmayan değeri silmek hata değil
        crate::platform::win::reg_delete_tree("Software", "RustFare_TestRun");
        unsafe { std::env::remove_var("RUSTFARE_RUN_KEY") };
    }
}
