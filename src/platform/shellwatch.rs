//! Kabuk izleyici: Windows genelindeki pencere olaylarını dinler (enjeksiyon yok; yalnızca
//! `SetWinEventHook` ile süreç dışı olaylar).
//!
//! 1. **Gezgin pencerelerini yakalama:** Gezgin Fare varsayılan dosya yöneticisiyken başka
//!    uygulamaların doğrudan açtığı Dosya Gezgini pencereleri ("Klasörde göster",
//!    "Reveal in File Explorer" vb. `SHOpenFolderAndSelectItems` kullanır ve varsayılan
//!    dosya yöneticisi ayarını atlar) gizlenir; aynı klasör, seçili dosyalarla birlikte
//!    Gezgin Fare'de açılır. Denetim Masası gibi dosya sistemi olmayan konumlara dokunulmaz.
//! 2. **Dosya iletişim kutusu hızlı geçiş:** Herhangi bir programın Aç/Kaydet penceresi
//!    öndeyken Ctrl+G, pencereyi Gezgin Fare'deki etkin klasöre götürür; istenirse
//!    pencere açılınca bunu kendiliğinden yapar. (İletişim kutusunun kendisini başka bir
//!    uygulamayla değiştirmek her programa kod enjekte etmeyi gerektirir; yapılmaz.)
//! 3. **İletişim kutusu seçim kipi:** Ayar açıkken Aç/Kaydet penceresi öne gelince Gezgin Fare
//!    seçim kipinde öne gelir; seçilen dosyalar kutunun dosya adı alanına yazılıp "Aç/Kaydet"e
//!    basılır (`pick_send`, `pick_goto`). Yalnızca pencere mesajları; enjeksiyon yok.
//! 4. **Windows araması yerine Gezgin Fare:** Öne gelen pencere `SearchHost.exe` sürecine aitse
//!    yazılmış metin UI Automation ile okunur, arama (hâlâ öndeyse) Esc ile kapatılır ve Gezgin Fare
//!    arama penceresi açılır (ADR 0004). Küresel klavye kancası kullanılmaz.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_CONTROL, MOD_NOREPEAT};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::platform::win::wide;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
    /// Başka uygulamaların açtığı Gezgin pencerelerini Gezgin Fare'de aç.
    pub capture_explorer: bool,
    /// Dosya iletişim kutularında Ctrl+G ile Gezgin Fare'deki klasöre git.
    pub dialog_hotkey: bool,
    /// İletişim kutusu açılınca kendiliğinden Gezgin Fare'deki klasöre git.
    pub dialog_auto: bool,
    /// Windows araması öne gelince kapat ve Gezgin Fare arama penceresini aç.
    pub search_replace: bool,
    /// Aç/Kaydet penceresi öne gelince Gezgin Fare'yi seçim kipinde öne getir.
    pub dialog_pick: bool,
    /// Test kipi: yalnızca bu klasörün altındaki Gezgin pencerelerini yakala.
    pub test_root: Option<PathBuf>,
}

/// İzleyicinin Gezgin Fare'ye ilettiği istek.
#[derive(Clone, Debug, PartialEq)]
pub enum Capture {
    /// Gezgin penceresinden alınan, Gezgin Fare'de açılacak konum.
    Folder { dir: PathBuf, select: Vec<PathBuf> },
    ThisPc,
    Home,
    /// Windows araması kapatıldı; kullanıcının o ana kadar yazdığı metinle arama penceresini aç.
    Search(String),
    /// Bu Aç/Kaydet penceresi (`dlg`, HWND değeri) için seçim kipine gir. `was_hidden`: Gezgin Fare
    /// o an tepsideydi; seçim bitince tepsiye geri döner.
    Pick { dlg: isize, was_hidden: bool },
}

/// Seçim kipinden iletişim kutusuna gönderilecek sonuç (izleyici iş parçacığında uygulanır).
enum PickOut {
    Files(isize, Vec<PathBuf>),
    Dir(isize, PathBuf),
}
static PICK_OUT: Mutex<Vec<PickOut>> = Mutex::new(Vec::new());

/// Gezgin Fare arama penceresinin durumu: (açık mı, son kapanma anı). Windows araması düğmesine hızlı
/// art arda basılınca aç/kapa davranışı için.
static POPUP_STATE: Mutex<(bool, Option<Instant>)> = Mutex::new((false, None));

