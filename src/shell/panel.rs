//! Başlat ve bildirim panellerinin ortak kısmı: pencere, açılış hareketi, kaydırma, tıklanan yerler ve simgeler.

use std::collections::HashMap;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, ShowWindow, SW_HIDE};

use super::gfx::{ease, rgb, Align, Canvas, Color, Image, Rect, View};
use super::{sys, Style};
use crate::platform::win;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Hit {
    /// Başlat: sabitlenen / uygulama listesindeki sıra
    Pin(usize),
    App(usize),
    Files,
    Folder(usize),
    Settings,
    Power,
    /// Bildirim kimliği
    Note(u32),
    Dismiss(u32),
    Clear,
    Radio(usize),
    Snip,
    Net,
    Mute,
    Volume,
    MediaPrev,
    MediaToggle,
    MediaNext,
    MediaLock,
    /// Kutudaki bildirim simgesi
    Tray(usize),
    Toast,
    /// Takvimde ay değiştir (0 = bu ay)
    Month(i32),
}

pub struct Panel {
    pub hwnd: HWND,
    pub canvas: Canvas,
    pub items: Vec<(Rect, Hit)>,
    pub mouse: Option<(f32, f32)>,
    /// Kaydırma: hedef, çizilen, en fazla
    scroll: f32,
    pub at: f32,
    pub max: f32,
    /// Açılış hareketi (0–1)
    open: f32,
    entrance: (f32, f32),
    /// Üzerine gelinen yerlerin büyümesi (0–1); durağan olanlar tutulmaz.
    zoom: HashMap<Hit, f32>,
    pub visible: bool,
    /// Son gizlenme: aynı tıklamanın paneli yeniden açmasını önler.
    pub hidden: Option<Instant>,
    /// Windows tuşuyla açıldığı an: hemen ardından odağı kaybederse kapanmaz.
    pub keep: Option<Instant>,
    pub flow_anchor: Option<(i32, i32)>,
    pub switching: Option<Instant>,
}

impl Panel {
    pub fn new(hwnd: HWND, canvas: Canvas) -> Self {
        Self { hwnd, canvas, items: Vec::new(), mouse: None, scroll: 0.0, at: 0.0, max: 0.0, open: 0.0, entrance: (0.0, 0.0), zoom: HashMap::new(), visible: false, hidden: None, keep: None, flow_anchor: None, switching: None }
    }

    pub fn hit(&self, p: (f32, f32)) -> Option<Hit> {
        let p = self.view().invert(p);
        self.items.iter().rev().find(|(r, _)| r.has(p)).map(|(_, h)| *h)
    }

    pub fn hot(&self) -> Option<Hit> {
        self.mouse.and_then(|p| self.hit(p))
    }

    pub fn rect_of(&self, h: Hit) -> Option<Rect> {
        let v = self.view();
        self.items.iter().find(|(_, x)| *x == h).map(|(r, _)| v.apply(*r))
    }

    pub fn to_top(&mut self) {
        (self.scroll, self.at) = (0.0, 0.0);
    }

    pub fn wheel(&mut self, notches: f32) {
        self.scroll = (self.scroll - notches * 110.0).clamp(0.0, self.max);
    }

    /// İçerik koordinatındaki satır görünür kalsın.
    pub fn reveal(&mut self, y: f32, h: f32, view: f32) {
        self.scroll = self.scroll.clamp((y + h - view).max(0.0), y.max(0.0)).min(self.max);
    }

    pub fn begin(&mut self) {
        (self.open, self.visible, self.mouse) = (0.0, true, None);
        self.zoom.clear();
    }

    /// Direct3D açılışında panelin tam boyutlu görüntüsünü hazırlar.
    pub fn finish_entrance(&mut self) {
        self.open = 1.0;
    }

