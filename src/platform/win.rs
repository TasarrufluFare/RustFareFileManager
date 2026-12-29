//! Windows kabuk (shell) entegrasyonu: dosya açma, "Birlikte aç", özellikler
//! penceresi, panoya dosya kopyalama (Gezgin ile uyumlu), simgeler/küçük resimler,
//! sürücü bilgileri, kısayol oluşturma ve yerel Windows bağlam menüsü.

#![allow(clippy::missing_safety_doc)]

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use windows::core::{Interface, BOOL, PCSTR, PCWSTR, PSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::NetworkManagement::WNet::{WNetConnectionDialog, WNetDisconnectDialog};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::CF_HDROP;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(std::iter::once(0)).collect()
}

pub fn from_wide(buf: &[u16]) -> String {
    let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

pub fn com_init_sta() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    }
}

// ---------------------------------------------------------------------------
// Ana pencere tanıtıcısı

static MAIN_HWND: OnceLock<isize> = OnceLock::new();

pub fn set_main_hwnd(h: isize) {
    let _ = MAIN_HWND.set(h);
}

fn main_hwnd() -> HWND {
    HWND(MAIN_HWND.get().copied().unwrap_or(0) as *mut c_void)
}

pub fn main_hwnd_pub() -> HWND {
    main_hwnd()
}

/// Windows'ta "animasyon efektleri" açık mı?
pub fn animations_on() -> bool {
    crate::platform::tune::anim(crate::platform::tune::Anim::Controls)
}

/// 0: okunmadı, 1: açık, 2: koyu
static SYSTEM_DARK: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

fn read_system_dark() -> bool {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let (mut light, mut len) = (1u32, 4u32);
    let _ = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows::core::w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            windows::core::w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut light as *mut _ as *mut _),
            Some(&mut len),
        )
    };
    SYSTEM_DARK.store(if light == 0 { 2 } else { 1 }, std::sync::atomic::Ordering::Relaxed);
    light == 0
}

/// Windows uygulama modu koyu mu? `egui::Context::system_theme` kullanılamaz: pencereye tema
/// dayatılınca (açık/koyu seçilince) winit değişikliği bildirmez. Değer WM_SETTINGCHANGE ile tazelenir.
pub fn system_dark() -> bool {
    match SYSTEM_DARK.load(std::sync::atomic::Ordering::Relaxed) {
        0 => read_system_dark(),
        v => v == 2,
    }
}

pub fn wake_pub() {
    wake();
}

/// Pencereyi DWM ile görünmez yapar/geri getirir (arka planda başlarken ilk kare görünmesin).
pub fn cloak(hwnd: isize, on: bool) {
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};
    let v: i32 = on as i32;
    unsafe {
        let _ = DwmSetWindowAttribute(HWND(hwnd as *mut c_void), DWMWINDOWATTRIBUTE(13), &v as *const i32 as *const c_void, 4);
    }
}

/// Kurulum/kaldırma programının çalışan Gezgin Fare'den (gizli olsa da) çıkmasını istediği ileti.
pub const EXIT_MESSAGE: &str = "GezginFare.Exit";

pub fn exit_message_id() -> u32 {
    let w = wide(EXIT_MESSAGE);
    unsafe { RegisterWindowMessageW(PCWSTR(w.as_ptr())) }
}

/// Çalışan bir Gezgin Fare ana penceresi (gizli olabilir) var mı?
pub fn running_instance_exists() -> bool {
    struct Found(bool);
    extern "system" fn cb(h: HWND, lp: LPARAM) -> BOOL {
        let f = unsafe { &mut *(lp.0 as *mut Found) };
        let name = wide(MAIN_PROP);
        if !unsafe { GetPropW(h, PCWSTR(name.as_ptr())) }.0.is_null() {
            f.0 = true;
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut f = Found(false);
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut f as *mut Found as isize));
    }
    f.0
}

// ---------------------------------------------------------------------------
// ShellExecute

fn shell_execute(file: &Path, verb: Option<&str>, params: Option<&str>, dir: Option<&Path>) -> Result<(), String> {
    let wfile = wide(file.as_os_str());
    let wverb = verb.map(wide);
    let wparams = params.map(wide);
    let wdir = dir.map(|d| wide(d.as_os_str()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        // `--open` kopyası hemen kapanır: iş bitmeden dönülmesin.
        fMask: SEE_MASK_INVOKEIDLIST | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
        hwnd: main_hwnd(),
        lpVerb: wverb.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
        lpFile: PCWSTR(wfile.as_ptr()),
        lpParameters: wparams.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
        lpDirectory: wdir.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // "openas" için hata arayüzünü bastırma.
    if verb == Some("openas") || verb == Some("runas") {
        info.fMask = SEE_MASK_INVOKEIDLIST;
    }
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| e.message().to_string())
}

/// `--open` seçeneği: açar ve Windows hata kodunu döndürür (0: tamam).
pub fn open_here(path: &Path) -> i32 {
    // Önce düz açma: `INVOKEIDLIST` yeni süreçte bütün sağ tık menüsü eklentilerini yükler (~300 ms).
    let (file, dir) = (wide(path.as_os_str()), path.parent().map(|d| wide(d.as_os_str())));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
        lpFile: PCWSTR(file.as_ptr()),
        lpDirectory: dir.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    if unsafe { ShellExecuteExW(&mut info) }.is_ok() {
        return 0;
    }
    // UAC penceresinde "Hayır" denmişse yeniden sorma.
    if unsafe { GetLastError() } == ERROR_CANCELLED {
        return ERROR_CANCELLED.0 as i32;
    }
    match shell_execute(path, None, None, path.parent()) {
        Ok(()) => 0,
        Err(_) => unsafe { GetLastError() }.0.max(1) as i32,
    }
}

/// Dosyayı varsayılan uygulamayla açar. Windows, başlatılan programı başlatanın alt süreci sayar ve Görev Yöneticisi'nde
/// onun altında gösterir; bu yüzden işi hemen kapanan ikinci bir kopyamız yapar (ADR 0020).
pub fn open(path: &Path) -> Result<(), String> {
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    let Ok(mut c) = std::env::current_exe().and_then(|e| std::process::Command::new(e).arg("--open").arg(path).spawn()) else {
        return shell_execute(path, None, None, path.parent());
    };
    let t = std::time::Instant::now();
    // Uzun süren açılışta (UAC onayı, ağ) arayüz beklemez; hata yalnızca hemen gelirse bildirilir.
    while t.elapsed().as_millis() < 1500 {
        match c.try_wait() {
            Ok(Some(s)) => {
                return match s.code().unwrap_or(0) {
                    0 => Ok(()),
                    e => Err(windows::core::Error::from_hresult(windows::core::HRESULT::from_win32(e as u32)).message()),
                }
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(5)),
            Err(_) => break,
        }
    }
    Ok(())
}

pub fn open_verb(path: &Path, verb: &str) -> Result<(), String> {
    shell_execute(path, Some(verb), None, path.parent())
}

pub fn open_with(path: &Path) -> Result<(), String> {
    shell_execute(path, Some("openas"), None, None)
}

pub fn run_as_admin(path: &Path) -> Result<(), String> {
    shell_execute(path, Some("runas"), None, path.parent())
}

/// Yönetici onayıyla (UAC) çalıştırır.
pub fn launch_as_admin(exe: &Path, args: &str) -> Result<(), String> {
    shell_execute(exe, Some("runas"), Some(args), None)
}

pub fn launch(exe: &str, args: &str, dir: Option<&Path>) -> Result<(), String> {
    shell_execute(Path::new(exe), Some("open"), Some(args), dir)
}

/// Klasörde Windows Terminal (yoksa Komut İstemi) açar.
pub fn open_terminal(dir: &Path) -> Result<(), String> {
    let d = dir.to_string_lossy().to_string();
    let quoted = format!("-d \"{}\"", d.trim_end_matches('\\').to_string() + "\\.");
    if launch("wt.exe", &quoted, Some(dir)).is_ok() {
        return Ok(());
    }
    launch("cmd.exe", "", Some(dir))
}

pub fn open_powershell(dir: &Path) -> Result<(), String> {
    launch("powershell.exe", "-NoExit", Some(dir))
}

/// Windows "Özellikler" penceresini gösterir (tek veya çoklu öğe).
pub fn show_properties(paths: &[PathBuf]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    if paths.len() == 1 && paths[0].exists() {
        let w = wide(paths[0].as_os_str());
        let ok = unsafe { SHObjectProperties(Some(main_hwnd()), SHOP_FILEPATH, PCWSTR(w.as_ptr()), PCWSTR::null()) };
        return if ok.as_bool() { Ok(()) } else { Err("Özellikler penceresi açılamadı".into()) };
    }
    unsafe {
        let arr = shell_item_array(paths).map_err(|e| e.message().to_string())?;
        let dobj: IDataObject = arr.BindToHandler(None, &BHID_DataObject).map_err(|e| e.message().to_string())?;
        SHMultiFileProperties(&dobj, 0).map_err(|e| e.message().to_string())
    }
}

unsafe fn shell_item_array(paths: &[PathBuf]) -> windows::core::Result<IShellItemArray> {
    let mut pidls: Vec<*const ITEMIDLIST> = Vec::new();
    let mut err = None;
    for p in paths {
        let w = wide(p.as_os_str());
        let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
        match unsafe { SHParseDisplayName(PCWSTR(w.as_ptr()), None, &mut pidl, 0, None) } {
            Ok(()) => pidls.push(pidl as *const _),
            Err(e) => {
                err = Some(e);
                break;
            }
        }
    }
    let res = match err {
        Some(e) => Err(e),
        None => unsafe { SHCreateShellItemArrayFromIDLists(&pidls) },
    };
    for p in pidls {
        unsafe { ILFree(Some(p)) };
    }
    res
}

// ---------------------------------------------------------------------------
// Pano (Gezgin ile uyumlu CF_HDROP)

fn preferred_drop_effect_format() -> u32 {
    let name = wide("Preferred DropEffect");
    unsafe { RegisterClipboardFormatW(PCWSTR(name.as_ptr())) }
}

fn open_clipboard_retry() -> bool {
    for _ in 0..10 {
        if unsafe { OpenClipboard(None) }.is_ok() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    false
}

/// Dosyaları panoya koyar. `cut` true ise Gezgin'deki "Kes" gibi davranır.
pub fn clipboard_set_files(paths: &[PathBuf], cut: bool) -> Result<(), String> {
    // DROPFILES + çift sıfırla biten UTF-16 yol listesi
    let mut list: Vec<u16> = Vec::new();
    for p in paths {
        list.extend(p.as_os_str().encode_wide());
        list.push(0);
    }
    list.push(0);
    let header = std::mem::size_of::<DROPFILES>();
    let bytes = header + list.len() * 2;
    unsafe {
        if !open_clipboard_retry() {
            return Err("Pano açılamadı".into());
        }
        let r = (|| -> Result<(), String> {
            EmptyClipboard().map_err(|e| e.message().to_string())?;
            let h = GlobalAlloc(GMEM_MOVEABLE, bytes).map_err(|e| e.message().to_string())?;
            let ptr = GlobalLock(h) as *mut u8;
            let df = DROPFILES { pFiles: header as u32, pt: POINT::default(), fNC: BOOL(0), fWide: BOOL(1) };
            std::ptr::copy_nonoverlapping(&df as *const _ as *const u8, ptr, header);
            std::ptr::copy_nonoverlapping(list.as_ptr() as *const u8, ptr.add(header), list.len() * 2);
            let _ = GlobalUnlock(h);
            SetClipboardData(CF_HDROP.0 as u32, Some(HANDLE(h.0))).map_err(|e| e.message().to_string())?;

            let eff: u32 = if cut { 2 } else { 5 }; // DROPEFFECT_MOVE : DROPEFFECT_COPY|LINK
            let h2 = GlobalAlloc(GMEM_MOVEABLE, 4).map_err(|e| e.message().to_string())?;
            let p2 = GlobalLock(h2) as *mut u32;
            *p2 = eff;
            let _ = GlobalUnlock(h2);
            SetClipboardData(preferred_drop_effect_format(), Some(HANDLE(h2.0))).map_err(|e| e.message().to_string())?;
            Ok(())
        })();
        let _ = CloseClipboard();
        r
    }
}

/// Panoya metin koyar.
pub fn clipboard_set_text(text: &str) -> Result<(), String> {
    let w: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        if !open_clipboard_retry() {
            return Err("Pano açılamadı".into());
        }
        let r = (|| -> Result<(), String> {
            EmptyClipboard().map_err(|e| e.message().to_string())?;
            let h = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2).map_err(|e| e.message().to_string())?;
            let ptr = GlobalLock(h) as *mut u16;
            std::ptr::copy_nonoverlapping(w.as_ptr(), ptr, w.len());
            let _ = GlobalUnlock(h);
            SetClipboardData(13 /* CF_UNICODETEXT */, Some(HANDLE(h.0))).map_err(|e| e.message().to_string())?;
            Ok(())
        })();
        let _ = CloseClipboard();
        r
    }
}

