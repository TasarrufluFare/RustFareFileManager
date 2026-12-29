//! Dosya seçici: başka bir programın dosya açma ya da klasör seçme penceresi yerine Gezgin Fare'nin
//! seçim kipi kullanılır (ADR 0041).
//!
//! `shellwatch` iş parçacığında çalışır. Sıra: pencere daha ekrana gelmeden saydam yapılır (`on_created`,
//! ADR 0042) → görünür olunca özellikleri okunur (tür süzgeci, çoklu seçim, klasör mü) → arayüz seçiciyi
//! çizince (`ready`) Windows penceresi gizlenir → seçilen yollar gizli pencerenin dosya adı alanına yazılıp onaylanır, iptalde o pencere de iptal edilir.
//! Yalnızca pencere iletileri ve UI Automation (ADR 0004).
//!
//! Güvenlik ağı: herhangi bir adım başarısızsa Windows penceresi yeniden gösterilir. Pencere görünmezken
//! Gezgin Fare ölürse bunu ayrı bekçi süreci (`--dialog-guard`) yapar.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::core::PCWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::platform::shellwatch::{class_of, dialog_goto, find_filename_edit};
use crate::platform::shellwatch;
use crate::platform::win::{bring_to_front, find_own_window, wide};

/// Seçici pencerenin başlığı; pencere bununla bulunur.
pub const TITLE: &str = "Gezgin Fare Dosya Seçici";

/// Dosya türü süzgeci. `exts` boşsa her dosya uyar; doluysa küçük harfli son ekler (".png").
#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    pub label: String,
    pub exts: Vec<String>,
}

/// Gezgin Fare'nin karşılayacağı pencere.
#[derive(Clone, Debug, PartialEq)]
pub struct PickReq {
    /// Pencerenin HWND değeri.
    pub dlg: isize,
    /// İsteyen pencerenin başlığı ("Claude"); bilinmiyorsa iletişim kutusununki.
    pub title: String,
    /// Windows penceresinin yerine geç (gizle). Eski tarz pencerelerde `false`: açma mı kaydetme mi
    /// olduğu dışarıdan anlaşılamaz.
    pub replace: bool,
    /// Klasör seçiliyor.
    pub folder: bool,
    pub multi: bool,
    pub filters: Vec<Filter>,
    pub filter: usize,
}

enum Out {
    Ready,
    Files(Vec<PathBuf>),
    Folder(PathBuf),
    Goto(PathBuf),
    Cancel,
    Native,
}
static OUT: Mutex<Vec<(isize, Out)>> = Mutex::new(Vec::new());
/// Süren seçimin penceresi (0 = yok).
static ACTIVE: AtomicIsize = AtomicIsize::new(0);

fn out(dlg: isize, o: Out) {
    OUT.lock().unwrap().push((dlg, o));
}

/// Seçim kipi ekranda: Windows penceresi artık gizlenebilir.
pub fn ready(dlg: isize) {
    out(dlg, Out::Ready);
}
pub fn send_files(dlg: isize, files: Vec<PathBuf>) {
    out(dlg, Out::Files(files));
}
/// Klasör seçme penceresinde `dir`i seçer.
pub fn send_folder(dlg: isize, dir: PathBuf) {
    out(dlg, Out::Folder(dir));
}
/// Eski tarz pencereyi `dir` klasörüne götürür ve seçimi orada kullanıcıya bırakır.
pub fn goto(dlg: isize, dir: PathBuf) {
    out(dlg, Out::Goto(dir));
}
/// Özgün pencereyi de iptal eder.
pub fn cancel(dlg: isize) {
    out(dlg, Out::Cancel);
}
/// Windows penceresine geri döner.
pub fn use_native(dlg: isize) {
    out(dlg, Out::Native);
}
/// `dlg` için seçim hâlâ sürüyor mu?
pub fn active(dlg: isize) -> bool {
    ACTIVE.load(Ordering::SeqCst) == dlg
}

// ---------------------------------------------------------------------------
// Saf mantık

