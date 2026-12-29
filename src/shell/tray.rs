//! Bildirim alanı: programların `Shell_NotifyIcon` ile bildirdiği simgeler (ADR 0019).
//!
//! `Shell_NotifyIcon`, sınıfı `Shell_TrayWnd` olan en öndeki pencereye ileti gönderir. O adla kendi (görünmez) penceremizi
//! açıp iletileri karşılarız; Explorer çalışıyorsa olduğu gibi ona da iletiriz, böylece onun kaydı da tam kalır.

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering as AO};
use std::sync::Mutex;
use std::cell::RefCell;
use std::time::{Duration, Instant};

use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::platform::win;

type Pixels = (usize, usize, Vec<u8>);

#[derive(Clone, Default)]
pub struct Icon {
    pub hwnd: isize,
    pub id: u32,
    guid: [u8; 16],
    callback: u32,
    /// Programın bildirdiği ileti biçimi; bildirimi görmediysek `None`.
    version: Option<u32>,
    hidden: bool,
    pub tip: String,
    pub image: Option<Pixels>,
    /// Resim her değişince artar.
    pub rev: u32,
}

impl Icon {
    fn is(&self, hwnd: isize, id: u32, guid: &[u8; 16]) -> bool {
        if *guid != [0; 16] { self.guid == *guid } else { self.hwnd == hwnd && self.id == id }
    }

    pub fn key(&self) -> (isize, u32, [u8; 16]) {
        (self.hwnd, self.id, self.guid)
    }
}

static ICONS: Mutex<Vec<Icon>> = Mutex::new(Vec::new());
/// Son balon bildirimi (başlık, metin); yalnızca Explorer yokken biz gösteririz.
pub static BALLOON: Mutex<Option<(String, String)>> = Mutex::new(None);
static NOTIFY: AtomicIsize = AtomicIsize::new(0);
static MSG_ID: AtomicU32 = AtomicU32::new(0);
static ANNOUNCED: AtomicBool = AtomicBool::new(false);
#[derive(Default)]
struct InitialRegistration {
    retry_at: Option<Instant>,
    missing: Vec<(isize, u32)>,
    /// Eksik kaydı yüzünden bir kez uyarılmış programlar.
    asked: Vec<(isize, u32)>,
}

impl InitialRegistration {
    /// Tıklama adresi bilinmeyen simgenin sahibinden bir kez yeniden kayıt istenir.
    fn ask(&mut self, owner: (isize, u32)) {
        if owner.1 != 0 && !self.asked.contains(&owner) {
            self.asked.push(owner);
            self.missing.push(owner);
            self.retry_at.get_or_insert_with(|| Instant::now() + Duration::from_millis(1500));
        }
    }
}

const T_CHECK: usize = 1;
const T_RAISE: usize = 2;

/// Explorer simge ekleyip silince kendi çubuğunu öne alabiliyor. Programın sıradaki iletisi (silmeden sonra ekleme, eklemeden
/// sonra sürüm) o zaman bize uğramaz. Dönen: öndeki `Shell_TrayWnd` biz miyiz.
fn stay_first(h: HWND) -> bool {
    let first = || unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.ok() == Some(h);
    first() || {
        let _ = unsafe { SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOSENDCHANGING) };
        first()
    }
}

fn window_pid(h: isize) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(HWND(h as *mut _), Some(&mut pid)) };
    pid
}

thread_local! {
    static RAISE_UNTIL: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
    static INITIAL_REGISTRATION: RefCell<InitialRegistration> = RefCell::new(InitialRegistration::default());
}
/// Ok düğmesinin ekrandaki yeri: programlar pencerelerini simgelerinin yanına açar.
pub static ANCHOR: Mutex<(RECT, u32)> = Mutex::new((RECT { left: 0, top: 0, right: 0, bottom: 0 }, ABE_LEFT));
static CLICKED: Mutex<Option<(isize, u32, [u8; 16], RECT)>> = Mutex::new(None);
const TASKBAND: windows::core::PCWSTR = w!("TaskbandHWND");