/// Panodaki dosyaları ve "kes" durumunu okur.
pub fn clipboard_get_files() -> Option<(Vec<PathBuf>, bool)> {
    unsafe {
        IsClipboardFormatAvailable(CF_HDROP.0 as u32).ok()?;
        if !open_clipboard_retry() {
            return None;
        }
        let res = (|| {
            let h = GetClipboardData(CF_HDROP.0 as u32).ok()?;
            let hdrop = HDROP(h.0);
            let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, None);
            let mut files = Vec::new();
            for i in 0..count {
                let len = DragQueryFileW(hdrop, i, None) as usize;
                let mut buf = vec![0u16; len + 1];
                DragQueryFileW(hdrop, i, Some(&mut buf));
                files.push(PathBuf::from(from_wide(&buf)));
            }
            let mut cut = false;
            let fmt = preferred_drop_effect_format();
            if IsClipboardFormatAvailable(fmt).is_ok() {
                if let Ok(h2) = GetClipboardData(fmt) {
                    let g = HGLOBAL(h2.0);
                    let p = GlobalLock(g) as *const u32;
                    if !p.is_null() {
                        cut = (*p & 2) != 0 && (*p & 1) == 0;
                        let _ = GlobalUnlock(g);
                    }
                }
            }
            Some((files, cut))
        })();
        let _ = CloseClipboard();
        res
    }
}

pub fn clipboard_has_files() -> bool {
    unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok() }
}

/// Kes işleminden sonra panoyu temizler (Gezgin'in davranışı).
pub fn clipboard_clear() {
    unsafe {
        if open_clipboard_retry() {
            let _ = EmptyClipboard();
            let _ = CloseClipboard();
        }
    }
}

// ---------------------------------------------------------------------------
// Klavye

pub fn key_down(vk: i32) -> bool {
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}
pub const VK_CONTROL: i32 = 0x11;
pub const VK_SHIFT: i32 = 0x10;
pub const VK_MENU: i32 = 0x12;

// ---------------------------------------------------------------------------
// Dosya türü adları

static TYPE_NAMES: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

/// Windows'un yerelleştirilmiş dosya türü adını döner ("Metin Belgesi" gibi).
pub fn type_name(ext: &str, is_dir: bool) -> String {
    let key = if is_dir { "<dir>".to_string() } else { ext.to_string() };
    let map = TYPE_NAMES.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(v) = map.lock().unwrap().get(&key) {
        return v.clone();
    }
    let name = if is_dir { "klasor".to_string() } else { format!("dosya.{ext}") };
    let w = wide(&name);
    let mut sfi = SHFILEINFOW::default();
    let attr = if is_dir { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
    let r = unsafe {
        SHGetFileInfoW(
            PCWSTR(w.as_ptr()),
            attr,
            Some(&mut sfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES,
        )
    };
    let mut s = if r != 0 { from_wide(&sfi.szTypeName) } else { String::new() };
    if s.is_empty() {
        s = if is_dir {
            "Dosya klasörü".into()
        } else if ext.is_empty() {
            "Dosya".into()
        } else {
            format!("{} Dosyası", ext.to_uppercase())
        };
    }
    map.lock().unwrap().insert(key, s.clone());
    s
}

// ---------------------------------------------------------------------------
// Simgeler ve küçük resimler

/// Kabuktan simge veya küçük resim alır. RGBA (önceden çarpılmış alfa) döner.
/// Bazı Windows sürümlerinde (ör. Windows 10'da masaüstü / hızlı erişim klasörleri)
/// ilk yöntem başarısız olabildiğinden sırayla yedek yöntemler denenir.
pub fn shell_image(path: &Path, size: i32, icon_only: bool) -> Option<(usize, usize, Vec<u8>)> {
    let primary = if icon_only { SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK } else { SIIGBF_RESIZETOFIT | SIIGBF_BIGGERSIZEOK };
    factory_image(path, size, primary, icon_only).or_else(|| shell_image_fallback(path, size, icon_only))
}

/// `need_alpha`: simge isteniyorsa alfa kanalsız (beyaz zeminli) sonuç reddedilir,
/// böylece maskeyi uygulayan SHGetFileInfo yedeği devreye girer.
fn factory_image(path: &Path, size: i32, flags: SIIGBF, need_alpha: bool) -> Option<(usize, usize, Vec<u8>)> {
    let w = wide(path.as_os_str());
    unsafe {
        let fac: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None).ok()?;
        let hbm = fac.GetImage(SIZE { cx: size, cy: size }, flags).ok()?;
        let r = hbitmap_ex(hbm);
        let _ = DeleteObject(HGDIOBJ(hbm.0));
        let (w, h, b, alpha) = r?;
        if need_alpha && !alpha {
            return None;
        }
        Some((w, h, b))
    }
}

/// Yedek zincir: "shell:" önekli ad → bayraksız → SHGetFileInfo (yol) → SHGetFileInfo (PIDL).
pub(crate) fn shell_image_fallback(path: &Path, size: i32, icon_only: bool) -> Option<(usize, usize, Vec<u8>)> {
    let s = path.to_string_lossy().to_string();
    if s.starts_with("::") {
        let alt = PathBuf::from(format!("shell:{s}"));
        if let Some(r) = factory_image(&alt, size, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK, true) {
            return Some(r);
        }
    }
    if !icon_only {
        // Küçük resim yoksa simge olarak dene
        if let Some(r) = factory_image(path, size, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK, false) {
            return Some(r);
        }
    }
    let large = size > 20;
    let size_flag = if large { SHGFI_LARGEICON } else { SHGFI_SMALLICON };
    unsafe {
        let mut sfi = SHFILEINFOW::default();
        let cb = std::mem::size_of::<SHFILEINFOW>() as u32;
        // Gerçek yol
        if !s.starts_with("::") {
            let w = wide(path.as_os_str());
            let r = SHGetFileInfoW(PCWSTR(w.as_ptr()), FILE_FLAGS_AND_ATTRIBUTES(0), Some(&mut sfi), cb, SHGFI_ICON | size_flag);
            if r != 0 && !sfi.hIcon.is_invalid() {
                let res = hicon_to_rgba(sfi.hIcon);
                let _ = DestroyIcon(sfi.hIcon);
                if res.is_some() {
                    return res;
                }
            }
        }
        // Kabuk ayrıştırma adı → PIDL
        let name = if s.starts_with("::") { format!("shell:{s}") } else { s.clone() };
        let w = wide(&name);
        let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
        if SHParseDisplayName(PCWSTR(w.as_ptr()), None, &mut pidl, 0, None).is_ok() && !pidl.is_null() {
            let mut sfi = SHFILEINFOW::default();
            let r = SHGetFileInfoW(PCWSTR(pidl as *const u16), FILE_FLAGS_AND_ATTRIBUTES(0), Some(&mut sfi), cb, SHGFI_PIDL | SHGFI_ICON | size_flag);
            ILFree(Some(pidl as *const _));
            if r != 0 && !sfi.hIcon.is_invalid() {
                let res = hicon_to_rgba(sfi.hIcon);
                let _ = DestroyIcon(sfi.hIcon);
                return res;
            }
        }
    }
    None
}

/// Belirli bir uzantı için genel simge (dosyanın var olması gerekmez).
pub fn ext_icon(ext: &str, is_dir: bool, large: bool) -> Option<(usize, usize, Vec<u8>)> {
    let name = if is_dir { "klasor".to_string() } else { format!("dosya.{ext}") };
    let w = wide(&name);
    let mut sfi = SHFILEINFOW::default();
    let attr = if is_dir { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
    let size_flag = if large { SHGFI_LARGEICON } else { SHGFI_SMALLICON };
    unsafe {
        let r = SHGetFileInfoW(
            PCWSTR(w.as_ptr()),
            attr,
            Some(&mut sfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_USEFILEATTRIBUTES | size_flag,
        );
        if r == 0 || sfi.hIcon.is_invalid() {
            return None;
        }
        let res = hicon_to_rgba(sfi.hIcon);
        let _ = DestroyIcon(sfi.hIcon);
        res
    }
}

pub unsafe fn hicon_to_rgba(icon: HICON) -> Option<(usize, usize, Vec<u8>)> {
    let mut ii = ICONINFO::default();
    unsafe { GetIconInfo(icon, &mut ii).ok()? };
    let mut res = if !ii.hbmColor.is_invalid() { unsafe { hbitmap_ex(ii.hbmColor) } } else { None };
    // Alfa kanalı olmayan eski tarz simgelerde saydamlık maskeden gelir (Windows 10'da
    // bazı klasör simgeleri böyledir; maske uygulanmazsa beyaz kare görünür).
    if let Some((w, h, buf, false)) = res.as_mut() {
        if !ii.hbmMask.is_invalid() {
            if let Some((mw, mh, mbuf, _)) = unsafe { hbitmap_ex(ii.hbmMask) } {
                if mw == *w && mh == *h {
                    for (p, m) in buf.chunks_exact_mut(4).zip(mbuf.chunks_exact(4)) {
                        if m[0] > 127 {
                            p.copy_from_slice(&[0, 0, 0, 0]);
                        } else {
                            p[3] = 255;
                        }
                    }
                }
            }
        }
    }
    let res = res.map(|(w, h, b, _)| (w, h, b));
    unsafe {
        if !ii.hbmColor.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(ii.hbmColor.0));
        }
        if !ii.hbmMask.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(ii.hbmMask.0));
        }
    }
    res
}

/// Bitmap → RGBA. Son değer: kaynakta gerçek bir alfa kanalı var mıydı?
/// (Yoksa alfa 255'e ayarlanır ve renk kanalları olduğu gibi kalır.)
unsafe fn hbitmap_ex(hbm: HBITMAP) -> Option<(usize, usize, Vec<u8>, bool)> {
    let mut bm = BITMAP::default();
    let n = unsafe {
        GetObjectW(HGDIOBJ(hbm.0), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut c_void))
    };
    if n == 0 || bm.bmWidth <= 0 || bm.bmHeight == 0 {
        return None;
    }
    let w = bm.bmWidth;
    let h = bm.bmHeight.abs();
    let mut bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut buf = vec![0u8; (w * h * 4) as usize];
    unsafe {
        let hdc = GetDC(None);
        let lines = GetDIBits(hdc, hbm, 0, h as u32, Some(buf.as_mut_ptr() as *mut c_void), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, hdc);
        if lines == 0 {
            return None;
        }
    }
    let has_alpha = buf.chunks_exact(4).any(|p| p[3] != 0);
    for p in buf.chunks_exact_mut(4) {
        p.swap(0, 2); // BGRA -> RGBA
        if !has_alpha {
            p[3] = 255;
        }
    }
    Some((w as usize, h as usize, buf, has_alpha))
}

// ---------------------------------------------------------------------------
// Sürücüler

#[derive(Clone, Debug)]
pub struct DriveInfo {
    pub root: PathBuf,
    pub label: String,
    pub fs: String,
    pub total: u64,
    pub free: u64,
    pub kind: DriveKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveKind {
    Fixed,
    Removable,
    Network,
    CdRom,
    Ram,
    Unknown,
}

impl DriveInfo {
    pub fn display(&self) -> String {
        let letter = self.root.to_string_lossy().trim_end_matches('\\').to_string();
        let label = if self.label.is_empty() {
            match self.kind {
                DriveKind::Fixed => "Yerel Disk".to_string(),
                DriveKind::Removable => "USB Sürücü".to_string(),
                DriveKind::Network => "Ağ Sürücüsü".to_string(),
                DriveKind::CdRom => "DVD Sürücüsü".to_string(),
                _ => "Sürücü".to_string(),
            }
        } else {
            self.label.clone()
        };
        format!("{label} ({letter})")
    }
}

pub fn drives() -> Vec<DriveInfo> {
    let mut out = Vec::new();
    let mask = unsafe { GetLogicalDrives() };
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let root = format!("{}:\\", (b'A' + i as u8) as char);
        let wroot = wide(&root);
        let kind = match unsafe { GetDriveTypeW(PCWSTR(wroot.as_ptr())) } {
            2 => DriveKind::Removable,
            3 => DriveKind::Fixed,
            4 => DriveKind::Network,
            5 => DriveKind::CdRom,
            6 => DriveKind::Ram,
            _ => DriveKind::Unknown,
        };
        let mut label = [0u16; 261];
        let mut fsname = [0u16; 261];
        let _ = unsafe {
            GetVolumeInformationW(PCWSTR(wroot.as_ptr()), Some(&mut label), None, None, None, Some(&mut fsname))
        };
        let (mut free, mut total) = (0u64, 0u64);
        let _ = unsafe { GetDiskFreeSpaceExW(PCWSTR(wroot.as_ptr()), Some(&mut free), Some(&mut total), None) };
        out.push(DriveInfo {
            root: PathBuf::from(root),
            label: from_wide(&label),
            fs: from_wide(&fsname),
            total,
            free,
            kind,
        });
    }
    out
}

pub fn map_network_drive() {
    unsafe {
        let _ = WNetConnectionDialog(main_hwnd(), 1 /* RESOURCETYPE_DISK */);
    }
}

pub fn disconnect_network_drive() {
    unsafe {
        let _ = WNetDisconnectDialog(Some(main_hwnd()), 1);
    }
}

// ---------------------------------------------------------------------------
// Öznitelikler, kısayollar

pub fn set_attributes(path: &Path, attrs: u32) -> Result<(), String> {
    let w = wide(path.as_os_str());
    let a = if attrs == 0 { FILE_ATTRIBUTE_NORMAL.0 } else { attrs };
    unsafe { SetFileAttributesW(PCWSTR(w.as_ptr()), FILE_FLAGS_AND_ATTRIBUTES(a)) }.map_err(|e| e.message().to_string())
}