/// "Resimler (*.png;*.jpg)" → son ekler. Desen yoksa ya da `*.ek` biçiminde değilse süzülmez:
/// kullanıcıdan dosya saklamaktansa fazlasını göstermek yeğdir.
pub fn parse_filter(label: &str) -> Filter {
    let inner = label.trim_end().strip_suffix(')').and_then(|s| s.rsplit_once('(')).map_or("", |x| x.1);
    let mut exts = Vec::new();
    for p in inner.split([';', ',']).map(str::trim).filter(|p| !p.is_empty()) {
        match p.strip_prefix('*') {
            Some(e) if e.starts_with('.') && e.len() > 1 && !e.contains(['*', '?']) => exts.push(e.to_lowercase()),
            _ => {
                exts.clear();
                break;
            }
        }
    }
    Filter { label: label.to_string(), exts }
}

pub fn matches(exts: &[String], name: &str) -> bool {
    let n = name.to_lowercase();
    exts.is_empty() || exts.iter().any(|e| n.ends_with(e.as_str()))
}

/// Dosya adı alanına yazılacak metin: tek dosyada düz yol, çoklu seçimde tırnaklı tam yollar.
fn names_text(files: &[PathBuf]) -> String {
    match files {
        [one] => one.to_string_lossy().into_owned(),
        many => many.iter().map(|f| format!("\"{}\"", f.display())).collect::<Vec<_>>().join(" "),
    }
}

// ---------------------------------------------------------------------------
// Pencereyi okuma ve pencereye yazma

fn hw(h: isize) -> HWND {
    HWND(h as *mut _)
}
fn alive(h: isize) -> bool {
    unsafe { IsWindow(Some(hw(h))).as_bool() }
}
fn visible(h: isize) -> bool {
    unsafe { IsWindowVisible(hw(h)).as_bool() }
}
fn item(dlg: HWND, id: i32) -> Option<HWND> {
    unsafe { GetDlgItem(Some(dlg), id).ok().filter(|h| !h.0.is_null()) }
}

/// Yanıt vermeyen ya da yetkisi yüksek pencerede takılmadan ileti gönderir; `None`: ulaşılamadı.
fn send(h: HWND, msg: u32, w: usize, l: isize) -> Option<usize> {
    let mut r = 0usize;
    let ok = unsafe { SendMessageTimeoutW(h, msg, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG, 2000, Some(&mut r)) };
    (ok.0 != 0).then_some(r)
}

fn title_of(h: HWND) -> String {
    let mut b = [0u16; 256];
    let n = unsafe { GetWindowTextW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

fn descendant(h: HWND, class: &str) -> Option<HWND> {
    struct Find<'a>(&'a str, Option<HWND>);
    unsafe extern "system" fn cb(h: HWND, l: LPARAM) -> windows::core::BOOL {
        let f = unsafe { &mut *(l.0 as *mut Find) };
        if class_of(h) == f.0 {
            f.1 = Some(h);
        }
        f.1.is_none().into()
    }
    let mut f = Find(class, None);
    unsafe {
        let _ = EnumChildWindows(Some(h), Some(cb), LPARAM(&mut f as *mut Find as isize));
    }
    f.1
}

/// Pencerenin biçimi: (Windows penceresinin yerine geçilebilir mi, klasör mü). Dosya penceresi değilse `None`.
fn shape(dlg: HWND) -> Option<(bool, bool)> {
    let edit = unsafe { find_filename_edit(dlg) }?;
    let modern = unsafe { FindWindowExW(Some(dlg), None, windows::core::w!("DUIViewWndClassName"), PCWSTR::null()) }.is_ok_and(|h| !h.0.is_null());
    if !modern && !item(dlg, 0x461).is_some_and(|h| class_of(h) == "SHELLDLL_DefView") {
        return None; // aynı denetim numarasını kullanan ilgisiz bir pencere
    }
    // Klasör seçme penceresinde tür kutusu (cmb1) yoktur, ad alanı düz Edit'tir.
    let folder = modern && item(dlg, 0x480) == Some(edit) && item(dlg, 0x470).is_none();
    Some((modern, folder))
}

/// Tür kutusundaki süzgeçler ve seçili olan.
fn read_filters(dlg: HWND) -> (Vec<Filter>, usize) {
    let Some(cb) = item(dlg, 0x470) else { return (Vec::new(), 0) };
    // CB_ERR (-1) usize'da çok büyük sayıdır; üst sınır onu da eler.
    let n = send(cb, CB_GETCOUNT, 0, 0).filter(|n| *n < 1000).unwrap_or(0);
    let mut v = Vec::new();
    for i in 0..n {
        let Some(len) = send(cb, CB_GETLBTEXTLEN, i, 0).filter(|l| *l < 1 << 20) else { return (Vec::new(), 0) };
        let mut b = vec![0u16; len + 1];
        let Some(k) = send(cb, CB_GETLBTEXT, i, b.as_mut_ptr() as isize).filter(|k| *k <= len) else { return (Vec::new(), 0) };
        v.push(parse_filter(&String::from_utf16_lossy(&b[..k])));
    }
    let cur = send(cb, CB_GETCURSEL, 0, 0).filter(|c| *c < v.len()).unwrap_or(0);
    (v, cur)
}

/// Pencere birden çok seçime izin veriyor mu? Dosya listesi henüz yüklenmediyse `None`.
fn read_multi(dlg: HWND) -> Option<bool> {
    let view = descendant(dlg, "SHELLDLL_DefView")?;
    unsafe {
        let a: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL).ok()?;
        let c = a.CreatePropertyCondition(UIA_IsSelectionPatternAvailablePropertyId, &VARIANT::from(true)).ok()?;
        let list = a.ElementFromHandle(view).ok()?.FindFirst(TreeScope_Descendants, &c).ok()?;
        let p: IUIAutomationSelectionPattern = list.GetCurrentPatternAs(UIA_SelectionPatternId).ok()?;
        Some(p.CurrentCanSelectMultiple().ok()?.as_bool())
    }
}