    pub fn enter_from(&mut self, dock: RECT, popup: RECT, vertical: bool) {
        let distance = 22.0;
        self.entrance = if vertical {
            (if popup.left >= dock.right { -distance } else { distance }, 0.0)
        } else {
            (0.0, if popup.top >= dock.bottom { -distance } else { distance })
        };
    }

    fn view(&self) -> View {
        growth(self.open, self.entrance, self.canvas.size())
    }

    /// Üzerine gelinen yerin büyümesi (0–1).
    pub fn zoom(&self) -> HashMap<Hit, f32> {
        self.zoom.clone()
    }

    pub fn hide(&mut self) {
        if std::mem::take(&mut self.visible) {
            if let Some(anchor) = self.flow_anchor {
                if !super::search_flow::opening(self.hwnd.0 as isize) && win::animations_on() {
                    super::search_flow::play(self.hwnd.0 as isize, anchor, false);
                }
            }
            super::search_flow::cancel_opening(self.hwnd.0 as isize);
            self.hidden = Some(Instant::now());
            let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
        }
    }

    /// Açık, ya da Windows tuşuna basılınca odağı kaybedip az önce kapandı.
    pub fn just_open(&self) -> bool {
        self.visible || self.hidden.is_some_and(|t| t.elapsed().as_millis() < 500)
    }

    /// Animasyonları ilerletir; sürüyorsa true.
    pub fn step(&mut self, dt: f32) -> bool {
        self.scroll = self.scroll.clamp(0.0, self.max.max(0.0));
        let hot = self.hot();
        if let Some(h) = hot {
            self.zoom.entry(h).or_default();
        }
        let mut busy = false;
        self.zoom.retain(|h, z| {
            busy |= ease(z, f32::from(u8::from(hot == Some(*h))), dt);
            *z > 0.0
        });
        busy | ease(&mut self.open, 1.0, dt) | ease(&mut self.at, self.scroll, dt)
    }

    /// Paneli çubuğa bakan kenarından büyüterek açar.
    pub fn frame(&mut self, st: &Style, draw: impl FnOnce(&Canvas)) {
        let view = self.view();
        self.canvas.frame(Color::default(), |c| {
            let (w, h) = c.size();
            c.viewed(view, || {
                if st.glass.enabled {
                    c.glass(Rect::new(0.0, 0.0, w, h), st, st.glass.panel);
                } else {
                    c.rect(Rect::new(0.0, 0.0, w, h), 14.0, rgb(st.text, 0.12));
                    c.rect(Rect::new(1.0, 1.0, w - 2.0, h - 2.0), 13.0, rgb(st.bg, 1.0));
                }
                draw(c);
            });
        });
    }

    /// Kaydırma çubuğu (yalnızca gösterge).
    pub fn bar(c: &Canvas, st: &Style, view: Rect, at: f32, max: f32) {
        if max > 0.0 {
            let len = (view.h * view.h / (view.h + max)).max(28.0);
            c.rect(Rect::new(view.x + view.w - 4.0, view.y + (view.h - len) * at / max, 3.0, len), 1.5, rgb(st.text, 0.25));
        }
    }
}

/// Açılışın `open` (0–1) anındaki görünüm: `from` yönündeki kenar yerinde durur, yüzey oradan büyür. Çubuğa dik yönde
/// daha çok kısalması hafif bir yamulma verir.
pub fn growth(open: f32, from: (f32, f32), (w, h): (f32, f32)) -> View {
    let left = 1.0 - open;
    let side = |d: f32, size: f32| if d < 0.0 { 0.0 } else if d > 0.0 { size } else { size / 2.0 };
    let shrink = |d: f32| 1.0 - left * if d == 0.0 { 0.06 } else { 0.16 };
    View::around((side(from.0, w), side(from.1, h)), (shrink(from.0), shrink(from.1)), (from.0 * left, from.1 * left))
}