/// `target` için `lnk` yolunda .lnk kısayolu oluşturur.
pub fn create_shortcut(target: &Path, lnk: &Path) -> Result<(), String> {
    unsafe {
        let link: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.message().to_string())?;
        let wt = wide(target.as_os_str());
        link.SetPath(PCWSTR(wt.as_ptr())).map_err(|e| e.message().to_string())?;
        if let Some(dir) = target.parent() {
            let wd = wide(dir.as_os_str());
            let _ = link.SetWorkingDirectory(PCWSTR(wd.as_ptr()));
        }
        let pf: IPersistFile = link.cast().map_err(|e| e.message().to_string())?;
        let wl = wide(lnk.as_os_str());
        pf.Save(PCWSTR(wl.as_ptr()), true).map_err(|e| e.message().to_string())
    }
}

/// Bağımsız değişkenli, simgeli ve isteğe bağlı uygulama kimlikli (AppUserModelID) kısayol oluşturur.
/// Ayrı uygulama kimliği, görev çubuğuna sabitlenen kısayolun aynı exe'nin kendi düğmesiyle birleşmemesini sağlar.
pub fn create_shortcut_ex(target: &Path, lnk: &Path, args: &str, icon: Option<&Path>, app_id: Option<&str>, description: &str) -> Result<(), String> {
    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
    use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PROPVARIANT};
    use windows::Win32::System::Variant::VT_LPWSTR;
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    let err = |e: windows::core::Error| e.message().to_string();
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(err)?;
        let wt = wide(target.as_os_str());
        link.SetPath(PCWSTR(wt.as_ptr())).map_err(err)?;
        if let Some(dir) = target.parent() {
            let wd = wide(dir.as_os_str());
            let _ = link.SetWorkingDirectory(PCWSTR(wd.as_ptr()));
        }
        let wa = wide(args);
        link.SetArguments(PCWSTR(wa.as_ptr())).map_err(err)?;
        let wdsc = wide(description);
        let _ = link.SetDescription(PCWSTR(wdsc.as_ptr()));
        if let Some(i) = icon {
            let wi = wide(i.as_os_str());
            let _ = link.SetIconLocation(PCWSTR(wi.as_ptr()), 0);
        }
        if let Some(id) = app_id {
            // InitPropVariantFromString karşılığı (bkz. jumplist): CoTaskMem kopyası, sonra PropVariantClear.
            let ps: IPropertyStore = link.cast().map_err(err)?;
            let wid = wide(id);
            let dup = SHStrDupW(PCWSTR(wid.as_ptr())).map_err(err)?;
            let mut pv = PROPVARIANT::default();
            {
                let inner = &mut *pv.Anonymous.Anonymous;
                inner.vt = VT_LPWSTR;
                inner.Anonymous.pwszVal = dup;
            }
            let r = ps.SetValue(&PKEY_AppUserModel_ID, &pv);
            let _ = PropVariantClear(&mut pv);
            r.map_err(err)?;
            ps.Commit().map_err(err)?;
        }
        let pf: IPersistFile = link.cast().map_err(err)?;
        let wl = wide(lnk.as_os_str());
        pf.Save(PCWSTR(wl.as_ptr()), true).map_err(err)
    }
}

/// "Gezgin Ara" düğmesinin uygulama kimliği: Gezgin Fare'den ayrı bir görev çubuğu düğmesi olur.
pub const SEARCH_APP_ID: &str = "GezginFare.Ara";

/// Başlat menüsüne büyüteç simgeli "Gezgin Ara" kısayolunu (`rustfare.exe --search`) koyar ve yolunu döndürür.
/// Görev çubuğuna sabitlemeyi kullanıcı yapar: Windows uygulamaların kendini sabitlemesine izin vermez.
pub fn create_search_shortcut() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("RustFare");
    std::fs::create_dir_all(&data).map_err(|e| e.to_string())?;
    let icon = data.join("gezgin-ara.ico");
    std::fs::write(&icon, include_bytes!("../../assets/search.ico")).map_err(|e| e.to_string())?;
    let programs = known_folder(&FOLDERID_Programs).ok_or("Başlat menüsü klasörü bulunamadı")?;
    let lnk = programs.join("Gezgin Ara.lnk");
    create_shortcut_ex(&exe, &lnk, "--search", Some(&icon), Some(SEARCH_APP_ID), "Gezgin Fare ile ara")?;
    Ok(lnk)
}

/// Kısayolun bağımsız değişkenleri ve uygulama kimliği.
pub fn shortcut_args_and_app_id(lnk: &Path) -> Option<(String, Option<String>)> {
    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
    use windows::Win32::System::Com::STGM_READ;
    use windows::Win32::System::Variant::VT_LPWSTR;
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let pf: IPersistFile = link.cast().ok()?;
        let wl = wide(lnk.as_os_str());
        pf.Load(PCWSTR(wl.as_ptr()), STGM_READ).ok()?;
        let mut buf = [0u16; 512];
        link.GetArguments(&mut buf).ok()?;
        let args = from_wide(&buf);
        let ps: IPropertyStore = link.cast().ok()?;
        let v = ps.GetValue(&PKEY_AppUserModel_ID).ok()?;
        let inner = &*v.Anonymous.Anonymous;
        let id = (inner.vt == VT_LPWSTR).then(|| inner.Anonymous.pwszVal.to_string().unwrap_or_default());
        Some((args, id))
    }
}

/// Bilinen kullanıcı klasörleri.
pub fn known_folder(id: &windows::core::GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s.map(PathBuf::from)
    }
}

pub fn user_folders() -> Vec<(&'static str, PathBuf)> {
    let ids: [(&str, windows::core::GUID); 6] = [
        ("Masaüstü", FOLDERID_Desktop),
        ("İndirilenler", FOLDERID_Downloads),
        ("Belgeler", FOLDERID_Documents),
        ("Resimler", FOLDERID_Pictures),
        ("Müzik", FOLDERID_Music),
        ("Videolar", FOLDERID_Videos),
    ];
    ids.iter().filter_map(|(n, id)| known_folder(id).map(|p| (*n, p))).collect()
}

/// Windows "Son kullanılanlar" klasörü (shell:recent). Testlerde `RUSTFARE_RECENT_DIR`
/// ile sahte bir klasöre yönlendirilir; böylece kullanıcının gerçek listesine dokunulmaz.
pub fn recent_folder() -> Option<PathBuf> {
    if let Some(v) = std::env::var_os("RUSTFARE_RECENT_DIR") {
        return Some(PathBuf::from(v));
    }
    known_folder(&FOLDERID_Recent)
}

/// Son kullanılanlarda gösterilecek hedef mi? Gezgin gibi yalnızca dosya sistemi öğeleri:
/// sürücü yolu (var olmalı) veya ağ yolu (yavaş olabileceğinden varlığı denetlenmez).
/// "ms-photos:…" gibi uygulama/protokol hedefleri ve göreli yollar reddedilir.
pub fn recent_target_ok(t: &Path) -> bool {
    let s = t.to_string_lossy();
    let b = s.as_bytes();
    if s.starts_with("\\\\") {
        return !s.starts_with("\\\\?\\") || t.exists();
    }
    let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/');
    drive && t.exists()
}

/// .lnk kısayolunun hedef yolunu çözer (dosyayı aramaz, ağ/UI beklemesi yapmaz).
pub fn resolve_shortcut(lnk: &Path) -> Option<PathBuf> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let pf: IPersistFile = link.cast().ok()?;
        let wl = wide(lnk.as_os_str());
        pf.Load(PCWSTR(wl.as_ptr()), STGM_READ).ok()?;
        let mut buf = [0u16; 1024];
        // SLGP_RAWPATH = 4: ortam değişkenlerini genişletmeden; 0 = standart yol
        link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
        let s = from_wide(&buf);
        if s.is_empty() {
            None
        } else {
            Some(PathBuf::from(s))
        }
    }
}

// ---------------------------------------------------------------------------
// Yerel Windows bağlam menüsü ("Daha fazla seçenek göster")

pub enum ShellEvent {
    /// Kullanıcı yerel menüden "Yeniden adlandır"ı seçti.
    Rename(PathBuf),
    /// Menüden bir komut çalıştırıldı; görünüm yenilenmeli.
    Refresh,
    Error(String),
    /// Toplu/komşulu açma başarısız oldu: dosyaları tek tek normal yolla aç.
    OpenFallback(Vec<PathBuf>),
}

struct MenuRequest {
    /// Boşsa `folder` için arka plan menüsü gösterilir.
    items: Vec<PathBuf>,
    folder: PathBuf,
    pt: POINT,
    extended: bool,
    /// Menü göstermeden varsayılan fiili (Aç) tüm öğelere tek çağrıda uygula.
    default_only: bool,
    /// Sıralama sütunu ve artan mı (görünmez klasör görünümünde uygulanır).
    sort: (PROPERTYKEY, bool),
}

thread_local! {
    /// Son "Aç" çağrısının görünmez Gezgin görünümü: açılan uygulama (ör. Fotoğraflar)
    /// komşu dosyaları bu görünümden okuyabilsin diye bir sonraki çağrıya kadar yaşar.
    static LAST_BROWSER: std::cell::RefCell<Option<IExplorerBrowser>> = const { std::cell::RefCell::new(None) };
}

static MENU_QUEUE: Mutex<VecDeque<MenuRequest>> = Mutex::new(VecDeque::new());
static SHELL_EVENTS: Mutex<Vec<ShellEvent>> = Mutex::new(Vec::new());
static SHELL_HWND: OnceLock<isize> = OnceLock::new();
static WAKER: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

thread_local! {
    static CURRENT_MENU: RefCell<Option<IContextMenu>> = const { RefCell::new(None) };
}

pub fn set_waker(f: impl Fn() + Send + Sync + 'static) {
    let _ = WAKER.set(Box::new(f));
}

fn wake() {
    if let Some(w) = WAKER.get() {
        w();
    }
}

pub fn push_event(e: ShellEvent) {
    SHELL_EVENTS.lock().unwrap().push(e);
    wake();
}

pub fn take_events() -> Vec<ShellEvent> {
    std::mem::take(&mut *SHELL_EVENTS.lock().unwrap())
}

const WM_RUN_MENU: u32 = WM_APP + 1;

extern "system" fn shell_wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR => {
            let handled = CURRENT_MENU.with(|m| {
                let m = m.borrow();
                let cm = m.as_ref()?;
                if let Ok(cm3) = cm.cast::<IContextMenu3>() {
                    let mut res = LRESULT(0);
                    if unsafe { cm3.HandleMenuMsg2(msg, wp, lp, Some(&mut res)) }.is_ok() {
                        return Some(res);
                    }
                } else if let Ok(cm2) = cm.cast::<IContextMenu2>() {
                    if unsafe { cm2.HandleMenuMsg(msg, wp, lp) }.is_ok() {
                        return Some(LRESULT(0));
                    }
                }
                None
            });
            if let Some(r) = handled {
                return r;
            }
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
        WM_RUN_MENU => {
            loop {
                let req = MENU_QUEUE.lock().unwrap().pop_front();
                let Some(req) = req else { break };
                if let Err(e) = unsafe { run_context_menu(hwnd, &req) } {
                    push_event(ShellEvent::Error(e.message().to_string()));
                }
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

fn ensure_shell_thread() -> Option<HWND> {
    if let Some(h) = SHELL_HWND.get() {
        return Some(HWND(*h as *mut c_void));
    }
    let (tx, rx) = std::sync::mpsc::channel::<isize>();
    std::thread::Builder::new()
        .name("shell-menu".into())
        .spawn(move || unsafe {
            com_init_sta();
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let cls = wide("RustFareShellHelper");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(shell_wndproc),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                ..Default::default()
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                PCWSTR(cls.as_ptr()),
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinst.into()),
                None,
            );
            let Ok(hwnd) = hwnd else {
                let _ = tx.send(0);
                return;
            };
            let _ = tx.send(hwnd.0 as isize);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        })
        .ok()?;
    let h = rx.recv().ok()?;
    if h == 0 {
        return None;
    }
    let _ = SHELL_HWND.set(h);
    Some(HWND(h as *mut c_void))
}

/// Yerel Windows bağlam menüsünü imleç konumunda gösterir.
/// `items` boşsa `folder` için klasör arka planı menüsü açılır.
pub fn show_native_menu(items: Vec<PathBuf>, folder: PathBuf, extended: bool) {
    let Some(hwnd) = ensure_shell_thread() else {
        push_event(ShellEvent::Error("Kabuk menüsü başlatılamadı".into()));
        return;
    };
    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    MENU_QUEUE.lock().unwrap().push_back(MenuRequest { items, folder, pt, extended, default_only: false, sort: (PROPERTYKEY::default(), true) });
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_RUN_MENU, WPARAM(0), LPARAM(0));
    }
}

/// Dosyaları Dosya Gezgini'nin yaptığı gibi açar: görünmez bir Gezgin klasör görünümü
/// (ExplorerBrowser) aynı klasörü aynı sıralamayla açar, dosyaları seçer ve "Aç" komutunu
/// o görünüm üzerinden çalıştırır. Böylece Fotoğraflar/Medya Oynatıcı gibi uygulamalar
/// klasördeki diğer dosyalara ok tuşlarıyla geçebilir; birden çok seçim tek pencerede
/// açılır. Öğeler `folder` içinde olmalı. Başarısız olursa normal açmaya düşülür.
pub fn open_in_view(items: Vec<PathBuf>, folder: PathBuf, sort: (PROPERTYKEY, bool)) {
    let Some(hwnd) = ensure_shell_thread() else {
        push_event(ShellEvent::OpenFallback(items));
        return;
    };
    MENU_QUEUE.lock().unwrap().push_back(MenuRequest { items, folder, pt: POINT::default(), extended: false, default_only: true, sort });
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_RUN_MENU, WPARAM(0), LPARAM(0));
    }
}