/// Seçilen dosyaları yazıp "Aç"a basar. `false`: yazılamadı.
fn submit_files(dlg: HWND, files: &[PathBuf]) -> bool {
    let Some(edit) = (unsafe { find_filename_edit(dlg) }).filter(|_| !files.is_empty()) else { return false };
    let w = wide(names_text(files));
    send(edit, WM_SETTEXT, 0, w.as_ptr() as isize) == Some(1) && unsafe { PostMessageW(Some(dlg), WM_COMMAND, WPARAM(1 /* IDOK */), LPARAM(0)) }.is_ok()
}

/// Klasörü yazıp "Klasör Seç" düğmesine basar (IDOK iletisi seçmez, yalnızca klasörün içine girer).
fn submit_folder(dlg: HWND, dir: &Path) -> bool {
    let (Some(edit), Some(ok)) = (unsafe { find_filename_edit(dlg) }, item(dlg, 1)) else { return false };
    let w = wide(dir.as_os_str());
    send(edit, WM_SETTEXT, 0, w.as_ptr() as isize) == Some(1) && unsafe { PostMessageW(Some(ok), BM_CLICK, WPARAM(0), LPARAM(0)) }.is_ok()
}

fn submit_cancel(dlg: HWND) -> bool {
    unsafe { PostMessageW(Some(dlg), WM_COMMAND, WPARAM(2 /* IDCANCEL */), LPARAM(0)) }.is_ok()
}

// ---------------------------------------------------------------------------
// Seçim oturumu (yalnızca izleyici iş parçacığı)

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    /// Pencerenin özellikleri okunuyor.
    Probe,
    /// Arayüzün seçiciyi çizmesi bekleniyor.
    Wait,
    Picking,
    /// Sonuç gönderildi, pencerenin kapanması bekleniyor.
    Confirm,
}

#[derive(Clone, Copy)]
struct Session {
    dlg: isize,
    owner: isize,
    replace: bool,
    folder: bool,
    stage: Stage,
    at: Instant,
    hid_at: Option<Instant>,
}

#[derive(Default)]
struct Watch {
    /// Görülen ama içeriği henüz tanınmayan pencereler.
    cands: Vec<(isize, Instant)>,
    /// Ele alınmış pencereler (her pencere için bir kez).
    seen: HashSet<isize>,
    ses: Option<Session>,
    /// Bekçi süreci başlatılmış pencereler.
    guarded: HashSet<isize>,
}