/// Gezgin Fare arama penceresinin HWND değeri (0: yok). Windows araması açılınca pencere doğrudan izleyici
/// iş parçacığından öne alınır; arayüz karesini beklemek Windows aramasını ~200 ms ekranda bırakıyordu.
static POPUP_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// Arama penceresi açıldı/kapandı (Gezgin Fare arayüzünden bildirilir).
pub fn set_search_popup_open(open: bool) {
    let mut s = POPUP_STATE.lock().unwrap();
    if s.0 && !open {
        s.1 = Some(Instant::now());
        POPUP_HWND.store(0, std::sync::atomic::Ordering::SeqCst);
    }
    s.0 = open;
}

/// Arama penceresi oluşturuldu: izleyici gerektiğinde bunu öne alabilsin.
pub fn set_search_popup_hwnd(hwnd: isize) {
    POPUP_HWND.store(hwnd, std::sync::atomic::Ordering::SeqCst);
}

/// Seçilen dosyaları `dlg` iletişim kutusuna gönderir: dosya adı alanına yazar ve "Aç/Kaydet"e basar.
/// Birden çok dosya aynı klasörde olmalıdır (iletişim kutusu `"a" "b"` biçimini klasöre göre çözer).
pub fn pick_send(dlg: isize, files: Vec<PathBuf>) {
    PICK_OUT.lock().unwrap().push(PickOut::Files(dlg, files));
}

/// `dlg` iletişim kutusunu `dir` klasörüne götürür (dosya adı korunur); Kaydet kutuları için.
pub fn pick_goto(dlg: isize, dir: PathBuf) {
    PICK_OUT.lock().unwrap().push(PickOut::Dir(dlg, dir));
}

/// İletişim kutusunun birden çok dosyayı kabul ettiği biçim: `"a.txt" "b.txt"` (yalnızca adlar).
pub fn dialog_names(files: &[PathBuf]) -> String {
    files.iter().filter_map(|f| f.file_name()).map(|n| format!("\"{}\"", n.to_string_lossy())).collect::<Vec<_>>().join(" ")
}

static CFG: Mutex<Option<Config>> = Mutex::new(None);
static CURRENT: Mutex<Option<PathBuf>> = Mutex::new(None);
static CAPTURES: Mutex<Vec<Capture>> = Mutex::new(Vec::new());
static WAKER: Mutex<Option<Box<dyn Fn() + Send>>> = Mutex::new(None);
static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Gezgin Fare'nin etkin sekmesindeki klasör (iletişim kutusu geçişi için).
pub fn set_current_folder(p: Option<&Path>) {
    let mut c = CURRENT.lock().unwrap();
    if c.as_deref() != p {
        *c = p.map(|p| p.to_path_buf());
    }
}

pub fn take_captures() -> Vec<Capture> {
    std::mem::take(&mut *CAPTURES.lock().unwrap())
}

fn cfg() -> Config {
    CFG.lock().unwrap().clone().unwrap_or_default()
}

/// Ayarları uygular; gerekiyorsa izleyici iş parçacığını başlatır. Birden çok Gezgin Fare
/// süreci varsa yalnızca biri izler (adlandırılmış mutex).
pub fn configure(c: Config, waker: impl Fn() + Send + 'static) {
    let any = c.capture_explorer || c.dialog_hotkey || c.dialog_auto || c.search_replace || c.dialog_pick;
    *CFG.lock().unwrap() = Some(c);
    *WAKER.lock().unwrap() = Some(Box::new(waker));
    if !any || STARTED.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    unsafe {
        let name = wide("Local\\GezginFare.ShellWatch");
        let m = windows::Win32::System::Threading::CreateMutexW(None, true, PCWSTR(name.as_ptr()));
        if m.is_err() || GetLastError() == ERROR_ALREADY_EXISTS {
            return; // başka bir Gezgin Fare penceresi zaten izliyor
        }
        // Mutex süreç boyunca tutulur (kapatılmaz).
    }
    STARTED.store(true, std::sync::atomic::Ordering::SeqCst);
    let _ = std::thread::Builder::new().name("shell-watch".into()).spawn(|| unsafe { run() });
}

fn wake() {
    if let Some(w) = WAKER.lock().unwrap().as_ref() {
        w();
    }
}

