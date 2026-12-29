//! Gezgin Ara için kabukla ortak Direct3D yüzeyini kullanır.
use std::sync::mpsc::{channel, Sender};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::Instant;

use windows::core::w;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::mesh::{Gpu, Image, Photo};
use crate::platform::win;

static OPENING: AtomicIsize = AtomicIsize::new(0);
static IMAGE_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub const START_TITLE: windows::core::PCWSTR = w!("Gezgin Fare Başlat Paneli");
pub const SEARCH_TITLE: windows::core::PCWSTR = w!("Gezgin Fare Arama");

pub fn visible_window(title: windows::core::PCWSTR) -> isize {
    unsafe {
        FindWindowW(None, title).ok().filter(|h| IsWindowVisible(*h).as_bool()).map_or(0, |h| h.0 as isize)
    }
}

pub fn can_open() -> bool {
    IMAGE_READY.load(Ordering::Acquire)
}

pub fn prewarm() {
    let _ = worker();
}

pub fn opening(hwnd: isize) -> bool {
    hwnd != 0 && OPENING.load(Ordering::Acquire) == hwnd
}

pub fn cancel_opening(hwnd: isize) {
    if OPENING.compare_exchange(hwnd, 0, Ordering::AcqRel, Ordering::Acquire).is_ok() && hwnd != 0 {
        win::cloak(hwnd, false);
        unsafe { let _ = ShowWindow(HWND(hwnd as *mut _), SW_SHOWNOACTIVATE); }
    }
}

struct Request {
    hwnd: isize,
    rect: RECT,
    icon: RECT,
    photo: Option<Photo>,
    opening: bool,
    morph_source: Option<isize>,
}

/// İki pencere arasında aynı görüntüyü kullanarak geçiş başlatır.
pub fn morph(source: isize, target: isize) -> bool {
    let (Some([l, t, r, b]), Some([x, y, xx, yy])) = (win::window_rect(source), win::window_rect(target)) else { return false };
    if source == target || r <= l || b <= t || xx <= x || yy <= y { return false; }
    unsafe { let _ = DwmFlush(); }
    let rect = RECT { left: l, top: t, right: r, bottom: b };
    let Some(photo) = Photo::take(&rect) else { return false };
    let dest = RECT { left: x, top: y, right: xx, bottom: yy };
    OPENING.store(target, Ordering::Release);
    win::cloak(target, true);
    if worker().send(Request { hwnd: target, rect, icon: dest, photo: Some(photo), opening: false, morph_source: Some(source) }).is_err() {
        cancel_opening(target);
        return false;
    }
    true
}

/// Görüntüyü bir kez alır. Çizim ve ekran yenilemesi ayrı iş parçacığında yapılır.
pub fn play(hwnd: isize, anchor: (i32, i32), opening: bool) -> bool {
    let Some([left, top, right, bottom]) = win::window_rect(hwnd) else { return false };
    let rect = RECT { left, top, right, bottom };
    if right <= left || bottom <= top {
        return false;
    }
    let photo = if opening {
        if !can_open() {
            return false;
        }
        None
    } else {
        unsafe { let _ = DwmFlush(); }
        let Some(photo) = Photo::take(&rect) else { return false };
        Some(photo)
    };
    let icon = RECT { left: anchor.0 - 12, top: anchor.1 - 12, right: anchor.0 + 12, bottom: anchor.1 + 12 };
    if opening {
        OPENING.store(hwnd, Ordering::Release);
        win::cloak(hwnd, true);
    }
    if worker().send(Request { hwnd, rect, icon, photo, opening, morph_source: None }).is_ok() {
        true
    } else {
        if opening { cancel_opening(hwnd); }
        false
    }
}