thread_local! {
    static W: RefCell<Watch> = RefCell::new(Watch::default());
    static BUSY: Cell<bool> = const { Cell::new(false) };
}

/// Yeni dosya penceresinin içi (DUIViewWndClassName) oluşturuldu: pencere ~100 ms sonra gösterilecek.
/// Kullanıcı onu hiç görmesin diye şimdiden saydam yapılır. Kaydetme penceresine `shape` uymaz.
pub fn on_created(view: HWND) {
    let root = unsafe { GetAncestor(view, GA_ROOT) };
    let busy = W.with(|w| w.borrow().ses.is_some());
    if busy || class_of(root) != "#32770" || !matches!(shape(root), Some((true, _))) || !veil(root) {
        return;
    }
    if guarded(root.0 as isize) {
        offer(root);
    } else {
        unveil(root);
    }
}

fn veil(h: HWND) -> bool {
    unsafe {
        SetWindowLongPtrW(h, GWL_EXSTYLE, GetWindowLongPtrW(h, GWL_EXSTYLE) | WS_EX_LAYERED.0 as isize);
        SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA).is_ok()
    }
}

fn veiled(h: HWND) -> bool {
    let mut a = 255u8;
    unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) & WS_EX_LAYERED.0 as isize != 0 && GetLayeredWindowAttributes(h, None, Some(&mut a), None).is_ok() && a == 0 }
}

/// `veil`i geri alır (saydam değilse dokunmaz).
fn unveil(h: HWND) {
    if veiled(h) {
        unsafe {
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
            SetWindowLongPtrW(h, GWL_EXSTYLE, GetWindowLongPtrW(h, GWL_EXSTYLE) & !(WS_EX_LAYERED.0 as isize));
        }
    }
}

/// Pencerenin bekçisi var mı; yoksa başlatır.
fn guarded(dlg: isize) -> bool {
    if W.with(|w| w.borrow().guarded.contains(&dlg)) {
        return true;
    }
    let ok = spawn_guard(dlg);
    if ok {
        W.with(|w| w.borrow_mut().guarded.insert(dlg));
    }
    ok
}

/// Yeni görünen ya da öne gelen bir iletişim kutusu (#32770).
pub fn offer(h: HWND) {
    if unsafe { GetAncestor(h, GA_ROOT) } != h {
        return; // sekme sayfası gibi iç içe kutu
    }
    let h = h.0 as isize;
    W.with(|w| {
        let mut w = w.borrow_mut();
        if !w.seen.contains(&h) && !w.cands.iter().any(|c| c.0 == h) {
            w.cands.push((h, Instant::now()));
        }
    });
}

/// Penceresi gizlenen program (ya da pencerenin kendisi) öne geldi: kipsel pencere gibi seçiciyi öne getir.
pub fn on_foreground(h: HWND) {
    let hit = W.with(|w| w.borrow().ses.is_some_and(|s| s.stage == Stage::Picking && s.replace && (s.owner == h.0 as isize || s.dlg == h.0 as isize)));
    if hit {
        bring_to_front(find_own_window(TITLE));
    }
}

/// İzleyicinin zamanlayıcısından çağrılır.
pub fn tick() {
    // UI Automation çağrısı ileti döngüsünü çalıştırıp buraya yeniden girebilir.
    if BUSY.replace(true) {
        return;
    }
    W.with(|w| {
        let mut w = w.borrow_mut();
        w.seen.retain(|h| alive(*h));
        w.guarded.retain(|h| alive(*h));
    });
    candidates();
    for (dlg, o) in std::mem::take(&mut *OUT.lock().unwrap()) {
        handle(dlg, o);
    }
    if let Some(s) = W.with(|w| w.borrow().ses) {
        let next = step(s);
        W.with(|w| w.borrow_mut().ses = next);
        if next.is_none() {
            ACTIVE.store(0, Ordering::SeqCst);
            shellwatch::wake();
        }
    }
    // Kimsenin ilgilenmediği saydam pencere kalmasın (arka planda açıldı, arayüz yanıt vermedi…).
    let orphans: Vec<isize> = W.with(|w| {
        let w = w.borrow();
        let used = |h: isize| w.ses.is_some_and(|s| s.dlg == h) || w.cands.iter().any(|c| c.0 == h);
        w.guarded.iter().copied().filter(|h| !used(*h)).collect()
    });
    for h in orphans {
        unveil(hw(h));
    }
    BUSY.set(false);
}