// ---------------------------------------------------------------------------
// İzleyici iş parçacığı

const HOTKEY_ID: i32 = 0x4746;
const TIMER_MS: u32 = 60;

struct State {
    /// Gizlenmiş ve konumu beklenen Gezgin pencereleri: (pencere, ilk görülme, klasör hazır olduğu an)
    pending: Vec<(HWND, Instant, Option<Instant>)>,
    /// Hızlı geçiş kısayolunun kayıtlı olduğu iletişim kutusu
    hotkey_dlg: Option<HWND>,
    /// Kendiliğinden geçiş yapılmış iletişim kutuları
    auto_done: HashSet<isize>,
    /// Kendiliğinden geçiş için bekleyen iletişim kutusu (pencere, zaman)
    auto_due: Option<(HWND, Instant)>,
    /// Geçişten sonra dosya adı kutusuna yazılacak metin; `true` ise ardından "Aç/Kaydet"e basılır.
    restore: Option<(HWND, String, Instant, bool)>,
    /// Seçim kipi istenmiş iletişim kutuları (her kutu için bir kez).
    pick_done: HashSet<isize>,
    /// Son Windows araması yakalama anı: Esc ile kapanırken gelen tekrar olayları yok sayılır.
    last_search: Option<Instant>,
    /// Son gönderilen Esc: bir açılışta açılma ve öne gelme olayları art arda gelir; ikinci Esc, arama
    /// kapandıktan sonra öne gelen Gezgin Fare penceresine gidip onu kapatıyordu.
    last_esc: Option<Instant>,
    /// Gezgin'de bırakılmasına karar verilen pencereler (Denetim Masası, test kökü dışı…).
    /// Yeniden gösterilince gelen "gösterildi" olayı onları tekrar yakalamasın.
    released: HashSet<isize>,
}

thread_local! {
    static STATE: std::cell::RefCell<State> = std::cell::RefCell::new(State {
        pending: Vec::new(),
        hotkey_dlg: None,
        auto_done: HashSet::new(),
        auto_due: None,
        restore: None,
        pick_done: HashSet::new(),
        last_search: None,
        last_esc: None,
        released: HashSet::new(),
    });
}

