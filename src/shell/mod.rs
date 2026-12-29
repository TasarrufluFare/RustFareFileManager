//! Gezgin Fare görev çubuğu ve masaüstü widget'ları (ADR 0016).
//!
//! Ayrı ve küçük bir süreçte çalışır (`rustfare.exe --shell …`): ana uygulama meşgulken de akıcı kalır, egui/OpenGL
//! yüklenmez. Süreci ana uygulama başlatır ve izler (`configure`); ana uygulama kapanınca süreç de kapanır.
//! Windows görev çubuğu yalnızca gizlenir; kapanışta, çökmede ve sonraki açılışta geri getirilir (`restore_windows_bar`).

mod alone;
mod apps;
mod bar;
mod center;
mod desktop;
mod focus;
mod floating;
mod gfx;
mod notes;
mod panel;
mod pop;
mod preview;
mod start;
mod sys;
mod flow;
mod mesh;
pub(crate) mod search_flow;
mod tray;
pub mod widgets;

use std::cell::RefCell;
use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering as AO};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::{w, Owned, BOOL, PCSTR, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, GetMonitorInfoW, HMONITOR, InvalidateRect, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, PAINTSTRUCT};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::Threading::{CreateMutexW, OpenProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VIRTUAL_KEY, VK_ESCAPE};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::platform::win;
use bar::{Bar, Hit};
use center::Center;
use desktop::Desk;
use floating::Placement;
use gfx::{Canvas, Gfx, Image};
use panel::{Icons, Panel};
use pop::{Kind, Pop};
use preview::Preview;
use start::Start;
use sys::{Media, MediaCmd, MediaWatch};
use widgets::Widgets;

/// Çubuktan ana uygulamaya: "Windows görev çubuğuna dön".
pub const OFF_REQUEST: &str = "::gorev-cubugu-kapat";

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Glass {
    pub enabled: bool,
    pub dock: u8,
    pub panel: u8,
    pub widget: u8,
    pub border: u8,
    pub radius: u8,
    pub tint: Option<[u8; 3]>,
}