/// Görünmez Gezgin görünümünde klasörü açar, öğeleri seçer ve seçimin bağlam menüsünü döner.
/// Teşhis: RUSTFARE_OPEN_LOG ortam değişkeni bir dosya yoluysa açma adımlarını yazar.
pub fn open_log(msg: &str) {
    if let Some(p) = std::env::var_os("RUSTFARE_OPEN_LOG") {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
            let _ = writeln!(f, "{msg}");
        }
    }
}

unsafe fn view_selection_menu(hwnd: HWND, req: &MenuRequest) -> windows::core::Result<IContextMenu> {
    unsafe {
        let eb: IExplorerBrowser = CoCreateInstance(&ExplorerBrowser, None, CLSCTX_INPROC_SERVER)?;
        let rc = RECT { left: 0, top: 0, right: 800, bottom: 600 };
        let fs = FOLDERSETTINGS { ViewMode: FVM_DETAILS.0 as u32, fFlags: FWF_NOWEBVIEW.0 as u32 };
        eb.Initialize(hwnd, &rc, Some(&fs))?;
        // Önceki görünümü şimdi kapat (yeni çağrı onun yerini alır).
        if let Some(old) = LAST_BROWSER.with(|b| b.borrow_mut().replace(eb.clone())) {
            let _ = old.Destroy();
        }
        let _ = eb.SetOptions(EBO_NOTRAVELLOG | EBO_NOWRAPPERWINDOW);
        let wf = wide(req.folder.as_os_str());
        let pidl = ILCreateFromPathW(PCWSTR(wf.as_ptr()));
        if pidl.is_null() {
            return Err(windows::core::Error::from(E_FAIL));
        }
        let r = eb.BrowseToIDList(pidl, 0 /* SBSP_ABSOLUTE */);
        ILFree(Some(pidl));
        r?;
        let fv: IFolderView2 = eb.GetCurrentView()?;
        if req.sort.0 != PROPERTYKEY::default() {
            let dir = if req.sort.1 { SORT_ASCENDING } else { SORT_DESCENDING };
            let _ = fv.SetSortColumns(&[SORTCOLUMN { propkey: req.sort.0, direction: dir }]);
        }
        let full: Vec<*mut ITEMIDLIST> = req.items.iter().map(|p| ILCreateFromPathW(PCWSTR(wide(p.as_os_str()).as_ptr()))).collect();
        let child: Vec<*const ITEMIDLIST> = full.iter().filter(|p| !p.is_null()).map(|p| ILFindLastID(*p) as *const _).collect();
        // Görünüm klasörü arka planda listeler: öğeler görünene dek mesaj pompala (en çok 3 sn).
        let want = child.len() as i32;
        let flags = (SVSI_SELECT.0 | SVSI_DESELECTOTHERS.0 | SVSI_FOCUSED.0 | SVSI_ENSUREVISIBLE.0) as u32;
        let t0 = std::time::Instant::now();
        let mut ok = false;
        while t0.elapsed() < std::time::Duration::from_secs(3) {
            // İlk öğe odaklanır ve diğer seçimleri temizler; kalanlar seçime eklenir.
            let first = want > 0 && fv.SelectAndPositionItems(1, child.as_ptr(), None, flags).is_ok();
            let rest = first && child[1..].iter().all(|c| fv.SelectAndPositionItems(1, c, None, SVSI_SELECT.0 as u32).is_ok());
            if rest && fv.ItemCount(SVGIO_SELECTION).unwrap_or(0) == want {
                ok = true;
                break;
            }
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        for p in full {
            if !p.is_null() {
                ILFree(Some(p));
            }
        }
        open_log(&format!("görünüm: seçim ok={ok} öğe={} süre={:?} sayı={:?}", want, t0.elapsed(), fv.ItemCount(SVGIO_ALLVIEW)));
        if !ok {
            return Err(windows::core::Error::from(E_FAIL));
        }
        let sv: IShellView = fv.cast()?;
        let cm: IContextMenu = sv.GetItemObject(SVGIO_SELECTION)?;
        // Açılan uygulama komşu dosyaları "site" üzerinden klasör görünümünden sorgular
        // (SID_SFolderView). Gezgin tarayıcısı bu hizmeti sağlar.
        if let Ok(ows) = cm.cast::<windows::Win32::System::Ole::IObjectWithSite>() {
            let r = ows.SetSite(&eb);
            open_log(&format!("site: {r:?}"));
        }
        Ok(cm)
    }
}

unsafe fn run_context_menu(hwnd: HWND, req: &MenuRequest) -> windows::core::Result<()> {
    let cm: IContextMenu = unsafe {
        if req.default_only {
            match view_selection_menu(hwnd, req) {
                Ok(cm) => cm,
                Err(e) => {
                    open_log(&format!("görünüm hatası: {e:?}"));
                    push_event(ShellEvent::OpenFallback(req.items.clone()));
                    return Err(e);
                }
            }
        } else if req.items.is_empty() {
            let w = wide(req.folder.as_os_str());
            let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None)?;
            let sf: IShellFolder = item.BindToHandler(None, &BHID_SFObject)?;
            sf.CreateViewObject(hwnd)?
        } else {
            let arr = shell_item_array(&req.items)?;
            arr.BindToHandler(None, &BHID_SFUIObject)?
        }
    };
    let menu = unsafe { CreatePopupMenu()? };
    let mut flags = CMF_NORMAL | CMF_EXPLORE | CMF_CANRENAME;
    if req.extended {
        flags |= CMF_EXTENDEDVERBS;
    }
    if req.default_only {
        flags = CMF_DEFAULTONLY;
    }
    const FIRST: u32 = 1;
    unsafe { cm.QueryContextMenu(menu, 0, FIRST, 0x7FFF, flags).ok()? };
    CURRENT_MENU.with(|m| *m.borrow_mut() = Some(cm.clone()));
    let cmd = if req.default_only {
        let d = unsafe { GetMenuDefaultItem(menu, 0, GET_MENU_DEFAULT_ITEM_FLAGS(0)) };
        if d == u32::MAX {
            push_event(ShellEvent::OpenFallback(req.items.clone()));
            -1
        } else {
            d as i32
        }
    } else { unsafe {
        let _ = SetForegroundWindow(hwnd);
        let c = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, req.pt.x, req.pt.y, hwnd, None);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        c.0
    } };
    let result = if cmd >= FIRST as i32 {
        let id = (cmd as u32 - FIRST) as usize;
        let mut verb = [0u16; 128];
        let verb_s = unsafe {
            if cm.GetCommandString(id, GCS_VERBW, None, PSTR(verb.as_mut_ptr() as *mut u8), verb.len() as u32).is_ok() {
                from_wide(&verb)
            } else {
                String::new()
            }
        };
        if verb_s.eq_ignore_ascii_case("rename") && req.items.len() == 1 {
            push_event(ShellEvent::Rename(req.items[0].clone()));
            Ok(())
        } else {
            let wdir = wide(req.folder.as_os_str());
            let owner = if main_hwnd().0.is_null() { hwnd } else { main_hwnd() };
            let info = CMINVOKECOMMANDINFOEX {
                cbSize: std::mem::size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                fMask: 0x4000 /* CMIC_MASK_UNICODE */ | CMIC_MASK_PTINVOKE,
                hwnd: owner,
                lpVerb: PCSTR(id as *const u8),
                lpVerbW: PCWSTR(id as *const u16),
                lpDirectory: PCSTR::null(),
                lpDirectoryW: PCWSTR(wdir.as_ptr()),
                nShow: SW_SHOWNORMAL.0,
                ptInvoke: req.pt,
                ..Default::default()
            };
            let r = unsafe { cm.InvokeCommand(&info as *const _ as *const CMINVOKECOMMANDINFO) };
            if req.default_only {
                open_log(&format!("çağrı: komut={id} sonuç={r:?}"));
                if r.is_err() {
                    push_event(ShellEvent::OpenFallback(req.items.clone()));
                }
            } else {
                push_event(ShellEvent::Refresh);
            }
            r
        }
    } else {
        Ok(())
    };
    CURRENT_MENU.with(|m| *m.borrow_mut() = None);
    unsafe {
        let _ = DestroyMenu(menu);
    }
    result
}

// ---------------------------------------------------------------------------
// Ana pencere alt sınıflaması: Ctrl+V'yi güvenilir biçimde yakalar.
// (egui, panoda metin yoksa Ctrl+V için hiçbir olay üretmez.)

static PASTE_REQ: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

unsafe extern "system" fn main_subclass(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    if msg == WM_KEYDOWN && wp.0 == 0x56 {
        use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
        let (ctrl, shift, alt) = unsafe { (GetKeyState(VK_CONTROL) < 0, GetKeyState(VK_SHIFT) < 0, GetKeyState(VK_MENU) < 0) };
        if ctrl && !alt {
            PASTE_REQ.store(if shift { 2 } else { 1 }, std::sync::atomic::Ordering::SeqCst);
            wake();
        }
    }
    if msg == WM_SETTINGCHANGE {
        let before = SYSTEM_DARK.load(std::sync::atomic::Ordering::Relaxed);
        if before != 0 && read_system_dark() != (before == 2) {
            wake();
        }
    }
    if msg != 0 && msg == EXIT_MSG.load(std::sync::atomic::Ordering::Relaxed) {
        crate::platform::tray::request_exit();
        return LRESULT(0);
    }
    if msg == WM_COPYDATA {
        // Başka bir RustFare süreci (ör. bir klasöre çift tıklama) yol gönderdi.
        let cds = unsafe { &*(lp.0 as *const windows::Win32::System::DataExchange::COPYDATASTRUCT) };
        if cds.dwData == COPYDATA_OPEN && !cds.lpData.is_null() {
            let n = cds.cbData as usize / 2;
            let w = unsafe { std::slice::from_raw_parts(cds.lpData as *const u16, n) };
            let req = String::from_utf16_lossy(w).trim_end_matches('\0').to_string();
            if req == SEARCH_REQUEST || req.starts_with(&format!("{SEARCH_REQUEST}:")) || req == crate::shell::OFF_REQUEST {
                // "Gezgin Ara" düğmesi ve görev çubuğu istekleri: ana pencere tepside kalır.
                queue_open_request(&req);
                return LRESULT(1);
            }
            OPEN_REQ.lock().unwrap().push(req);
            unsafe {
                // Tepside çalışıyorsa pencereyi geri getir.
                crate::platform::tray::unhide();
                if !IsWindowVisible(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_SHOW);
                }
                if IsIconic(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                }
                let _ = SetForegroundWindow(hwnd);
            }
            wake();
            return LRESULT(1);
        }
    }
    if TITLEBAR_ON.load(std::sync::atomic::Ordering::Relaxed) {
        if let Some(r) = unsafe { titlebar_proc(hwnd, msg, wp, lp) } {
            return r;
        }
    }
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

// ---------------------------------------------------------------------------
// Tek pencere: klasör açılırken RustFare zaten çalışıyorsa yeni süreç başlatmak
// yerine yol çalışan pencereye gönderilir (yeni sekme olarak açılır). Böylece ilk
// açılıştan sonraki klasör açmalar anında olur.

const COPYDATA_OPEN: usize = 0x5246_4F50;
const MAIN_PROP: &str = "RustFare.MainWindow";
static OPEN_REQ: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Çalışan Gezgin Fare'ye "arama penceresini aç" isteği (`--search`); bir dosya yolu olamaz.
pub const SEARCH_REQUEST: &str = "::gezgin-ara";

/// Bu süreçte işlenecek bir açma isteği ekler (ilk açılışta `--search` için) ve arayüzü uyandırır.
pub fn queue_open_request(req: &str) {
    OPEN_REQ.lock().unwrap().push(req.to_string());
    wake();
}

/// Ana pencereyi işaretler (diğer süreçler bu işaretle bulur).
static EXIT_MSG: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn mark_main_window(hwnd: isize) {
    EXIT_MSG.store(exit_message_id(), std::sync::atomic::Ordering::Relaxed);
    // Test örnekleri kendini ana pencere olarak işaretlemez: kullanıcının açtığı klasörler
    // yanlışlıkla bir test penceresine iletilmesin.
    if std::env::var_os("RUSTFARE_NO_SINGLE_INSTANCE").is_some() {
        return;
    }
    let w = wide(MAIN_PROP);
    unsafe {
        let _ = SetPropW(HWND(hwnd as *mut c_void), PCWSTR(w.as_ptr()), Some(HANDLE(1 as *mut c_void)));
    }
}

/// Ana pencereyi öne getirir (başka bir uygulama öndeyken de: ön plan iş parçacığına geçici bağlanır).
pub fn bring_main_to_front() {
    bring_to_front(main_hwnd().0 as isize);
}

/// Bu sürecin `hwnd` penceresini öne getirir (arama penceresi gibi ikincil pencereler için de).
pub fn bring_to_front(hwnd: isize) {
    let h = HWND(hwnd as *mut c_void);
    if h.0.is_null() {
        return;
    }
    unsafe {
        use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let fg = GetForegroundWindow();
        let fg_thread = GetWindowThreadProcessId(fg, None);
        let me = GetCurrentThreadId();
        // Yanıt vermeyen pencereye bağlanan iş parçacığı onunla birlikte takılır.
        let attached = fg_thread != 0 && fg_thread != me && !IsHungAppWindow(fg).as_bool() && AttachThreadInput(me, fg_thread, true).as_bool();
        // Windows, son girişi alan sürecin öne geçmesine izin verir: kullanılmayan F24 tuşuna
        // bir an bas-bırak (hiçbir uygulamada karşılığı yoktur).
        {
            use windows::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYEVENTF_KEYUP};
            keybd_event(0x87, 0, Default::default(), 0);
            keybd_event(0x87, 0, KEYEVENTF_KEYUP, 0);
        }
        let _ = BringWindowToTop(h);
        let ok = SetForegroundWindow(h).as_bool();
        if attached {
            let _ = AttachThreadInput(me, fg_thread, false);
        }
        open_log(&format!("öne getir: önceki={:?} bağlandı={attached} sonuç={ok} şimdi_önde={}", fg.0, GetForegroundWindow() == h));
    }
}

