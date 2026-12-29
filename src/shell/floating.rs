//! Serbest görev çubuğunun hareketi, boyutu ve ekran sınırları.

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromRect, ScreenToClient, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetForegroundWindow, GetWindowRect};

use super::{bar, monitor, scale, sys};

pub(super) const GRIP: f32 = 10.0;
pub(super) const CORNER: f32 = 13.0;
const MIN_WIDTH: f32 = 360.0;
const MIN_HEIGHT: f32 = bar::HEIGHT + GRIP;
const KEYS: [&str; 4] = ["FloatingBarLeft", "FloatingBarTop", "FloatingBarRight", "FloatingBarBottom"];
const LOCK: &str = "BarLayoutLocked";
const PLACEMENT: &str = "BarPlacement";
const EDGE_KEYS: [&str; 4] = ["EdgeBarLeft", "EdgeBarTop", "EdgeBarRight", "EdgeBarBottom"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Placement {
    Left,
    Right,
    Top,
    Bottom,
    Free,
}

impl Placement {
    pub(super) const ALL: [Self; 5] = [Self::Left, Self::Right, Self::Top, Self::Bottom, Self::Free];
    pub(super) const LABELS: [&str; 5] = ["Sol kenara sabitle", "Sağ kenara sabitle", "Üst kenara sabitle", "Alt kenara sabitle", "Serbest yerleşim"];

    pub(super) fn read() -> Self {
        Self::ALL.get(sys::reg_get(PLACEMENT).unwrap_or(0) as usize).copied().unwrap_or(Self::Left)
    }

    pub(super) fn vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    pub(super) fn is_edge(self) -> bool {
        self != Self::Free
    }

    pub(super) fn appbar_edge(self) -> u32 {
        use windows::Win32::UI::Shell::{ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP};
        match self {
            Self::Left => ABE_LEFT,
            Self::Right => ABE_RIGHT,
            Self::Top => ABE_TOP,
            Self::Bottom | Self::Free => ABE_BOTTOM,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Handle {
    Move,
    Corner { left: bool, top: bool },
}

pub(super) struct Drag {
    pub handle: Handle,
    pub previous: HWND,
    start: POINT,
    bounds: RECT,
}

pub(super) fn locked() -> bool {
    sys::reg_get(LOCK).unwrap_or(1) != 0
}

pub(super) fn save_lock(locked: bool) {
    sys::reg_set(LOCK, Some(u32::from(locked)));
}

pub(super) fn bounds(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r) }.ok()?;
    Some(r)
}

pub(super) fn save(placement: Placement, r: RECT) {
    let keys = if placement.is_edge() { EDGE_KEYS } else { KEYS };
    for (key, value) in keys.into_iter().zip([r.left, r.top, r.right, r.bottom]) {
        sys::reg_set(key, Some(value as u32));
    }
    if let Some(index) = Placement::ALL.iter().position(|p| *p == placement) {
        sys::reg_set(PLACEMENT, Some(index as u32));
    }
}

pub(super) fn screen_for(r: &RECT, fallback: HWND) -> RECT {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let ok = unsafe { GetMonitorInfoW(MonitorFromRect(r, MONITOR_DEFAULTTONEAREST), &mut info) };
    if ok.as_bool() { info.rcMonitor } else { monitor(fallback) }
}

pub(super) fn restore(h: HWND, placement: Placement) -> RECT {
    let read = || {
        let keys = if placement.is_edge() { EDGE_KEYS } else { KEYS };
        let [left, top, right, bottom] = keys.map(sys::reg_get);
        Some(RECT { left: left? as i32, top: top? as i32, right: right? as i32, bottom: bottom? as i32 })
    };
    if let Some(r) = read().filter(|r| r.right > r.left && r.bottom > r.top) {
        return place(placement, Some(r), screen_for(&r, h), scale(h));
    }
    let screen = monitor(h);
    if placement.is_edge() {
        return place(placement, None, screen, scale(h));
    }
    let gap = (bar::GAP * scale(h)).round() as i32;
    let r = RECT {
        left: screen.left + gap,
        top: screen.bottom - gap - ((bar::HEIGHT + GRIP) * scale(h)).round() as i32,
        right: screen.right - gap,
        bottom: screen.bottom - gap,
    };
    place(placement, Some(r), screen, scale(h))
}

pub(super) fn place(placement: Placement, existing: Option<RECT>, screen: RECT, scale: f32) -> RECT {
    let (sw, sh) = ((screen.right - screen.left).max(1), (screen.bottom - screen.top).max(1));
    let gap = ((bar::GAP * scale) as i32).min((sw.min(sh) - 1) / 2);
    let area = RECT { left: screen.left + gap, top: screen.top + gap, right: screen.right - gap, bottom: screen.bottom - gap };
    let default_size = if placement.vertical() { ((64.0 * scale) as i32, sh * 2 / 3) } else { (sw * 2 / 3, (MIN_HEIGHT * scale) as i32) };
    let (w, h) = existing.map_or(default_size, |r| (r.right.saturating_sub(r.left), r.bottom.saturating_sub(r.top)));
    let (x, y) = existing.map_or((area.left + (sw - w) / 2 - gap, area.top + (sh - h) / 2 - gap), |r| (r.left, r.top));
    let r = RECT { left: x, top: y, right: x.saturating_add(w), bottom: y.saturating_add(h) };
    if !placement.is_edge() {
        return fit(r, screen, scale);
    }
    let (aw, ah) = ((area.right - area.left).max(1), (area.bottom - area.top).max(1));
    let (min_w, min_h) = if placement.vertical() { (MIN_HEIGHT, MIN_WIDTH) } else { (MIN_WIDTH, MIN_HEIGHT) };
    let w = w.clamp(((min_w * scale) as i32).min(aw), aw);
    let h = h.clamp(((min_h * scale) as i32).min(ah), ah);
    let left = match placement {
        Placement::Left => area.left,
        Placement::Right => area.right - w,
        _ => x.clamp(area.left, area.right - w),
    };
    let top = match placement {
        Placement::Top => area.top,
        Placement::Bottom => area.bottom - h,
        _ => y.clamp(area.top, area.bottom - h),
    };
    RECT { left, top, right: left + w, bottom: top + h }
}

pub(super) fn snap(p: POINT, screen: RECT, scale: f32) -> Placement {
    let distances = [
        (p.x - screen.left).abs(),
        (screen.right - 1 - p.x).abs(),
        (p.y - screen.top).abs(),
        (screen.bottom - 1 - p.y).abs(),
    ];
    let (index, distance) = distances.into_iter().enumerate().min_by_key(|&(_, d)| d).unwrap_or((4, i32::MAX));
    if distance <= (24.0 * scale) as i32 { Placement::ALL[index] } else { Placement::Free }
}

pub(super) fn contains(r: RECT, p: POINT) -> bool {
    (r.left..r.right).contains(&p.x) && (r.top..r.bottom).contains(&p.y)
}

pub(super) fn overlap(a: RECT, b: RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

pub(super) fn edge_trigger(p: POINT, placement: Placement, bar: RECT, screen: RECT, scale: f32) -> bool {
    let in_x = (bar.left..bar.right).contains(&p.x);
    let in_y = (bar.top..bar.bottom).contains(&p.y);
    let width = ((4.0 * scale).round() as i32).max(1);
    contains(screen, p) && match placement {
        Placement::Left => in_y && p.x < screen.left + width,
        Placement::Right => in_y && p.x >= screen.right - width,
        Placement::Top => in_x && p.y < screen.top + width,
        Placement::Bottom => in_x && p.y >= screen.bottom - width,
        Placement::Free => false,
    }
}

/// Çubuk açıldıktan sonra fare kenarla arasındaki boşluktayken açık kalır.
pub(super) fn edge_corridor(p: POINT, placement: Placement, bar: RECT, screen: RECT) -> bool {
    let corridor = match placement {
        Placement::Left => RECT { left: screen.left, right: bar.left, ..bar },
        Placement::Right => RECT { left: bar.right, right: screen.right, ..bar },
        Placement::Top => RECT { top: screen.top, bottom: bar.top, ..bar },
        Placement::Bottom => RECT { top: bar.bottom, bottom: screen.bottom, ..bar },
        Placement::Free => return false,
    };
    contains(corridor, p)
}

/// Ekrandan çıkarılmış bir monitördeki kayıt dahil, çubuk erişilebilir kalır.
pub(super) fn fit(r: RECT, screen: RECT, scale: f32) -> RECT {
    let max_w = (screen.right - screen.left).max(1);
    let max_h = (screen.bottom - screen.top).max(1);
    let w = r.right.saturating_sub(r.left).clamp(((MIN_WIDTH * scale) as i32).min(max_w), max_w);
    let h = r.bottom.saturating_sub(r.top).clamp(((MIN_HEIGHT * scale) as i32).min(max_h), max_h);
    let left = r.left.clamp(screen.left, (screen.right - w).max(screen.left));
    let top = r.top.clamp(screen.top, (screen.bottom - h).max(screen.top));
    RECT { left, top, right: left + w, bottom: top + h }
}

pub(super) fn handle(p: (f32, f32), size: (f32, f32), locked: bool) -> Option<Handle> {
    let (x, y) = p;
    let (w, h) = size;
    if locked || x < 0.0 || x >= w || y < 0.0 || y >= h {
        return None;
    }
    let left = x < CORNER;
    let top = y < CORNER;
    if (left || x >= w - CORNER) && (top || y >= h - CORNER) {
        return Some(Handle::Corner { left, top });
    }
    (y < GRIP).then_some(Handle::Move)
}

pub(super) fn cursor_client(h: HWND) -> Option<(f32, f32)> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) }.ok()?;
    if !unsafe { ScreenToClient(h, &mut p) }.as_bool() {
        return None;
    }
    let k = scale(h);
    Some((p.x as f32 / k, p.y as f32 / k))
}