fn sync_taskband(host: HWND, explorer: Option<HWND>) {
    unsafe {
        let taskband = explorer.map(|h| GetPropW(h, TASKBAND)).unwrap_or_default();
        if taskband != GetPropW(host, TASKBAND) {
            if taskband.is_invalid() {
                let _ = RemovePropW(host, TASKBAND);
            } else {
                let _ = SetPropW(host, TASKBAND, Some(taskband));
            }
        }
    }
}

/// Explorer receives a shared block addressed to its process, then the caller receives the result.
fn relay_appbar(explorer: HWND, sender: WPARAM, data: &[u8]) -> Option<LRESULT> {
    const BLOCK: u32 = 40;
    if data.len() != 64 || u32_at(data, 0) != BLOCK {
        return None;
    }
    let source = u32_at(data, 56);
    let shared = HANDLE(i64::from_le_bytes(data[48..56].try_into().ok()?) as isize as *mut _);
    let mut target = 0;
    unsafe {
        GetWindowThreadProcessId(explorer, Some(&mut target));
        if shared.is_invalid() || source == 0 || target == 0 {
            return None;
        }
        let original = SHLockShared(shared, source);
        if original.is_null() {
            return None;
        }
        let relay = SHAllocShared(Some(original), BLOCK, target);
        if relay.is_invalid() {
            let _ = SHUnlockShared(original);
            return None;
        }
        let mut packet: [u8; 64] = data.try_into().expect("validated AppBar packet size");
        packet[48..56].copy_from_slice(&(relay.0 as isize as i64).to_le_bytes());
        packet[56..60].copy_from_slice(&target.to_le_bytes());
        let request = COPYDATASTRUCT { dwData: 0, cbData: packet.len() as u32, lpData: packet.as_mut_ptr().cast() };
        let mut result = 0;
        let sent = SendMessageTimeoutW(explorer, WM_COPYDATA, sender, LPARAM((&request as *const COPYDATASTRUCT) as isize), SMTO_ABORTIFHUNG, 1500, Some(&mut result));
        if sent.0 != 0 {
            let returned = SHLockShared(relay, target);
            if !returned.is_null() {
                std::ptr::copy_nonoverlapping(returned.cast::<u8>(), original.cast::<u8>(), BLOCK as usize);
                let _ = SHUnlockShared(returned);
            }
        }
        let _ = SHFreeShared(relay, target);
        let _ = SHUnlockShared(original);
        Some(LRESULT(result as isize))
    }
}

const SIGNATURE: u32 = 0x3475_3423;

fn u32_at(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4).map_or(0, |x| u32::from_le_bytes(x.try_into().unwrap()))
}

fn text_at(b: &[u8], at: usize, chars: usize) -> String {
    let w: Vec<u16> = b.get(at..at + chars * 2).unwrap_or_default().chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    String::from_utf16_lossy(&w)
}

/// Pencere tanıtıcıları iletide 32 bittir; işaretli genişletilir.
fn hwnd_at(b: &[u8], at: usize) -> isize {
    u32_at(b, at) as i32 as isize
}