pub fn take_open_requests() -> Vec<String> {
    std::mem::take(&mut *OPEN_REQ.lock().unwrap())
}

/// Çalışan bir RustFare penceresi varsa `path`'i ona gönderir ve true döner.
pub fn forward_to_running(path: &str) -> bool {
    use windows::Win32::System::DataExchange::COPYDATASTRUCT;
    struct Found(Option<HWND>);
    extern "system" fn cb(h: HWND, lp: LPARAM) -> BOOL {
        let f = unsafe { &mut *(lp.0 as *mut Found) };
        let name = wide(MAIN_PROP);
        let p = unsafe { GetPropW(h, PCWSTR(name.as_ptr())) };
        if !p.0.is_null() {
            f.0 = Some(h);
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut found = Found(None);
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut found as *mut Found as isize));
    }
    let Some(h) = found.0 else { return false };
    let data: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    let cds = COPYDATASTRUCT { dwData: COPYDATA_OPEN, cbData: (data.len() * 2) as u32, lpData: data.as_ptr() as *mut c_void };
    unsafe {
        // Çalışan pencerenin öne gelebilmesi için ön plan iznini ver.
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let _ = AllowSetForegroundWindow(pid);
        let mut res = 0usize;
        let r = SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), LPARAM(&cds as *const _ as isize), SMTO_ABORTIFHUNG, 3000, Some(&mut res));
        r.0 != 0 && res == 1
    }
}

/// Ana pencereye klavye alt sınıfını takar (pencerenin iş parçacığından çağrılmalı).
pub fn install_key_hook(hwnd: isize) {
    unsafe {
        let _ = SetWindowSubclass(HWND(hwnd as *mut c_void), Some(main_subclass), 0x5246, 0);
    }
}

// ---------------------------------------------------------------------------
// Özel başlık çubuğu (Windows 11 Gezgini gibi: sekmeler başlık çubuğunda).
//
// WM_NCCALCSIZE ile Windows'un başlık alanı istemci alanına katılır; yeniden
// boyutlandırma kenarlıkları, gölge, Aero Snap ve sistem menüsü korunur.
// WM_NCHITTEST ile sekme şeridinin boş kısımları "başlık" (sürükleme, çift tıkla
// büyütme), büyüt düğmesi HTMAXBUTTON (Windows 11 yaslama düzenleri menüsü) olur.

use std::sync::atomic::{AtomicBool as AB, AtomicU8 as AU8, Ordering as O};

static TITLEBAR_ON: AB = AB::new(false);
/// 0: yok, 1: büyüt düğmesi üzerinde, 2: büyüt düğmesine basılı
static MAX_BTN_STATE: AU8 = AU8::new(0);

#[derive(Default, Clone)]
pub struct TitleRegions {
    /// İstemci koordinatlarında (fiziksel piksel) sürüklenebilir alanlar.
    pub drag: Vec<RECT>,
    pub max_button: Option<RECT>,
}

static TITLE_REGIONS: Mutex<TitleRegions> = Mutex::new(TitleRegions { drag: Vec::new(), max_button: None });

pub fn set_title_regions(r: TitleRegions) {
    *TITLE_REGIONS.lock().unwrap() = r;
}

/// Yalnızca bayrağı ayarlar (çerçeve `apply_frame_and_placement` ile uygulanır).
pub fn set_titlebar_flag(on: bool) {
    TITLEBAR_ON.store(on, O::Relaxed);
}

pub fn max_button_state() -> u8 {
    MAX_BTN_STATE.load(O::Relaxed)
}

pub fn is_maximized() -> bool {
    let h = main_hwnd();
    !h.0.is_null() && unsafe { IsZoomed(h).as_bool() }
}

pub fn toggle_maximize() {
    let h = main_hwnd();
    if h.0.is_null() {
        return;
    }
    unsafe {
        let _ = ShowWindow(h, if IsZoomed(h).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
    }
}

/// Pencere kenarlığı kalınlığı. DPI'ye duyarlı işlevler (Windows 10 1607+) çalışma anında
/// yüklenir: doğrudan bağlansaydı daha eski Windows 10 sürümlerinde exe hiç başlamazdı.
fn resize_border(hwnd: HWND) -> i32 {
    use windows::Win32::System::LibraryLoader::GetProcAddress;
    type DpiForWindow = unsafe extern "system" fn(HWND) -> u32;
    type MetricsForDpi = unsafe extern "system" fn(i32, u32) -> i32;
    unsafe {
        let user32 = GetModuleHandleW(windows::core::w!("user32.dll")).unwrap_or_default();
        let f1 = GetProcAddress(user32, windows::core::s!("GetDpiForWindow"));
        let f2 = GetProcAddress(user32, windows::core::s!("GetSystemMetricsForDpi"));
        match (f1, f2) {
            (Some(f1), Some(f2)) => {
                let dpi_for_window: DpiForWindow = std::mem::transmute(f1);
                let metrics: MetricsForDpi = std::mem::transmute(f2);
                let dpi = dpi_for_window(hwnd);
                metrics(SM_CXPADDEDBORDER.0, dpi) + metrics(SM_CYSIZEFRAME.0, dpi)
            }
            _ => GetSystemMetrics(SM_CXPADDEDBORDER) + GetSystemMetrics(SM_CYSIZEFRAME),
        }
    }
}

/// Özel başlık çubuğunu açar/kapatır.
pub fn set_custom_titlebar(on: bool) {
    TITLEBAR_ON.store(on, O::Relaxed);
    apply_frame_and_placement(None);
}

/// Pencere yerleşimi: (normal dış dikdörtgen [sol, üst, sağ, alt], büyütülmüş mü).
pub fn window_placement() -> Option<([i32; 4], bool)> {
    let h = main_hwnd();
    if h.0.is_null() {
        return None;
    }
    let mut wp = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe { GetWindowPlacement(h, &mut wp).ok()? };
    let r = wp.rcNormalPosition;
    Some(([r.left, r.top, r.right, r.bottom], wp.showCmd == SW_SHOWMAXIMIZED.0 as u32))
}

/// Çerçeve değişikliğini uygular ve pencereyi (kayıtlı yerleşime veya aynı boyuta)
/// gerçekten yeniden boyutlandırır; böylece çizim yüzeyi yeni istemci alanına uyar.
/// Arka plan iş parçacığından yapılır: iletiler egui karesinin dışında, normal
/// kuyrukta işlenir.
pub fn apply_frame_and_placement(saved: Option<([i32; 4], bool)>) {
    let h = main_hwnd();
    if h.0.is_null() {
        return;
    }
    let hv = h.0 as isize;
    std::thread::spawn(move || unsafe {
        let h = HWND(hv as *mut c_void);
        // eframe pencereyi ilk kareler çizildikten sonra görünür yapar; önce onu bekle.
        for _ in 0..100 {
            if IsWindowVisible(h).as_bool() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        std::thread::sleep(std::time::Duration::from_millis(80));
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_FRAMECHANGED | flags);
        match saved {
            Some((r, max)) => {
                let mut wp = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                let _ = GetWindowPlacement(h, &mut wp);
                wp.rcNormalPosition = RECT { left: r[0], top: r[1], right: r[2], bottom: r[3] };
                wp.showCmd = if max { SW_SHOWMAXIMIZED.0 as u32 } else { SW_SHOWNORMAL.0 as u32 };
                let _ = SetWindowPlacement(h, &wp);
                if !max {
                    nudge(h);
                }
            }
            None => {
                if IsZoomed(h).as_bool() {
                    // Büyütülmüş pencerede boyutu oynatmak yerine geri yükleyip yeniden büyüt.
                    let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                    let _ = ShowWindow(h, SW_MAXIMIZE);
                } else {
                    nudge(h);
                }
            }
        }
        wake();
    });
}

/// Pencereyi 1 piksel büyütüp geri alır: gerçek bir boyut değişikliği, OpenGL
/// çizim yüzeyinin yeni istemci alanına göre yeniden oluşturulmasını sağlar.
unsafe fn nudge(h: HWND) {
    let mut rc = RECT::default();
    unsafe {
        let _ = GetWindowRect(h, &mut rc);
        let (w, hh) = (rc.right - rc.left, rc.bottom - rc.top);
        let z = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
        let _ = SetWindowPos(h, None, 0, 0, w + 1, hh, z);
        std::thread::sleep(std::time::Duration::from_millis(30));
        let _ = SetWindowPos(h, None, 0, 0, w, hh, z);
    }
}

fn lparam_point(lp: LPARAM) -> POINT {
    POINT { x: (lp.0 & 0xFFFF) as i16 as i32, y: ((lp.0 >> 16) & 0xFFFF) as i16 as i32 }
}

fn in_rect(r: &RECT, p: &POINT) -> bool {
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}

unsafe fn titlebar_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT};
    const HT_CLIENT: usize = 1;
    const HT_CAPTION: usize = 2;
    const HT_MAXBUTTON: usize = 9;
    const HT_TOP: usize = 12;
    const HT_TOPLEFT: usize = 13;
    const HT_TOPRIGHT: usize = 14;
    match msg {
        WM_NCCALCSIZE if wp.0 != 0 => {
            let params = unsafe { &mut *(lp.0 as *mut NCCALCSIZE_PARAMS) };
            let top = params.rgrc[0].top;
            unsafe { DefSubclassProc(hwnd, msg, wp, lp) };
            // Başlık alanını istemciye kat; büyütülmüşken ekran dışına taşan kenarlığı çıkar.
            params.rgrc[0].top = top + if unsafe { IsZoomed(hwnd).as_bool() } { resize_border(hwnd) } else { 0 };
            Some(LRESULT(0))
        }
        WM_NCHITTEST => {
            let r = unsafe { DefSubclassProc(hwnd, msg, wp, lp) };
            if r.0 as usize != HT_CLIENT {
                return Some(r);
            }
            let mut p = lparam_point(lp);
            unsafe {
                let _ = ScreenToClient(hwnd, &mut p);
            }
            let regions = TITLE_REGIONS.lock().unwrap().clone();
            if let Some(b) = &regions.max_button {
                if in_rect(b, &p) {
                    return Some(LRESULT(HT_MAXBUTTON as isize));
                }
            }
            let maximized = unsafe { IsZoomed(hwnd).as_bool() };
            let border = resize_border(hwnd);
            if !maximized && p.y < border {
                let mut rc = RECT::default();
                unsafe {
                    let _ = GetClientRect(hwnd, &mut rc);
                }
                return Some(LRESULT(if p.x < border * 2 {
                    HT_TOPLEFT
                } else if p.x >= rc.right - border * 2 {
                    HT_TOPRIGHT
                } else {
                    HT_TOP
                } as isize));
            }
            if regions.drag.iter().any(|d| in_rect(d, &p)) {
                return Some(LRESULT(HT_CAPTION as isize));
            }
            Some(r)
        }
        WM_NCMOUSEMOVE => {
            let st = if wp.0 == HT_MAXBUTTON { if MAX_BTN_STATE.load(O::Relaxed) == 2 { 2 } else { 1 } } else { 0 };
            if MAX_BTN_STATE.swap(st, O::Relaxed) != st {
                wake();
            }
            let mut t = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE | TME_NONCLIENT,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            unsafe {
                let _ = TrackMouseEvent(&mut t);
            }
            None
        }
        WM_NCMOUSELEAVE | WM_MOUSEMOVE => {
            if MAX_BTN_STATE.swap(0, O::Relaxed) != 0 {
                wake();
            }
            None
        }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if wp.0 == HT_MAXBUTTON => {
            MAX_BTN_STATE.store(2, O::Relaxed);
            wake();
            Some(LRESULT(0))
        }
        WM_NCLBUTTONUP if wp.0 == HT_MAXBUTTON => {
            let was_pressed = MAX_BTN_STATE.swap(1, O::Relaxed) == 2;
            if was_pressed {
                unsafe {
                    let _ = ShowWindow(hwnd, if IsZoomed(hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
                }
            }
            wake();
            Some(LRESULT(0))
        }
        _ => None,
    }
}

/// 0: yok, 1: yapıştır, 2: kısayol yapıştır
pub fn take_paste_request() -> u8 {
    PASTE_REQ.swap(0, std::sync::atomic::Ordering::SeqCst)
}

// ---------------------------------------------------------------------------
// Dışarıya sürükle-bırak (OLE). Kabuğun veri nesnesi kullanılır; böylece hedef
// (Gezgin, masaüstü, e-posta, tarayıcı, Word...) dosyaları normal bir Gezgin
// sürüklemesi gibi alır, küçük resimli sürükleme görüntüsü de kabukça çizilir.

/// Seçili dosyaları başka uygulamalara sürükler. Bırakılana veya iptal edilene
/// kadar bekler. Dönen değer: 0 = iptal, 1 = kopyalandı, 2 = taşındı, 4 = kısayol.
pub fn drag_out(paths: &[PathBuf]) -> Result<u32, String> {
    use windows::Win32::System::Ole::{IDropSource, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE};
    if paths.is_empty() {
        return Ok(0);
    }
    unsafe {
        let arr = shell_item_array(paths).map_err(|e| e.message().to_string())?;
        let dobj: IDataObject = arr.BindToHandler(None, &BHID_DataObject).map_err(|e| e.message().to_string())?;
        let hwnd = main_hwnd();
        let owner = if hwnd.0.is_null() { None } else { Some(hwnd) };
        match SHDoDragDrop(owner, &dobj, None::<&IDropSource>, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK) {
            Ok(eff) => Ok(eff.0),
            // DRAGDROP_S_CANCEL başarı kodu olarak da gelebilir
            Err(e) if e.code().0 == 0x0004_0101 => Ok(0),
            Err(e) => Err(e.message().to_string()),
        }
    }
}

/// Fare sol tuşu şu an basılı mı (gerçek donanım durumu)?
pub fn left_button_down() -> bool {
    key_down(0x01)
}

// ---------------------------------------------------------------------------
// Pencere efektleri: saydamlık, Mica/Akrilik arka plan, koyu başlık çubuğu.

/// Tüm pencerenin opaklığı (0.2–1.0).
pub fn set_window_opacity(opacity: f32) {
    let hwnd = main_hwnd();
    if hwnd.0.is_null() {
        return;
    }
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let layered = WS_EX_LAYERED.0 as isize;
        if opacity >= 0.999 {
            if ex & layered != 0 {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex & !layered);
            }
        } else {
            if ex & layered == 0 {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | layered);
            }
            let a = (opacity.clamp(0.2, 1.0) * 255.0).round() as u8;
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), a, LWA_ALPHA);
        }
    }
}