impl Default for Glass {
    fn default() -> Self {
        Self { enabled: false, dock: 72, panel: 86, widget: 80, border: 24, radius: 16, tint: None }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Config {
    pub bg: [u8; 3],
    pub accent: [u8; 3],
    pub bar: bool,
    /// Explorer kapatılır, masaüstünü de biz sunarız (ADR 0019).
    pub desktop: bool,
    /// `widgets::{CLOCK, MEDIA, SYSTEM}` bitleri; 0 = widget yok
    pub widgets: u8,
    pub glass: Glass,
}

impl Config {
    fn args(&self) -> Vec<String> {
        let hex = |c: [u8; 3]| format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
        vec![hex(self.bg), hex(self.accent), (self.bar as u8).to_string(), (self.desktop as u8).to_string(), self.widgets.to_string(), serde_json::to_string(&self.glass).unwrap_or_default()]
    }

    fn parse(a: &[String]) -> Option<Self> {
        let hex = |s: &str| u32::from_str_radix(s, 16).ok().map(|v| [(v >> 16) as u8, (v >> 8) as u8, v as u8]);
        let [bg, accent, bar, desktop, widgets, rest @ ..] = a else { return None };
        let glass = rest.first().and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
        Some(Self { bg: hex(bg)?, accent: hex(accent)?, bar: bar == "1", desktop: desktop == "1", widgets: widgets.parse().ok()?, glass })
    }
}

// ---------------------------------------------------------------------------
// Ana uygulama tarafı: süreci başlat, izle, çökerse Windows çubuğunu geri getir.

enum Msg {
    Set(Option<Config>),
    /// (süreç, düzgün mü kapandı)
    Died(u32, bool),
}

/// İstenen durumu bildirir (değişmediyse ucuzdur). `None`: kapat ve Windows görev çubuğuna dön.
pub fn configure(cfg: Option<Config>) {
    static LAST: Mutex<Option<Option<Config>>> = Mutex::new(None);
    static TX: OnceLock<Sender<Msg>> = OnceLock::new();
    let mut last = LAST.lock().unwrap();
    if *last == Some(cfg) {
        return;
    }
    *last = Some(cfg);
    let tx = TX.get_or_init(|| {
        let (tx, rx) = channel();
        let me = tx.clone();
        std::thread::spawn(move || {
            let (mut want, mut child, mut crashes) = (None, None::<u32>, Vec::<Instant>::new());
            // Önceki oturum yarıda kesildiyse çubuk gizli kalmış olabilir.
            restore_windows_bar();
            for m in rx {
                match m {
                    Msg::Set(c) => {
                        want = c;
                        crashes.clear();
                        match child {
                            Some(pid) => close_shell(pid), // kapanınca `Died` yenisini başlatır
                            None if want.is_some_and(|c| c.desktop) => child = want.and_then(|c| spawn(c, &me)),
                            None => {
                                alone::ensure_explorer(false);
                                child = want.and_then(|c| spawn(c, &me));
                            }
                        }
                    }
                    Msg::Died(pid, clean) if child == Some(pid) => {
                        restore_windows_bar();
                        crashes.retain(|t| t.elapsed() < Duration::from_secs(60));
                        crashes.push(Instant::now());
                        // Art arda çöküyorsa bırak: Windows görev çubuğu kalır.
                        let next = want.filter(|_| crashes.len() <= 3);
                        // Explorer'ı kapatan süreç, yerine geçecek yenisi başlasın diye düzgün kapanır.
                        if !(clean && next.is_some_and(|c| c.desktop)) {
                            alone::ensure_explorer(!clean);
                        }
                        child = next.and_then(|c| spawn(c, &me));
                    }
                    Msg::Died(..) => {}
                }
            }
        });
        tx
    });
    let _ = tx.send(Msg::Set(cfg));
}

fn spawn(c: Config, tx: &Sender<Msg>) -> Option<u32> {
    let mut child = std::process::Command::new(std::env::current_exe().ok()?)
        .arg("--shell")
        .arg(std::process::id().to_string())
        .args(c.args())
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn()
        .ok()?;
    let (pid, tx) = (child.id(), tx.clone());
    std::thread::spawn(move || {
        let clean = child.wait().is_ok_and(|s| matches!(s.code(), Some(0 | 1)));
        let _ = tx.send(Msg::Died(pid, clean));
    });
    Some(pid)
}

/// Süreç az önce başladıysa penceresi henüz yoktur: açılana kadar dener.
fn close_shell(pid: u32) {
    for _ in 0..60 {
        let mut h = HWND::default();
        while let Ok(next) = unsafe { FindWindowExW(None, Some(h).filter(|h| !h.is_invalid()), CLASS, None) } {
            h = next;
            let mut p = 0;
            unsafe { GetWindowThreadProcessId(h, Some(&mut p)) };
            if p == pid && unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok() {
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

// ---------------------------------------------------------------------------
// Windows görev çubuğu: yalnızca gizlenir. Eski durumu kayıt defterinde durur ki çökmeden sonra da geri gelsin.

const SAVED: &str = "WindowsBarState";
/// Şu an gizli tutulan Windows görev çubuğu (0: gizleme).
static HIDDEN: AtomicIsize = AtomicIsize::new(0);
/// Ana uygulama kapandı.
static ORPHAN: AtomicBool = AtomicBool::new(false);
/// Bildirim simgeleri için Windows görev çubuğu geçici olarak gösteriliyor.
static PEEK: AtomicBool = AtomicBool::new(false);
/// Explorer yokken masaüstü penceremiz
static DESK: AtomicIsize = AtomicIsize::new(0);

/// Explorer'ın çubuğu; aynı adlı kendi penceremiz (`tray`) değil.
fn windows_bar() -> Option<HWND> {
    let mut last = None;
    loop {
        let h = unsafe { FindWindowExW(None, last, w!("Shell_TrayWnd"), None) }.ok()?;
        if apps::window_exe(h).is_some_and(|e| e.file_name().is_some_and(|n| n.eq_ignore_ascii_case("explorer.exe"))) {
            return Some(h);
        }
        last = Some(h);
    }
}

fn bar_state(h: HWND, set: Option<u32>) -> u32 {
    let mut d = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: h, ..Default::default() };
    unsafe {
        match set {
            Some(s) => {
                d.lParam = LPARAM(s as isize);
                SHAppBarMessage(ABM_SETSTATE, &mut d) as u32
            }
            None => SHAppBarMessage(ABM_GETSTATE, &mut d) as u32,
        }
    }
}

fn hide_windows_bar() {
    flow::claim();
    let Some(h) = windows_bar() else { return };
    if sys::reg_get(SAVED).is_none() {
        sys::reg_set(SAVED, Some(bar_state(h, None)));
    }
    // Kendiliğinden gizlenen çubuk ekranda yer ayırmaz.
    bar_state(h, Some(ABS_AUTOHIDE));
    HIDDEN.store(h.0 as isize, AO::SeqCst);
    let _ = unsafe { ShowWindow(h, SW_HIDE) };
}

fn restore_windows_bar() {
    flow::release();
    HIDDEN.store(0, AO::SeqCst);
    let (Some(state), Some(h)) = (sys::reg_get(SAVED), windows_bar()) else { return };
    bar_state(h, Some(state));
    let _ = unsafe { ShowWindow(h, SW_SHOWNA) };
    sys::reg_set(SAVED, None);
}

/// Windows çubuğu Başlat menüsüyle birlikte yeniden görünür: hemen gizle.
unsafe extern "system" fn on_show(_: HWINEVENTHOOK, _: u32, h: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object == 0 && h.0 as isize == HIDDEN.load(AO::Relaxed) && !PEEK.load(AO::Relaxed) {
        let _ = unsafe { ShowWindow(h, SW_HIDE) };
    }
}

/// Pencere kendi düğmesiyle küçüldü ya da taşındı.
unsafe extern "system" fn on_window(_: HWINEVENTHOOK, event: u32, h: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object != 0 {
        return;
    }
    SHELL.with(|s| {
        let Ok(mut s) = s.try_borrow_mut() else { return };
        let Some(s) = s.as_mut() else { return };
        if event == EVENT_SYSTEM_MOVESIZEEND {
            s.remember(h);
        } else if !s.full && s.flow(h, flow::Kind::Minimized) {
            s.nudge(h, bar::Nudge::Swallow);
        }
    });
}

/// Windows tuşu Windows Başlat'ını açar. Klavye kancası kullanmadan (ADR 0004), Windows'un bunun için sunduğu
/// `IAppVisibility` bildirimini alıp yerine kendi panelimizi açarız. (Öne gelen pencereye bakmak yetmiyor: Windows 10'da
/// Başlat açılınca öne `SearchApp` geçiyor.)
#[windows_core::implement(IAppVisibilityEvents)]
struct WinStart(HWND);

impl IAppVisibilityEvents_Impl for WinStart_Impl {
    fn AppVisibilityOnMonitorChanged(&self, _: HMONITOR, _: MONITOR_APP_VISIBILITY, _: MONITOR_APP_VISIBILITY) -> windows::core::Result<()> {
        Ok(())
    }

    fn LauncherVisibilityChange(&self, visible: BOOL) -> windows::core::Result<()> {
        if visible.as_bool() {
            let bar = self.0 .0 as isize;
            std::thread::spawn(move || {
                close_windows_start();
                let _ = unsafe { PostMessageW(Some(HWND(bar as *mut c_void)), WM_WINSTART, WPARAM(0), LPARAM(0)) };
            });
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Kabuk süreci

const CLASS: PCWSTR = w!("GezginFareShell");
const WM_MEDIA: u32 = WM_APP + 1;
/// Bir simge yüklendi / uygulama listesi okundu / bildirimler değişti
const WM_ICONS: u32 = WM_APP + 3;
const WM_APPS: u32 = WM_APP + 4;
const WM_NOTES: u32 = WM_APP + 5;
/// Windows'un Başlat menüsü öne geldi (Windows tuşu)
const WM_WINSTART: u32 = WM_APP + 6;
/// Bildirim simgeleri değişti / masaüstü (bkz. `Desk::new`; 3 = kabuk menüsünden olay)
const WM_TRAY: u32 = WM_APP + 7;
const WM_DESK: u32 = WM_APP + 8;
/// Pencere kendini öne alsın
const WM_FRONT: u32 = WM_APP + 9;
/// Akarak açılan pencerenin sırası geldi: gerçekten aç (wp: pencere).
const WM_FLOW: u32 = WM_APP + 10;
const T_REFRESH: usize = 1;
const T_TICK: usize = 2;
const T_HOVER: usize = 3;
const T_LEAVE: usize = 4;
const T_PEEK: usize = 5;
const T_TOAST: usize = 6;
const T_DESK: usize = 7;
const T_EDGE: usize = 8;
const T_FRAME: usize = 9;
const NET_SETTINGS: &str = "ms-settings:network-status";
const SOUND_SETTINGS: &str = "ms-settings:sound";

pub struct Style {
    pub bg: [u8; 3],
    pub text: [u8; 3],
    pub accent: [u8; 3],
    pub glass: Glass,
}

/// Durum kilidi bırakıldıktan sonra yapılacak iş (menüler ve başka pencereler ileti döngüsüne geri girer).
pub enum Act {
    Start,
    Search,
    /// Gizli bildirim simgeleri kutusu
    Tray,
    Volume,
    OpenMedia,
    ShowMedia,
    TrayIcon(tray::Icon, tray::Button, RECT),
    Many(Vec<Act>),
    /// Dosyaların (boşsa klasörün) Windows sağ tık menüsü
    ShellMenu(Vec<std::path::PathBuf>, std::path::PathBuf),
    Recycle(Vec<std::path::PathBuf>),
    /// "Çalıştır" kutusu
    Run,
    /// (başlık, metin); yalnızca Explorer yokken
    Toast(String, String),
    /// Windows görev çubuğunu geçici göster
    Peek,
    Desktop,
    Center,
    /// Windows tuşu: kendi Başlat panelimizi aç ya da kapat
    WinStart,
    Front(HWND),
    StartMenu(panel::Hit),
    Power,
    Folder(std::path::PathBuf),
    Note(notes::Cmd),
    Mute,
    Media(MediaCmd),
    Launch(String),
    Activate(HWND),
    /// Beklemeden aç ve öne getir
    Show(HWND),
    Minimize(HWND),
    Close(HWND),
    AppMenu(usize),
    BarMenu,
    DragWidgets,
}

struct Shell {
    style: Style,
    bar: Option<Bar>,
    preview: Option<Preview>,
    widgets: Option<Widgets>,
    desk: Option<Desk>,
    menus: Option<Menus>,
    media: Option<MediaWatch>,
    now: Option<Media>,
    art_id: u32,
    frames: std::collections::HashMap<isize, FrameClock>,
    animations: bool,
    /// Pencerelerin küçülmeden önce görülen çerçeveleri
    seen: std::collections::HashMap<isize, RECT>,
    hook_msg: u32,
    explorer_msg: u32,
    full: bool,
    covered: bool,
    edge_timer: bool,
    edge_entered: Option<Instant>,
    revealed: Option<Instant>,
    /// Explorer kapatılmayı bekliyor
    leave: bool,
    /// Yenileme zamanlayıcısı kurulu
    pending: bool,
}

struct FrameClock {
    last: Instant,
    running: bool,
}

/// Çubuktan açılan kutular
#[derive(Clone, Copy, PartialEq)]
enum Open {
    Start,
    Center,
    Pop(Kind),
}

/// Çubukla birlikte gelen paneller.
struct Menus {
    start: Start,
    center: Center,
    pop: Pop,
    player: Pop,
    icons: Icons,
    notes: notes::Watch,
    /// En son görülen bildirimin zamanı; ilk okumada belirlenir.
    seen: Option<i64>,
    /// Kutusu gösterilen son bildirimin zamanı
    toasted: i64,
    /// Panel açılırken önde olan pencere
    back: HWND,
}

thread_local!(static SHELL: RefCell<Option<Shell>> = const { RefCell::new(None) });

fn scale(h: HWND) -> f32 {
    unsafe { GetDpiForWindow(h) as f32 / 96.0 }
}

fn monitor(h: HWND) -> RECT {
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = unsafe { GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY), &mut m) };
    m.rcMonitor
}

fn redraw(h: HWND) {
    let _ = unsafe { InvalidateRect(Some(h), None, false) };
}

fn client_animations() -> bool {
    use crate::platform::tune::{anim, Anim};
    anim(Anim::Controls)
}

fn window(ex: WINDOW_EX_STYLE, owner: Option<HWND>, w: i32, h: i32) -> windows::core::Result<HWND> {
    unsafe { CreateWindowExW(ex | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, CLASS, w!("Gezgin Fare"), WS_POPUP, 0, 0, w, h, owner, None, Some(GetModuleHandleW(None)?.into()), None) }
}

fn float_bar(h: HWND, r: RECT, show: bool) {
    let flags = SWP_NOACTIVATE | SWP_NOZORDER | if show { SWP_SHOWWINDOW } else { Default::default() };
    let _ = unsafe { SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, flags) };
}

fn oriented(r: RECT, before: Placement, after: Placement) -> RECT {
    if before.vertical() == after.vertical() {
        return r;
    }
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let left = r.left + (w - h) / 2;
    let top = r.top + (h - w) / 2;
    RECT { left, top, right: left + h, bottom: top + w }
}

fn foreground_covers(fg: HWND, bar: RECT) -> bool {
    if fg.is_invalid() || unsafe { IsIconic(fg) }.as_bool() || !unsafe { IsWindowVisible(fg) }.as_bool() {
        return false;
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(fg, Some(&mut pid)) };
    if pid == std::process::id() || matches!(class_of(fg).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
        return false;
    }
    visible_frame(fg).is_some_and(|r| floating::overlap(r, bar))
}

fn visible_frame(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    let exact = unsafe {
        use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
        DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, (&mut r as *mut RECT).cast(), size_of::<RECT>() as u32).is_ok()
    };
    (exact || unsafe { GetWindowRect(h, &mut r) }.is_ok()).then_some(r)
}

/// Widget'ların z-sırasındaki yeri: masaüstü simgelerini taşıyan pencerenin hemen önü. "Masaüstünü göster" bu
/// pencereyi en öne alır, o yüzden "en alt" yetmez. `None`: zaten yerinde.
fn above_desktop(me: HWND) -> Option<HWND> {
    unsafe {
        let icons = |h: HWND| FindWindowExW(Some(h), None, w!("SHELLDLL_DefView"), None).is_ok();
        let own = Some(HWND(DESK.load(AO::Relaxed) as *mut c_void)).filter(|h| !h.is_invalid());
        let mut host = own.or_else(|| FindWindowW(w!("Progman"), None).ok().filter(|h| icons(*h)));
        let mut last = None;
        while host.is_none() {
            let next = FindWindowExW(None, last, w!("WorkerW"), None).ok()?;
            host = Some(next).filter(|h| icons(*h));
            last = Some(next);
        }
        let prev = GetWindow(host?, GW_HWNDPREV).unwrap_or(HWND_TOP);
        if prev == me {
            return None;
        }
        // En öndeki pencerelerin arkasına geçerken onlardan biri olma.
        let top = GetWindowLongPtrW(prev, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
        Some(if top { HWND_TOP } else { prev })
    }
}

fn class_of(h: HWND) -> String {
    let mut class = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut class) };
    String::from_utf16_lossy(&class[..n.max(0) as usize])
}

/// Öndeki pencere bütün ekranı kaplıyor mu (oyun, video)? Masaüstünün kendisi sayılmaz.
fn fullscreen(fg: HWND, bar: HWND) -> bool {
    unsafe {
        if fg.is_invalid() || MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) != MonitorFromWindow(bar, MONITOR_DEFAULTTOPRIMARY) {
            return false;
        }
        // Başlat ve bildirim merkezi de tam ekran bir çekirdek penceredir.
        if matches!(class_of(fg).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Windows.UI.Core.CoreWindow" | "XamlExplorerHostIslandWindow" | "GezginFareShell" | "MultitaskingViewFrame") {
            return false;
        }
        if IsZoomed(fg).as_bool() {
            return false;
        }
    }
    let Some(r) = visible_frame(fg) else { return false };
    let m = monitor(bar);
    r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
}

/// `--shell <ana süreç> <Config::args>`; pencere döngüsü bitince döner.
pub fn run(args: &[String]) {
    let Some((parent, cfg)) = args.split_first().and_then(|(p, rest)| Some((p.parse::<u32>().ok()?, Config::parse(rest)?))) else { return };
    unsafe {
        win::com_init_sta();
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // Ayar değişince yeni süreç, eskisi kapanana kadar bekler.
        let Ok(one) = CreateMutexW(None, false, w!("Local\\GezginFare.Shell")).map(|h| Owned::new(h)) else { return };
        if WaitForSingleObject(*one, 5000) == WAIT_TIMEOUT {
            return;
        }
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |i| {
            restore_windows_bar();
            hook(i);
        }));
        let r = start(&cfg, parent);
        if r.is_ok() {
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        SHELL.with(|s| s.borrow_mut().take());
        restore_windows_bar();
        std::process::exit(alone::exit_code(!ORPHAN.load(AO::SeqCst)));
    }
}

fn start(cfg: &Config, parent: u32) -> windows::core::Result<()> {
    unsafe {
        let class = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: GetModuleHandleW(None)?.into(), lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
        RegisterClassW(&class);
        // Koyu sağ tık menüsü: Windows 10 1903+ yalnızca sıra numarasıyla sunar (135 = SetPreferredAppMode, 2 = koyu).
        let light = cfg.bg.iter().map(|c| *c as u32).sum::<u32>() > 382;
        if let Some(f) = LoadLibraryW(w!("uxtheme.dll")).ok().filter(|_| !light && win::windows_build() >= 18362).and_then(|l| GetProcAddress(l, PCSTR(135 as *const u8))) {
            let f: extern "system" fn(i32) -> i32 = std::mem::transmute(f);
            f(2);
        }
        let gfx = Gfx::new()?;
        apps::LIGHT.store(light, AO::Relaxed);
        let bg = if cfg.glass.enabled { cfg.glass.tint.unwrap_or(cfg.bg) } else { cfg.bg };
        let bright = (u32::from(bg[0]) * 21 + u32::from(bg[1]) * 72 + u32::from(bg[2]) * 7) >= 14500;
        let style = Style { bg, accent: cfg.accent, text: if bright { [20, 20, 24] } else { [245, 245, 250] }, glass: cfg.glass };

        if cfg.bar {
            alone::wait_young_explorer();
        }
        // Explorer çalışıyorsa önce normal başlar; uygun olunca onu kapatıp yeniden başlarız (`T_TICK`).
        let explorer = windows_bar().is_some();
        let mut desk = None;
        if cfg.desktop && cfg.bar && !explorer {
            let h = CreateWindowExW(WS_EX_TOOLWINDOW, CLASS, w!("Gezgin Fare Masaüstü"), WS_POPUP, 0, 0, 10, 10, None, None, Some(GetModuleHandleW(None)?.into()), None)?;
            let m = monitor(h);
            let _ = SetWindowPos(h, Some(HWND_BOTTOM), m.left, m.top, m.right - m.left, m.bottom - m.top, SWP_NOACTIVATE);
            desk = Some(Desk::new(h, Canvas::new(&gfx, h)?, WM_DESK));
            DESK.store(h.0 as isize, AO::SeqCst);
            let at = h.0 as isize;
            win::set_waker(move || {
                let _ = PostMessageW(Some(HWND(at as *mut c_void)), WM_DESK, WPARAM(3), LPARAM(0));
            });
        }
        let mut bar = None;
        let mut preview = None;
        if cfg.bar {
            let h = window(WS_EX_TOPMOST, None, 800, bar::HEIGHT as i32)?;
            // Önce çiz, sonra Windows çubuğunu gizle: arada boş ekran kalmasın.
            let placement = Placement::read();
            let b = Bar::new(h, Canvas::new(&gfx, h)?, Bar::icon_px(scale(h)), placement);
            hide_windows_bar();
            for e in [EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MOVESIZEEND] {
                SetWinEventHook(e, e, None, Some(on_window), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
            }
            if let Some(d) = &desk {
                alone::take_over(h, d.hwnd);
                let _ = ShowWindow(d.hwnd, SW_SHOWNA);
            }
            if alone::on() {
                alone::reserve(monitor(h), 0);
            }
            float_bar(h, floating::restore(h, placement), true);
            let mut pid = 0;
            let tid = windows_bar().map_or(0, |t| GetWindowThreadProcessId(t, Some(&mut pid)));
            SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(on_show), pid, tid, WINEVENT_OUTOFCONTEXT);
            let p = window(WS_EX_TOPMOST, None, 10, 10)?;
            preview = Some(Preview::new(p, Canvas::new(&gfx, p)?));
            bar = Some(b);
        }

        let mut menus = None;
        if let Some(b) = &bar {
            if let Ok(v) = CoCreateInstance::<_, IAppVisibility>(&AppVisibility, None, CLSCTX_ALL) {
                if v.Advise(&IAppVisibilityEvents::from(WinStart(b.hwnd))).is_ok() {
                    std::mem::forget(v); // süreç boyunca dinler
                }
            }
            tray::start(b.hwnd, WM_TRAY);
            let panel = || {
                let h = window(WS_EX_TOPMOST, None, 10, 10)?;
                windows::core::Result::Ok(Panel::new(h, Canvas::new(&gfx, h)?))
            };
            let start = Start::new(panel()?);
            let _ = SetWindowTextW(start.panel.hwnd, search_flow::START_TITLE);
            start.load(b.hwnd, WM_APPS);
            let icons = Icons::start(b.hwnd, WM_ICONS, bar::icon_source(36.0 * scale(b.hwnd)));
            menus = Some(Menus { start, center: Center::new(panel()?), pop: Pop::new(panel()?), player: Pop::new(panel()?), icons, notes: notes::Watch::start(b.hwnd, WM_NOTES), seen: None, toasted: 0, back: HWND::default() });
        }

        let mut wid = None;
        if cfg.widgets != 0 {
            // Sahibi masaüstü olan pencere "Masaüstünü göster"de de görünür kalır.
            let owner = desk.as_ref().map(|d| d.hwnd).or_else(|| FindWindowW(w!("Progman"), None).ok());
            let h = window(WINDOW_EX_STYLE(0), owner, 10, 10)?;
            let (k, m) = (scale(h), monitor(h));
            let (cw, ch) = ((widgets::WIDTH * k) as i32, (widgets::height(cfg.widgets) * k) as i32);
            let at = |n: &str, d: i32, max: i32| sys::reg_get(n).map_or(d, |v| v as i32).clamp(0, max.max(0));
            let x = at("WidgetsX", m.right - cw - (24.0 * k) as i32, m.right - cw);
            let y = at("WidgetsY", (24.0 * k) as i32, m.bottom - ch);
            let _ = SetWindowPos(h, Some(HWND_BOTTOM), x, y, cw, ch, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            wid = Some(Widgets::new(h, Canvas::new(&gfx, h)?, cfg.widgets));
        }

        let Some(main) = bar.as_ref().map(|b| b.hwnd).or(wid.as_ref().map(|w| w.hwnd)) else { return Err(E_INVALIDARG.into()) };
        let shell = Shell {
            style,
            bar,
            preview,
            widgets: wid,
            desk,
            menus,
            media: (cfg.bar || cfg.widgets & widgets::MEDIA != 0).then(|| MediaWatch::start(main, WM_MEDIA)),
            now: None,
            art_id: u32::MAX,
            frames: Default::default(),
            animations: client_animations(),
            seen: Default::default(),
            hook_msg: RegisterWindowMessageW(w!("SHELLHOOK")),
            explorer_msg: RegisterWindowMessageW(w!("TaskbarCreated")),
            full: false,
            covered: false,
            edge_timer: false,
            edge_entered: None,
            revealed: None,
            leave: cfg.desktop && cfg.bar && explorer,
            pending: false,
        };
        SHELL.with(|s| *s.borrow_mut() = Some(shell));
        let _ = RegisterShellHookWindow(main);
        SetTimer(Some(main), T_TICK, 1000, None);
        SetTimer(Some(main), T_REFRESH, 50, None);

        // Ana uygulama kapanınca (çökse de) kapan.
        let main = main.0 as isize;
        std::thread::spawn(move || {
            if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, parent) {
                WaitForSingleObject(p, INFINITE);
            }
            ORPHAN.store(true, AO::SeqCst);
            let _ = PostMessageW(Some(HWND(main as *mut c_void)), WM_CLOSE, WPARAM(0), LPARAM(0));
        });
        Ok(())
    }
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_MOUSEACTIVATE if h.0 as isize != DESK.load(AO::Relaxed) => return LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR if lp.0 as u16 as u32 == HTCLIENT => {
            let cursor = SHELL.with(|s| {
                let s = s.try_borrow().ok()?;
                let b = s.as_ref()?.bar.as_ref().filter(|b| b.hwnd == h)?;
                let handle = b.drag.as_ref().map(|d| d.handle).or_else(|| b.float_handle(floating::cursor_client(h)?))?;
                Some(match handle {
                    floating::Handle::Move => IDC_SIZEALL,
                    floating::Handle::Corner { left, top } if left == top => IDC_SIZENWSE,
                    floating::Handle::Corner { .. } => IDC_SIZENESW,
                })
            });
            if let Some(cursor) = cursor.and_then(|id| unsafe { LoadCursorW(None, id) }.ok()) {
                unsafe { SetCursor(Some(cursor)) };
                return LRESULT(1);
            }
        }
        // Başka bir program bütün pencereleri küçültse de çubuk ve masaüstü yerinde kalır.
        WM_SIZE if wp.0 as u32 == SIZE_MINIMIZED => {
            let _ = unsafe { ShowWindowAsync(h, SW_SHOWNOACTIVATE) };
            return LRESULT(0);
        }
        WM_CLOSE => {
            let player = SHELL.with(|s| {
                let Ok(mut s) = s.try_borrow_mut() else { return false };
                let Some(m) = s.as_mut().and_then(|s| s.menus.as_mut()) else { return false };
                if m.player.panel.hwnd != h {
                    return false;
                }
                m.player.panel.hide();
                true
            });
            if player {
                return LRESULT(0);
            }
            unsafe { PostQuitMessage(0) };
            return LRESULT(0);
        }
        _ => {}
    }
    // Kendi çağrılarımızın yol açtığı iç içe iletiler Windows'un varsayılanına gider.
    let r = SHELL.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().and_then(|s| s.handle(h, msg, wp, lp))));
    match r {
        Some(act) => {
            if let Some(a) = act {
                run_act(h, a);
            }
            LRESULT(0)
        }
        None => unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
}

