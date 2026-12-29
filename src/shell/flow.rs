//! Pencerenin çubuktaki simgesine akarak küçülmesi ve oradan akarak açılması (ADR 0047).
//!
//! Pencerenin görüntüsü bir kez alınır, ekran kartı onu her yenilemede simgeye doğru daralan bir huni gibi büker (`mesh`,
//! ADR 0048). Uygulamanın penceresine dokunulmaz, süreç dışıdır (ADR 0004). Windows'un kendi küçültme animasyonu
//! üst üste binmesin diye bu oturumda kapatılır; kullanıcının kayıtlı tercihi değişmez ve çıkışta geri konur.

use std::sync::atomic::{AtomicBool, Ordering as AO};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
use windows::Win32::UI::WindowsAndMessaging::*;

use super::floating::Placement;
use super::gfx::{Canvas, Color, Gfx};
use super::focus;
use super::mesh::{Gpu, Image, Photo, Screen};
use crate::platform::tune::{self, Anim};

const DOWN: f32 = 0.42;
const UP: f32 = 0.36;

/// Windows'un animasyonu bizim için kapalı mı?
static CLAIMED: AtomicBool = AtomicBool::new(false);
/// Şu an akan pencere; aynı anda bir tane.
static ACTIVE: Mutex<Option<isize>> = Mutex::new(None);

/// Akış kullanılacaksa Windows'un küçültme animasyonunu bu oturumda kapatır. Kullanıcı animasyonları kapattıysa bırakır.
pub fn claim() {
    let want = tune::anim(Anim::Windows) && tune::anim(Anim::Controls);
    if want {
        CLAIMED.store(true, AO::SeqCst);
        tune::session_window_anim(false);
        let _ = worker().send(None);
    } else {
        CLAIMED.store(false, AO::SeqCst);
        tune::session_window_anim(tune::anim(Anim::Windows));
    }
}

/// Kullanıcının kayıtlı tercihine döner. Çöken çubuğun ardından ana uygulama da çağırır; `CLAIMED` onun sürecinde boştur.
pub fn release() {
    CLAIMED.store(false, AO::SeqCst);
    tune::session_window_anim(tune::anim(Anim::Windows));
}