impl Drag {
    pub(super) fn start(h: HWND, handle: Handle) -> Option<Self> {
        let mut start = POINT::default();
        unsafe { GetCursorPos(&mut start) }.ok()?;
        Some(Self { handle, previous: unsafe { GetForegroundWindow() }, start, bounds: bounds(h)? })
    }

    pub(super) fn next(&self, h: HWND, vertical: bool) -> Option<RECT> {
        let mut p = POINT::default();
        unsafe { GetCursorPos(&mut p) }.ok()?;
        let r = self.bounds;
        let (dx, dy) = (p.x - self.start.x, p.y - self.start.y);
        let k = scale(h);
        Some(match self.handle {
            Handle::Move => RECT { left: r.left + dx, top: r.top + dy, right: r.right + dx, bottom: r.bottom + dy },
            Handle::Corner { left, top } => {
                let screen = screen_for(&r, h);
                let dx = if left { dx.max(screen.left - r.left) } else { dx.min(screen.right - r.right) };
                let dy = if top { dy.max(screen.top - r.top) } else { dy.min(screen.bottom - r.bottom) };
                resize(r, (dx, dy), left, top, k, vertical)
            }
        })
    }
}

fn resize(mut r: RECT, (dx, dy): (i32, i32), left: bool, top: bool, scale: f32, vertical: bool) -> RECT {
    let (min_w, min_h) = if vertical { (MIN_HEIGHT, MIN_WIDTH) } else { (MIN_WIDTH, MIN_HEIGHT) };
    let (w, h) = ((min_w * scale) as i32, (min_h * scale) as i32);
    if left {
        r.left = (r.left + dx).min(r.right - w);
    } else {
        r.right = (r.right + dx).max(r.left + w);
    }
    if top {
        r.top = (r.top + dy).min(r.bottom - h);
    } else {
        r.bottom = (r.bottom + dy).max(r.top + h);
    }
    r
}

