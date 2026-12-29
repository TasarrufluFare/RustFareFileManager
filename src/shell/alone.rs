//! Explorer olmadan çalışma (ADR 0019): Explorer'ın kendi "Explorer'dan çık" iletisiyle kapatılması, yerine geçilmesi ve
//! geri getirilmesi. Süreç sonlandırma ve oturum açma kabuğu kaydı (Winlogon) kullanılmaz: oturum her zaman Explorer ile
//! açılır, bizde bir sorun olursa bilgisayarı yeniden başlatmak yeter.

use std::sync::atomic::{AtomicBool, Ordering as AO};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::core::{w, Owned, PCSTR, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::{GetProcessTimes, OpenProcess, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::{focus, sys, windows_bar, Act};
use crate::platform::win;

/// Bu süreç şu an kabuğun yerinde.
static ON: AtomicBool = AtomicBool::new(false);
/// Explorer'ı biz kapattık; geri getirilmesi gerekir.
const FLAG: &str = "ExplorerOff";

pub fn on() -> bool {
    ON.load(AO::Relaxed)
}

/// Kabuk süreci kapanırken çıkış kodu. Windows, kabuk penceresinin sahibi kapanınca Explorer'ı kendisi açar; kod 1 ise açmaz.
/// `stay`: ana uygulama yaşıyor, yerimize yenisini başlatacak ya da Explorer'ı kendisi açacak.
pub fn exit_code(stay: bool) -> i32 {
    if !on() {
        return 0;
    }
    if !stay {
        if sys::auto_restart_shell() {
            sys::reg_set(FLAG, None);
            return 0;
        }
        ensure_explorer(false);
    }
    1
}

/// Biz kapattıysak ve hâlâ yoksa Explorer'ı kabuk olarak yeniden açar ve oturmasını bekler: açılırken çubuğuna dokunulursa
/// çöküyor. Not ancak o ayaktayken silinir; olmadıysa sonraki çağrı yeniden dener.
/// `crashed`: önce Windows'un açmasını bekler, çünkü ikinci Explorer yalnızca bir klasör penceresi olur.
pub fn ensure_explorer(crashed: bool) {
    if sys::reg_get(FLAG).is_none() {
        return;
    }
    let dir = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    for n in 0..3 {
        let up = windows_bar().is_some() || (crashed && n == 0 && steady(Duration::from_secs(4)));
        if !up && std::process::Command::new(format!(r"{dir}\explorer.exe")).spawn().is_err() {
            return;
        }
        if steady(Duration::from_secs(15)) {
            sys::reg_set(FLAG, None);
            return;
        }
    }
}

/// Explorer'ın çubuğu `limit` içinde görünür ve ardından 3 saniye boyunca ayakta kalır mı?
fn steady(limit: Duration) -> bool {
    let (start, mut since) = (Instant::now(), None::<(isize, Instant)>);
    loop {
        match windows_bar().filter(|h| unsafe { IsWindowVisible(*h) }.as_bool()).map(|h| h.0 as isize) {
            Some(h) => match since {
                Some((was, t)) if was == h => {
                    if t.elapsed() >= Duration::from_secs(3) {
                        return true;
                    }
                }
                _ => since = Some((h, Instant::now())),
            },
            None => since = None,
        }
        if since.is_none() && start.elapsed() >= limit {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn explorer() -> Option<Owned<HANDLE>> {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(windows_bar()?, Some(&mut pid));
        OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, false, pid).ok().map(|p| Owned::new(p))
    }
}

/// Explorer kaç saniyedir çalışıyor?
fn age() -> Option<u64> {
    let ticks = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
    let p = explorer()?;
    let (mut c, mut a, mut b, mut d) = Default::default();
    unsafe { GetProcessTimes(*p, &mut c, &mut a, &mut b, &mut d) }.ok()?;
    Some(ticks(unsafe { GetSystemTimeAsFileTime() }).saturating_sub(ticks(c)) / 10_000_000)
}

/// Explorer en az bir dakikadır çalışıyor mu? Oturum açılırken başlangıç programlarını o başlatır; önce bitirsin.
pub fn settled() -> bool {
    age().is_some_and(|s| s > 60)
}

/// Çubuğumuz açılmadan önce: yeni başlamış Explorer'ın açılmasını bekler (en çok 8 saniye). Onu biz kapattıysak beklemez.
pub fn wait_young_explorer() {
    for _ in 0..80 {
        if age().map_or(sys::reg_get(FLAG).is_some(), |s| s >= 6) {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Explorer'dan kapanmasını ister ve bekler; açık klasör pencereleri de kapanır. Kapanmazsa false.
pub fn exit_explorer() -> bool {
    let (Some(t), Some(p)) = (windows_bar(), explorer()) else { return true };
    let _ = super::desktop::save_explorer_layout();
    sys::reg_set(FLAG, Some(1));
    // Ctrl+Shift+sağ tık > "Explorer'dan çık" ile aynı ileti.
    let sent = unsafe { PostMessageW(Some(t), WM_USER + 436, WPARAM(0), LPARAM(0)) }.is_ok();
    let gone = sent && unsafe { WaitForSingleObject(*p, 15_000) } == WAIT_OBJECT_0;
    if !gone {
        sys::reg_set(FLAG, None);
    }
    gone
}

const HOTKEYS: [(VIRTUAL_KEY, fn() -> Act); 8] = [
    (VK_E, || Act::Folder(std::path::PathBuf::new())),
    (VK_R, || Act::Run),
    (VK_D, || Act::Desktop),
    (VK_S, || Act::Search),
    (VK_Q, || Act::Search),
    (VK_A, || Act::Center),
    (VK_I, || Act::Launch("ms-settings:".into())),
    (VK_X, || Act::BarMenu),
];

pub fn hotkey(id: usize) -> Option<Act> {
    HOTKEYS.get(id).map(|h| h.1())
}

/// Windows'a kabuğun artık biz olduğumuzu bildirir. Windows tuşu `HSHELL_TASKMAN` olarak `bar`a gelir.
pub fn take_over(bar: HWND, desk: HWND) {
    ON.store(true, AO::SeqCst);
    unsafe {
        if let Ok(u) = LoadLibraryW(w!("user32.dll")) {
            for (name, h) in [(c"SetShellWindow", desk), (c"SetTaskmanWindow", bar)] {
                if let Some(f) = GetProcAddress(u, PCSTR(name.as_ptr() as *const u8)) {
                    let f: extern "system" fn(HWND) -> isize = std::mem::transmute(f);
                    f(h);
                }
            }
        }
        // Küçültülen pencereler masaüstünde başlık kutusu olarak kalmasın; kabuk olayları da bu ayarla gelir.
        let mut m = MINIMIZEDMETRICS { cbSize: size_of::<MINIMIZEDMETRICS>() as u32, ..Default::default() };
        let at = &mut m as *mut _ as *mut _;
        if SystemParametersInfoW(SPI_GETMINIMIZEDMETRICS, m.cbSize, Some(at), Default::default()).is_ok() {
            m.iArrange = MINIMIZEDMETRICS_ARRANGE(ARW_HIDE);
            let _ = SystemParametersInfoW(SPI_SETMINIMIZEDMETRICS, m.cbSize, Some(at), Default::default());
        }
        for (i, k) in HOTKEYS.iter().enumerate() {
            let _ = RegisterHotKey(Some(bar), i as i32, MOD_WIN | MOD_NOREPEAT, k.0 .0 as u32);
        }
    }
}

/// Ekranın altından yer ayırır.
pub fn reserve(mut screen: RECT, px: i32) {
    screen.bottom -= px;
    let mut now = RECT::default();
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut now as *mut _ as *mut _), Default::default());
        if now != screen {
            // Duyuru sırasında alan eski haline dönebiliyor: ardından bir kez de duyurmadan ayarlanır.
            for f in [SPIF_SENDCHANGE, Default::default()] {
                let _ = SystemParametersInfoW(SPI_SETWORKAREA, 0, Some(&mut screen as *mut _ as *mut _), f);
            }
        }
    }
}

/// Ayarlar gibi Mağaza uygulamaları Explorer olmadan açılmayabilir: masaüstü karşılıkları.
pub fn target(t: String) -> String {
    if !on() {
        return t;
    }
    match t.as_str() {
        super::NET_SETTINGS => "ncpa.cpl",
        super::SOUND_SETTINGS => "mmsys.cpl",
        "ms-settings:" => "control.exe",
        "ms-screenclip:" => "SnippingTool.exe",
        _ => return t,
    }
    .into()
}

/// Bütün pencereleri küçültür; hepsi zaten küçükse son küçültülenleri eski sırasıyla geri getirir. Pencereler tek tek
/// beklenir: aynı anda küçülür ya da açılırlarsa her biri başkasını öne atar ve sıra bozulur. `desk`: masaüstü penceresi.
pub fn toggle_desktop(desk: isize) {
    /// Son küçültülenler (en üstteki önce) ve küçülmeyi reddedenler (ör. yönetici olarak çalışan program)
    static LAST: Mutex<(Vec<isize>, Vec<isize>)> = Mutex::new((Vec::new(), Vec::new()));
    let small = |h: isize| unsafe { !IsWindow(Some(HWND(h as *mut _))).as_bool() || IsIconic(HWND(h as *mut _)).as_bool() };
    let wait = |ms: u64, done: &dyn Fn() -> bool| {
        let t = Instant::now();
        while !done() && t.elapsed() < Duration::from_millis(ms) {
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let ask = focus::current();
    std::thread::spawn(move || {
        let mut g = LAST.lock().unwrap();
        let (last, stuck) = &mut *g;
        let up: Vec<isize> = super::apps::windows().into_iter().map(|(h, _)| h.0 as isize).filter(|h| !small(*h)).collect();
        if up.iter().any(|h| !stuck.contains(h)) {
            // Odak önce masaüstüne geçer; küçülen pencere sıradakini öne atmasın.
            super::front(HWND(desk as *mut _));
            up.iter().for_each(|h| _ = unsafe { ShowWindowAsync(HWND(*h as *mut _), SW_SHOWMINNOACTIVE) });
            wait(600, &|| up.iter().all(|h| small(*h)));
            *stuck = up.iter().copied().filter(|h| !small(*h)).collect();
            *last = up;
            return;
        }
        stuck.clear();
        let back: Vec<isize> = last.drain(..).filter(|h| small(*h) && unsafe { IsWindow(Some(HWND(*h as *mut _))) }.as_bool()).collect();
        for h in back.iter().rev() {
            // Bu arada çubuktan bir pencere istendi: onun önüne geçme.
            if focus::current() != ask {
                return;
            }
            unsafe {
                let w = HWND(*h as *mut _);
                focus::open(w);
                wait(300, &|| !small(*h));
                let _ = SetWindowPos(w, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
            }
        }
        if let Some(h) = back.first() {
            focus::show(HWND(*h as *mut _), None);
        }
    });
}

/// Windows'un "Çalıştır" kutusu (shell32, 61 numaralı işlev).
pub fn run_dialog() {
    std::thread::spawn(|| unsafe {
        win::com_init_sta();
        if let Some(f) = LoadLibraryW(w!("shell32.dll")).ok().and_then(|l| GetProcAddress(l, PCSTR(61 as *const u8))) {
            let f: extern "system" fn(HWND, HICON, PCWSTR, PCWSTR, PCWSTR, u32) -> i32 = std::mem::transmute(f);
            f(HWND::default(), HICON::default(), PCWSTR::null(), PCWSTR::null(), PCWSTR::null(), 0);
        }
    });
}

/// Aynı tuş iki ayrı iletiyle gelebilir.
pub fn repeated() -> bool {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    LAST.lock().unwrap().replace(Instant::now()).is_some_and(|t| t.elapsed() < Duration::from_millis(200))
}