unsafe fn run() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        let _h1: HWINEVENTHOOK = SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(on_event), 0, 0, flags);
        let _h2: HWINEVENTHOOK = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_event), 0, 0, flags);
        // Windows 11 araması hep vardır ve gizlenip (cloak) açılır: açıldığı an, öne gelmeden önce yakalamak için.
        let _h3: HWINEVENTHOOK = SetWinEventHook(EVENT_OBJECT_UNCLOAKED, EVENT_OBJECT_UNCLOAKED, None, Some(on_event), 0, 0, flags);
        let _ = SetTimer(None, 0, TIMER_MS, Some(on_timer));
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_HOTKEY && msg.wParam.0 as i32 == HOTKEY_ID {
                let dlg = STATE.with(|s| s.borrow().hotkey_dlg);
                if let (Some(dlg), Some(dir)) = (dlg, CURRENT.lock().unwrap().clone()) {
                    dialog_goto(dlg, &dir);
                }
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn class_of(h: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

unsafe extern "system" fn on_event(_hook: HWINEVENTHOOK, event: u32, hwnd: HWND, id_object: i32, _id_child: i32, _thread: u32, _time: u32) {
    if hwnd.0.is_null() || id_object != 0 /* OBJID_WINDOW */ {
        return;
    }
    let c = cfg();
    let class = class_of(hwnd);
    unsafe {
        if event == EVENT_OBJECT_SHOW && class == "CabinetWClass" && GetParent(hwnd).map_or(true, |p| p.0.is_null()) {
            let known = STATE.with(|s| {
                let s = s.borrow();
                s.released.contains(&(hwnd.0 as isize)) || s.pending.iter().any(|p| p.0 == hwnd)
            });
            if c.capture_explorer && !known {
                // Yanıp sönmesin diye hemen gizle; konum okununca ya kapatılır ya geri gösterilir.
                let _ = ShowWindow(hwnd, SW_HIDE);
                STATE.with(|s| s.borrow_mut().pending.push((hwnd, Instant::now(), None)));
            }
        } else if event == EVENT_SYSTEM_FOREGROUND {
            on_foreground(hwnd, &class, &c);
        } else if event == EVENT_OBJECT_UNCLOAKED && c.search_replace && is_windows_search(hwnd) {
            on_windows_search(hwnd);
        }
    }
}

unsafe fn on_foreground(hwnd: HWND, class: &str, c: &Config) {
    // Gezgin Fare arama penceresi açıkken öndeki pencere değişti (ör. görev çubuğuna basıldı): pencere
    // hemen kontrol edip kapansın; yoksa kapanma 250 ms'e kadar gecikir ve aç/kapa yanlış sezilirdi.
    if POPUP_STATE.lock().unwrap().0 {
        wake();
    }
    if c.search_replace && is_windows_search(hwnd) {
        unsafe { on_windows_search(hwnd) };
        return;
    }
    let is_dialog = class == "#32770" && unsafe { find_filename_edit(hwnd).is_some() };
    if is_dialog && c.dialog_pick {
        let first = STATE.with(|s| s.borrow_mut().pick_done.insert(hwnd.0 as isize));
        if first {
            let was_hidden = !crate::platform::tray::main_visible();
            CAPTURES.lock().unwrap().push(Capture::Pick { dlg: hwnd.0 as isize, was_hidden });
            crate::platform::tray::show_main();
            wake();
        }
    }
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        // Kısayol yalnızca bir dosya iletişim kutusu öndeyken kayıtlıdır.
        if s.hotkey_dlg.is_some() && s.hotkey_dlg != Some(hwnd) {
            unsafe {
                let _ = UnregisterHotKey(None, HOTKEY_ID);
            }
            s.hotkey_dlg = None;
        }
        if is_dialog {
            if c.dialog_hotkey && s.hotkey_dlg.is_none() && unsafe { RegisterHotKey(None, HOTKEY_ID, MOD_CONTROL | MOD_NOREPEAT, 'G' as u32) }.is_ok() {
                s.hotkey_dlg = Some(hwnd);
            }
            if c.dialog_auto && !c.dialog_pick && !s.auto_done.contains(&(hwnd.0 as isize)) {
                s.auto_done.insert(hwnd.0 as isize);
                // İletişim kutusu ilk klasörünü yükledikten sonra geç.
                s.auto_due = Some((hwnd, Instant::now() + Duration::from_millis(350)));
            }
        }
    });
}

/// Windows araması öne geldi: yazılmış metni al, aramayı kapat, Gezgin Fare'ye ilet.
/// Windows araması odak kaybında kapanmaz (odağı geri alır); bu yüzden Esc gönderilir, ama yalnızca
/// o an öndeki pencere hâlâ aramaysa: tuş başka bir pencereye gidemez.
unsafe fn on_windows_search(search: HWND) {
    let (popup_open, closed_at) = *POPUP_STATE.lock().unwrap();
    // Görev çubuğu düğmesi aç/kapa çalışır: Gezgin Fare penceresi az önce (düğmeye basılınca odağı
    // kaybedip) kapandıysa bu basış "kapat" demektir; yeniden açma.
    let toggle_off = is_toggle_off(popup_open, closed_at.map(|t| t.elapsed()));
    // Açılış (uncloak) ve öne gelme olayları art arda gelir: kısa sürede bir kez işle. Pencere açıksa
    // her seferinde bildir (Gezgin Fare penceresi yeniden öne gelsin).
    let fresh = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let fresh = popup_open || is_new_opening(s.last_search.map(|t| t.elapsed()));
        if fresh {
            s.last_search = Some(Instant::now());
        }
        fresh
    });
    // Pencere zaten açıksa (ikinci tıklama / Win+S): Windows aramasını kapatan Esc'i beklemeden pencereyi hemen
    // öne al; Windows araması odağı kaybedince kendiliğinden gizlenir.
    if popup_open {
        let h = POPUP_HWND.load(std::sync::atomic::Ordering::SeqCst);
        if h != 0 {
            crate::platform::win::bring_to_front(h);
        }
    }
    if fresh && !toggle_off {
        let text = unsafe { uia_focused_text() };
        CAPTURES.lock().unwrap().push(Capture::Search(text));
        wake();
    }
    // Kapatma her olayda denenir (öne gelme açılıştan sonra gelebilir), ama yalnızca arama öndeyken ve
    // kısa sürede bir kez: tuş eşzamansız işlenir, ikinci Esc bir sonraki öndeki pencereye gider.
    // Önce öndeki pencere kontrol edilir: arama henüz öne gelmemişken (açılma olayı) zamanlayıcı başlarsa
    // hemen ardından gelen öne gelme olayındaki asıl Esc engellenirdi.
    let esc_ok = || {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            let ok = is_new_opening(s.last_esc.map(|t| t.elapsed()));
            if ok {
                s.last_esc = Some(Instant::now());
            }
            ok
        })
    };
    unsafe {
        if GetForegroundWindow() == search && esc_ok() {
            use windows::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYEVENTF_KEYUP};
            keybd_event(0x1B, 0, Default::default(), 0); // VK_ESCAPE
            keybd_event(0x1B, 0, KEYEVENTF_KEYUP, 0);
        }
    }
}