/// `Shell_NotifyIcon` iletisini listeye uygular. Dönen: (simge listemizde mi, balon).
/// Düzen: imza, komut, ardından 32 bitlik NOTIFYICONDATAW.
fn apply(list: &mut Vec<Icon>, b: &[u8], image: impl Fn(u32) -> Option<Pixels>) -> (bool, Option<(String, String)>) {
    if u32_at(b, 0) != SIGNATURE || b.len() < 32 {
        return (false, None);
    }
    let (cmd, d) = (u32_at(b, 4), &b[8..]);
    let (hwnd, id, flags) = (hwnd_at(d, 4), u32_at(d, 8), NOTIFY_ICON_DATA_FLAGS(u32_at(d, 12)));
    let mut guid = [0u8; 16];
    if flags.contains(NIF_GUID) {
        guid.copy_from_slice(d.get(936..952).unwrap_or(&[0; 16]));
    }
    let at = list.iter().position(|i| i.is(hwnd, id, &guid));
    match (NOTIFY_ICON_MESSAGE(cmd), at) {
        (NIM_DELETE, Some(i)) => {
            list.remove(i);
            (true, None)
        }
        (NIM_SETVERSION, Some(i)) => {
            list[i].version = Some(u32_at(d, 800));
            (true, None)
        }
        // Çubuk değişince simgesini yeniden eklemeyip yalnızca güncelleyen programlar da var.
        (NIM_ADD | NIM_MODIFY, at) if at.is_some() || cmd == NIM_ADD.0 || flags.contains(NIF_ICON) => {
            let i = at.unwrap_or_else(|| {
                list.push(Icon { id, guid, ..Default::default() });
                list.len() - 1
            });
            let it = &mut list[i];
            if hwnd != 0 {
                it.hwnd = hwnd;
                it.id = id;
            }
            if flags.contains(NIF_MESSAGE) {
                it.callback = u32_at(d, 16);
            }
            if flags.contains(NIF_ICON) {
                if let Some(pixels) = image(u32_at(d, 20)) {
                    it.image = Some(pixels);
                    it.rev = it.rev.wrapping_add(1);
                }
            }
            if flags.contains(NIF_TIP) {
                it.tip = text_at(d, 24, 128);
            }
            if flags.contains(NIF_STATE) && u32_at(d, 284) & NIS_HIDDEN.0 != 0 {
                it.hidden = u32_at(d, 280) & NIS_HIDDEN.0 != 0;
            }
            let info = if flags.contains(NIF_INFO) { text_at(d, 288, 256) } else { String::new() };
            (true, (!info.is_empty()).then(|| (text_at(d, 804, 64), info)))
        }
        (_, at) => (at.is_some(), None),
    }
}

/// Görünen simgeler; kapanmış programlarınki ayıklanır.
pub fn icons() -> Vec<Icon> {
    let mut l = ICONS.lock().unwrap();
    l.retain(|i| unsafe { IsWindow(Some(HWND(i.hwnd as *mut _))) }.as_bool());
    // Explorer'ın kendi ses ve ağ simgeleri: çubukta karşılıkları var. (Sabit GUID'lerin ilk alanı)
    let own = |i: &Icon| matches!(u32_at(&i.guid, 0), 0x7820_AE73 | 0x7820_AE74);
    l.iter().filter(|i| !i.hidden && (i.image.is_some() || i.callback != 0) && !own(i)).cloned().collect()
}

#[derive(Clone, Copy, PartialEq)]
pub enum Button {
    Left,
    Double,
    Right,
}