/// Açılış animasyonu: pencere DWM ile gizlenir (cloak); hazır olunca tamamen saydam
/// olarak gösterilip hedef opaklığa yumuşakça (≈200 ms, yavaşlayarak) çıkarılır.
/// (Pencere kütüphanesi görünür olurken katmanlı stili sıfırladığından, stil
/// pencere görünür olduktan sonra yeniden uygulanır.)
pub fn fade_in(target: f32) {
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};
    let hwnd = main_hwnd();
    if hwnd.0.is_null() {
        return;
    }
    let hv = hwnd.0 as isize;
    const DWMWA_CLOAK: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(13);
    let cloak = |h: HWND, on: bool| unsafe {
        let v: i32 = on as i32;
        let _ = DwmSetWindowAttribute(h, DWMWA_CLOAK, &v as *const i32 as *const c_void, 4);
    };
    cloak(hwnd, true);
    std::thread::spawn(move || unsafe {
        let h = HWND(hv as *mut c_void);
        for _ in 0..1500 {
            if IsWindowVisible(h).as_bool() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        // Çerçeve/yerleşim düzeltmeleri (apply_frame_and_placement) bitsin; pencere gizli kalır.
        std::thread::sleep(std::time::Duration::from_millis(130));
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        SetWindowLongPtrW(h, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as isize);
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA);
        cloak(h, false);
        const STEPS: u32 = 14;
        for i in 1..=STEPS {
            let t = i as f32 / STEPS as f32;
            let eased = 1.0 - (1.0 - t).powi(3);
            let a = (target.clamp(0.2, 1.0) * eased * 255.0).round() as u8;
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), a, LWA_ALPHA);
            std::thread::sleep(std::time::Duration::from_millis(14));
        }
        set_window_opacity(target);
    });
}

/// Windows 11 sistem arka planı: 1 = yok, 2 = Mica, 3 = Akrilik, 4 = Mica Alt (sekmeli).
pub fn set_backdrop(kind: i32) {
    use windows::Win32::Graphics::Dwm::{DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE};
    use windows::Win32::UI::Controls::MARGINS;
    let hwnd = main_hwnd();
    if hwnd.0.is_null() || !supports_backdrop() {
        return;
    }
    unsafe {
        // Özel başlık çubuğunda çerçeve istemci alanına genişletilmez: genişletilirse
        // Windows kendi küçült/büyüt/kapat düğmelerini de çizer ve bunlar saydam başlık
        // şeridinin altından görünür. Arka plan efekti genişletme olmadan da çalışır.
        let extend = kind > 1 && !TITLEBAR_ON.load(O::Relaxed);
        let m = if extend {
            MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 }
        } else {
            MARGINS::default()
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &m);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, &kind as *const i32 as *const c_void, 4);
    }
}

/// Windows derleme numarası (Windows 10: 10240–19045, Windows 11: 22000+).
pub fn windows_build() -> u32 {
    use std::sync::OnceLock;
    use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
    static BUILD: OnceLock<u32> = OnceLock::new();
    *BUILD.get_or_init(|| {
        #[link(name = "ntdll")]
        extern "system" {
            fn RtlGetVersion(info: *mut OSVERSIONINFOW) -> i32;
        }
        let mut v = OSVERSIONINFOW { dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32, ..Default::default() };
        unsafe { RtlGetVersion(&mut v) };
        v.dwBuildNumber
    })
}

pub fn is_win11() -> bool {
    windows_build() >= 22000
}

/// Mica / Akrilik sistem arka planı (DWMWA_SYSTEMBACKDROP_TYPE) Windows 11 22H2 (22621) ister.
pub fn supports_backdrop() -> bool {
    windows_build() >= 22621
}

pub fn set_dark_titlebar(dark: bool) {
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
    let hwnd = main_hwnd();
    if hwnd.0.is_null() {
        return;
    }
    let v: i32 = dark as i32;
    unsafe {
        // Windows 10 1809–1909'da öznitelik numarası 19'dur; 2004 ve sonrasında 20.
        let attr = if windows_build() < 19041 { windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(19) } else { DWMWA_USE_IMMERSIVE_DARK_MODE };
        let _ = DwmSetWindowAttribute(hwnd, attr, &v as *const i32 as *const c_void, 4);
    }
}

// ---------------------------------------------------------------------------
// Kabuk ad alanı: Gezgin'in gezinti bölmesindeki öğeler (OneDrive, Ağ, Linux,
// Galeri, Dropbox / Google Drive gibi bulut sağlayıcıları) ve sanal klasörler.

pub const NETWORK_PARSE: &str = "::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}";
pub const LINUX_PARSE: &str = "::{B2B4A4D1-2754-4140-A2EB-9A76D9D7CDC6}";
pub const GALLERY_PARSE: &str = "::{E88865EA-0E1C-4E20-9AA6-EDCD0212C87C}";
const THISPC_GUID: &str = "{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
const BIN_GUID: &str = "{645FF040-5081-101B-9F08-00AA002F954E}";
const HOME_GUID: &str = "{F874310E-B6B7-47DC-BC84-B9E6B38F5903}";

#[derive(Clone, Debug)]
pub struct ShellChild {
    pub name: String,
    /// Kabuk ayrıştırma adı (her zaman var).
    pub parse: String,
    /// Dosya sistemi yolu (sanal öğelerde yok).
    pub fs: Option<PathBuf>,
    pub folder: bool,
    pub hidden: bool,
    pub size: u64,
    pub modified: Option<std::time::SystemTime>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum NavKind {
    OneDrive,
    Gallery,
    Network,
    Linux,
    Other,
}

#[derive(Clone, Debug)]
pub struct NavItem {
    pub title: String,
    pub parse: String,
    pub fs: Option<PathBuf>,
    pub kind: NavKind,
}

unsafe fn take_pwstr(p: windows::core::PWSTR) -> String {
    let s = unsafe { p.to_string().unwrap_or_default() };
    unsafe { CoTaskMemFree(Some(p.0 as *const c_void)) };
    s
}

fn filetime_to_system(ft: FILETIME) -> Option<std::time::SystemTime> {
    let t = ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64;
    if t < 116_444_736_000_000_000 {
        return None;
    }
    Some(std::time::UNIX_EPOCH + std::time::Duration::from_nanos((t - 116_444_736_000_000_000) * 100))
}

unsafe fn describe(item: &IShellItem) -> Option<ShellChild> {
    use windows::Win32::Storage::EnhancedStorage::{PKEY_DateModified, PKEY_Size};
    use windows::Win32::System::SystemServices::{SFGAO_FILESYSTEM, SFGAO_FOLDER, SFGAO_HIDDEN, SFGAO_STREAM};
    unsafe {
        let name = take_pwstr(item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?);
        let parse = take_pwstr(item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).ok()?);
        let attrs = item.GetAttributes(SFGAO_FOLDER | SFGAO_FILESYSTEM | SFGAO_STREAM | SFGAO_HIDDEN).unwrap_or_default();
        let fs = if attrs.0 & SFGAO_FILESYSTEM.0 != 0 {
            item.GetDisplayName(SIGDN_FILESYSPATH).ok().map(|p| PathBuf::from(take_pwstr(p)))
        } else {
            None
        };
        // Zip gibi "klasör + akış" öğeleri dosya sayılır.
        let folder = attrs.0 & SFGAO_FOLDER.0 != 0 && attrs.0 & SFGAO_STREAM.0 == 0;
        let (mut size, mut modified) = (0, None);
        if let Ok(i2) = item.cast::<IShellItem2>() {
            size = i2.GetUInt64(&PKEY_Size).unwrap_or(0);
            modified = i2.GetFileTime(&PKEY_DateModified).ok().and_then(filetime_to_system);
        }
        Some(ShellChild { name, parse, fs, folder, hidden: attrs.0 & SFGAO_HIDDEN.0 != 0, size, modified })
    }
}

unsafe fn enum_children(folder: &IShellItem, limit: usize) -> windows::core::Result<Vec<IShellItem>> {
    let en: IEnumShellItems = unsafe { folder.BindToHandler(None, &BHID_EnumItems)? };
    let mut out = Vec::new();
    loop {
        let mut buf: [Option<IShellItem>; 32] = std::array::from_fn(|_| None);
        let mut got = 0u32;
        let _ = unsafe { en.Next(&mut buf, Some(&mut got)) };
        if got == 0 {
            break;
        }
        out.extend(buf.into_iter().take(got as usize).flatten());
        if out.len() >= limit {
            break;
        }
    }
    Ok(out)
}

/// Sanal bir kabuk klasörünün (Ağ, Linux, Galeri, \\BİLGİSAYAR...) içeriği.
/// Arka plan iş parçacığından çağrılmalı (ağ taraması saniyeler sürebilir).
pub fn shell_children(parse: &str) -> Result<Vec<ShellChild>, String> {
    com_init_sta();
    let w = wide(parse);
    unsafe {
        let folder: IShellItem = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None).map_err(|e| e.message().to_string())?;
        let items = enum_children(&folder, 100_000).map_err(|e| e.message().to_string())?;
        Ok(items.iter().filter_map(|i| describe(i)).collect())
    }
}

/// Gezinti bölmesine sabitlenmiş ad alanı öğeleri (System.IsPinnedToNameSpaceTree).
/// Giriş, Bu bilgisayar ve Geri Dönüşüm Kutusu ayrı gösterildiği için dışarıda bırakılır.
pub fn nav_namespace_items() -> Vec<NavItem> {
    use windows::Win32::Storage::EnhancedStorage::PKEY_IsPinnedToNameSpaceTree;
    com_init_sta();
    let mut out = Vec::new();
    unsafe {
        // Boş ITEMIDLIST = Masaüstü (ad alanının kökü)
        let empty: [u16; 1] = [0];
        let root: Result<IShellItem, _> = SHCreateItemFromIDList(empty.as_ptr() as *const ITEMIDLIST);
        if let Ok(root) = root {
            for it in enum_children(&root, 500).unwrap_or_default() {
                let pinned = it
                    .cast::<IShellItem2>()
                    .ok()
                    .and_then(|i2| i2.GetBool(&PKEY_IsPinnedToNameSpaceTree).ok())
                    .is_some_and(|b| b.as_bool());
                if !pinned {
                    continue;
                }
                let Some(c) = describe(&it) else { continue };
                let up = c.parse.to_uppercase();
                if [THISPC_GUID, BIN_GUID, HOME_GUID].iter().any(|g| up.contains(g)) {
                    continue;
                }
                // Masaüstündeki sıradan dosya/klasörleri alma (yalnızca ad alanı uzantıları).
                if c.fs.as_ref().is_some_and(|p| p.parent().is_some_and(|pp| pp.ends_with("Desktop") || pp.ends_with("Masaüstü"))) {
                    continue;
                }
                let kind = if up.contains(&NETWORK_PARSE[2..]) {
                    NavKind::Network
                } else if up.contains(&LINUX_PARSE[2..]) {
                    NavKind::Linux
                } else if up.contains(&GALLERY_PARSE[2..]) {
                    NavKind::Gallery
                } else if c.name.to_lowercase().contains("onedrive") || is_onedrive_path(c.fs.as_deref()) {
                    NavKind::OneDrive
                } else {
                    NavKind::Other
                };
                out.push(NavItem { title: c.name, parse: c.parse, fs: c.fs, kind });
            }
        }
    }
    // Ad alanı okunamazsa veya eksikse: bilinen öğeleri doğrudan ekle.
    let has = |k: &NavKind, out: &Vec<NavItem>| out.iter().any(|n| &n.kind == k);
    if !has(&NavKind::OneDrive, &out) {
        for var in ["OneDriveConsumer", "OneDriveCommercial", "OneDrive"] {
            if let Ok(p) = std::env::var(var) {
                let p = PathBuf::from(p);
                if p.is_dir() && !out.iter().any(|n| n.fs.as_ref() == Some(&p)) {
                    let title = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "OneDrive".into());
                    out.push(NavItem { title, parse: p.display().to_string(), fs: Some(p), kind: NavKind::OneDrive });
                }
            }
        }
    }
    if !has(&NavKind::Network, &out) {
        out.push(NavItem { title: "Ağ".into(), parse: NETWORK_PARSE.into(), fs: None, kind: NavKind::Network });
    }
    if !has(&NavKind::Linux, &out) && wsl_installed() {
        out.push(NavItem { title: "Linux".into(), parse: LINUX_PARSE.into(), fs: None, kind: NavKind::Linux });
    }
    // Gezgin'deki sıra: Galeri, OneDrive / bulutlar, ... Ağ, Linux en sonda.
    out.sort_by_key(|n| match n.kind {
        NavKind::Gallery => 0,
        NavKind::OneDrive => 1,
        NavKind::Other => 2,
        NavKind::Network => 3,
        NavKind::Linux => 4,
    });
    out
}