fn candidates() {
    let list = W.with(|w| std::mem::take(&mut w.borrow_mut().cands));
    let mut keep = Vec::new();
    for (h, t) in list {
        // Oluşturulmuş ama gösterilmemiş pencere (yavaş ağ klasörü) daha uzun beklenir.
        if !alive(h) || t.elapsed() > Duration::from_secs(if visible(h) { 3 } else { 15 }) {
            continue;
        }
        // Yalnızca kullanıcının önündeki pencere: arka planda açılan kutu odağı çalmasın.
        let front = unsafe {
            let (mut a, mut b) = (0, 0);
            let fg = GetForegroundWindow();
            GetWindowThreadProcessId(fg, Some(&mut a));
            GetWindowThreadProcessId(hw(h), Some(&mut b));
            fg == hw(h) || (a == b && a != 0)
        };
        let Some((replace, folder)) = shape(hw(h)).filter(|_| front && visible(h)) else {
            keep.push((h, t));
            continue;
        };
        // Ödünç almadan önce: ileti gönderirken pencere olayları buraya yeniden girebilir.
        let ok = reachable(hw(h));
        W.with(|w| {
            let mut w = w.borrow_mut();
            w.seen.insert(h);
            // Bir seçim sürerken açılan ikinci pencere Windows'ta kalır.
            if w.ses.is_none() && ok {
                let owner = unsafe { GetWindow(hw(h), GW_OWNER).map(|o| GetAncestor(o, GA_ROOT).0 as isize).unwrap_or(0) };
                w.ses = Some(Session { dlg: h, owner, replace, folder, stage: Stage::Probe, at: Instant::now(), hid_at: None });
            }
        });
    }
    W.with(|w| w.borrow_mut().cands.extend(keep));
}

/// Yetkisi yüksek (yönetici) programın penceresine ileti gönderilemez; orada Windows penceresi kalır.
fn reachable(dlg: HWND) -> bool {
    unsafe { find_filename_edit(dlg) }.is_some_and(|e| send(e, 0x00B0 /* EM_GETSEL */, 0, 0).is_some())
}

fn handle(dlg: isize, o: Out) {
    let Some(mut s) = W.with(|w| w.borrow().ses).filter(|s| s.dlg == dlg) else { return };
    let h = hw(dlg);
    let confirmed = |s: Session, ok: bool| if ok { Some(Session { stage: Stage::Confirm, at: Instant::now(), ..s }) } else { native(s) };
    let next = match o {
        Out::Ready if s.stage == Stage::Wait => {
            // Bekçi başlatılamazsa pencere gizlenmez.
            s.replace = s.replace && guarded(dlg);
            s.stage = Stage::Picking;
            Some(s)
        }
        Out::Ready => Some(s),
        Out::Files(f) => confirmed(s, submit_files(h, &f)),
        Out::Folder(d) => confirmed(s, submit_folder(h, &d)),
        // Gizlenmemiş (eski tarz) pencerede iptal, önceden olduğu gibi Windows penceresine döner.
        Out::Cancel if s.replace => confirmed(s, submit_cancel(h)),
        Out::Goto(d) => {
            unsafe { dialog_goto(h, &d) };
            native(s)
        }
        Out::Cancel | Out::Native => native(s),
    };
    W.with(|w| w.borrow_mut().ses = next);
    if next.is_none() {
        ACTIVE.store(0, Ordering::SeqCst);
        shellwatch::wake();
    }
}

/// Oturumu bitirir ve seçimi Windows penceresine bırakır.
fn native(s: Session) -> Option<Session> {
    unveil(hw(s.dlg));
    if s.replace {
        unsafe {
            let _ = ShowWindowAsync(hw(s.dlg), SW_SHOW);
        }
    }
    // Pencere bir ileti kutusu açtıysa ("Dosya bulunamadı") öne o gelsin.
    bring_to_front(unsafe { GetLastActivePopup(hw(s.dlg)) }.0 as isize);
    None
}