/// Tıklamayı simgenin sahibine, onun istediği sürümün biçiminde bildirir.
pub fn click(i: &Icon, b: Button, rect: RECT) {
    if i.callback == 0 {
        return;
    }
    let h = HWND(i.hwnd as *mut _);
    if !unsafe { IsWindow(Some(h)) }.as_bool() {
        return;
    }
    *CLICKED.lock().unwrap() = Some((i.hwnd, i.id, i.guid, rect));
    let mut p = POINT { x: rect.left + (rect.right - rect.left) / 2, y: rect.top + (rect.bottom - rect.top) / 2 };
    unsafe {
        let mut cursor = POINT::default();
        if GetCursorPos(&mut cursor).is_ok() && super::floating::contains(rect, cursor) {
            p = cursor;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid != 0 {
            let _ = AllowSetForegroundWindow(pid);
        }
    }
    let version = i.version.unwrap_or(0);
    let send_as = |m: u32, modern: bool| {
        let (wp, lp) = if modern {
            ((p.x as u32 & 0xFFFF) | ((p.y as u32) << 16), (m & 0xFFFF) | (i.id << 16))
        } else {
            (i.id, m)
        };
        if let Err(err) = unsafe { PostMessageW(Some(h), i.callback, WPARAM(wp as usize), LPARAM(lp as i32 as isize)) } {
            win::open_log(&format!("[tray] callback rejected icon={} version={:?} event={m:#x} error={err}", i.id, i.version));
        }
    };
    let send = |m: u32| send_as(m, version >= 4);
    match b {
        Button::Left => {
            send(WM_MOUSEMOVE);
            send(WM_LBUTTONDOWN);
            send(WM_LBUTTONUP);
            if version >= 3 {
                send(NIN_SELECT);
            }
        }
        Button::Double => {
            send(WM_MOUSEMOVE);
            send(WM_LBUTTONDBLCLK);
            send(WM_LBUTTONUP);
        }
        Button::Right => {
            send(WM_MOUSEMOVE);
            send(WM_RBUTTONDOWN);
            send(WM_RBUTTONUP);
            if version >= 3 {
                send(WM_CONTEXTMENU);
            } else if i.version.is_none() {
                // Biz açılmadan kaydolan program sürümünü yinelemeyebilir. Qt menüyü yalnızca sürüm 4 biçimli bu iletiyle açar.
                send_as(WM_CONTEXTMENU, true);
            }
        }
    }
}

/// İletileri karşılayan pencereyi kendi iş parçacığında açar: programlar yanıtı beklerken çizim onları tutmaz.
/// Liste değişince `notify` penceresine `msg` gider.
pub fn start(notify: HWND, msg: u32) {
    NOTIFY.store(notify.0 as isize, AO::SeqCst);
    MSG_ID.store(msg, AO::SeqCst);
    std::thread::spawn(|| unsafe {
        let Ok(inst) = GetModuleHandleW(None) else { return };
        let class = WNDCLASSW { lpfnWndProc: Some(host), hInstance: inst.into(), lpszClassName: w!("Shell_TrayWnd"), ..Default::default() };
        RegisterClassW(&class);
        let Ok(h) = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("Shell_TrayWnd"), None, WS_POPUP, 0, 0, 0, 0, None, None, Some(inst.into()), None) else { return };
        let _ = CreateWindowExW(Default::default(), w!("Static"), None, WS_CHILD, 0, 0, 0, 0, Some(h), None, Some(inst.into()), None);
        // Görev yöneticisi gibi yönetici haklı programların simgeleri de gelsin.
        let _ = ChangeWindowMessageFilterEx(h, WM_COPYDATA, MSGFLT_ALLOW, None);
        sync_taskband(h, super::windows_bar());
        // Explorer'ın penceresi de en üsttedir; öne o geçerse iletiler bize gelmez.
        SetTimer(Some(h), T_CHECK, 500, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    });
}

unsafe extern "system" fn host(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_TIMER if wp.0 == T_RAISE => {
                stay_first(h);
                if RAISE_UNTIL.get().is_none_or(|t| Instant::now() >= t) {
                    let _ = KillTimer(Some(h), T_RAISE);
                }
                LRESULT(0)
            }
            WM_TIMER => {
                sync_taskband(h, super::windows_bar());
                if stay_first(h) {
                    if !ANNOUNCED.swap(true, AO::Relaxed) {
                        INITIAL_REGISTRATION.with_borrow_mut(|s| s.retry_at = Some(Instant::now() + Duration::from_millis(1500)));
                        let _ = SendNotifyMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("TaskbarCreated")), WPARAM(0), LPARAM(0));
                    } else {
                        let retry = INITIAL_REGISTRATION.with_borrow_mut(|s| {
                            if s.retry_at.is_some_and(|at| Instant::now() >= at) {
                                s.retry_at = None;
                                std::mem::take(&mut s.missing)
                            } else {
                                Vec::new()
                            }
                        });
                        for (raw, pid) in retry {
                            let owner = HWND(raw as *mut _);
                            if window_pid(raw) == pid && !ICONS.lock().unwrap().iter().any(|i| i.hwnd == raw && i.callback != 0) {
                                let sent = PostMessageW(Some(owner), RegisterWindowMessageW(w!("TaskbarCreated")), WPARAM(0), LPARAM(0)).is_ok();
                                win::open_log(&format!("[tray] registration retry pid={pid} sent={sent}"));
                            }
                        }
                    }
                }
                LRESULT(0)
            }
            WM_COPYDATA if lp.0 != 0 => {
                let c = &*(lp.0 as *const COPYDATASTRUCT);
                let data = if c.lpData.is_null() { &[] } else { std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize) };
                let real = super::windows_bar();
                let forward = || {
                    let mut r = 0usize;
                    if let Some(t) = real {
                        SendMessageTimeoutW(t, msg, wp, lp, SMTO_ABORTIFHUNG, 3000, Some(&mut r));
                    }
                    LRESULT(r as isize)
                };
                match c.dwData {
                    1 => {
                        let r = forward();
                        let (known, balloon) = apply(&mut ICONS.lock().unwrap(), data, |i| win::hicon_to_rgba(HICON(i as i32 as isize as *mut _)));
                        // Yanıt dönmeden öne geç: program sıradaki iletisini hemen gönderir. Explorer biraz sonra da öne geçebilir.
                        if real.is_some() {
                            stay_first(h);
                            RAISE_UNTIL.set(Some(Instant::now() + Duration::from_millis(500)));
                            SetTimer(Some(h), T_RAISE, 15, None);
                        }
                        let silent: Vec<isize> = ICONS.lock().unwrap().iter().filter(|i| i.callback == 0).map(|i| i.hwnd).collect();
                        for raw in silent {
                            INITIAL_REGISTRATION.with_borrow_mut(|s| s.ask((raw, window_pid(raw))));
                        }
                        if !known && r.0 != 0 && u32_at(data, 0) == SIGNATURE && u32_at(data, 4) == NIM_DELETE.0 {
                            INITIAL_REGISTRATION.with_borrow_mut(|s| {
                                if s.retry_at.is_some_and(|at| Instant::now() < at) {
                                    let raw = hwnd_at(data, 12);
                                    let pid = window_pid(raw);
                                    if pid != 0 && !s.missing.contains(&(raw, pid)) {
                                        s.missing.push((raw, pid));
                                    }
                                }
                            });
                        }
                        if real.is_none() && balloon.is_some() {
                            *BALLOON.lock().unwrap() = balloon;
                        }
                        let _ = PostMessageW(Some(HWND(NOTIFY.load(AO::Relaxed) as *mut _)), MSG_ID.load(AO::Relaxed), WPARAM(0), LPARAM(0));
                        if std::env::var_os("RUSTFARE_OPEN_LOG").is_some() && data.len() >= 32 {
                            let owner = HWND(hwnd_at(data, 12) as *mut _);
                            let name = super::apps::window_exe(owner).and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
                            if let Some(name) = name {
                                win::open_log(&format!("[tray] {name} request={} captured={known} explorer={}", u32_at(data, 4), r.0));
                            }
                        }
                        if known { LRESULT(1) } else { r }
                    }
                    // Shell_NotifyIconGetRect: komut 1 konumu, 2 boyutu sorar.
                    3 => {
                        let mut guid = [0u8; 16];
                        guid.copy_from_slice(data.get(24..40).unwrap_or(&[0; 16]));
                        if !ICONS.lock().unwrap().iter().any(|i| i.is(hwnd_at(data, 16), u32_at(data, 20), &guid)) {
                            return forward();
                        }
                        let r = CLICKED.lock().unwrap().as_ref().and_then(|&(hwnd, id, clicked_guid, r)| {
                            let matches = if guid != [0; 16] { guid == clicked_guid } else { hwnd == hwnd_at(data, 16) && id == u32_at(data, 20) };
                            matches.then_some(r)
                        });
                        let r = match r {
                            Some(r) => r,
                            None => {
                                let anchor = ANCHOR.lock().unwrap().0;
                                if anchor.right > anchor.left && anchor.bottom > anchor.top {
                                    anchor
                                } else {
                                    super::floating::bounds(HWND(NOTIFY.load(AO::Relaxed) as *mut _)).unwrap_or(anchor)
                                }
                            }
                        };
                        let (x, y) = if u32_at(data, 4) == 1 { (r.left, r.top) } else { (r.right - r.left, r.bottom - r.top) };
                        LRESULT(((x as u32 & 0xFFFF) | ((y as u32) << 16)) as isize)
                    }
                    0 if real.is_none() => bar_query(data),
                    0 => real.and_then(|h| relay_appbar(h, wp, data)).unwrap_or_else(forward),
                    _ => forward(),
                }
            }
            // Çubuğa doğrudan gönderilen komutlar (ör. "bütün pencereleri küçült") asıl sahibine.
            WM_COMMAND | WM_USER..=0x7FFF => {
                if let Some(t) = super::windows_bar() {
                    let _ = PostMessageW(Some(t), msg, wp, lp);
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(h, msg, wp, lp),
        }
    }
}