/// Aynı açılışın art arda gelen olayları (açılma + öne gelme, ~10 ms arayla) tek sayılır. Daha uzun
/// tutulursa peş peşe tıklamada ikinci tıklamanın Esc'i engellenir ve Windows araması açık kalır.
const SAME_OPENING: Duration = Duration::from_millis(150);
/// Gezgin Fare penceresi bu kadar süre önce kapandıysa gelen Windows araması, kapatmak için basılan
/// düğmenin sonucudur (basma → odak kaybı → bırakma → Windows araması açılır): yeniden açma.
const TOGGLE_OFF_WINDOW: Duration = Duration::from_millis(250);

/// Önceki olaydan bu yana geçen süreye göre bu olay yeni bir açılış mı?
fn is_new_opening(last_ago: Option<Duration>) -> bool {
    last_ago.is_none_or(|d| d > SAME_OPENING)
}

/// Windows araması, düğmeye basılarak Gezgin Fare penceresini kapatmanın yan etkisi mi?
fn is_toggle_off(popup_open: bool, closed_ago: Option<Duration>) -> bool {
    !popup_open && closed_ago.is_some_and(|d| d < TOGGLE_OFF_WINDOW)
}

/// Öndeki pencere Windows araması mı (ör. fare görev çubuğu arama düğmesinin üzerine gelince açılan
/// önizleme)? Gezgin Fare arama penceresi bu durumda odak kaybını "kapat" saymaz.
pub fn foreground_is_windows_search() -> bool {
    is_windows_search(unsafe { GetForegroundWindow() })
}

/// Pencere Windows aramasına mı ait (Windows 11: SearchHost.exe, Windows 10: SearchApp.exe)?
fn is_windows_search(h: HWND) -> bool {
    matches!(process_name(h).to_ascii_lowercase().as_str(), "searchhost.exe" | "searchapp.exe")
}

/// Pencerenin sahibi olan sürecin dosya adı (ör. `SearchHost.exe`); okunamazsa boş.
fn process_name(h: HWND) -> String {
    use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    let Ok(p) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else { return String::new() };
    let mut buf = [0u16; 512];
    let mut n = buf.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut n) }.is_ok();
    unsafe {
        let _ = CloseHandle(p);
    }
    if !ok {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..n as usize]).rsplit('\\').next().unwrap_or("").to_string()
}

/// Klavye odağındaki denetimin metni (UI Automation "Value"); Windows arama kutusuna yazılanı okur.
unsafe fn uia_focused_text() -> String {
    use windows::Win32::System::Variant::VT_BSTR;
    use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation, UIA_ValueValuePropertyId};
    unsafe {
        let Ok(a) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) else { return String::new() };
        let Ok(v) = a.GetFocusedElement().and_then(|e| e.GetCurrentPropertyValue(UIA_ValueValuePropertyId)) else { return String::new() };
        let inner = &*v.Anonymous.Anonymous;
        if inner.vt != VT_BSTR {
            return String::new();
        }
        inner.Anonymous.bstrVal.to_string().trim().to_string()
    }
}