fn is_onedrive_path(p: Option<&Path>) -> bool {
    let Some(p) = p else { return false };
    ["OneDriveConsumer", "OneDriveCommercial", "OneDrive"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .any(|o| o.eq_ignore_ascii_case(&p.to_string_lossy()))
}

fn wsl_installed() -> bool {
    let sys = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    Path::new(&sys).join("System32").join("wsl.exe").exists() && Path::new("\\\\wsl.localhost\\").exists()
}

// ---------------------------------------------------------------------------
// Galeri: Resimler kitaplığının klasörleri (Gezgin Galerisi'nin koleksiyonu)

pub fn pictures_library_folders() -> Vec<PathBuf> {
    let mut out = Vec::new();
    unsafe {
        if let Ok(lib) = CoCreateInstance::<_, IShellLibrary>(&ShellLibrary, None, CLSCTX_INPROC_SERVER) {
            if lib.LoadLibraryFromKnownFolder(&FOLDERID_PicturesLibrary, 0 /* STGM_READ */).is_ok() {
                if let Ok(arr) = lib.GetFolders::<IShellItemArray>(LFF_FORCEFILESYSTEM) {
                    for i in 0..arr.GetCount().unwrap_or(0) {
                        if let Ok(it) = arr.GetItemAt(i) {
                            if let Ok(p) = it.GetDisplayName(SIGDN_FILESYSPATH) {
                                out.push(PathBuf::from(take_pwstr(p)));
                            }
                        }
                    }
                }
            }
        }
    }
    if out.is_empty() {
        if let Some(p) = known_folder(&FOLDERID_Pictures) {
            out.push(p);
        }
    }
    out
}

/// Tema dosyası (.json) seçme penceresi: `save_as` verilirse kaydetme, yoksa açma.
pub fn theme_file(save_as: Option<&str>) -> Option<PathBuf> {
    unsafe {
        let dlg: IFileDialog = match save_as {
            Some(_) => CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER),
            None => CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER),
        }
        .ok()?;
        let spec = [windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC { pszName: windows::core::w!("Gezgin Fare teması (*.json)"), pszSpec: windows::core::w!("*.json") }];
        let _ = dlg.SetFileTypes(&spec);
        let _ = dlg.SetDefaultExtension(windows::core::w!("json"));
        if let Some(n) = save_as {
            let _ = dlg.SetFileName(PCWSTR(wide(n).as_ptr()));
        }
        if let Ok(o) = dlg.GetOptions() {
            let _ = dlg.SetOptions(o | FOS_FORCEFILESYSTEM);
        }
        let owner = main_hwnd();
        dlg.Show(if owner.0.is_null() { None } else { Some(owner) }).ok()?;
        let p = dlg.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        Some(PathBuf::from(take_pwstr(p)))
    }
}

/// Windows'un klasör seçme penceresi.
pub fn pick_folder(title: &str) -> Option<PathBuf> {
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let _ = dlg.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM);
        let wt = wide(title);
        let _ = dlg.SetTitle(PCWSTR(wt.as_ptr()));
        let owner = main_hwnd();
        dlg.Show(if owner.0.is_null() { None } else { Some(owner) }).ok()?;
        let item = dlg.GetResult().ok()?;
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        Some(PathBuf::from(take_pwstr(p)))
    }
}

// ---------------------------------------------------------------------------
// Varsayılan dosya yöneticisi (HKCU, yönetici izni gerekmez).
//
// Etkinleştirildiğinde:
//  * Directory\shell ve Drive\shell varsayılan fiili "openinrustfare" olur → klasörlere
//    ve sürücülere çift tıklamak (Gezgin, masaüstü, diğer uygulamalar) RustFare'i açar.
//  * "Dosya Gezgini" başlatıcısının (Win+E, görev çubuğu simgesi) komutu RustFare olur.
// Devre dışı bırakınca yalnızca RustFare'in eklediği anahtarlar kaldırılır.

use windows::Win32::System::Registry::*;

pub const DEFAULT_FM_BASE: &str = "Software\\Classes";
const FM_VERB: &str = "openinrustfare";
const LAUNCHER_CLSID: &str = "CLSID\\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\\shell\\opennewwindow";

fn reg_set(base: &str, sub: &str, name: Option<&str>, value: &str) -> Result<(), String> {
    let path = wide(format!("{base}\\{sub}"));
    let mut key = HKEY::default();
    unsafe {
        let r = RegCreateKeyExW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr()), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut key, None);
        if r.is_err() {
            return Err(format!("Kayıt defteri anahtarı oluşturulamadı ({sub}): {}", r.0));
        }
        let data: Vec<u8> = value.encode_utf16().chain(Some(0)).flat_map(|c| c.to_le_bytes()).collect();
        let wname = name.map(wide);
        let r = RegSetValueExW(key, wname.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr())), None, REG_SZ, Some(&data));
        let _ = RegCloseKey(key);
        if r.is_err() {
            return Err(format!("Kayıt defteri değeri yazılamadı ({sub}): {}", r.0));
        }
    }
    Ok(())
}

fn reg_get(base: &str, sub: &str, name: Option<&str>) -> Option<String> {
    let path = wide(format!("{base}\\{sub}"));
    let wname = name.map(wide);
    let mut buf = vec![0u16; 2048];
    let mut len = (buf.len() * 2) as u32;
    unsafe {
        let r = RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(path.as_ptr()),
            wname.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr())),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut c_void),
            Some(&mut len),
        );
        if r.is_err() {
            return None;
        }
    }
    Some(from_wide(&buf))
}

fn reg_delete_value(base: &str, sub: &str, name: Option<&str>) {
    let path = wide(format!("{base}\\{sub}"));
    let mut key = HKEY::default();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr()), None, KEY_WRITE, &mut key).is_ok() {
            let wname = name.map(wide);
            let _ = RegDeleteValueW(key, wname.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr())));
            let _ = RegCloseKey(key);
        }
    }
}

pub(crate) fn reg_delete_tree(base: &str, sub: &str) {
    let path = wide(format!("{base}\\{sub}"));
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr()));
    }
}

fn notify_assoc_changed() {
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
}

/// RustFare'i varsayılan dosya yöneticisi yapar. `base` normalde `Software\Classes`
/// (testlerde ayrı bir anahtar kullanılır).
pub fn set_default_file_manager(base: &str, exe: &Path) -> Result<(), String> {
    backup_fm_values(base)?;
    let exe = exe.display().to_string();
    let open_cmd = format!("\"{exe}\" \"%1\"");
    for class in ["Directory", "Drive"] {
        reg_set(base, &format!("{class}\\shell\\{FM_VERB}"), None, "Gezgin Fare ile aç")?;
        reg_set(base, &format!("{class}\\shell\\{FM_VERB}\\command"), None, &open_cmd)?;
        reg_set(base, &format!("{class}\\shell"), None, FM_VERB)?;
    }
    // Win+E ve görev çubuğundaki "Dosya Gezgini" başlatıcısı
    reg_set(base, &format!("{LAUNCHER_CLSID}\\command"), None, &format!("\"{exe}\""))?;
    reg_set(base, &format!("{LAUNCHER_CLSID}\\command"), Some("DelegateExecute"), "")?;
    if base == DEFAULT_FM_BASE {
        notify_assoc_changed();
    }
    Ok(())
}

/// Yedek anahtarı (`base` altında): ilk etkinleştirmeden önceki değerler, kapatınca birebir geri yazılır.
/// Fikir: rustyfiles `default_fm_undo.rs` (MIT); başka bir dosya yöneticisinin ayarı silinip geçilmesin.
const FM_BACKUP: &str = "RustFare.DefaultFmBackup";

/// Yedeklenen değerler: (yedekteki ad, alt anahtar, değer adı).
const FM_BACKED_UP: [(&str, &str, Option<&str>); 4] = [
    ("Directory", "Directory\\shell", None),
    ("Drive", "Drive\\shell", None),
    ("LauncherCmd", LAUNCHER_CLSID_CMD, None),
    ("LauncherDelegate", LAUNCHER_CLSID_CMD, Some("DelegateExecute")),
];
const LAUNCHER_CLSID_CMD: &str = "CLSID\\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\\shell\\opennewwindow\\command";

/// Yedekte değer "=…" (vardı) ya da "!" (yoktu). Yedek zaten varsa dokunulmaz: ikinci etkinleştirme Gezgin Fare'nin
/// kendi değerlerini yedeklemesin.
fn backup_fm_values(base: &str) -> Result<(), String> {
    if reg_get(base, FM_BACKUP, Some("Directory")).is_some() {
        return Ok(());
    }
    for (name, sub, value) in FM_BACKED_UP {
        let cur = reg_get(base, sub, value).filter(|v| v != FM_VERB && !v.contains("rustfare.exe"));
        reg_set(base, FM_BACKUP, Some(name), &cur.map_or("!".to_string(), |v| format!("={v}")))?;
    }
    Ok(())
}

/// Windows Gezgini'ni (ya da önceki dosya yöneticisini) yeniden varsayılan yapar: Gezgin Fare'nin yazdıklarını siler,
/// yedekteki önceki değerleri birebir geri yazar.
pub fn unset_default_file_manager(base: &str) {
    for class in ["Directory", "Drive"] {
        if reg_get(base, &format!("{class}\\shell"), None).is_some_and(|v| v == FM_VERB) {
            reg_delete_value(base, &format!("{class}\\shell"), None);
        }
        reg_delete_tree(base, &format!("{class}\\shell\\{FM_VERB}"));
    }
    reg_delete_tree(base, "CLSID\\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}");
    for (name, sub, value) in FM_BACKED_UP {
        if let Some(v) = reg_get(base, FM_BACKUP, Some(name)).and_then(|v| v.strip_prefix('=').map(str::to_string)) {
            let _ = reg_set(base, sub, value, &v);
        }
    }
    reg_delete_tree(base, FM_BACKUP);
    if base == DEFAULT_FM_BASE {
        notify_assoc_changed();
    }
}

#[cfg(test)]
pub(crate) fn reg_set_for_test(base: &str, sub: &str, name: Option<&str>, value: &str) {
    reg_set(base, sub, name, value).unwrap();
}
#[cfg(test)]
pub(crate) fn reg_get_for_test(base: &str, sub: &str, name: Option<&str>) -> Option<String> {
    reg_get(base, sub, name)
}

/// Etkin mi? Etkinse kayıtlı exe yolunu döner.
pub fn default_file_manager_exe(base: &str) -> Option<PathBuf> {
    if reg_get(base, "Directory\\shell", None)? != FM_VERB {
        return None;
    }
    let cmd = reg_get(base, &format!("Directory\\shell\\{FM_VERB}\\command"), None)?;
    let exe = cmd.trim_start_matches('"').split('"').next()?.to_string();
    Some(PathBuf::from(exe))
}

// ---------------------------------------------------------------------------
// Bulut eşitleme durumu (OneDrive ve diğer bulut sağlayıcıları)

pub const ATTR_OFFLINE: u32 = 0x1000;
pub const ATTR_RECALL_ON_OPEN: u32 = 0x40000;
pub const ATTR_PINNED: u32 = 0x80000;
pub const ATTR_UNPINNED: u32 = 0x100000;
pub const ATTR_RECALL_ON_DATA_ACCESS: u32 = 0x400000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CloudState {
    /// Yalnızca çevrimiçi (yer tutucu; açınca indirilir)
    OnlineOnly,
    /// Bu cihazda kullanılabilir (eşitlenmiş)
    Local,
    /// Bu cihazda her zaman tutulur
    Pinned,
    Syncing,
    PendingUpload,
    PendingDownload,
    Error,
    Warning,
    Excluded,
}

impl CloudState {
    pub fn label(self) -> &'static str {
        match self {
            CloudState::OnlineOnly => "Yalnızca çevrimiçi kullanılabilir",
            CloudState::Local => "Bu cihazda kullanılabilir (eşitlendi)",
            CloudState::Pinned => "Bu cihazda her zaman kullanılabilir",
            CloudState::Syncing => "Eşitleniyor",
            CloudState::PendingUpload => "Karşıya yükleme bekleniyor",
            CloudState::PendingDownload => "İndirme bekleniyor",
            CloudState::Error => "Eşitleme hatası",
            CloudState::Warning => "Eşitleme uyarısı",
            CloudState::Excluded => "Eşitlemenin dışında",
        }
    }
    pub fn busy(self) -> bool {
        matches!(self, CloudState::Syncing | CloudState::PendingUpload | CloudState::PendingDownload)
    }
}