fn worker() -> &'static Sender<Request> {
    static WORKER: OnceLock<Sender<Request>> = OnceLock::new();
    WORKER.get_or_init(|| {
        let (tx, rx) = channel::<Request>();
        std::thread::spawn(move || {
            let mut gpu = Gpu::new().ok();
            let mut cached: Option<Image> = None;
            for request in rx {
                if gpu.as_ref().is_none_or(|g| g.lost()) {
                    gpu = Gpu::new().ok();
                    cached = None;
                    IMAGE_READY.store(false, Ordering::Release);
                }
                if let Some(gpu) = &gpu {
                    let image = if let Some(photo) = request.photo {
                        let image = gpu.image(photo).ok();
                        // Dönüşüm fotoğrafı diğer panelindir. Yalnızca bu panelin
                        // kendi kapanış görüntüsü sonraki açılışta kullanılabilir.
                        if request.morph_source.is_none() {
                            cached = image.clone();
                            IMAGE_READY.store(cached.is_some(), Ordering::Release);
                        }
                        image
                    } else {
                        cached.clone()
                    };
                    if let Some(image) = image {
                        if let Some(source) = request.morph_source {
                            draw_morph(gpu, source, request.hwnd, request.rect, request.icon, &image);
                        } else {
                            draw(gpu, request.hwnd, request.rect, request.icon, request.opening, &image);
                        }
                    } else if request.opening || request.morph_source.is_some() {
                        cancel_opening(request.hwnd);
                    }
                } else if request.opening || request.morph_source.is_some() {
                    cancel_opening(request.hwnd);
                }
            }
        });
        tx
    })
}

fn draw_morph(gpu: &Gpu, source: isize, target: isize, from: RECT, to: RECT, image: &Image) {
    struct Restore(isize, isize);
    impl Drop for Restore {
        fn drop(&mut self) {
            if opening(self.0) {
                unsafe { let _ = ShowWindow(HWND(self.1 as *mut _), SW_HIDE); }
                cancel_opening(self.0);
                win::bring_to_front(self.0);
            }
        }
    }
    let _restore = Restore(target, source);
    let bounds = RECT { left: from.left.min(to.left) - 48, top: from.top.min(to.top) - 48, right: from.right.max(to.right) + 48, bottom: from.bottom.max(to.bottom) + 48 };
    let Ok(hwnd) = (unsafe { CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), w!("Gezgin Fare Dönüşüm"), WS_POPUP, bounds.left, bounds.top, bounds.right - bounds.left, bounds.bottom - bounds.top, None, None, None, None) }) else { return };
    let Ok(screen) = gpu.screen(hwnd, (bounds.right - bounds.left) as u32, (bounds.bottom - bounds.top) as u32, image) else {
        unsafe { let _ = DestroyWindow(hwnd); }
        return;
    };
    let start = Instant::now();
    let mut revealed = false;
    let mut handed_off = false;
    // Aramanın neon kenarı, kayan görüntünün üzerinde ayrı bir şerit gibi
    // görünmesin. Aramayı ancak iki panelin kenarları çakışınca göster.
    let into_search = unsafe { FindWindowW(None, SEARCH_TITLE) }.is_ok_and(|h| h.0 as isize == target);
    let reveal_at = if into_search { 0.68 } else { 0.45 };
    loop {
        if !opening(target) { break; }
        let t = (start.elapsed().as_secs_f32() / 0.42).min(1.0);
        let motion = if into_search { (t / reveal_at).min(1.0) } else { t };
        let k = motion * motion * motion * (10.0 + motion * (-15.0 + 6.0 * motion));
        let mix = |a: i32, b: i32| a as f32 + (b - a) as f32 * k;
        let (l, top, r, bottom) = (mix(from.left, to.left), mix(from.top, to.top), mix(from.right, to.right), mix(from.bottom, to.bottom));
        let mut vertices = Vec::with_capacity(66);
        let wave = if motion >= 1.0 { 0.0 } else { (motion * std::f32::consts::PI).sin() };
        for row in 0..=32 {
            let v = row as f32 / 32.0;
            let bend = (v * std::f32::consts::PI).sin() * wave * ((to.left - from.left) as f32 * 0.10).clamp(-40.0, 40.0);
            let tilt = wave * 16.0 * (1.0 - 2.0 * v);
            let y = top + (bottom - top) * v - bounds.top as f32 + wave * 10.0;
            vertices.push([l + bend - bounds.left as f32, y - tilt, 0.0, v]);
            vertices.push([r + bend - bounds.left as f32, y + tilt, 1.0, v]);
        }
        // Hedef içerik, şekil son boyutuna yaklaşırken yüzeyin altından görünür.
        let blend = ((t - reveal_at) / (1.0 - reveal_at)).clamp(0.0, 1.0);
        let blend = blend * blend * (3.0 - 2.0 * blend);
        let opacity = if into_search && !revealed { 1.0 } else { 1.0 - blend };
        if !screen.show(&vertices, opacity) { break; }
        if !handed_off {
            // İlk dolu kare sunulmadan yüzeyi gösterme.
            unsafe { let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE); let _ = DwmFlush(); }
            unsafe { let _ = ShowWindow(HWND(source as *mut _), SW_HIDE); }
            handed_off = true;
        }
        if !revealed && t >= reveal_at {
            unsafe {
                let _ = SetWindowPos(HWND(target as *mut _), Some(hwnd), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
            win::cloak(target, false);
            unsafe { let _ = DwmFlush(); }
            revealed = true;
        }
        if t >= 1.0 { break; }
    }
    drop(_restore);
    unsafe { let _ = DwmFlush(); }
    drop(screen);
    unsafe { let _ = DestroyWindow(hwnd); }
}