/// Seçim kipinin sonucunu iletişim kutusuna uygular (izleyici iş parçacığında).
unsafe fn apply_pick(out: PickOut) {
    unsafe {
        match out {
            PickOut::Dir(dlg, dir) => {
                let dlg = HWND(dlg as *mut _);
                if IsWindow(Some(dlg)).as_bool() {
                    dialog_goto(dlg, &dir);
                    let _ = SetForegroundWindow(dlg);
                }
            }
            PickOut::Files(dlg, files) => {
                let dlg = HWND(dlg as *mut _);
                if !IsWindow(Some(dlg)).as_bool() {
                    return;
                }
                let Some(edit) = find_filename_edit(dlg) else { return };
                match files.as_slice() {
                    [] => {}
                    [one] => {
                        let w = wide(one.as_os_str());
                        SendMessageW(edit, WM_SETTEXT, None, Some(LPARAM(w.as_ptr() as isize)));
                        let _ = PostMessageW(Some(dlg), WM_COMMAND, WPARAM(1 /* IDOK */), LPARAM(0));
                    }
                    many => {
                        // Önce klasöre geç, sonra adları yazıp onayla (dialog_goto'nun geri yazma adımı).
                        let Some(dir) = many[0].parent() else { return };
                        dialog_goto(dlg, dir);
                        let names = dialog_names(many);
                        // shortcut: sabit bekleme; çok yavaş/ağ klasörlerinde adlar eski klasörde aranabilir,
                        // sorun olursa iletişim kutusunun klasörü değişene kadar yokla.
                        STATE.with(|s| s.borrow_mut().restore = Some((edit, names, Instant::now() + Duration::from_millis(600), true)));
                    }
                }
                let _ = SetForegroundWindow(dlg);
            }
        }
    }
}

/// Pencereyi Gezgin'de bırak: bir daha yakalanmasın diye işaretle ve geri göster.
unsafe fn release(hwnd: HWND) {
    STATE.with(|s| s.borrow_mut().released.insert(hwnd.0 as isize));
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
    }
}

unsafe extern "system" fn on_timer(_h: HWND, _m: u32, _id: usize, _t: u32) {
    unsafe {
        // Kapanmış pencereleri bırakılanlar listesinden düşür.
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.released.retain(|h| IsWindow(Some(HWND(*h as *mut _))).as_bool());
            // Kapanan iletişim kutuları: aynı HWND yeniden kullanılırsa seçim kipi yine açılsın.
            s.pick_done.retain(|h| IsWindow(Some(HWND(*h as *mut _))).as_bool());
        });
        // Kendiliğinden iletişim kutusu geçişi
        let due = STATE.with(|s| {
            let mut s = s.borrow_mut();
            match s.auto_due {
                Some((h, t)) if Instant::now() >= t => {
                    s.auto_due = None;
                    Some(h)
                }
                _ => None,
            }
        });
        if let Some(dlg) = due {
            if IsWindow(Some(dlg)).as_bool() {
                if let Some(dir) = CURRENT.lock().unwrap().clone() {
                    dialog_goto(dlg, &dir);
                }
            }
        }
        // Dosya adı kutusunu eski haline getir
        let rest = STATE.with(|s| {
            let mut s = s.borrow_mut();
            match &s.restore {
                Some((_, _, t, _)) if Instant::now() >= *t => s.restore.take(),
                _ => None,
            }
        });
        if let Some((edit, text, _, press_ok)) = rest {
            if IsWindow(Some(edit)).as_bool() {
                let w = wide(&text);
                SendMessageW(edit, WM_SETTEXT, None, Some(LPARAM(w.as_ptr() as isize)));
                if press_ok {
                    let dlg = GetAncestor(edit, GA_ROOT);
                    if !dlg.0.is_null() {
                        let _ = PostMessageW(Some(dlg), WM_COMMAND, WPARAM(1 /* IDOK */), LPARAM(0));
                    }
                }
            }
        }
        // Seçim kipinden gelen sonuçlar
        let outs = std::mem::take(&mut *PICK_OUT.lock().unwrap());
        for o in outs {
            apply_pick(o);
        }
        // Gizlenmiş Gezgin pencereleri
        let pending = STATE.with(|s| std::mem::take(&mut s.borrow_mut().pending));
        let mut keep = Vec::new();
        for (hwnd, first, ready) in pending {
            if !IsWindow(Some(hwnd)).as_bool() {
                continue;
            }
            let age = first.elapsed();
            match read_location(hwnd) {
                Some(Loc2::Fs(dir)) => {
                    // Seçim klasör yüklendikten biraz sonra uygulanır: kısa bir süre daha bekle.
                    let ready_at = ready.unwrap_or_else(Instant::now);
                    if ready_at.elapsed() < Duration::from_millis(250) && age < Duration::from_secs(3) {
                        keep.push((hwnd, first, Some(ready_at)));
                        continue;
                    }
                    let test_ok = cfg().test_root.as_ref().is_none_or(|r| crate::engine::fsops::same_path(&dir, r) || dir.starts_with(r));
                    if !test_ok {
                        release(hwnd);
                        continue;
                    }
                    let select = read_selection(hwnd);
                    let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                    CAPTURES.lock().unwrap().push(Capture::Folder { dir, select });
                    // Arka planda (gizli) çalışıyorsa pencereyi göster: çizim döngüsü yeniden başlasın.
                    crate::platform::tray::show_main();
                    wake();
                }
                Some(Loc2::ThisPc) | Some(Loc2::Home) if cfg().test_root.is_none() => {
                    let cap = if matches!(read_location(hwnd), Some(Loc2::ThisPc)) { Capture::ThisPc } else { Capture::Home };
                    let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                    CAPTURES.lock().unwrap().push(cap);
                    // Arka planda (gizli) çalışıyorsa pencereyi göster: çizim döngüsü yeniden başlasın.
                    crate::platform::tray::show_main();
                    wake();
                }
                Some(_) => {
                    // Denetim Masası, Ağ, Geri Dönüşüm Kutusu…: Gezgin'de kalsın.
                    release(hwnd);
                }
                None if age < Duration::from_secs(3) => keep.push((hwnd, first, ready)),
                None => {
                    release(hwnd);
                }
            }
        }
        if !keep.is_empty() {
            STATE.with(|s| s.borrow_mut().pending.extend(keep));
        }
    }
}

