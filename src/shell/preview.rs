//! Uygulama düğmesinin üzerinde canlı pencere önizlemeleri (DWM küçük resimleri). Penceresi olmayan
//! uygulamada yalnızca adını gösterir.

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::apps::App;
use super::gfx::{ease, rgb, Align, Canvas, Color, Rect, View};
use super::panel::growth;
use super::{Act, Style};

const W: f32 = 212.0;
const H: f32 = 120.0;
const TITLE: f32 = 30.0;
const PAD: f32 = 8.0;

/// Geri yüklenen pencere için DWM'de canlı küçük resmi kısa süre etkin tutar.
/// Odak işçisinden çağrılır. Kaynak pencerenin boyutuna ve odağına dokunmaz.
pub(super) fn refresh_source(host: HWND, source: HWND) {
    let Ok(thumb) = (unsafe { DwmRegisterThumbnail(host, source) }) else {
        return;
    };
    let props = DWM_THUMBNAIL_PROPERTIES {
        dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
        rcDestination: RECT { left: 8, top: 8, right: 10, bottom: 10 },
        opacity: 1,
        fVisible: true.into(),
        ..Default::default()
    };
    if unsafe { DwmUpdateThumbnailProperties(thumb, &props) }.is_ok() {
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    let _ = unsafe { DwmUnregisterThumbnail(thumb) };
}

struct Card {
    hwnd: HWND,
    title: String,
    /// DWM küçük resim tanıtıcısı
    thumb: Option<isize>,
    glow: f32,
}

pub struct Preview {
    pub hwnd: HWND,
    canvas: Canvas,
    pub app: Option<usize>,
    cards: Vec<Card>,
    label: String,
    /// (kart, kapatma düğmesi mi)
    pub hot: Option<(usize, bool)>,
    /// Açılış (0–1) ve çubuğa bakan yön
    open: f32,
    from: (f32, f32),
}

fn card(i: usize) -> Rect {
    Rect::new(PAD + i as f32 * (W + PAD), PAD, W, TITLE + H)
}

fn close(i: usize) -> Rect {
    let r = card(i);
    Rect::new(r.x + r.w - 28.0, r.y + 3.0, 24.0, 24.0)
}

impl Preview {
    pub fn new(hwnd: HWND, canvas: Canvas) -> Self {
        Self { hwnd, canvas, app: None, cards: Vec::new(), label: String::new(), hot: None, open: 1.0, from: (0.0, 0.0) }
    }

    /// `center`: düğmenin çubuk boyunca ortası (ekran pikseli).
    pub fn show(&mut self, i: usize, a: &App, center: f32, bar: RECT, screen: RECT, scale: f32, placement: super::floating::Placement) {
        // Komşu düğmeye geçerken yeniden büyümez.
        if self.app.is_none() {
            self.open = 0.0;
        }
        self.clear();
        self.app = Some(i);
        self.label = a.name();
        // Ekrana sığdığı kadar
        let space = match placement {
            super::floating::Placement::Left => screen.right - bar.right,
            super::floating::Placement::Right => bar.left - screen.left,
            _ => screen.right - screen.left,
        };
        let fit = ((space as f32 / scale - 2.0 * PAD) / (W + PAD)).max(1.0) as usize;
        for w in a.wins.iter().take(fit) {
            let thumb = unsafe { DwmRegisterThumbnail(self.hwnd, w.hwnd) }.ok();
            self.cards.push(Card { hwnd: w.hwnd, title: w.title.clone(), thumb, glow: 0.0 });
        }
        let (w, h) = match self.cards.len() {
            0 => (self.label.chars().count() as f32 * 7.5 + 28.0, 32.0),
            n => (PAD + n as f32 * (W + PAD), TITLE + H + 2.0 * PAD),
        };
        let (pw, ph) = ((w * scale) as i32, (h * scale) as i32);
        let gap = (8.0 * scale) as i32;
        let r = if placement.vertical() {
            super::floating::side_popup(bar, screen, (center - ph as f32 / 2.0) as i32, pw, ph, gap, placement)
        } else {
            super::floating::popup(bar, screen, (center - pw as f32 / 2.0) as i32, pw, ph, gap)
        };
        self.from = if placement.vertical() {
            (if r.left >= bar.right { -14.0 } else { 14.0 }, 0.0)
        } else {
            (0.0, if r.top >= bar.bottom { -14.0 } else { 14.0 })
        };
        self.place_all((w, h), scale);
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    /// Canlı resimler Windows'undur, çizimle birlikte büyümeleri için yerleri ayrıca bildirilir.
    fn place_all(&self, size: (f32, f32), scale: f32) {
        let view = growth(self.open, self.from, size);
        for (i, t) in self.cards.iter().enumerate().filter_map(|(i, c)| Some((i, c.thumb?))) {
            place(t, card(i), scale, view, self.open);
        }
    }

    fn clear(&mut self) {
        for c in self.cards.drain(..) {
            if let Some(t) = c.thumb {
                let _ = unsafe { DwmUnregisterThumbnail(t) };
            }
        }
        self.hot = None;
        self.app = None;
    }

    pub fn hide(&mut self) {
        if self.app.is_some() {
            self.clear();
            let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
        }
    }

    pub fn hover(&mut self, p: Option<(f32, f32)>) -> bool {
        let new = p.and_then(|p| (0..self.cards.len()).find(|i| card(*i).has(p)).map(|i| (i, close(i).has(p))));
        std::mem::replace(&mut self.hot, new) != new
    }

    pub fn click(&self) -> Option<Act> {
        let (i, x) = self.hot?;
        let h = self.cards.get(i)?.hwnd;
        Some(if x { Act::Close(h) } else { Act::Activate(h) })
    }

    pub fn paint(&mut self, st: &Style, dt: f32) -> bool {
        let mut busy = false;
        for (i, c) in self.cards.iter_mut().enumerate() {
            busy |= ease(&mut c.glow, self.hot.is_some_and(|h| h.0 == i) as u8 as f32, dt);
        }
        let size = self.canvas.size();
        if self.open < 1.0 {
            busy |= ease(&mut self.open, 1.0, dt);
            self.place_all(size, super::scale(self.hwnd));
        }
        let view = growth(self.open, self.from, size);
        let (cards, label, hot) = (&self.cards, &self.label, self.hot);
        self.canvas.frame(Color::default(), |c| c.viewed(view, || {
            let (w, h) = size;
            let r = Rect::new(0.0, 0.0, w, h);
            if st.glass.enabled { c.glass(r, st, st.glass.panel); } else { c.rect(r, 10.0, rgb(st.bg, 1.0)); }
            if cards.is_empty() {
                c.text(label, Rect::new(0.0, 0.0, w, h), 12.5, false, Align::Center, rgb(st.text, 1.0));
            }
            for (i, k) in cards.iter().enumerate() {
                let r = card(i);
                c.rect(r, 8.0, rgb(st.text, 0.05 + 0.10 * k.glow));
                let shown = hot.is_some_and(|h| h.0 == i);
                c.text(&k.title, Rect::new(r.x + 8.0, r.y, r.w - if shown { 40.0 } else { 16.0 }, TITLE), 12.0, false, Align::Left, rgb(st.text, 1.0));
                if shown {
                    let on = hot == Some((i, true));
                    if on {
                        c.rect(close(i), 6.0, rgb([196, 43, 28], 1.0));
                    }
                    c.glyph('\u{E711}', close(i), 10.0, rgb(if on { [255; 3] } else { st.text }, 1.0));
                }
            }
        }));
        busy
    }
}

/// Küçük resmi kartın içine, oranını koruyarak yerleştirir.
fn place(t: isize, r: Rect, scale: f32, view: View, opacity: f32) {
    unsafe {
        let s = DwmQueryThumbnailSourceSize(t).unwrap_or_default();
        let (bw, bh) = (r.w - 12.0, r.h - TITLE - 6.0);
        let k = (bw / s.cx.max(1) as f32).min(bh / s.cy.max(1) as f32);
        let d = Rect::new(r.x + 6.0, r.y + TITLE, bw, bh).center(s.cx as f32 * k, s.cy as f32 * k);
        let d = view.apply(d);
        let px = |v: f32| (v * scale).round() as i32;
        let p = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
            rcDestination: RECT { left: px(d.x), top: px(d.y), right: px(d.x + d.w), bottom: px(d.y + d.h) },
            opacity: (opacity.clamp(0.0, 1.0) * 255.0) as u8,
            fVisible: true.into(),
            ..Default::default()
        };
        let _ = DwmUpdateThumbnailProperties(t, &p);
    }
}