/// Pencerenin çubuğa göre yönü: hangi kenarı önce akar.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    fn of(p: Placement, win: &RECT, icon: &RECT) -> Self {
        match p {
            Placement::Left => Side::Left,
            Placement::Right => Side::Right,
            Placement::Top => Side::Top,
            Placement::Bottom => Side::Bottom,
            Placement::Free if icon.top + icon.bottom < win.top + win.bottom => Side::Top,
            Placement::Free => Side::Bottom,
        }
    }

    /// Dikdörtgeni akış eksenine çevirir: (uzak uç, yakın uç, yan başlangıç, yan bitiş). Yakın uç hep büyüktür.
    fn axes(self, r: &RECT) -> [f32; 4] {
        let [l, t, rr, b] = [r.left, r.top, r.right, r.bottom].map(|v| v as f32);
        match self {
            Side::Bottom => [t, b, l, rr],
            Side::Top => [-b, -t, l, rr],
            Side::Right => [l, rr, t, b],
            Side::Left => [-rr, -l, t, b],
        }
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

/// `t` anında (0 pencere, 1 simge) yüzeyin `n + 1` enine kesiti: (eksendeki yer, yan başlangıç, yan bitiş). İlk kesit
/// çubuğa en uzak olandır. Tam sayıya yuvarlanmaz: yavaş hareket de pürüzsüz kalır.
fn rows(win: &RECT, icon: &RECT, side: Side, t: f32, n: usize) -> Vec<[f32; 3]> {
    let [far0, near0, a0, b0] = side.axes(win);
    let [i0, i1, ia, ib] = side.axes(icon);
    let end = (i0 + i1) / 2.0;
    // Önce kenarlar simgeye doğru bükülür, çubuğa yakın uç akmaya başlar, uzak uç arkadan yetişir.
    let bend = smooth(t / 0.55);
    let near = lerp(near0, end, smooth(t / 0.80));
    let far = lerp(far0, end, smooth((t - 0.12) / 0.88).powf(1.25));
    let mid = (ia + ib) / 2.0;
    let half = (ib - ia) * 0.32;
    (0..=n)
        .map(|i| {
            let p = lerp(far, near, i as f32 / n as f32);
            let k = bend * smooth((p - far0) / (end - far0).max(1.0));
            [p, lerp(a0, mid - half, k), lerp(b0, mid + half, k)]
        })
        .collect()
}

/// Kesitler çizilecek köşelere dönüşür: (x, y, u, v), her kesitte iki köşe.
fn mesh(win: &RECT, icon: &RECT, side: Side, t: f32) -> Vec<[f32; 4]> {
    const N: usize = 128;
    let rows = rows(win, icon, side, t, N);
    let point = |i: usize, [p, a, b]: [f32; 3], c: f32| {
        let (s, q) = (i as f32 / N as f32, if c == 0.0 { a } else { b });
        match side {
            Side::Bottom => [q, p, c, s],
            Side::Top => [q, -p, c, 1.0 - s],
            Side::Right => [p, q, s, c],
            Side::Left => [-p, q, 1.0 - s, c],
        }
    };
    rows.into_iter().enumerate().flat_map(|(i, r)| [point(i, r, 0.0), point(i, r, 1.0)]).collect()
}

pub(super) fn search_vertices(win: &RECT, icon: &RECT, t: f32) -> Vec<[f32; 4]> {
    let dx = (icon.left + icon.right - win.left - win.right) as f32 / (win.right - win.left).max(1) as f32;
    let dy = (icon.top + icon.bottom - win.top - win.bottom) as f32 / (win.bottom - win.top).max(1) as f32;
    let side = if dx.abs() > dy.abs() {
        if dx < 0.0 { Side::Left } else { Side::Right }
    } else if dy < 0.0 {
        Side::Top
    } else {
        Side::Bottom
    };
    mesh(win, icon, side, t)
}

fn opacity(t: f32) -> f32 {
    (1.0 - (t - 0.88) / 0.12).clamp(0.0, 1.0)
}

/// Pencerenin görünen kısmı: ekran dışında ve kenardaki çubuğun arkasında kalan yerleri çıkar (görüntü ekrandan alınır).
fn visible(win: RECT, bar: RECT, p: Placement) -> RECT {
    let [x, y, w, h] = [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|m| unsafe { GetSystemMetrics(m) });
    let mut r = RECT { left: win.left.max(x), top: win.top.max(y), right: win.right.min(x + w), bottom: win.bottom.min(y + h) };
    if super::floating::overlap(win, bar) {
        match p {
            Placement::Bottom => r.bottom = r.bottom.min(bar.top),
            Placement::Top => r.top = r.top.max(bar.bottom),
            Placement::Left => r.left = r.left.max(bar.right),
            Placement::Right => r.right = r.right.min(bar.left),
            Placement::Free => {}
        }
    }
    r
}

fn size(r: &RECT) -> (i32, i32) {
    (r.right - r.left, r.bottom - r.top)
}

fn near_size(a: (i32, i32), b: (i32, i32)) -> bool {
    (a.0 - b.0).abs() <= 24 && (a.1 - b.1).abs() <= 24
}

/// Küçültülmüş pencerenin ekrandaki yeri. Son görülen yeri görüntünün boyutuna uyuyorsa odur (kenara yaslanmış pencerede
/// Windows'un kaydı başka yeri gösterir), yoksa Windows'un kaydı.
fn origin(h: HWND, seen: Option<RECT>, image: (i32, i32)) -> Option<RECT> {
    if let Some(r) = seen.filter(|r| near_size(size(r), image)) {
        return Some(r);
    }
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe { GetWindowPlacement(h, &mut p) }.ok()?;
    if p.flags.contains(WPF_RESTORETOMAXIMIZED) {
        let m = super::monitor(h);
        // Çubuk yer ayırmışsa ekran görüntüden biraz büyüktür.
        let (w, hh) = size(&m);
        return ((w - image.0).abs() < 200 && (hh - image.1).abs() < 200).then_some(m);
    }
    let r = p.rcNormalPosition;
    near_size(size(&r), image).then_some(r)
}

pub struct Job {
    pub window: HWND,
    /// Pencerenin küçülmeden önce görülen çerçevesi
    pub seen: Option<RECT>,
    /// Simgenin ekrandaki yeri
    pub icon: RECT,
    pub bar: HWND,
    pub placement: Placement,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// Çubuktan küçültme: pencereyi de biz küçültürüz.
    Minimize,
    /// Pencere kendi düğmesiyle zaten küçüldü.
    Minimized,
    /// Küçük pencere açılacak; akış bitince çubuğa `WM_FLOW` gider.
    Open,
}

/// Akışı başlatır. `false`: kullanılmıyor ya da başka bir pencere akıyor; işi çağıran hemen kendisi yapar.
pub fn start(job: Job, kind: Kind) -> bool {
    if !CLAIMED.load(AO::Relaxed) {
        return false;
    }
    {
        let mut a = ACTIVE.lock().unwrap();
        if a.is_some() {
            return false;
        }
        *a = Some(job.window.0 as isize);
    }
    let sent = worker().send(Some((job, kind))).is_ok();
    if !sent {
        *ACTIVE.lock().unwrap() = None;
    }
    sent
}

/// Pencere tutamaçları iş parçacıkları arasında geçebilir; yalnızca `HWND` türü bunu söylemez.
unsafe impl Send for Job {}

/// Ekran kartı hazırlığı uzun sürer: tek iş parçacığı bunu bir kez yapıp bekler. `None` yalnızca hazırlanmasını ister.
fn worker() -> Sender<Option<(Job, Kind)>> {
    static TX: OnceLock<Sender<Option<(Job, Kind)>>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = channel::<Option<(Job, Kind)>>();
        std::thread::spawn(move || {
            let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
            let mut gpu = Gpu::new().ok();
            // İlk ekran görüntüsü yavaştır (~100 ms): o gecikme ilk küçültmede yaşanmasın.
            drop(Photo::take(&super::monitor(HWND::default())));
            let mut kept = Vec::<Kept>::new();
            for (job, kind) in rx.into_iter().flatten() {
                // Her çıkışta (panik dahil) yer açılsın.
                struct Free;
                impl Drop for Free {
                    fn drop(&mut self) {
                        *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    }
                }
                let _free = Free;
                if gpu.as_ref().is_none_or(|g| g.lost()) {
                    kept.clear();
                    gpu = Gpu::new().ok();
                }
                kept.retain(|k| unsafe { IsWindow(Some(HWND(k.window as *mut _))) }.as_bool());
                play(&job, kind, gpu.as_ref(), &mut kept);
                pump();
            }
        });
        tx
    })
    .clone()
}