/// Oturumu bir adım ilerletir; `None`: bitti.
fn step(mut s: Session) -> Option<Session> {
    let h = hw(s.dlg);
    if !alive(s.dlg) {
        if s.stage == Stage::Confirm && s.owner != 0 && alive(s.owner) {
            bring_to_front(s.owner);
        }
        return None;
    }
    let main = crate::platform::win::main_hwnd_pub();
    match s.stage {
        Stage::Probe => {
            let multi = read_multi(h);
            if multi.is_none() && s.at.elapsed() < Duration::from_millis(700) {
                return Some(s);
            }
            let (filters, filter) = if s.folder { (Vec::new(), 0) } else { read_filters(h) };
            let title = Some(title_of(hw(s.owner))).filter(|t| s.owner != 0 && !t.is_empty()).unwrap_or_else(|| title_of(h));
            ACTIVE.store(s.dlg, Ordering::SeqCst);
            shellwatch::push_capture(shellwatch::Capture::Pick(PickReq {
                dlg: s.dlg,
                title,
                replace: s.replace,
                folder: s.folder,
                // Okunamadıysa karışma: tek seçimli pencere ilk dosyayı alır.
                multi: multi.unwrap_or(true),
                filters,
                filter,
            }));
            // Ana pencere tepsideyken çizim döngüsünü bu ileti uyandırır.
            crate::platform::win::wake_pub();
            shellwatch::wake();
            s.stage = Stage::Wait;
            s.at = Instant::now();
            Some(s)
        }
        // Arayüz yanıt vermiyor: seçimi Windows'a bırak.
        Stage::Wait if s.at.elapsed() > Duration::from_secs(3) => native(s),
        Stage::Wait => Some(s),
        Stage::Picking => {
            // Gezgin Fare dondu ya da pencere kendi ileti kutusunu açtı.
            if unsafe { IsHungAppWindow(main).as_bool() || !IsWindowEnabled(h).as_bool() } {
                return native(s);
            }
            if s.replace && visible(s.dlg) && s.hid_at.is_none_or(|t| t.elapsed() > Duration::from_millis(500)) {
                unsafe {
                    let _ = ShowWindowAsync(h, SW_HIDE);
                }
                s.hid_at = Some(Instant::now());
            }
            Some(s)
        }
        // Dosya reddedildi (ileti kutusu) ya da pencere kapanmadı: kullanıcı Windows'ta sürdürsün.
        Stage::Confirm if unsafe { !IsWindowEnabled(h).as_bool() } || s.at.elapsed() > Duration::from_secs(5) => native(s),
        Stage::Confirm => Some(s),
    }
}

// ---------------------------------------------------------------------------
// Bekçi süreci

fn spawn_guard(dlg: isize) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    std::process::Command::new(exe)
        .args(["--dialog-guard", &std::process::id().to_string(), &dlg.to_string()])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn()
        .is_ok()
}

/// `--dialog-guard <süreç> <pencere>`: pencere kapanana kadar bekler; Gezgin Fare önce ölürse gizli
/// pencereyi geri gösterir. Yoksa isteyen program görünmeyen kipsel bir pencereye takılı kalırdı.
pub fn guard(pid: u32, dlg: isize) {
    unsafe {
        let p = OpenProcess(PROCESS_SYNCHRONIZE, false, pid);
        while alive(dlg) {
            if p.as_ref().map_or(true, |p| WaitForSingleObject(*p, 500) != WAIT_TIMEOUT) {
                if class_of(hw(dlg)) == "#32770" && (!visible(dlg) || veiled(hw(dlg))) {
                    unveil(hw(dlg));
                    let _ = ShowWindowAsync(hw(dlg), SW_SHOW);
                    let _ = SetForegroundWindow(hw(dlg));
                }
                return;
            }
        }
    }
}

#[cfg(test)]
#[path = "pick_tests.rs"]
mod tests;