// ---------------------------------------------------------------------------
// Gezgin penceresinin konumu ve seçimi

enum Loc2 {
    Fs(PathBuf),
    ThisPc,
    Home,
    Other,
}

fn variant_i4(i: i32) -> VARIANT {
    let mut v = VARIANT::default();
    unsafe {
        let inner = &mut *v.Anonymous.Anonymous;
        inner.vt = VT_I4;
        inner.Anonymous.lVal = i;
    }
    v
}

/// Pencereye ait Gezgin klasör görünümü.
unsafe fn shell_view_of(hwnd: HWND) -> Option<IShellView> {
    unsafe {
        let sw: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok()?;
        for i in 0..sw.Count().ok()? {
            let Ok(disp) = sw.Item(&variant_i4(i)) else { continue };
            let Ok(wb) = disp.cast::<IWebBrowser2>() else { continue };
            if wb.HWND().ok().map(|h| h.0) != Some(hwnd.0 as isize) {
                continue;
            }
            let sp: IServiceProvider = wb.cast().ok()?;
            let sb: IShellBrowser = sp.QueryService(&SID_STopLevelBrowser).ok()?;
            return sb.QueryActiveShellView().ok();
        }
        None
    }
}

unsafe fn read_location(hwnd: HWND) -> Option<Loc2> {
    unsafe {
        let sv = shell_view_of(hwnd)?;
        let fv: IFolderView2 = sv.cast().ok()?;
        let item: IShellItem = fv.GetFolder().ok()?;
        if let Ok(p) = item.GetDisplayName(SIGDN_FILESYSPATH) {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as *const _));
            if !s.is_empty() {
                return Some(Loc2::Fs(PathBuf::from(s)));
            }
        }
        let p = item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).ok()?;
        let s = p.to_string().unwrap_or_default().to_ascii_lowercase();
        CoTaskMemFree(Some(p.0 as *const _));
        Some(if s == "::{20d04fe0-3aea-1069-a2d8-08002b30309d}" {
            Loc2::ThisPc
        } else if s == "::{f874310e-b6b7-47dc-bc84-b9e6b38f5903}" || s == "::{679f85cb-0220-4080-b29b-5540cc05aab6}" {
            Loc2::Home
        } else {
            Loc2::Other
        })
    }
}