/// Explorer yokken `SHAppBarMessage`: yalnızca çubuğun yeri bildirilir. Yanıt, soran sürecin paylaşımlı belleğine yazılır.
/// Düzen: 32 bitlik APPBARDATA (40), komut @40, bellek @48, süreç @56.
unsafe fn bar_query(b: &[u8]) -> LRESULT {
    if b.len() < 60 || u32_at(b, 40) != ABM_GETTASKBARPOS {
        return LRESULT(0);
    }
    let mem = HANDLE(u64::from_le_bytes(b[48..56].try_into().unwrap()) as usize as *mut _);
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(HWND(NOTIFY.load(AO::Relaxed) as *mut _), &mut r);
        let p = SHLockShared(mem, u32_at(b, 56)) as *mut u8;
        if p.is_null() {
            return LRESULT(0);
        }
        // APPBARDATA: kenar @12, dikdörtgen @16
        (p.add(12) as *mut u32).write_unaligned(ANCHOR.lock().unwrap().1);
        (p.add(16) as *mut RECT).write_unaligned(r);
        let _ = SHUnlockShared(p as *const _);
    }
    LRESULT(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_click_delivers_one_menu_gesture_in_the_registered_format() {
        const CALLBACK: u32 = WM_APP + 12;
        let owner = unsafe {
            CreateWindowExW(Default::default(), w!("STATIC"), None, Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None)
        }.unwrap();
        let mut icon = Icon { hwnd: owner.0 as isize, id: 7, callback: CALLBACK, version: Some(4), ..Default::default() };
        let rect = RECT { left: -30020, top: -30014, right: -30000, bottom: -30002 };
        let messages = || {
            let mut events = Vec::new();
            let mut msg = MSG::default();
            while unsafe { PeekMessageW(&mut msg, Some(owner), CALLBACK, CALLBACK, PM_REMOVE) }.as_bool() {
                events.push((msg.wParam.0 as u32, msg.lParam.0 as u32));
            }
            events
        };
        click(&icon, Button::Right, rect);
        let modern = messages();
        icon.version = Some(0);
        click(&icon, Button::Right, rect);
        let legacy = messages();
        icon.version = None;
        click(&icon, Button::Right, rect);
        let unknown = messages();
        let _ = unsafe { DestroyWindow(owner) };
        let center = u32::from((-30010i16) as u16) | (u32::from((-30008i16) as u16) << 16);
        assert_eq!(modern, [(center, (7 << 16) | WM_MOUSEMOVE), (center, (7 << 16) | WM_RBUTTONDOWN), (center, (7 << 16) | WM_RBUTTONUP), (center, (7 << 16) | WM_CONTEXTMENU)]);
        assert_eq!(legacy, [(7, WM_MOUSEMOVE), (7, WM_RBUTTONDOWN), (7, WM_RBUTTONUP)]);
        assert_eq!(unknown, [(7, WM_MOUSEMOVE), (7, WM_RBUTTONDOWN), (7, WM_RBUTTONUP), (center, (7 << 16) | WM_CONTEXTMENU)]);
    }

    fn message(cmd: u32, flags: NOTIFY_ICON_DATA_FLAGS, id: u32, tip: &str) -> Vec<u8> {
        let mut b = vec![0u8; 964];
        let mut put = |at: usize, v: &[u8]| b[at..at + v.len()].copy_from_slice(v);
        put(0, &SIGNATURE.to_le_bytes());
        put(4, &cmd.to_le_bytes());
        put(12, &0x1234u32.to_le_bytes());
        put(16, &id.to_le_bytes());
        put(20, &flags.0.to_le_bytes());
        put(24, &0x401u32.to_le_bytes());
        put(28, &9u32.to_le_bytes());
        put(32, &tip.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>());
        put(808, &4u32.to_le_bytes());
        b
    }

    #[test]
    fn tray_messages_update_the_list() {
        let mut l = Vec::new();
        let img = |i: u32| (i == 9).then(|| (1, 1, vec![0; 4]));
        let all = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        assert!(apply(&mut l, &message(NIM_ADD.0, all, 7, "Ses"), img).0);
        assert_eq!((l[0].hwnd, l[0].id, l[0].callback, l[0].tip.as_str()), (0x1234, 7, 0x401, "Ses"));
        assert!(l[0].image.is_some());
        apply(&mut l, &message(NIM_MODIFY.0, NIF_TIP, 7, "Sessiz"), img);
        apply(&mut l, &message(NIM_SETVERSION.0, NOTIFY_ICON_DATA_FLAGS(0), 7, ""), img);
        assert_eq!((l.len(), l[0].tip.as_str(), l[0].version, l[0].callback), (1, "Sessiz", Some(4), 0x401), "değişmeyen alanlar kalır");
        apply(&mut l, &message(NIM_ADD.0, all, 7, "Ses"), img);
        assert_eq!((l.len(), l[0].version), (1, Some(4)), "yeniden ekleme bilinen sürümü silmez");
        assert!(!apply(&mut l, &message(NIM_MODIFY.0, NIF_TIP, 8, "?"), img).0, "bilinmeyen simge resimsiz eklenmez");
        assert!(apply(&mut l, &message(NIM_MODIFY.0, NIF_ICON, 8, ""), img).0, "ekleme kaçırıldıysa güncelleme ekler");
        apply(&mut l, &message(NIM_DELETE.0, NOTIFY_ICON_DATA_FLAGS(0), 7, ""), img);
        assert_eq!(l.iter().map(|i| i.id).collect::<Vec<_>>(), [8]);
        assert!(!apply(&mut l, &[0; 8], img).0, "kısa ya da imzasız ileti yok sayılır");
    }

    #[test]
    fn an_owner_is_asked_to_register_again_only_once() {
        let mut s = InitialRegistration::default();
        s.ask((1, 0));
        assert!(s.missing.is_empty() && s.retry_at.is_none(), "kapanmış programa sorulmaz");
        s.ask((1, 5));
        s.ask((1, 5));
        assert_eq!(s.missing, [(1, 5)]);
        assert!(s.retry_at.is_some());
        s.missing.clear();
        s.ask((1, 5));
        assert!(s.missing.is_empty());
    }

    #[test]
    fn guid_only_updates_preserve_callback_window_and_last_good_image() {
        let mut icons = Vec::new();
        let mut add = message(NIM_ADD.0, NIF_GUID | NIF_MESSAGE | NIF_ICON, 7, "");
        add[944] = 1;
        assert!(apply(&mut icons, &add, |_| Some((1, 1, vec![0; 4]))).0);
        let mut update = message(NIM_MODIFY.0, NIF_GUID | NIF_ICON, 0, "");
        update[944] = 1;
        update[12..16].fill(0);
        assert!(apply(&mut icons, &update, |_| None).0);
        assert_eq!((icons[0].hwnd, icons[0].id, icons[0].callback), (0x1234, 7, 0x401));
        assert!(icons[0].image.is_some());
    }
}