/// Küçültülen pencerenin saklanan görüntüsü: küçükken ekrandan alınamaz, açılırken bu akar.
struct Kept {
    window: isize,
    win: RECT,
    image: Image,
}

const KEEP: usize = 4;

fn play(job: &Job, kind: Kind, gpu: Option<&Gpu>, kept: &mut Vec<Kept>) {
    let ghost = Ghost::new(job);
    let small = || iconic(job.window);
    match kind {
        Kind::Minimize | Kind::Minimized => {
            let film = ghost.as_ref().and_then(|g| {
                g.show(0.0);
                let gpu = gpu?;
                let image = gpu.image(g.photo()?).ok()?;
                let film = Film::new(gpu, job, g.win, &image)?;
                kept.retain(|k| k.window != job.window.0 as isize);
                kept.truncate(KEEP - 1);
                kept.insert(0, Kept { window: job.window.0 as isize, win: g.win, image });
                Some(film)
            });
            if kind == Kind::Minimize {
                focus::minimize(job.window);
            }
            // Bildirim de pencere küçülmeden önce gelebilir.
            if !wait(400, small) {
                return;
            }
            match (film, ghost) {
                (Some(f), g) => {
                    // İlk kare ekrana çıkmadan altındaki görüntü kalkmasın.
                    f.show(0.0);
                    let _ = unsafe { DwmFlush() };
                    drop(g);
                    run(DOWN, |t| f.show(t), small);
                }
                (None, Some(g)) => run(DOWN, |t| g.show(t), small),
                _ => {}
            }
        }
        Kind::Open => {
            let film = ghost.as_ref().and_then(|g| {
                let k = kept.iter().find(|k| k.window == job.window.0 as isize && k.win == g.win)?;
                Film::new(gpu?, job, g.win, &k.image)
            });
            match (&film, &ghost) {
                (Some(f), _) => run(UP, |t| f.show(1.0 - t), small),
                (None, Some(g)) => run(UP, |t| g.show(1.0 - t), small),
                _ => {}
            }
            if small() {
                let _ = unsafe { PostMessageW(Some(job.bar), super::WM_FLOW, WPARAM(job.window.0 as usize), LPARAM(0)) };
                // Pencere kendini çizene kadar görüntüsü üstünde kalır.
                if ghost.is_some() && wait(500, || !small()) {
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        }
    }
}

/// `secs` boyunca her ekran yenilemesinde bir kare gösterir (`show` yenilemeyi bekler). `go` yanlış olursa (pencere bu
/// arada açıldı) ya da çizilemezse bırakır.
fn run(secs: f32, show: impl Fn(f32) -> bool, go: impl Fn() -> bool) {
    let start = Instant::now();
    loop {
        let t = (start.elapsed().as_secs_f32() / secs).min(1.0);
        if !show(t) || t >= 1.0 || !go() {
            return;
        }
        pump();
    }
}

fn iconic(h: HWND) -> bool {
    unsafe { IsIconic(h) }.as_bool()
}

fn wait(ms: u64, done: impl Fn() -> bool) -> bool {
    let t = Instant::now();
    while !done() {
        if t.elapsed() > Duration::from_millis(ms) {
            return false;
        }
        pump();
        std::thread::sleep(Duration::from_millis(4));
    }
    true
}

/// Pencere bu iş parçacığınındır: iletileri işlenmezse Windows onu donmuş sayar.
fn pump() {
    let mut m = MSG::default();
    while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
        unsafe { DispatchMessageW(&m) };
    }
}

/// Pencerenin DWM'deki canlı görüntüsü, kendi yerinde. Akacak görüntü bundan alınır: böylece üstündeki başka pencereler
/// karışmaz ve zaten küçülmüş pencere de alınabilir. Ekran kartı kullanılamıyorsa bütün olarak kendisi kayar.
struct Ghost {
    hwnd: HWND,
    at: RECT,
    /// Pencerenin görünen kısmı ve görüntüdeki yeri
    win: RECT,
    source: RECT,
    icon: RECT,
    thumb: isize,
    _canvas: Canvas,
}

impl Ghost {
    fn new(job: &Job) -> Option<Self> {
        let hwnd = super::window(WS_EX_TOPMOST | WS_EX_TRANSPARENT, None, 1, 1).ok()?;
        let made = Self::fill(hwnd, job);
        if made.is_none() {
            let _ = unsafe { DestroyWindow(hwnd) };
        }
        made
    }

    fn fill(hwnd: HWND, job: &Job) -> Option<Self> {
        let thumb = unsafe { DwmRegisterThumbnail(hwnd, job.window) }.ok()?;
        // Hiç gösterilmemiş pencerenin görüntüsü yoktur; boyutu tutmaz ve akış atlanır.
        let s = unsafe { DwmQueryThumbnailSourceSize(thumb) }.ok()?;
        let whole = origin(job.window, job.seen, (s.cx, s.cy))?;
        let win = visible(whole, super::floating::bounds(job.bar)?, job.placement);
        if size(&win).0 < 40 || size(&win).1 < 40 {
            return None;
        }
        let at = area(&win, &job.icon);
        let mut canvas = Canvas::new(&Gfx::new().ok()?, hwnd).ok()?;
        unsafe { SetWindowPos(hwnd, Some(job.bar), at.left, at.top, at.right - at.left, at.bottom - at.top, SWP_NOACTIVATE | SWP_SHOWWINDOW) }.ok()?;
        canvas.frame(Color::default(), |_| {});
        let source = offset(&win, whole.left, whole.top);
        Some(Self { hwnd, at, win, source, icon: job.icon, thumb, _canvas: canvas })
    }

    fn show(&self, t: f32) -> bool {
        let k = smooth(t);
        let go = |a: i32, b: i32| lerp(a as f32, b as f32, k).round() as i32;
        let (w, i) = (&self.win, &self.icon);
        let r = RECT { left: go(w.left, i.left), top: go(w.top, i.top), right: go(w.right, i.right), bottom: go(w.bottom, i.bottom) };
        let p = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
            rcDestination: offset(&r, self.at.left, self.at.top),
            rcSource: self.source,
            opacity: ((1.0 - k * k) * 255.0) as u8,
            fVisible: true.into(),
            ..Default::default()
        };
        unsafe { DwmUpdateThumbnailProperties(self.thumb, &p).is_ok() && DwmFlush().is_ok() }
    }

    /// Ekrandaki hâli. Ekran görüntüsüne kapalı pencere (ör. parola yöneticisi) alınmaz.
    fn photo(&self) -> Option<Photo> {
        let mut hidden = 0;
        let source = HWND(ACTIVE.lock().unwrap().as_ref().copied()? as *mut _);
        let _ = unsafe { GetWindowDisplayAffinity(source, &mut hidden) };
        if hidden != 0 {
            return None;
        }
        // Görüntünün ekrana çıktığından emin ol.
        let _ = unsafe { DwmFlush() };
        Photo::take(&self.win)
    }
}