unsafe fn read_selection(hwnd: HWND) -> Vec<PathBuf> {
    unsafe {
        let Some(sv) = shell_view_of(hwnd) else { return Vec::new() };
        let Ok(arr) = sv.GetItemObject::<IShellItemArray>(SVGIO_SELECTION) else { return Vec::new() };
        let mut out = Vec::new();
        for i in 0..arr.GetCount().unwrap_or(0) {
            if let Ok(it) = arr.GetItemAt(i) {
                if let Ok(p) = it.GetDisplayName(SIGDN_FILESYSPATH) {
                    out.push(PathBuf::from(p.to_string().unwrap_or_default()));
                    CoTaskMemFree(Some(p.0 as *const _));
                }
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Dosya iletişim kutusu

/// Aç/Kaydet iletişim kutusunun dosya adı kutusu (Vista sonrası: cmb13 = 0x47C içindeki Edit;
/// eski stil: edt1 = 0x480).
unsafe fn find_filename_edit(dlg: HWND) -> Option<HWND> {
    unsafe {
        // Modern iletişim kutusu dosya görünümünü DirectUIHWND içinde barındırır.
        let combo = GetDlgItem(Some(dlg), 0x47C).ok().filter(|h| !h.0.is_null());
        if let Some(c) = combo {
            let mut h = FindWindowExW(Some(c), None, PCWSTR::null(), PCWSTR::null()).ok();
            // ComboBoxEx32 → ComboBox → Edit
            for _ in 0..3 {
                let Some(cur) = h.filter(|x| !x.0.is_null()) else { break };
                if class_of(cur) == "Edit" {
                    return Some(cur);
                }
                h = FindWindowExW(Some(cur), None, PCWSTR::null(), PCWSTR::null()).ok();
            }
        }
        GetDlgItem(Some(dlg), 0x480).ok().filter(|h| !h.0.is_null() && class_of(*h) == "Edit")
    }
}

fn get_text(h: HWND) -> String {
    let mut buf = vec![0u16; 4096];
    let n = unsafe { SendMessageW(h, WM_GETTEXT, Some(WPARAM(buf.len())), Some(LPARAM(buf.as_mut_ptr() as isize))) };
    buf.truncate(n.0.max(0) as usize);
    String::from_utf16_lossy(&buf)
}

/// İletişim kutusunu `dir` klasörüne götürür: klasör yolunu dosya adı kutusuna yazıp
/// "Aç/Kaydet"e basar (kutu klasöre geçer), sonra eski dosya adını geri yazar.
pub(crate) unsafe fn dialog_goto(dlg: HWND, dir: &Path) {
    unsafe {
        let Some(edit) = find_filename_edit(dlg) else { return };
        if !dir.is_dir() {
            return;
        }
        let old = get_text(edit);
        let w = wide(dir.as_os_str());
        SendMessageW(edit, WM_SETTEXT, None, Some(LPARAM(w.as_ptr() as isize)));
        let _ = PostMessageW(Some(dlg), WM_COMMAND, WPARAM(1 /* IDOK */), LPARAM(0));
        STATE.with(|s| s.borrow_mut().restore = Some((edit, old, Instant::now() + Duration::from_millis(250), false)));
    }
}

#[cfg(test)]
mod pick_tests {
    use super::{dialog_names, is_new_opening, is_toggle_off, SAME_OPENING, TOGGLE_OFF_WINDOW};
    use std::path::PathBuf;
    use std::time::Duration;

    #[test]
    fn rapid_clicks_are_new_openings_but_duplicate_events_are_not() {
        assert!(is_new_opening(None));
        assert!(!is_new_opening(Some(Duration::from_millis(10)))); // açılma + öne gelme olayı
        assert!(is_new_opening(Some(SAME_OPENING + Duration::from_millis(1)))); // sonraki tıklama
    }

    #[test]
    fn closing_by_button_is_toggle_off_only_shortly_after_close() {
        assert!(is_toggle_off(false, Some(Duration::from_millis(100))));
        assert!(!is_toggle_off(false, Some(TOGGLE_OFF_WINDOW + Duration::from_millis(1)))); // yeni tıklama: aç
        assert!(!is_toggle_off(true, Some(Duration::from_millis(100)))); // pencere açık: kapatma değil
        assert!(!is_toggle_off(false, None));
    }

    #[test]
    fn dialog_names_quotes_file_names_only() {
        let f = [PathBuf::from(r"C:\a\x y.txt"), PathBuf::from(r"C:\a\Ödev.pdf")];
        assert_eq!(dialog_names(&f), r#""x y.txt" "Ödev.pdf""#);
    }
}