impl Shell {
    /// `None`: Windows'un varsayılanı. `Some(act)`: işlendi, ardından `act` yapılır.
    fn handle(&mut self, h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<Option<Act>> {
        let is_bar = self.bar.as_ref().is_some_and(|b| b.hwnd == h);
        let is_prev = self.preview.as_ref().is_some_and(|b| b.hwnd == h);
        let k = scale(h);
        let at = || ((lp.0 & 0xFFFF) as i16 as f32 / k, (lp.0 >> 16 & 0xFFFF) as i16 as f32 / k);
        if self.menus.as_ref().is_some_and(|m| m.player.panel.hwnd == h) {
            if msg == WM_DPICHANGED {
                let r = unsafe { *(lp.0 as *const RECT) };
                let _ = unsafe { SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_NOZORDER) };
                return Some(None);
            }
            if let Some(result) = self.player_msg(h, msg, at()) {
                return Some(result);
            }
        }
        if self.menus.as_ref().is_some_and(|m| m.start.panel.hwnd == h || m.center.panel.hwnd == h || m.pop.panel.hwnd == h) {
            if let Some(r) = self.panel_msg(h, msg, wp, at()) {
                return Some(r);
            }
        }
        if self.desk.as_ref().is_some_and(|d| d.hwnd == h) {
            if let Some(r) = self.desk_msg(msg, wp, lp, at()) {
                return Some(r);
            }
        }
        if msg == self.hook_msg {
            if let Some(a) = self.shell_key(wp.0 as u32, lp) {
                return Some(Some(a));
            }
            self.shell_event(h, wp.0, HWND(lp.0 as *mut c_void));
            return Some(None);
        }
        if msg == self.explorer_msg && is_bar {
            // Explorer yeniden başladı: yeni çubuğu gizle, yerimizi yeniden ayır. Yeni sürecin çubuğunu
            // `T_TICK` da denetler (olay kancası eski sürece bağlıydı).
            if windows_bar().is_some_and(|t| t.0 as isize != HIDDEN.load(AO::Relaxed)) {
                hide_windows_bar();
            }
            self.redock();
            return Some(None);
        }
        match msg {
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                unsafe { BeginPaint(h, &mut ps) };
                let dt = self.frame_time(h);
                let busy = match (&mut self.bar, &mut self.preview, &mut self.widgets) {
                    (Some(b), ..) if is_bar => b.paint(&self.style, self.now.as_ref(), dt),
                    (_, Some(p), _) if is_prev => p.paint(&self.style, dt),
                    (.., Some(w)) => w.paint(&self.style, self.now.as_ref(), dt),
                    _ => false,
                };
                let _ = unsafe { EndPaint(h, &ps) };
                self.animate(h, busy);
            }
            WM_TIMER => self.timer(h, wp.0),
            WM_SETTINGCHANGE => {
                let animations = client_animations();
                // Kullanıcı animasyon tercihini değiştirmiş olabilir.
                if is_bar {
                    flow::claim();
                }
                if std::mem::replace(&mut self.animations, animations) != animations {
                    self.redraw_all();
                    if let Some(p) = &self.preview {
                        redraw(p.hwnd);
                    }
                    if let Some(m) = &self.menus {
                        for panel in [&m.start.panel, &m.center.panel, &m.pop.panel, &m.player.panel] {
                            if panel.visible {
                                redraw(panel.hwnd);
                            }
                        }
                    }
                }
                return None;
            }
            WM_HOTKEY => return Some(alone::hotkey(wp.0)),
            WM_SYSCOMMAND if is_bar && wp.0 as u32 & 0xFFF0 == SC_TASKLIST => return Some(Some(Act::WinStart)),
            WM_TRAY => {
                let p = &mut self.menus.as_mut()?.pop;
                if let Some((t, b)) = tray::BALLOON.lock().unwrap().take() {
                    return Some(Some(Act::Toast(t, b)));
                }
                if p.panel.visible && p.kind == Kind::Tray {
                    p.collect();
                    let r = self.pop_rect()?;
                    let _ = unsafe { SetWindowPos(self.menus.as_ref()?.pop.panel.hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_NOZORDER) };
                    redraw(self.menus.as_ref()?.pop.panel.hwnd);
                }
            }
            WM_WINSTART => return Some(Some(Act::WinStart)),
            WM_FRONT => return Some(Some(Act::Front(h))),
            WM_FLOW => return Some(Some(Act::Show(HWND(wp.0 as *mut c_void)))),
            WM_ICONS | WM_APPS => {
                let m = self.menus.as_mut()?;
                if msg == WM_ICONS {
                    m.icons.collect();
                } else {
                    m.start.collect();
                }
                redraw(m.start.panel.hwnd);
                redraw(m.center.panel.hwnd);
            }
            WM_NOTES => {
                let (m, b) = (self.menus.as_mut()?, self.bar.as_mut()?);
                m.center.state = m.notes.now.lock().unwrap().clone();
                let newest = m.center.state.notes.first().map_or(0, |n| n.time);
                if m.seen.is_none() || m.center.panel.visible {
                    m.seen = Some(newest);
                }
                b.net = m.center.state.net;
                b.unread = m.seen.is_some_and(|s| newest > s);
                redraw(b.hwnd);
                redraw(m.center.panel.hwnd);
                // Köşedeki bildirim kutusunu normalde Windows gösterir.
                if alone::on() && b.unread && m.toasted != newest {
                    m.toasted = newest;
                    let n = &m.center.state.notes[0];
                    return Some(Some(Act::Toast(n.title.clone(), n.body.clone())));
                }
            }
            WM_MEDIA => {
                let was_empty = self.now.is_none();
                self.now = self.media.as_ref()?.now.lock().unwrap().clone();
                let show_player = was_empty && self.now.is_some() && !self.full;
                if self.now.is_none() {
                    if let Some(player) = self.menus.as_mut().map(|m| &mut m.player) {
                        player.panel.hide();
                    }
                }
                let id = self.now.as_ref().map_or(u32::MAX, |m| m.art_id);
                if id != self.art_id {
                    self.art_id = id;
                    if let Some(x) = &mut self.widgets {
                        x.art = self.now.as_ref().and_then(|m| m.art.clone()).map(Image::from_shared_bgra);
                    }
                }
                if let Some(p) = self.menus.as_ref().map(|m| &m.player).filter(|p| p.panel.visible) {
                    redraw(p.panel.hwnd);
                }
                self.redraw_all();
                if show_player {
                    return Some(Some(Act::ShowMedia));
                }
            }
            WM_DPICHANGED if is_bar => {
                let b = self.bar.as_ref()?;
                if b.drag.is_none() {
                    let r = unsafe { *(lp.0 as *const RECT) };
                    float_bar(h, floating::place(b.placement, Some(r), floating::screen_for(&r, h), k), false);
                }
                redraw(h);
            }
            WM_DISPLAYCHANGE if is_bar => self.redock(),
            WM_MOUSEMOVE => {
                if let Some(r) = self.bar.as_ref().filter(|_| is_bar).and_then(|b| b.drag.as_ref()?.next(h, b.placement.vertical())) {
                    float_bar(h, r, false);
                    redraw(h);
                    return Some(None);
                }
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                let _ = unsafe { TrackMouseEvent(&mut t) };
                self.hover(h, Some(at()));
            }
            WM_MOUSELEAVE => self.hover(h, None),
            WM_LBUTTONDOWN => {
                if let Some(b) = self.bar.as_mut().filter(|_| is_bar) {
                    if let Some(drag) = b.float_handle(at()).and_then(|handle| floating::Drag::start(h, handle)) {
                        b.drag = Some(drag);
                        b.down = None;
                        b.hot = None;
                        if let Some(p) = &mut self.preview {
                            p.hide();
                        }
                        if let Some(m) = &mut self.menus {
                            m.start.panel.hide();
                            m.center.panel.hide();
                            m.pop.panel.hide();
                        }
                        // Arka plan penceresi, fare sınırlarından çıkınca hareket iletilerini alamaz.
                        let _ = unsafe { SetForegroundWindow(h) };
                        unsafe { SetCapture(h) };
                        return Some(None);
                    }
                    b.press(at());
                    redraw(h);
                } else if let Some(w) = self.widgets.as_ref().filter(|w| w.hwnd == h) {
                    if w.hit(at()).is_none() {
                        return Some(Some(Act::DragWidgets));
                    }
                }
            }
            WM_LBUTTONUP | WM_CAPTURECHANGED | WM_CANCELMODE if is_bar && self.bar.as_ref()?.drag.is_some() => {
                self.finish_bar_drag(h, msg != WM_CAPTURECHANGED);
            }
            WM_LBUTTONUP => return Some(self.click(h, at())),
            WM_MBUTTONUP if is_bar => {
                let b = self.bar.as_ref()?;
                return Some(b.app(b.hit(at())).and_then(|a| a.target()).map(Act::Launch));
            }
            WM_RBUTTONUP if is_bar => {
                if let Some(p) = &mut self.preview {
                    p.hide();
                }
                return Some(Some(match self.bar.as_ref()?.hit(at()) {
                    Some(Hit::App(i)) => Act::AppMenu(i),
                    Some(Hit::Volume) => Act::Launch(SOUND_SETTINGS.into()),
                    _ => Act::BarMenu,
                }));
            }
            WM_MOUSEWHEEL if is_bar => {
                let b = self.bar.as_mut()?;
                let hit = floating::cursor_client(h).and_then(|p| b.hit(p));
                let delta = (wp.0 >> 16) as i16;
                if hit == Some(Hit::Volume) {
                    sys::change_volume(f32::from(delta) / 120.0 * 0.02);
                    b.volume = sys::volume();
                    redraw(h);
                } else if b.wheel_apps(hit, delta) {
                    let _ = unsafe { KillTimer(Some(h), T_HOVER) };
                    if let Some(p) = &mut self.preview {
                        p.hide();
                    }
                    redraw(h);
                }
            }
            WM_WINDOWPOSCHANGING if self.widgets.as_ref().is_some_and(|w| w.hwnd == h) => {
                // Tıklamak ya da sürüklemek öne getirmesin.
                let p = unsafe { &mut *(lp.0 as *mut WINDOWPOS) };
                match above_desktop(h) {
                    Some(after) => {
                        p.hwndInsertAfter = after;
                        p.flags &= !SWP_NOZORDER;
                    }
                    None => p.flags |= SWP_NOZORDER,
                }
            }
            WM_EXITSIZEMOVE if self.widgets.as_ref().is_some_and(|w| w.hwnd == h) => {
                let mut r = RECT::default();
                if unsafe { GetWindowRect(h, &mut r) }.is_ok() {
                    sys::reg_set("WidgetsX", Some(r.left.max(0) as u32));
                    sys::reg_set("WidgetsY", Some(r.top.max(0) as u32));
                }
            }
            _ => return None,
        }
        Some(None)
    }

    fn finish_bar_drag(&mut self, h: HWND, release: bool) {
        let Some(b) = self.bar.as_mut() else { return };
        let Some(drag) = b.drag.take() else { return };
        if release {
            let _ = unsafe { ReleaseCapture() };
        }
        if let Some(r) = floating::bounds(h) {
            let mut point = POINT::default();
            let move_to_edge = drag.handle == floating::Handle::Move && unsafe { GetCursorPos(&mut point) }.is_ok();
            let screen = if move_to_edge {
                let cursor = RECT { left: point.x, top: point.y, right: point.x + 1, bottom: point.y + 1 };
                floating::screen_for(&cursor, h)
            } else {
                floating::screen_for(&r, h)
            };
            let placement = if move_to_edge { floating::snap(point, screen, scale(h)) } else { b.placement };
            let r = floating::place(placement, Some(oriented(r, b.placement, placement)), screen, scale(h));
            b.placement = placement;
            float_bar(h, r, false);
            floating::save(placement, r);
        }
        if !drag.previous.is_invalid() && drag.previous != h && unsafe { GetForegroundWindow() } == h {
            let _ = unsafe { SetForegroundWindow(drag.previous) };
        }
        redraw(h);
    }

    fn redock(&self) {
        // Windows çubuğu geçici gösterilirken bizimki gizli kalır; bitince yeniden yerleşir.
        if let Some(b) = self.bar.as_ref().filter(|_| !PEEK.load(AO::SeqCst)) {
            if b.drag.is_none() {
                if let Some(r) = floating::bounds(b.hwnd) {
                    let fitted = floating::place(b.placement, Some(r), floating::screen_for(&r, b.hwnd), scale(b.hwnd));
                    if r != fitted {
                        float_bar(b.hwnd, fitted, false);
                    }
                }
            }
        }
    }

    fn frame_time(&mut self, h: HWND) -> f32 {
        let now = Instant::now();
        let clock = self.frames.entry(h.0 as isize).or_insert(FrameClock { last: now, running: false });
        let dt = now.duration_since(std::mem::replace(&mut clock.last, now)).as_secs_f32();
        if !self.animations {
            return f32::INFINITY;
        }
        // Uzun aradan sonraki ilk kare sıçramasın.
        if dt == 0.0 || dt > 0.05 { 0.016 } else { dt }
    }

    fn animate(&mut self, h: HWND, busy: bool) {
        let Some(clock) = self.frames.get_mut(&(h.0 as isize)) else { return };
        let show = busy && unsafe { IsWindowVisible(h) }.as_bool();
        match (clock.running, show) {
            (false, true) => {
                // 16 ms, varsayılan Windows zamanlayıcı çözünürlüğünde iki adıma yuvarlanabilir.
                clock.running = unsafe { SetTimer(Some(h), T_FRAME, 15, None) } != 0;
            }
            (true, false) => {
                let _ = unsafe { KillTimer(Some(h), T_FRAME) };
                clock.running = false;
            }
            _ => {}
        }
    }

    fn player_msg(&mut self, h: HWND, msg: u32, at: (f32, f32)) -> Option<Option<Act>> {
        let dt = if msg == WM_PAINT { self.frame_time(h) } else { 0.0 };
        let p = &mut self.menus.as_mut()?.player;
        match msg {
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                unsafe { BeginPaint(h, &mut ps) };
                let busy = p.paint(&self.style, dt, self.now.as_ref());
                let _ = unsafe { EndPaint(h, &ps) };
                self.animate(h, busy);
            }
            WM_LBUTTONDOWN if sys::reg_get("MediaBarLocked").unwrap_or(1) == 0 && p.panel.hit(at).is_none() => return Some(Some(Act::DragWidgets)),
            WM_LBUTTONUP => {
                let action = p.click(at, false, self.now.as_ref());
                redraw(h);
                return Some(action);
            },
            WM_MOUSEMOVE => {
                let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                let _ = unsafe { TrackMouseEvent(&mut track) };
                let old = p.panel.hot();
                p.panel.mouse = Some(at);
                if old != p.panel.hot() {
                    redraw(h);
                }
            }
            WM_MOUSELEAVE => {
                p.panel.mouse = None;
                redraw(h);
            }
            WM_EXITSIZEMOVE => {
                if let Some(r) = floating::bounds(h) {
                    sys::reg_set("MediaBarX", Some(r.left as u32));
                    sys::reg_set("MediaBarY", Some(r.top as u32));
                }
            }
            WM_TIMER => return None,
            _ => return None,
        }
        Some(None)
    }

    fn panel_msg(&mut self, h: HWND, msg: u32, wp: WPARAM, at: (f32, f32)) -> Option<Option<Act>> {
        let dt = if msg == WM_PAINT { self.frame_time(h) } else { 0.0 };
        let Menus { start, center, pop, icons, .. } = self.menus.as_mut()?;
        let (is_start, is_pop) = (start.panel.hwnd == h, pop.panel.hwnd == h);
        // Ses kaydırıcısı ses kutusuna aittir.
        let mut none = (None, false);
        let (panel, volume, drag) = if is_start {
            (&mut start.panel, &mut none.0, &mut none.1)
        } else if is_pop {
            (&mut pop.panel, &mut pop.volume, &mut pop.drag)
        } else {
            (&mut center.panel, &mut none.0, &mut none.1)
        };
        match msg {
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                unsafe { BeginPaint(h, &mut ps) };
                let busy = if is_start { start.paint(&self.style, icons, dt) } else if is_pop { pop.paint(&self.style, dt, self.now.as_ref()) } else { center.paint(&self.style, icons, dt) };
                let _ = unsafe { EndPaint(h, &ps) };
                self.animate(h, busy);
                return Some(None);
            }
            // Başka yere tıklanınca kapan.
            // Windows Başlat kapanınca Windows odağı az sonra eski pencereye verir: geri al.
            WM_SHOWWINDOW if wp.0 == 0 && is_start => { panel.visible = false; }
            WM_ACTIVATE if wp.0 & 0xFFFF == 0 && (search_flow::opening(h.0 as isize) || (is_start && (panel.switching.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) || search_flow::visible_window(search_flow::SEARCH_TITLE) != 0))) => {}
            WM_ACTIVATE if wp.0 & 0xFFFF == 0 && panel.keep.take().is_some_and(|t| t.elapsed().as_millis() < 300) => {
                let _ = unsafe { PostMessageW(Some(h), WM_FRONT, WPARAM(0), LPARAM(0)) };
            }
            WM_ACTIVATE if is_pop && wp.0 & 0xFFFF == 0 && pop.tray_context.take().is_some_and(|at| at.elapsed() < Duration::from_secs(2)) => {}
            WM_ACTIVATE if wp.0 & 0xFFFF == 0 => panel.hide(),
            WM_MOUSEMOVE => {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                let _ = unsafe { TrackMouseEvent(&mut t) };
                let old = panel.hot();
                panel.mouse = Some(at);
                if *drag {
                    *volume = panel::slide(panel, at.0);
                } else if old == panel.hot() {
                    return Some(None);
                }
            }
            WM_MOUSELEAVE => panel.mouse = None,
            WM_MOUSEWHEEL if is_pop && pop.kind == Kind::Volume => {
                sys::change_volume((wp.0 >> 16) as i16 as f32 / 120.0 * 0.02);
                *volume = sys::volume();
            }
            WM_MOUSEWHEEL => panel.wheel((wp.0 >> 16) as i16 as f32 / 120.0),
            WM_LBUTTONDOWN if panel.hit(at) == Some(panel::Hit::Volume) => {
                *drag = true;
                *volume = panel::slide(panel, at.0);
                unsafe { SetCapture(h) };
            }
            WM_LBUTTONUP if *drag => {
                *drag = false;
                let _ = unsafe { ReleaseCapture() };
            }
            WM_LBUTTONUP => {
                redraw(h);
                return Some(if is_start { start.click(at) } else if is_pop { pop.click(at, false, self.now.as_ref()) } else { center.click(at) });
            }
            WM_RBUTTONUP if is_pop => return Some(pop.click(at, true, self.now.as_ref())),
            WM_RBUTTONUP if is_start => return Some(panel.hit(at).filter(|x| start.item(*x).is_some()).map(Act::StartMenu)),
            WM_CHAR if is_start => start.typed(char::from_u32(wp.0 as u32)?),
            WM_KEYDOWN if is_start => {
                redraw(h);
                return Some(start.key(VIRTUAL_KEY(wp.0 as u16)));
            }
            WM_KEYDOWN if wp.0 as u16 == VK_ESCAPE.0 => panel.hide(),
            _ => return None,
        }
        redraw(h);
        Some(None)
    }

    /// Paneli açılmaya hazırlar: (pencere, ekrandaki yeri). Açıksa kapatır.
    fn toggle_panel(&mut self, what: Open) -> Option<(HWND, RECT)> {
        let (b, m) = (self.bar.as_mut()?, self.menus.as_mut()?);
        if let Some(p) = &mut self.preview {
            p.hide();
        }
        let same = !matches!(what, Open::Pop(k) if k != m.pop.kind);
        let p = match what {
            Open::Start => &mut m.start.panel,
            Open::Center => &mut m.center.panel,
            Open::Pop(_) => &mut m.pop.panel,
        };
        if p.visible && same {
            p.hide();
            return None;
        }
        let fg = unsafe { GetForegroundWindow() };
        if b.apps.find(fg).is_some() {
            m.back = fg;
        } else if b.apps.find(b.active).is_some() {
            m.back = b.active;
        }
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(b.hwnd, &mut r) };
        let k = scale(b.hwnd);
        let gap = (10.0 * k) as i32;
        let (w, h) = match what {
            Open::Start => {
                m.start.open();
                m.start.load(b.hwnd, WM_APPS); // yeni kurulanlar
                (start::W, start::H)
            }
            Open::Center => {
                m.center.open();
                m.notes.send(notes::Cmd::Refresh);
                m.seen = m.center.state.notes.first().map(|n| n.time).or(m.seen);
                b.unread = false;
                redraw(b.hwnd);
                (center::W, center::H)
            }
            Open::Pop(k) => {
                m.pop.open(k);
                let vertical = b.placement.vertical();
                let popup = self.pop_rect()?;
                let p = &mut self.menus.as_mut()?.pop.panel;
                p.enter_from(r, popup, vertical);
                return Some((p.hwnd, popup));
            }
        };
        let (w, h) = ((w * k) as i32, (h * k) as i32);
        let start = what == Open::Start;
        let button = b.rect_of(if start { Hit::Start } else { Hit::Clock });
        if start {
            m.start.panel.flow_anchor = button.map(|button| (
                r.left + ((button.x + button.w * 0.5) * k) as i32,
                r.top + ((button.y + button.h * 0.5) * k) as i32,
            ));
        }
        let x = if start {
            button.map_or(r.left + (r.right - r.left - w) / 2, |b| r.left + ((b.x + b.w / 2.0) * k) as i32 - w / 2)
        } else { r.right - w - gap };
        let screen = monitor(b.hwnd);
        let popup = if b.placement.vertical() {
            let y = button.map_or(if start { r.top } else { r.bottom - h }, |b| r.top + ((b.y + b.h / 2.0) * k) as i32 - h / 2);
            floating::side_popup(r, screen, y, w, h, gap, b.placement)
        } else {
            floating::popup(r, screen, x, w, h, gap)
        };
        let panel = if start { &mut m.start.panel } else { &mut m.center.panel };
        panel.enter_from(r, popup, b.placement.vertical());
        Some((panel.hwnd, popup))
    }

    /// Küçük kutunun ekrandaki yeri: ait olduğu düğmenin üstü; bildirim köşede.
    fn pop_rect(&self) -> Option<RECT> {
        let (b, p) = (self.bar.as_ref()?, &self.menus.as_ref()?.pop);
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(b.hwnd, &mut r) };
        let k = scale(b.hwnd);
        let gap = (10.0 * k) as i32;
        let (w, h) = p.size();
        let (w, h) = ((w * k) as i32, (h * k) as i32);
        let button = b.rect_of(match p.kind {
            Kind::Tray => Hit::Tray,
            Kind::Volume => Hit::Volume,
            Kind::Media => Hit::Media,
            Kind::Toast => Hit::Desktop,
        })?;
        let x = (r.left + ((button.x + button.w / 2.0) * k) as i32 - w / 2).min(r.right - w - if p.kind == Kind::Toast { gap } else { 0 });
        let screen = monitor(b.hwnd);
        Some(if b.placement.vertical() {
            let y = r.top + ((button.y + button.h / 2.0) * k) as i32 - h / 2;
            floating::side_popup(r, screen, y, w, h, gap, b.placement)
        } else {
            floating::popup(r, screen, x, w, h, gap)
        })
    }

    /// Kabuk olaylarıyla gelen tuşlar; Explorer varken bunları o işler.
    fn shell_key(&self, code: u32, lp: LPARAM) -> Option<Act> {
        if !alone::on() {
            return None;
        }
        match code {
            HSHELL_TASKMAN => Some(Act::WinStart),
            HSHELL_APPCOMMAND => {
                // APPCOMMAND_* (winuser.h)
                match (lp.0 >> 16) as u32 & 0x0FFF {
                    8 => return Some(Act::Mute),
                    9 => sys::change_volume(-0.02),
                    10 => sys::change_volume(0.02),
                    11 => return Some(Act::Media(MediaCmd::Next)),
                    12 => return Some(Act::Media(MediaCmd::Prev)),
                    14 => return Some(Act::Media(MediaCmd::Toggle)),
                    _ => {}
                }
                None
            }
            _ => None,
        }
    }

    /// Masaüstü penceresi; `None`: ortak yola devam.
    fn desk_msg(&mut self, msg: u32, wp: WPARAM, lp: LPARAM, at: (f32, f32)) -> Option<Option<Act>> {
        let d = self.desk.as_mut()?;
        match msg {
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                unsafe { BeginPaint(d.hwnd, &mut ps) };
                d.paint(&self.style);
                let _ = unsafe { EndPaint(d.hwnd, &ps) };
            }
            WM_DESK if wp.0 <= 1 => {
                d.collect();
                redraw(d.hwnd);
            }
            // Art arda gelen dosya olayları tek okumada toplanır.
            WM_DESK if wp.0 == 2 => unsafe {
                SetTimer(Some(d.hwnd), T_DESK, 300, None);
            },
            WM_DESK => {
                for e in win::take_events() {
                    if let win::ShellEvent::Rename(p) = e {
                        return Some(Some(Act::Folder(p))); // ana pencerede seçili açılır
                    }
                }
                d.load();
            }
            WM_WINDOWPOSCHANGING => {
                let p = unsafe { &mut *(lp.0 as *mut WINDOWPOS) };
                p.hwndInsertAfter = HWND_BOTTOM;
                p.flags &= !SWP_NOZORDER;
            }
            WM_SETTINGCHANGE if wp.0 as u32 == SPI_SETDESKWALLPAPER.0 => d.load(),
            WM_DISPLAYCHANGE => {
                let m = monitor(d.hwnd);
                let _ = unsafe { SetWindowPos(d.hwnd, None, m.left, m.top, m.right - m.left, m.bottom - m.top, SWP_NOACTIVATE) };
                d.load();
            }
            _ => return d.message(msg, wp, at),
        }
        Some(None)
    }

    /// Pencerenin yerini saklar: küçüldükten sonra Windows bunu söylemez.
    fn remember(&mut self, h: HWND) {
        if h.is_invalid() || unsafe { IsIconic(h) }.as_bool() {
            return;
        }
        if let Some(r) = visible_frame(h) {
            if self.seen.len() > 64 {
                self.seen.retain(|h, _| unsafe { IsWindow(Some(HWND(*h as *mut c_void))) }.as_bool());
            }
            self.seen.insert(h.0 as isize, r);
        }
    }

    fn flow(&self, window: HWND, kind: flow::Kind) -> bool {
        let Some(b) = self.bar.as_ref().filter(|_| self.animations) else { return false };
        let Some(icon) = b.place_of(window) else { return false };
        flow::start(flow::Job { window, seen: self.seen.get(&(window.0 as isize)).copied(), icon, bar: b.hwnd, placement: b.placement }, kind)
    }

    fn nudge(&mut self, window: HWND, n: bar::Nudge) {
        let Some(b) = self.bar.as_mut() else { return };
        if let Some(i) = b.apps.list.iter().position(|a| a.wins.iter().any(|w| w.hwnd == window)) {
            b.nudge(Hit::App(i), n);
            redraw(b.hwnd);
        }
    }

    fn redraw_all(&self) {
        self.bar.iter().map(|b| b.hwnd).chain(self.widgets.iter().map(|w| w.hwnd)).for_each(redraw);
    }

    fn shell_event(&mut self, main: HWND, code: usize, target: HWND) {
        // HSHELL_FLASH = REDRAW | HIGHBIT; RUDEAPPACTIVATED = ACTIVATED | HIGHBIT
        // Etkin pencere çizgisi, pencere listesinin yenilenmesini beklemez.
        if code as u32 & 0x7FFF == HSHELL_WINDOWACTIVATED {
            self.remember(unsafe { GetForegroundWindow() });
            self.follow();
            self.check_fullscreen();
        }
        match (code as u32 & 0x7FFF, code & 0x8000 != 0) {
            (HSHELL_REDRAW, true) => {
                if let Some(w) = self.bar.as_mut().and_then(|b| b.apps.find(target)) {
                    w.flash = true;
                    redraw(main);
                }
            }
            // Art arda gelen olaylar tek yenilemede toplanır. Bekleyen yenileme ertelenmez: başlığını sürekli değiştiren bir
            // pencere yoksa yenilemeyi hiç yaptırmaz.
            (HSHELL_WINDOWACTIVATED | HSHELL_WINDOWCREATED | HSHELL_WINDOWDESTROYED | HSHELL_REDRAW, _) if !self.pending => {
                self.pending = true;
                unsafe { SetTimer(Some(main), T_REFRESH, 40, None) };
            }
            _ => {}
        }
    }

    fn timer(&mut self, h: HWND, id: usize) {
        if !matches!(id, T_TICK | T_PEEK | T_EDGE | T_FRAME) {
            let _ = unsafe { KillTimer(Some(h), id) };
        }
        match id {
            T_FRAME if unsafe { IsWindowVisible(h) }.as_bool() => redraw(h),
            T_FRAME => self.animate(h, false),
            T_EDGE => self.update_bar_visibility(),
            T_REFRESH => {
                self.pending = false;
                self.refresh();
            }
            T_TICK => {
                self.remember(unsafe { GetForegroundWindow() });
                if let Some(w) = &mut self.widgets {
                    w.tick();
                    redraw(w.hwnd);
                }
                if let Some(m) = self.menus.as_ref().filter(|m| m.player.panel.visible && self.now.as_ref().is_some_and(|media| media.playing && media.length > 0.0)) {
                    redraw(m.player.panel.hwnd);
                }
                if let Some(m) = self.menus.as_mut().filter(|m| m.pop.panel.visible && m.pop.kind == Kind::Volume && !m.pop.drag) {
                    m.pop.volume = sys::volume();
                    redraw(m.pop.panel.hwnd);
                }
                if let Some(b) = &mut self.bar {
                    if self.leave && alone::settled() {
                        self.leave = false;
                        leave_explorer(b.hwnd);
                    }
                    let mut r = RECT::default();
                    if let (Ok(()), Some(t)) = (unsafe { GetWindowRect(b.hwnd, &mut r) }, b.rect_of(Hit::Tray)) {
                        let (k, x) = (scale(b.hwnd), r.left);
                        let anchor = RECT {
                            left: x + (t.x * k) as i32, right: x + ((t.x + t.w) * k) as i32,
                            top: r.top + (t.y * k) as i32, bottom: r.top + ((t.y + t.h) * k) as i32,
                        };
                        *tray::ANCHOR.lock().unwrap() = (anchor, b.placement.appbar_edge());
                    }
                    let (c, v) = (bar::clock(), sys::volume());
                    if c != b.clock || v != b.volume {
                        (b.clock, b.volume) = (c, v);
                        redraw(b.hwnd);
                    }
                    if let Some(t) = windows_bar().filter(|t| !PEEK.load(AO::Relaxed) && unsafe { IsWindowVisible(*t) }.as_bool()) {
                        HIDDEN.store(t.0 as isize, AO::SeqCst);
                        let _ = unsafe { ShowWindow(t, SW_HIDE) };
                    }
                }
                self.follow();
                self.check_fullscreen();
            }
            T_HOVER => {
                let (Some(b), Some(p)) = (&self.bar, &mut self.preview) else { return };
                show_preview(b, p);
            }
            T_LEAVE => {
                // Fare önizlemeye geçtiyse açık kalsın.
                let (Some(b), Some(p)) = (&self.bar, &mut self.preview) else { return };
                let mut c = POINT::default();
                let _ = unsafe { GetCursorPos(&mut c) };
                let over = unsafe { WindowFromPoint(c) };
                if over != p.hwnd && b.app(b.hot).is_none() {
                    p.hide();
                }
            }
            T_PEEK => self.end_peek(h),
            T_TOAST => {
                if let Some(m) = self.menus.as_mut().filter(|m| m.pop.kind == Kind::Toast) {
                    m.pop.panel.hide();
                }
            }
            T_DESK => self.desk.iter().for_each(Desk::load),
            _ => {}
        }
    }

    fn follow(&mut self) {
        if let Some(b) = &mut self.bar {
            if sync_active(b) {
                redraw(b.hwnd);
            }
        }
    }

    fn refresh(&mut self) {
        if let Some(w) = &self.widgets {
            if let Some(after) = above_desktop(w.hwnd) {
                let _ = unsafe { SetWindowPos(w.hwnd, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
            }
        }
        let Some(b) = &mut self.bar else { return };
        b.apps.refresh(Bar::icon_px(scale(b.hwnd)), Some(b.hwnd));
        sync_active(b);
        if let Some(w) = b.apps.find(b.active) {
            w.flash = false;
        }
        redraw(b.hwnd);
        self.check_fullscreen();
    }

    /// Kenardaki çubuğu çakışma, tam ekran ve açık kullanıcı isteğine göre gösterir.
    fn check_fullscreen(&mut self) {
        let Some(b) = self.bar.as_ref() else { return };
        let h = b.hwnd;
        let fg = unsafe { GetForegroundWindow() };
        let full = fullscreen(fg, h);
        self.covered = b.layout_locked && b.placement.is_edge() && !full
            && floating::bounds(h).is_some_and(|rect| foreground_covers(fg, rect));
        if full != self.full {
            self.full = full;
            if full {
                self.revealed = None;
                self.edge_entered = None;
                self.finish_bar_drag(h, true);
                if let Some(p) = &mut self.preview {
                    p.hide();
                }
                if let Some(m) = &mut self.menus {
                    m.start.panel.hide();
                    m.center.panel.hide();
                    m.pop.panel.hide();
                    m.player.panel.hide();
                }
            }
        }
        self.update_bar_visibility();
    }

    fn update_bar_visibility(&mut self) {
        let Some(b) = self.bar.as_ref() else { return };
        let (h, placement) = (b.hwnd, b.placement);
        let Some(rect) = floating::bounds(h) else { return };
        let (full, covered) = (self.full, self.covered);
        if PEEK.load(AO::Relaxed) {
            self.poll_edge(h, false);
            return;
        }
        let visible = unsafe { IsWindowVisible(h) }.as_bool();
        let now = Instant::now();
        let mut point = POINT::default();
        let has_cursor = (covered || self.revealed.is_some()) && unsafe { GetCursorPos(&mut point) }.is_ok();
        let over_bar = has_cursor && floating::contains(rect, point);
        let edge_screen = (covered && has_cursor && !over_bar).then(|| monitor(h));
        let over = over_bar || edge_screen.is_some_and(|screen| floating::edge_corridor(point, placement, rect, screen));
        let panel = self.preview.as_ref().is_some_and(|p| p.app.is_some())
            || self.menus.as_ref().is_some_and(|m| m.start.panel.visible || m.center.panel.visible || m.pop.panel.visible);
        if over || panel {
            if let Some(until) = &mut self.revealed {
                *until = (*until).max(now + Duration::from_millis(350));
            }
        }
        if self.revealed.is_some_and(|until| until <= now) {
            self.revealed = None;
        }
        if !visible && edge_screen.is_some_and(|screen| floating::edge_trigger(point, placement, rect, screen, scale(h))) {
            let entered = self.edge_entered.get_or_insert(now);
            if now.duration_since(*entered) >= Duration::from_millis(150) {
                self.revealed = Some(now + Duration::from_millis(650));
            }
        } else {
            self.edge_entered = None;
        }
        let show = !full && (!covered || self.revealed.is_some() || (visible && (over || panel)));
        if show != visible {
            let _ = unsafe { ShowWindow(h, if show { SW_SHOWNA } else { SW_HIDE }) };
        }
        self.poll_edge(h, covered || self.revealed.is_some());
    }

    fn poll_edge(&mut self, h: HWND, on: bool) {
        if std::mem::replace(&mut self.edge_timer, on) != on {
            if on {
                unsafe { SetTimer(Some(h), T_EDGE, 75, None) };
            } else {
                let _ = unsafe { KillTimer(Some(h), T_EDGE) };
            }
        }
    }

    /// Bildirim simgeleri için gösterilen Windows çubuğundan çıkılınca kendi çubuğumuza dön.
    fn end_peek(&mut self, h: HWND) {
        let Some(t) = windows_bar() else { return };
        let (mut r, mut c) = (RECT::default(), POINT::default());
        let fg = unsafe {
            let _ = GetWindowRect(t, &mut r);
            let _ = GetCursorPos(&mut c);
            GetForegroundWindow()
        };
        let mut pid = (0, 0);
        unsafe {
            GetWindowThreadProcessId(fg, Some(&mut pid.0));
            GetWindowThreadProcessId(t, Some(&mut pid.1));
        }
        // Simgenin menüsü açıkken ya da fare çubuğun üzerindeyken bekle.
        let over_bar = c.x >= r.left && c.x < r.right && c.y >= r.top && c.y < r.bottom;
        if fg == t || over_bar || (pid.0 != 0 && pid.0 == pid.1 && fg != unsafe { GetShellWindow() }) {
            return;
        }
        let _ = unsafe { KillTimer(Some(h), T_PEEK) };
        PEEK.store(false, AO::SeqCst);
        unsafe {
            let _ = ShowWindow(t, SW_HIDE);
        }
        self.redock();
        self.check_fullscreen();
    }

    fn hover(&mut self, h: HWND, p: Option<(f32, f32)>) {
        if let Some(w) = self.widgets.as_mut().filter(|w| w.hwnd == h) {
            let hot = p.and_then(|p| w.hit(p));
            if std::mem::replace(&mut w.hot, hot) != hot {
                redraw(h);
            }
            return;
        }
        let (Some(b), Some(v)) = (&mut self.bar, &mut self.preview) else { return };
        let leave = || unsafe {
            SetTimer(Some(b.hwnd), T_LEAVE, 180, None);
        };
        if v.hwnd == h {
            if v.hover(p) {
                redraw(h);
            }
            if p.is_none() {
                leave();
            }
            return;
        }
        let hot = p.and_then(|p| b.hit(p));
        if hot == b.hot {
            return;
        }
        if b.app(hot).is_none() {
            let _ = unsafe { KillTimer(Some(b.hwnd), T_HOVER) };
            leave();
        } else {
            // Önizleme zaten açıksa komşu düğmeye hemen geç.
            let wait = if v.app.is_some() { 40 } else { 380 };
            unsafe { SetTimer(Some(b.hwnd), T_HOVER, wait, None) };
        }
        b.hot = hot;
        // Fare çubuktan çıktı.
        if p.is_none() {
            b.down = None;
        }
        redraw(h);
    }

    fn click(&mut self, h: HWND, p: (f32, f32)) -> Option<Act> {
        if let Some(w) = self.widgets.as_ref().filter(|w| w.hwnd == h) {
            return w.click(p, self.now.as_ref()?).map(Act::Media);
        }
        let (Some(b), Some(v)) = (&mut self.bar, &mut self.preview) else { return None };
        if v.hwnd == h {
            v.hover(Some(p));
            let a = v.click();
            v.hide();
            return a;
        }
        redraw(h);
        let hit = b.release(p)?;
        if hit == Hit::MoreApps {
            let _ = unsafe { KillTimer(Some(b.hwnd), T_HOVER) };
            b.next_page();
            v.hide();
            return None;
        }
        b.hot = Some(hit);
        let _ = unsafe { KillTimer(Some(b.hwnd), T_HOVER) };
        sync_active(b);
        let act = b.click(hit);
        match &act {
            Some(Act::Minimize(_)) => b.nudge(hit, bar::Nudge::Swallow),
            Some(Act::Activate(_) | Act::Launch(_)) => b.nudge(hit, bar::Nudge::Rise),
            _ => {}
        }
        match (&act, b.app(Some(hit))) {
            (None, Some(_)) => show_preview(b, v),
            _ => v.hide(),
        }
        act
    }
}

/// `fg` çubukta yoksa ait olduğu pencere: uygulamanın iletişim kutusu öndeyken de o uygulama etkindir.
fn listed(b: &Bar, fg: HWND) -> HWND {
    let has = |h: HWND| b.apps.list.iter().any(|a| a.wins.iter().any(|w| w.hwnd == h));
    if has(fg) {
        return fg;
    }
    Some(unsafe { GetAncestor(fg, GA_ROOTOWNER) }).filter(|h| has(*h)).unwrap_or(fg)
}

/// Öndeki pencereyi okur; değiştiyse true. Çubuğun kendi menüsü açılınca etkin uygulama değişmiş sayılmaz.
fn sync_active(b: &mut Bar) -> bool {
    let fg = unsafe { GetForegroundWindow() };
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(fg, Some(&mut pid)) };
    if pid != std::process::id() || fg.0 as isize == DESK.load(AO::Relaxed) {
        let fg = listed(b, fg);
        if let Some(a) = b.apps.list.iter_mut().find(|a| a.wins.iter().any(|w| w.hwnd == fg)) {
            a.last = fg;
        }
        // İstek daha gerçekleşmediyse çizgi isteneni gösterir.
        let fg = match focus::pending() {
            Some((h, true)) => h,
            Some((h, false)) if h == fg => HWND::default(),
            _ => fg,
        };
        return std::mem::replace(&mut b.active, fg) != fg;
    }
    false
}