impl Drop for Ghost {
    fn drop(&mut self) {
        unsafe {
            let _ = DwmUnregisterThumbnail(self.thumb);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// Akan yüzeyin saydam penceresi; çubuğun hemen altında durur.
struct Film {
    hwnd: HWND,
    at: RECT,
    /// Görüntünün saydam kenarıyla birlikte yeri
    win: RECT,
    icon: RECT,
    side: Side,
    screen: Option<Screen>,
}

impl Film {
    /// İlk kareyi (pencerenin kendisini ya da simgesini) göstermeden döner.
    fn new(gpu: &Gpu, job: &Job, win: RECT, image: &Image) -> Option<Self> {
        let hwnd = super::window(WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP, None, 1, 1).ok()?;
        let at = area(&win, &job.icon);
        let mut f = Self { hwnd, at, win: RECT { left: win.left - 1, top: win.top - 1, right: win.right + 1, bottom: win.bottom + 1 }, icon: job.icon, side: Side::of(job.placement, &win, &job.icon), screen: None };
        let (w, h) = size(&at);
        unsafe { SetWindowPos(hwnd, Some(job.bar), at.left, at.top, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW) }.ok()?;
        f.screen = Some(gpu.screen(hwnd, w as u32, h as u32, image).ok()?);
        Some(f)
    }

    fn show(&self, t: f32) -> bool {
        let Some(s) = &self.screen else { return false };
        let mut m = mesh(&self.win, &self.icon, self.side, t);
        for v in &mut m {
            v[0] -= self.at.left as f32;
            v[1] -= self.at.top as f32;
        }
        s.show(&m, opacity(t))
    }
}

impl Drop for Film {
    fn drop(&mut self) {
        self.screen = None;
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

fn area(a: &RECT, b: &RECT) -> RECT {
    RECT { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) }
}

fn offset(r: &RECT, x: i32, y: i32) -> RECT {
    RECT { left: r.left - x, top: r.top - y, right: r.right - x, bottom: r.bottom - y }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIN: RECT = RECT { left: 300, top: 100, right: 1500, bottom: 900 };

    fn cases() -> [(Side, RECT); 4] {
        let icon = |left, top| RECT { left, top, right: left + 44, bottom: top + 40 };
        [(Side::Bottom, icon(900, 1030)), (Side::Top, icon(400, 6)), (Side::Left, icon(6, 500)), (Side::Right, icon(1870, 300))]
    }

    #[test]
    fn it_starts_as_the_window_and_ends_in_the_icon() {
        for (side, icon) in cases() {
            let m = mesh(&WIN, &icon, side, 0.0);
            for (x, y, u, v) in [(300.0, 100.0, 0.0, 0.0), (1500.0, 100.0, 1.0, 0.0), (300.0, 900.0, 0.0, 1.0), (1500.0, 900.0, 1.0, 1.0)] {
                assert!(m.contains(&[x, y, u, v]), "{side:?} {x} {y}");
            }
            for [x, y, ..] in mesh(&WIN, &icon, side, 1.0) {
                assert!(x >= icon.left as f32 && x <= icon.right as f32 && y >= icon.top as f32 && y <= icon.bottom as f32, "{side:?} {x} {y}");
            }
        }
    }

    #[test]
    fn it_never_folds_over() {
        let full = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        for (side, icon) in cases() {
            for (win, step) in [WIN, full].iter().flat_map(|w| (0..=50).map(move |s| (w, s))) {
                let r = rows(win, &icon, side, step as f32 / 50.0, 128);
                assert!(r.iter().all(|r| r[1] < r[2]), "{side:?} {step}");
                assert!(r.windows(2).all(|p| p[0][0] <= p[1][0] + 0.01), "{side:?} {step}");
            }
        }
    }

    #[test]
    fn it_moves_a_little_every_frame() {
        // 144 Hz'de art arda iki kare arasında hiçbir nokta sıçramaz.
        let frames = (DOWN * 144.0) as usize;
        for (side, icon) in cases() {
            let mut last = mesh(&WIN, &icon, side, 0.0);
            for f in 1..=frames {
                let m = mesh(&WIN, &icon, side, f as f32 / frames as f32);
                let far = m.iter().zip(&last).map(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1])).fold(0.0, f32::max);
                assert!(far < 60.0, "{side:?} {f}: {far}");
                last = m;
            }
        }
    }
}