fn draw(gpu: &Gpu, source: isize, r: RECT, i: RECT, opening: bool, image: &Image) {
    struct Restore(isize);
    impl Drop for Restore {
        fn drop(&mut self) {
            if OPENING.compare_exchange(self.0, 0, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                win::cloak(self.0, false);
                unsafe { let _ = ShowWindow(HWND(self.0 as *mut _), SW_SHOWNOACTIVATE); }
                win::bring_to_front(self.0);
            }
        }
    }
    let _restore = opening.then_some(Restore(source));
    let bounds = RECT {
        left: r.left.min(i.left) - 2,
        top: r.top.min(i.top) - 2,
        right: r.right.max(i.right) + 2,
        bottom: r.bottom.max(i.bottom) + 2,
    };
    let width = bounds.right - bounds.left;
    let height = bounds.bottom - bounds.top;
    let Ok(hwnd) = (unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP,
            w!("STATIC"), w!("Gezgin Ara Animasyon"), WS_POPUP,
            bounds.left, bounds.top, width, height, None, None, None, None,
        )
    }) else { return };
    struct Surface(HWND);
    impl Drop for Surface {
        fn drop(&mut self) {
            unsafe { let _ = DestroyWindow(self.0); }
        }
    }
    let surface = Surface(hwnd);
    let Ok(screen) = gpu.screen(surface.0, width as u32, height as u32, image) else { return };
    if opening {
        if !unsafe { IsWindow(Some(HWND(source as *mut _))) }.as_bool() {
            cancel_opening(source);
            return;
        }
    }
    unsafe { let _ = ShowWindow(surface.0, SW_SHOWNOACTIVATE); }
    let start = Instant::now();
    let duration = if opening { 0.36 } else { 0.42 };
    loop {
        if opening && !self::opening(source) {
            break;
        }
        let progress = (start.elapsed().as_secs_f32() / duration).min(1.0);
        let collapse = if opening { 1.0 - progress } else { progress };
        let mut vertices = super::flow::search_vertices(&r, &i, collapse);
        for vertex in &mut vertices {
            vertex[0] -= bounds.left as f32;
            vertex[1] -= bounds.top as f32;
        }
        let opacity = (1.0 - (collapse - 0.88) / 0.12).clamp(0.0, 1.0);
        if !screen.show(&vertices, opacity) || progress >= 1.0 {
            break;
        }
    }
    drop(_restore);
    drop(screen);
    drop(surface);
}