/// Yalnızca dosya özniteliklerinden (hızlı) durum.
pub fn cloud_state_from_attrs(attrs: u32) -> CloudState {
    if attrs & ATTR_PINNED != 0 {
        CloudState::Pinned
    } else if attrs & (ATTR_RECALL_ON_DATA_ACCESS | ATTR_RECALL_ON_OPEN | ATTR_OFFLINE) != 0 {
        CloudState::OnlineOnly
    } else {
        CloudState::Local
    }
}

/// Yer tutucu öznitelikleri taşıyor mu (bulut sağlayıcısının yönettiği dosya)?
pub fn has_cloud_attrs(attrs: u32) -> bool {
    attrs & (ATTR_PINNED | ATTR_UNPINNED | ATTR_RECALL_ON_DATA_ACCESS | ATTR_RECALL_ON_OPEN) != 0
}

/// Kabuğun System.StorageProviderState değeri (ham).
pub fn storage_provider_state(path: &Path) -> Option<u32> {
    use windows::Win32::Storage::EnhancedStorage::PKEY_StorageProviderState;
    let w = wide(path.as_os_str());
    unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None).ok()?;
        item.GetUInt32(&PKEY_StorageProviderState).ok()
    }
}

/// Kabuk durumu + öznitelikler → gösterilecek durum.
/// System.StorageProviderState: 0 yok, 1 seyrek (yalnızca çevrimiçi), 2 eşitlendi,
/// 3 sabitlendi, 4 karşıya yükleme bekliyor, 5 indirme bekliyor, 6 aktarılıyor,
/// 7 hata, 8 uyarı, 9 hariç tutuldu, 10 bekliyor.
pub fn cloud_state(path: &Path, attrs: u32) -> CloudState {
    match storage_provider_state(path) {
        Some(4) => CloudState::PendingUpload,
        Some(5) => CloudState::PendingDownload,
        Some(6) | Some(10) => CloudState::Syncing,
        Some(7) => CloudState::Error,
        Some(8) => CloudState::Warning,
        Some(9) => CloudState::Excluded,
        Some(3) => CloudState::Pinned,
        Some(1) if attrs & ATTR_PINNED == 0 => CloudState::OnlineOnly,
        _ => cloud_state_from_attrs(attrs),
    }
}

/// "Bu cihazda her zaman tut" (pin=true) veya "Alan boşalt" (pin=false).
/// OneDrive bu öznitelikleri izleyip dosyayı indirir ya da yer tutucuya çevirir.
pub fn set_cloud_pin(path: &Path, pin: bool) -> Result<(), String> {
    let w = wide(path.as_os_str());
    unsafe {
        let cur = GetFileAttributesW(PCWSTR(w.as_ptr()));
        if cur == u32::MAX {
            return Err("Öznitelikler okunamadı".into());
        }
        // Yalnızca değiştirilebilir öznitelikleri koru.
        let settable = 0x1 | 0x2 | 0x4 | 0x20 | 0x100 | 0x1000 | 0x2000 | ATTR_PINNED | ATTR_UNPINNED;
        let mut a = cur & settable;
        if pin {
            a = (a | ATTR_PINNED) & !ATTR_UNPINNED;
        } else {
            a = (a | ATTR_UNPINNED) & !ATTR_PINNED;
        }
        SetFileAttributesW(PCWSTR(w.as_ptr()), FILE_FLAGS_AND_ATTRIBUTES(a)).map_err(|e| e.message().to_string())
    }
}

/// Bu sürecin `title` başlıklı üst düzey penceresi (bulunamazsa 0).
pub fn find_own_window(title: &str) -> isize {
    let w = wide(title);
    let Ok(h) = (unsafe { FindWindowW(PCWSTR::null(), PCWSTR(w.as_ptr())) }) else { return 0 };
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    if pid == std::process::id() { h.0 as isize } else { 0 }
}

/// Fare imlecinin bulunduğu ekranın çalışma alanı (görev çubuğu hariç), fiziksel piksel:
/// [sol, üst, sağ, alt].
pub fn work_area_at_cursor() -> [i32; 4] {
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    unsafe {
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let m = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(m, &mut mi).as_bool() {
            let r = mi.rcWork;
            return [r.left, r.top, r.right, r.bottom];
        }
        [0, 0, 1920, 1040]
    }
}

/// Görev çubuğundaki Gezgin Ara düğmesinin ekran koordinatı (fiziksel piksel).
/// UI Automation çağrısı ayrı iş parçacığında yapılır, böylece Explorer beklerse arama arayüzü kilitlenmez.
pub fn search_button_center() -> Option<(i32, i32)> {
    use std::sync::mpsc;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
        use windows::Win32::System::Variant::VARIANT;
        use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation, TreeScope_Descendants, UIA_NamePropertyId};
        unsafe {
            let initialized = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let result = (|| -> windows::core::Result<Option<(i32, i32)>> {
                let automation: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
                for class in [windows::core::w!("Shell_TrayWnd"), windows::core::w!("Shell_SecondaryTrayWnd")] {
                    let mut previous = HWND::default();
                    loop {
                        let Ok(h) = FindWindowExW(None, Some(previous), class, PCWSTR::null()) else { break };
                        if h.0.is_null() { break; }
                        previous = h;
                        let Ok(root) = automation.ElementFromHandle(h) else { continue };
                        for name in ["Gezgin Ara", "Gezgin Fare ile ara"] {
                            let condition = automation.CreatePropertyCondition(UIA_NamePropertyId, &VARIANT::from(name))?;
                            if let Ok(button) = root.FindFirst(TreeScope_Descendants, &condition) {
                                if let Ok(r) = button.CurrentBoundingRectangle() {
                                    if r.right > r.left && r.bottom > r.top {
                                        return Ok(Some(((r.left + r.right) / 2, (r.top + r.bottom) / 2)));
                                    }
                                }
                            }
                        }
                    }
                }
                Ok(None)
            })().ok().flatten();
            if initialized { CoUninitialize(); }
            let _ = tx.send(result);
        }
    });
    rx.recv_timeout(std::time::Duration::from_millis(300)).ok().flatten()
}

pub fn cursor_position() -> Option<(i32, i32)> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) }.ok()?;
    Some((p.x, p.y))
}

/// Arama penceresi gibi ikincil, çerçevesiz bir pencereye Windows 11 görünümü verir: yuvarlak köşe,
/// koyu/açık tema ve ana pencereyle aynı arka plan efekti (`kind`: DWMWA_SYSTEMBACKDROP_TYPE değeri;
/// 1 = yok, 2 = Mika, 3 = Akrilik, 4 = Mika Alt).
pub fn style_popup_window(hwnd: isize, kind: i32, dark: bool) {
    use windows::Win32::Graphics::Dwm::{DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE};
    use windows::Win32::UI::Controls::MARGINS;
    let h = HWND(hwnd as *mut c_void);
    if h.0.is_null() {
        return;
    }
    unsafe {
        let round: i32 = 2; // DWMWCP_ROUND
        let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const i32 as *const c_void, 4);
        // Gizlenirken Windows'un solma geçişi kapanış animasyonunun altında görünmesin.
        let off: i32 = 1;
        let _ = DwmSetWindowAttribute(h, windows::Win32::Graphics::Dwm::DWMWA_TRANSITIONS_FORCEDISABLED, &off as *const i32 as *const c_void, 4);
        let d: i32 = dark as i32;
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &d as *const i32 as *const c_void, 4);
        if supports_backdrop() && kind > 1 {
            // Çerçevesiz pencerede efektin istemci alanında görünmesi için çerçeve içeri genişletilir.
            let m = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
            let _ = DwmExtendFrameIntoClientArea(h, &m);
            let _ = DwmSetWindowAttribute(h, DWMWA_SYSTEMBACKDROP_TYPE, &kind as *const i32 as *const c_void, 4);
        }
    }
}

/// Çerçevesiz arama penceresinin dış köşelerini fiziksel pencere bölgesine uygular.
/// DWM'nin sabit köşe tercihi egui'nin ayarlanabilir yarıçapını karşılamaz.
pub fn round_popup_window(hwnd: isize, radius: u8) {
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR};
    use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, DeleteObject, SetWindowRgn};
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    let h = HWND(hwnd as *mut c_void);
    let Some([l, t, r, b]) = window_rect(hwnd) else { return };
    unsafe {
        // Çerçeveyi arayüz çiziyor. DWM'nin odak rengi üst kenarda görünmesin.
        let no_border = 0xffff_fffeu32; // DWMWA_COLOR_NONE
        let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, (&no_border as *const u32).cast(), 4);
        if radius == 0 {
            let _ = SetWindowRgn(h, None, true);
            return;
        }
        let dpi = GetDpiForWindow(h).max(96) as f32 / 96.0;
        let diameter = (radius as f32 * 2.0 * dpi).round() as i32;
        let region = CreateRoundRectRgn(0, 0, r - l + 1, b - t + 1, diameter, diameter);
        if !region.0.is_null() && SetWindowRgn(h, Some(region), true) == 0 {
            let _ = DeleteObject(region.into());
        }
        // Başarılı SetWindowRgn çağrısından sonra bölgenin sahibi Windows'tur.
    }
}

/// Pencerenin ekrandaki dış dikdörtgeni (fiziksel piksel [sol, üst, sağ, alt]).
pub fn window_rect(hwnd: isize) -> Option<[i32; 4]> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(HWND(hwnd as *mut c_void), &mut r) }.ok()?;
    Some([r.left, r.top, r.right, r.bottom])
}

/// Ekranın `rect` bölgesini (fiziksel piksel [sol, üst, sağ, alt]) `cols`×`rows` ızgaraya bölüp her
/// hücrenin ortasındaki rengi (RGB) satır satır döndürür. Kapanış animasyonu için kendi penceremizin
/// görüntüsünü almakta kullanılır (GDI ekran kopyası). Alınamazsa boş.
pub fn sample_screen(rect: [i32; 4], cols: usize, rows: usize) -> Vec<[u8; 3]> {
    use windows::Win32::Graphics::Gdi::*;
    let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
    if w <= 0 || h <= 0 || cols == 0 || rows == 0 {
        return Vec::new();
    }
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let got = unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, bmp.into());
        // CAPTUREBLT: saydam/katmanlı pencereler (arama penceresi) de kopyaya girsin.
        let ok = BitBlt(mem, 0, 0, w, h, Some(screen), rect[0], rect[1], SRCCOPY | CAPTUREBLT).is_ok();
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
            ..Default::default()
        };
        // GetDIBits: bitmap bir cihaz bağlamına seçiliyken çağrılmamalı (Windows belgesi); önce ayır.
        SelectObject(mem, old);
        let lines = if ok { GetDIBits(mem, bmp, 0, h as u32, Some(buf.as_mut_ptr() as *mut c_void), &mut bi, DIB_RGB_COLORS) } else { 0 };
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        lines
    };
    if got == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(cols * rows);
    for r in 0..rows {
        for c in 0..cols {
            let x = ((c as f32 + 0.5) * w as f32 / cols as f32) as usize;
            let y = ((r as f32 + 0.5) * h as f32 / rows as f32) as usize;
            let i = (y * w as usize + x) * 4; // BGRA
            out.push([buf[i + 2], buf[i + 1], buf[i]]);
        }
    }
    out
}

/// Kendi penceremizi hemen gizler (kapanış animasyonu başlarken arama penceresi bir kare daha görünmesin).
pub fn hide_window(hwnd: isize) {
    unsafe {
        let _ = ShowWindow(HWND(hwnd as *mut c_void), SW_HIDE);
    }
}

/// Kendi saydam penceremizde piksel başına saydamlığı açar: boş bölgeli "arka planı bulanıklaştır"
/// (bulanıklık yok, yalnızca alfa kanalı); OpenGL'in alfa 0 pikselleri arkadaki masaüstünü gösterir.
pub fn enable_per_pixel_alpha(hwnd: isize) {
    use windows::Win32::Graphics::Dwm::{DwmEnableBlurBehindWindow, DWM_BB_BLURREGION, DWM_BB_ENABLE, DWM_BLURBEHIND};
    use windows::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject};
    unsafe {
        let region = CreateRectRgn(0, 0, -1, -1);
        let bb = DWM_BLURBEHIND { dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION, fEnable: true.into(), hRgnBlur: region, fTransitionOnMaximized: false.into() };
        let _ = DwmEnableBlurBehindWindow(HWND(hwnd as *mut c_void), &bb);
        let _ = DeleteObject(region.into());
    }
}

/// Şu an öndeki (klavye odağındaki) üst düzey pencere.
pub fn foreground_window() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

/// Görev çubuğu penceresi mi (ana ya da ikincil ekrandaki)? Gezgin Ara düğmesine basınca odak bir an buraya geçer.
pub fn is_taskbar(hwnd: isize) -> bool {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(HWND(hwnd as *mut c_void), &mut buf) };
    matches!(String::from_utf16_lossy(&buf[..n.max(0) as usize]).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

/// Kayıtlı "Gezgin Ara" simgesini bu sürümdekiyle güncel tutar (yeni sürüm simgeyi değiştirdiyse sabitli düğme de
/// değişsin) ve Explorer'a simgeleri yenilemesini söyler. Kısayol hiç oluşturulmadıysa bir şey yapmaz.
pub fn refresh_search_icon() {
    let Some(base) = std::env::var_os("LOCALAPPDATA") else { return };
    let icon = PathBuf::from(base).join("RustFare").join("gezgin-ara.ico");
    let new: &[u8] = include_bytes!("../../assets/search.ico");
    if !icon.exists() || std::fs::read(&icon).is_ok_and(|old| old == new) {
        return;
    }
    if std::fs::write(&icon, new).is_ok() {
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    }
}