pub(super) fn side_popup(bar: RECT, screen: RECT, y: i32, w: i32, h: i32, gap: i32, placement: Placement) -> RECT {
    let right = placement == Placement::Left;
    let room = if right { screen.right - bar.right - gap } else { bar.left - screen.left - gap };
    let w = w.clamp(1, room.max(1));
    let h = h.clamp(1, (screen.bottom - screen.top).max(1));
    let x = if right { bar.right + gap } else { bar.left - gap - w };
    let left = x.clamp(screen.left, (screen.right - w).max(screen.left));
    let top = y.clamp(screen.top, (screen.bottom - h).max(screen.top));
    RECT { left, top, right: left + w, bottom: top + h }
}

/// Çubuğun üstüne sığıyorsa üstü, aksi halde daha çok yer olan tarafı seçer.
pub(super) fn popup(bar: RECT, screen: RECT, x: i32, w: i32, h: i32, gap: i32) -> RECT {
    let w = w.clamp(1, (screen.right - screen.left).max(1));
    let above = (bar.top - screen.top - gap).max(0);
    let below = (screen.bottom - bar.bottom - gap).max(0);
    let up = h <= above || above >= below;
    let available = if up { above } else { below };
    let h = h.clamp(1, available.max(1));
    let left = x.clamp(screen.left, (screen.right - w).max(screen.left));
    let y = if up { bar.top - gap - h } else { bar.bottom + gap };
    let top = y.clamp(screen.top, (screen.bottom - h).max(screen.top));
    RECT { left, top, right: left + w, bottom: top + h }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_lock_disables_moving_and_resizing() {
        let size = (700.0, 60.0);
        assert_eq!(handle((2.0, 2.0), size, false), Some(Handle::Corner { left: true, top: true }));
        assert_eq!(handle((2.0, 2.0), size, true), None);
        assert_eq!(handle((697.0, 58.0), size, true), None);
    }

    #[test]
    fn top_left_resize_cannot_move_the_opposite_corner() {
        let r = RECT { left: -700, top: 30, right: -100, bottom: 110 };
        assert_eq!(resize(r, (400, 70), true, true, 1.0, false), RECT { left: -460, top: 52, right: -100, bottom: 110 });
    }

    #[test]
    fn popup_below_top_bar_stays_on_the_negative_monitor() {
        let screen = RECT { left: -1920, top: -200, right: 0, bottom: 880 };
        let bar = RECT { left: -1910, top: -190, right: -1400, bottom: -130 };
        let r = popup(bar, screen, -2000, 600, 700, 10);
        assert_eq!(r, RECT { left: -1920, top: -120, right: -1320, bottom: 580 });
    }

    #[test]
    fn left_bar_and_trigger_stay_on_the_selected_screen_segment() {
        let screen = RECT { left: -1920, top: -200, right: 0, bottom: 880 };
        let bar = place(Placement::Left, None, screen, 1.0);
        assert_eq!(bar, RECT { left: -1914, top: -20, right: -1850, bottom: 700 });
        assert!(edge_trigger(POINT { x: -1917, y: 100 }, Placement::Left, bar, screen, 1.0));
        assert!(!edge_trigger(POINT { x: -1920, y: 750 }, Placement::Left, bar, screen, 1.0));
        assert!(!edge_trigger(POINT { x: -1916, y: 100 }, Placement::Left, bar, screen, 1.0));
        assert!(edge_corridor(POINT { x: -1916, y: 100 }, Placement::Left, bar, screen));
        assert!(!edge_corridor(POINT { x: -1916, y: 750 }, Placement::Left, bar, screen));
        assert_eq!(snap(POINT { x: -1, y: 300 }, screen, 1.0), Placement::Right);
        assert_eq!(snap(POINT { x: -800, y: 300 }, screen, 1.0), Placement::Free);
        assert_eq!(side_popup(bar, screen, -250, 300, 80, 10, Placement::Left), RECT {
            left: -1840, top: -200, right: -1540, bottom: -120,
        });
    }
}