/// İstenen durumu hemen gösterir; gerçek durum sonra okunur.
fn follow_now() {
    SHELL.with(|s| {
        if let Some(s) = s.borrow_mut().as_mut() {
            s.follow();
        }
    });
}

/// Mağaza uygulamasının çerçeve penceresini Explorer kapatır; o yokken istek uygulamanın kendi penceresine gider ve boş
/// kalan çerçeve gizlenir. Çubuk `bar` sonra listesini yeniler.
fn close(bar: HWND, h: HWND) {
    unsafe {
        if !alone::on() || class_of(h) != "ApplicationFrameWindow" {
            let _ = PostMessageW(Some(h), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0));
            return;
        }
        let core = FindWindowExW(Some(h), None, w!("Windows.UI.Core.CoreWindow"), None).unwrap_or_default();
        if !core.is_invalid() {
            let _ = PostMessageW(Some(core), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        let (bar, h, core) = (bar.0 as isize, h.0 as isize, core.0 as isize);
        std::thread::spawn(move || {
            let t = Instant::now();
            while core != 0 && IsWindow(Some(HWND(core as *mut c_void))).as_bool() {
                // Uygulama kapanmadı (ör. kaydetmeyi soruyor): penceresi kalsın.
                if t.elapsed().as_secs() >= 5 {
                    return;
                }
                std::thread::sleep(Duration::from_millis(30));
            }
            let _ = ShowWindow(HWND(h as *mut c_void), SW_HIDE);
            let _ = PostMessageW(Some(HWND(bar as *mut c_void)), WM_TIMER, WPARAM(T_REFRESH), LPARAM(0));
        });
    }
}

fn show_preview(b: &Bar, p: &mut Preview) {
    let (Some(Hit::App(i)), Some(a)) = (b.hot, b.app(b.hot)) else { return };
    let Some(r) = b.rect_of(Hit::App(i)).filter(|_| p.app != Some(i)) else { return };
    let mut w = RECT::default();
    let _ = unsafe { GetWindowRect(b.hwnd, &mut w) };
    let k = scale(b.hwnd);
    let center = if b.placement.vertical() { w.top as f32 + (r.y + r.h / 2.0) * k } else { w.left as f32 + (r.x + r.w / 2.0) * k };
    p.show(i, a, center, w, monitor(b.hwnd), k, b.placement);
}

// ---------------------------------------------------------------------------
// Eylemler: durum kilidi olmadan çalışır.

/// Öne getirir. Son girdi başka süreçteyse (Windows tuşu) Windows bunu reddeder: ana uygulamanın yöntemine geçilir.
fn front(h: HWND) {
    // Açılan panelin odağını, bekleyen pencere isteği geri almasın.
    focus::cancel();
    unsafe {
        let _ = SetForegroundWindow(h);
        if GetForegroundWindow() != h {
            win::bring_to_front(h.0 as isize);
        }
    }
}

/// Windows Başlat'ını kapatır. Açıkken odağı başka pencereye bırakmadığı için, Windows tuşunun gönderdiği aç/kapa iletisi
/// kullanılır; menü tam açılmadan gelen ileti yok sayılabildiğinden kapanana kadar yinelenir.
fn close_windows_start() {
    win::com_init_sta();
    let Ok(v) = (unsafe { CoCreateInstance::<_, IAppVisibility>(&AppVisibility, None, CLSCTX_ALL) }) else { return };
    let visible = || unsafe { v.IsLauncherVisible() }.is_ok_and(|b| b.as_bool());
    let wait = |until: &dyn Fn() -> bool| {
        (0..20).any(|_| {
            std::thread::sleep(Duration::from_millis(15));
            until()
        })
    };
    // Bildirim, menü öne geçmeden gelir.
    wait(&|| class_of(unsafe { GetForegroundWindow() }) == "Windows.UI.Core.CoreWindow");
    for _ in 0..3 {
        let Some(t) = windows_bar().filter(|_| visible()) else { return };
        let _ = unsafe { PostMessageW(Some(t), WM_SYSCOMMAND, WPARAM(SC_TASKLIST as usize), LPARAM(0)) };
        if wait(&|| !visible()) {
            return;
        }
    }
}

/// Explorer'ı kapatır; başarırsa bu süreç de kapanır ve ana uygulama masaüstünü sunacak yenisini başlatır.
fn leave_explorer(bar: HWND) {
    let bar = bar.0 as isize;
    std::thread::spawn(move || {
        let bar = HWND(bar as *mut c_void);
        win::com_init_sta();
        // Explorer kapanırken görev çubuğu ayarlarını yazar: kullanıcının kendi durumuyla kapansın.
        restore_windows_bar();
        if alone::exit_explorer() {
            let _ = unsafe { PostMessageW(Some(bar), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        } else {
            hide_windows_bar();
        }
    });
}

/// Köşede bildirim kutusu; odağı almaz.
fn toast(bar: HWND, title: String, body: String) {
    let r = SHELL.with(|s| {
        let mut s = s.borrow_mut();
        let s = s.as_mut().filter(|s| !s.full)?;
        let p = &mut s.menus.as_mut()?.pop;
        if p.panel.visible && p.kind != Kind::Toast {
            return None; // açık kutunun yerini alma; bildirim panelde durur
        }
        p.toast = (title, body);
        p.open(Kind::Toast);
        let popup = s.pop_rect()?;
        let b = s.bar.as_ref()?;
        let dock = floating::bounds(b.hwnd)?;
        let p = &mut s.menus.as_mut()?.pop.panel;
        p.enter_from(dock, popup, b.placement.vertical());
        Some((p.hwnd, popup))
    });
    if let Some((h, r)) = r {
        unsafe {
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_SHOWWINDOW | SWP_NOACTIVATE);
            SetTimer(Some(bar), T_TOAST, 6000, None);
        }
        redraw(h);
    }
}

fn toggle(what: Open) {
    if what == Open::Start {
        search_flow::prewarm();
    }
    // Pencere işlemleri durum kilidi bırakıldıktan sonra: diğer panelin kapanma iletisi işlenebilsin.
    let r = SHELL.with(|s| s.borrow_mut().as_mut().and_then(|s| s.toggle_panel(what)));
    if let Some((h, r)) = r {
        let search = if what == Open::Start { search_flow::visible_window(search_flow::SEARCH_TITLE) } else { 0 };
        if search != 0 && win::animations_on() {
            let _ = unsafe { SetWindowPos(h, Some(HWND_TOPMOST), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE) };
            SHELL.with(|s| {
                if let Some(panel) = s.borrow_mut().as_mut().and_then(|s| s.menus.as_mut()).map(|m| &mut m.start.panel) { panel.finish_entrance(); }
            });
            redraw(h);
            if search_flow::morph(search, h.0 as isize) { return; }
        }
        let gpu_open = what == Open::Start && win::animations_on() && search_flow::can_open();
        let flags = SWP_NOACTIVATE | if gpu_open { Default::default() } else { SWP_SHOWWINDOW };
        let _ = unsafe { SetWindowPos(h, Some(HWND_TOPMOST), r.left, r.top, r.right - r.left, r.bottom - r.top, flags) };
        if gpu_open {
            SHELL.with(|s| {
                if let Some(panel) = s.borrow_mut().as_mut().and_then(|s| s.menus.as_mut()).map(|m| &mut m.start.panel) {
                    panel.finish_entrance();
                    panel.keep = Some(Instant::now());
                }
            });
            if !start_button_anchor().is_some_and(|anchor| search_flow::play(h.0 as isize, anchor, true)) {
                unsafe { let _ = ShowWindow(h, SW_SHOWNOACTIVATE); }
            }
        }
        front(h);
        redraw(h);
    }
}

fn start_button_anchor() -> Option<(i32, i32)> {
    SHELL.with(|s| {
        let state = s.borrow();
        let bar = state.as_ref()?.bar.as_ref()?;
        let button = bar.rect_of(Hit::Start)?;
        let bounds = floating::bounds(bar.hwnd)?;
        let k = scale(bar.hwnd);
        Some((
            bounds.left + ((button.x + button.w * 0.5) * k) as i32,
            bounds.top + ((button.y + button.h * 0.5) * k) as i32,
        ))
    })
}

fn toggle_player(toggle: bool) {
    let place = SHELL.with(|s| {
        let mut state = s.borrow_mut();
        let state = state.as_mut()?;
        if state.full {
            return None;
        }
        let bar = state.bar.as_ref()?;
        let p = &mut state.menus.as_mut()?.player;
        if p.panel.visible {
            if toggle { p.panel.hide(); }
            return None;
        }
        let h = p.panel.hwnd;
        let (w, height) = p.open(Kind::Media);
        let anchor = monitor(bar.hwnd);
        let x = sys::reg_get("MediaBarX").map_or(anchor.left + (anchor.right - anchor.left - (w * scale(h)) as i32) / 2, |x| x as i32);
        let y = sys::reg_get("MediaBarY").map_or(anchor.top + (8.0 * scale(h)) as i32, |y| y as i32);
        let origin = RECT { left: x, top: y, right: x.saturating_add(1), bottom: y.saturating_add(1) };
        let area = floating::screen_for(&origin, bar.hwnd);
        let k = scale(h).max(1.0);
        let w = ((w * k).round() as i32).min((area.right - area.left).max(1));
        let height = ((height * k).round() as i32).min((area.bottom - area.top).max(1));
        Some((h, x.clamp(area.left, area.right - w), y.clamp(area.top, area.bottom - height), w, height))
    });
    if let Some((h, x, y, w, height)) = place {
        let _ = unsafe { SetWindowPos(h, Some(HWND_TOPMOST), x, y, w, height, SWP_NOACTIVATE | SWP_SHOWWINDOW) };
        redraw(h);
    }
}

/// Kabuk çağrıları yavaş olabilir (UAC, ağ): çubuğu bekletme.
fn launch(target: String) {
    let target = alone::target(target);
    std::thread::spawn(move || {
        win::com_init_sta();
        let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
        let _ = win::open(std::path::Path::new(&target));
    });
}

fn run_act(h: HWND, a: Act) {
    unsafe {
        match a {
            Act::Start => toggle(Open::Start),
            Act::Center => toggle(Open::Center),
            Act::Front(w) => front(w),
            Act::WinStart => {
                if alone::on() && alone::repeated() {
                    return;
                }
                let back = SHELL.with(|s| {
                    let mut s = s.borrow_mut();
                    let m = s.as_mut()?.menus.as_mut()?;
                    let p = &mut m.start.panel;
                    let open = p.just_open();
                    p.hide();
                    p.keep = (!open).then(Instant::now);
                    open.then_some(m.back)
                });
                match back {
                    Some(w) => front(w),
                    None => toggle(Open::Start),
                }
            }
            Act::StartMenu(hit) => start_menu(h, hit),
            Act::Power => power_menu(h),
            Act::Folder(p) => {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                std::thread::spawn(move || {
                    let p = p.display().to_string();
                    if !win::forward_to_running(&p) && !p.is_empty() {
                        launch(p);
                    }
                });
            }
            Act::Note(c) => SHELL.with(|s| {
                if let Some(m) = s.borrow().as_ref().and_then(|s| s.menus.as_ref()) {
                    m.notes.send(c);
                }
            }),
            Act::Search => {
                SHELL.with(|s| {
                    if let Some(m) = s.borrow_mut().as_mut().and_then(|s| s.menus.as_mut()) {
                        if m.start.panel.visible { m.start.panel.switching = Some(Instant::now()); }
                    }
                });
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                let request = SHELL.with(|s| {
                    let state = s.borrow();
                    let bar = state.as_ref()?.bar.as_ref()?;
                    let bounds = floating::bounds(bar.hwnd)?;
                    let edge = match bar.placement {
                        Placement::Left => 0, Placement::Right => 1,
                        Placement::Top => 2, Placement::Bottom | Placement::Free => 3,
                    };
                    let mut p = POINT::default();
                    let _ = GetCursorPos(&mut p);
                    Some(format!("{}:{},{},{},{},{},{},{}", win::SEARCH_REQUEST, bounds.left, bounds.top, bounds.right, bounds.bottom, edge, p.x, p.y))
                }).unwrap_or_else(|| win::SEARCH_REQUEST.to_string());
                std::thread::spawn(move || win::forward_to_running(&request));
            }
            // Tekrar basınca pencereler geri gelir.
            Act::Desktop if alone::on() => {
                focus::cancel();
                alone::toggle_desktop(DESK.load(AO::Relaxed));
            }
            Act::Desktop => {
                std::thread::spawn(|| {
                    win::com_init_sta();
                    let _ = CoCreateInstance::<_, IShellDispatch4>(&windows::Win32::UI::Shell::Shell, None, CLSCTX_ALL).and_then(|s| s.ToggleDesktop());
                });
            }
            Act::Mute => {
                sys::toggle_mute();
                SendMessageW(h, WM_TIMER, Some(WPARAM(T_TICK)), None);
            }
            Act::Media(c) => SHELL.with(|s| {
                if let Some(media) = s.borrow().as_ref().and_then(|s| s.media.as_ref()) {
                    media.send(c);
                }
            }),
            Act::Launch(t) => launch(t),
            // Küçük pencere önce simgesinden akarak büyür, bitince `Act::Show` gelir.
            Act::Activate(w) if IsIconic(w).as_bool() && SHELL.with(|s| s.borrow().as_ref().is_some_and(|s| s.flow(w, flow::Kind::Open))) => {}
            Act::Activate(w) | Act::Show(w) => {
                let bar = SHELL.with(|s| s.borrow().as_ref()?.bar.as_ref().map(|b| b.hwnd));
                focus::show(w, bar);
                follow_now();
            }
            Act::Minimize(w) => {
                let flows = SHELL.with(|s| {
                    let mut s = s.borrow_mut();
                    let Some(s) = s.as_mut() else { return false };
                    s.remember(w);
                    s.flow(w, flow::Kind::Minimize)
                });
                if !flows {
                    focus::minimize(w);
                }
                follow_now();
            }
            Act::Close(w) => close(h, w),
            Act::Tray => toggle(Open::Pop(Kind::Tray)),
            Act::Volume => toggle(Open::Pop(Kind::Volume)),
            Act::OpenMedia => toggle_player(true),
            Act::ShowMedia => toggle_player(false),
            Act::TrayIcon(i, b, place) => {
                if b == tray::Button::Right && GetForegroundWindow() != h {
                    // Menü açan süreç öne geçme iznini bu pencereden alır.
                    // WS_EX_NOACTIVATE nedeniyle doğrudan SetForegroundWindow başarısız olabilir.
                    front(h);
                }
                tray::click(&i, b, place);
            }
            Act::Toast(t, b) => toast(h, t, b),
            Act::Many(v) => v.into_iter().for_each(|a| run_act(h, a)),
            Act::ShellMenu(items, folder) => win::show_native_menu(items, folder, false),
            Act::Recycle(v) => {
                std::thread::spawn(move || trash::delete_all(v));
            }
            Act::Run => alone::run_dialog(),
            Act::Peek => {
                let Some(t) = windows_bar() else { return };
                PEEK.store(true, AO::SeqCst);
                let _ = ShowWindow(t, SW_SHOW);
                // Bizim çubuk gizlenmeden: öndeyken odağı devredebiliriz, gizlenince masaüstüne kaçar ve gösterim hemen biter.
                front(t);
                let _ = ShowWindow(h, SW_HIDE);
                SetTimer(Some(h), T_PEEK, 1000, None);
            }
            Act::DragWidgets => {
                let _ = ReleaseCapture();
                SendMessageW(h, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), None);
            }
            Act::AppMenu(i) => app_menu(h, i),
            Act::BarMenu => bar_menu(h),
        }
    }
}

fn bar_menu(h: HWND) {
    let Some((locked, placement)) = SHELL.with(|s| s.borrow().as_ref()?.bar.as_ref().map(|b| (b.layout_locked, b.placement))) else { return };
    let mut items = vec!["Görev Yöneticisi", "Masaüstünü göster", if alone::on() { "Çalıştır…" } else { "Windows çubuğunu geçici göster" }, "", if alone::on() { "Explorer'a dön" } else { "Windows görev çubuğuna dön" }];
    items.extend(["", if locked { "Yerleşimi düzenle" } else { "Yerleşimi kilitle" }]);
    let other: Vec<_> = Placement::ALL.into_iter().zip(Placement::LABELS).filter(|(candidate, _)| *candidate != placement).collect();
    items.extend(other.iter().map(|(_, label)| *label));
    match menu(h, &items) {
        Some(0) => launch("taskmgr.exe".into()),
        Some(1) => run_act(h, Act::Desktop),
        Some(2) => run_act(h, if alone::on() { Act::Run } else { Act::Peek }),
        Some(4) => {
            std::thread::spawn(|| win::forward_to_running(OFF_REQUEST));
        }
        Some(i) if i >= 6 => SHELL.with(|s| {
            let mut slot = s.borrow_mut();
            let Some(shell) = slot.as_mut() else { return };
            let Some(b) = shell.bar.as_mut() else { return };
            if i == 6 {
                b.layout_locked = !b.layout_locked;
                floating::save_lock(b.layout_locked);
            } else if let Some(&(next, _)) = other.get(i - 7) {
                if let Some(r) = floating::bounds(h) {
                    let screen = floating::screen_for(&r, h);
                    let r = if next == Placement::Free {
                        floating::restore(h, next)
                    } else {
                        floating::place(next, Some(oriented(r, b.placement, next)), screen, scale(h))
                    };
                    b.placement = next;
                    floating::save(next, r);
                    float_bar(h, r, false);
                }
            }
            redraw(h);
            shell.check_fullscreen();
        }),
        _ => {}
    }
}

fn start_menu(h: HWND, hit: panel::Hit) {
    let Some((it, pinned)) = SHELL.with(|s| {
        let s = s.borrow();
        let st = &s.as_ref()?.menus.as_ref()?.start;
        let it = st.item(hit)?.clone();
        let p = st.pinned(&it.target);
        Some((it, p))
    }) else {
        return;
    };
    let pick = menu(h, &["Aç", "Yönetici olarak çalıştır", "", if pinned { "Sabitlenenlerden kaldır" } else { "Başlat'a sabitle" }]);
    SHELL.with(|s| {
        if let Some(m) = s.borrow_mut().as_mut().and_then(|s| s.menus.as_mut()) {
            match pick {
                Some(0 | 1) => m.start.panel.hide(),
                Some(3) => m.start.toggle_pin(it.clone()),
                _ => {}
            }
            redraw(h);
        }
    });
    match pick {
        Some(0) => launch(it.target),
        Some(1) => {
            std::thread::spawn(move || {
                win::com_init_sta();
                let _ = win::run_as_admin(std::path::Path::new(&it.target));
            });
        }
        _ => {}
    }
}

fn power_menu(h: HWND) {
    use windows::Win32::System::Power::SetSuspendState;
    use windows::Win32::System::Shutdown::LockWorkStation;
    let shutdown = |args: &[&str]| {
        // Zorlamaz (/f yok): kaydedilmemiş işi olan program kapanmayı durdurabilir.
        let _ = std::process::Command::new("shutdown.exe").args(args).creation_flags(0x0800_0000).spawn();
    };
    match menu(h, &["Kilitle", "Uyku", "", "Oturumu kapat", "Yeniden başlat", "Bilgisayarı kapat"]) {
        Some(0) => drop(unsafe { LockWorkStation() }),
        Some(1) => {
            std::thread::spawn(|| unsafe { SetSuspendState(false, false, false) });
        }
        Some(3) => shutdown(&["/l"]),
        Some(4) => shutdown(&["/r", "/t", "0"]),
        Some(5) => shutdown(&["/s", "/hybrid", "/t", "0"]),
        _ => {}
    }
}

fn app_menu(h: HWND, i: usize) {
    let info = SHELL.with(|s| {
        let s = s.borrow();
        let a = s.as_ref()?.bar.as_ref()?.apps.list.get(i)?;
        Some((a.target(), a.pin.is_some(), a.wins.iter().map(|w| w.hwnd).collect::<Vec<_>>()))
    });
    let Some((target, pinned, wins)) = info else { return };
    let mut items = vec![if wins.is_empty() { "Aç" } else { "Yeni pencere" }, if pinned { "Çubuktan kaldır" } else { "Çubuğa sabitle" }];
    match wins.len() {
        0 => {}
        1 => items.extend(["", "Pencereyi kapat"]),
        _ => items.extend(["", "Bütün pencereleri kapat"]),
    }
    match menu(h, &items) {
        Some(0) => target.into_iter().for_each(launch),
        Some(1) => SHELL.with(|s| {
            if let Some(b) = s.borrow_mut().as_mut().and_then(|s| s.bar.as_mut()) {
                b.apps.toggle_pin(i);
                redraw(b.hwnd);
            }
        }),
        Some(3) => wins.into_iter().for_each(|w| run_act(h, Act::Close(w))),
        _ => {}
    }
}

/// Fare konumunda menü; "" ayırıcıdır. Seçilen satırın sırasını döndürür.
fn menu(h: HWND, items: &[&str]) -> Option<usize> {
    unsafe {
        let m = CreatePopupMenu().ok()?;
        for (i, t) in items.iter().enumerate() {
            let w = win::wide(t);
            let _ = AppendMenuW(m, if t.is_empty() { MF_SEPARATOR } else { MF_STRING }, i + 1, PCWSTR(w.as_ptr()));
        }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let mut r = RECT::default();
        let _ = GetWindowRect(h, &mut r);
        let placement = SHELL.with(|s| s.try_borrow().ok()?.as_ref()?.bar.as_ref().filter(|b| b.hwnd == h).map(|b| b.placement));
        let screen = monitor(h);
        // Çubukta daha çok yer olan tarafa, diğer pencerelerde farenin yanına açılır.
        let (x, y, align) = match placement {
            Some(Placement::Left) => (r.right + 4, p.y, TPM_LEFTALIGN | TPM_TOPALIGN),
            Some(Placement::Right) => (r.left - 4, p.y, TPM_RIGHTALIGN | TPM_TOPALIGN),
            Some(_) if r.top - screen.top >= screen.bottom - r.bottom => (p.x, r.top - 4, TPM_BOTTOMALIGN | TPM_CENTERALIGN),
            Some(_) => (p.x, r.bottom + 4, TPM_TOPALIGN | TPM_CENTERALIGN),
            None => (p.x, p.y, TPM_TOPALIGN),
        };
        focus::cancel();
        // Öne alınmazsa menü dışarı tıklanınca kapanmaz.
        let _ = SetForegroundWindow(h);
        let BOOL(r) = TrackPopupMenu(m, TPM_RETURNCMD | align, x, y, None, h, None);
        let _ = DestroyMenu(m);
        (r > 0).then(|| r as usize - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_survives_the_command_line() {
        let c = Config { bg: [1, 2, 250], accent: [255, 0, 16], bar: true, desktop: false, widgets: widgets::CLOCK | widgets::SYSTEM, glass: Glass { enabled: true, tint: Some([18, 30, 45]), ..Glass::default() } };
        assert_eq!(Config::parse(&c.args()), Some(c));
        assert_eq!(Config::parse(&["x".into()]), None);
    }
}