/// Ses satırının tıklanan yerleri; `w` satırın bittiği yer.
pub fn volume_items(w: f32, y: f32) -> [(Rect, Hit); 2] {
    [(Rect::new(16.0, y, 32.0, 32.0), Hit::Mute), (Rect::new(58.0, y, w - 58.0 - 66.0, 32.0), Hit::Volume)]
}

pub fn draw_volume(c: &Canvas, st: &Style, w: f32, y: f32, (v, mute): (f32, bool)) {
    let on = if mute { rgb(st.text, 0.6) } else { rgb(st.accent, 1.0) };
    let fg = rgb(st.text, 1.0);
    c.glyph(if mute { '\u{E74F}' } else { '\u{E995}' }, Rect::new(16.0, y, 32.0, 32.0), 16.0, fg);
    let t = Rect::new(58.0, y + 14.0, w - 58.0 - 66.0, 4.0);
    c.rect(t, 2.0, rgb(st.text, 0.18));
    c.rect(Rect { w: t.w * v, ..t }, 2.0, on);
    c.rect(Rect::new(t.x + t.w * v - 8.0, t.y - 6.0, 16.0, 16.0), 8.0, on);
    c.text(&format!("%{}", (v * 100.0).round()), Rect::new(w - 62.0, y, 46.0, 32.0), 12.5, false, Align::Right, fg);
}

/// Kaydırıcıda `x`e basıldı ya da sürüklendi.
pub fn slide(p: &Panel, x: f32) -> Option<(f32, bool)> {
    let r = p.rect_of(Hit::Volume)?;
    let v = ((x - r.x) / r.w).clamp(0.0, 1.0);
    sys::set_volume(v);
    Some((v, false))
}

type Pixels = (usize, usize, Vec<u8>);

/// Uygulama simgeleri: ilk istendiğinde arka planda yüklenir, gelince `notify` penceresine `msg` gider.
pub struct Icons {
    map: HashMap<String, Option<Image>>,
    tx: Sender<String>,
    done: Arc<Mutex<Vec<(String, Pixels)>>>,
}

impl Icons {
    pub fn start(notify: HWND, msg: u32, px: i32) -> Self {
        let (tx, rx) = channel::<String>();
        let done = Arc::new(Mutex::new(Vec::new()));
        let (out, h) = (done.clone(), notify.0 as isize);
        std::thread::spawn(move || {
            win::com_init_sta();
            for t in rx {
                if let Some(i) = super::apps::app_icon(&t, px) {
                    out.lock().unwrap().push((t, i));
                    let _ = unsafe { PostMessageW(Some(HWND(h as *mut _)), msg, WPARAM(0), LPARAM(0)) };
                }
            }
        });
        Self { map: HashMap::new(), tx, done }
    }

    pub fn want(&mut self, target: &str) {
        if !target.is_empty() && !self.map.contains_key(target) {
            self.map.insert(target.to_string(), None);
            let _ = self.tx.send(target.to_string());
        }
    }

    pub fn get(&self, target: &str) -> Option<&Image> {
        self.map.get(target)?.as_ref()
    }

    pub fn collect(&mut self) {
        for (t, px) in self.done.lock().unwrap().drain(..) {
            self.map.insert(t, Some(Image::from_rgba(px)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{growth, Rect};

    #[test]
    fn a_panel_grows_from_the_edge_facing_the_bar() {
        let all = Rect::new(0.0, 0.0, 200.0, 100.0);
        let up = growth(0.5, (0.0, 22.0), (200.0, 100.0)).apply(all);
        assert!((up.y + up.h - 111.0).abs() < 1e-3 && up.w < 200.0 && up.h / 100.0 < up.w / 200.0, "{up:?}");
        let right = growth(0.5, (-22.0, 0.0), (200.0, 100.0)).apply(all);
        assert!((right.x + 11.0).abs() < 1e-3, "{right:?}");
        assert_eq!(growth(1.0, (0.0, 22.0), (200.0, 100.0)).apply(all), all);
    }
}
