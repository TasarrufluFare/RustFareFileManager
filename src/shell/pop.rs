//! Çubuğun üstünde açılan küçük kutular: gizli bildirim simgeleri, ses, (Explorer yokken) bildirim.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::gfx::{rgb, Align, Image, Rect};
use super::panel::{draw_volume, volume_items, Hit, Panel};
use super::tray::{self, Button, Icon};
use super::{sys, Act, Style};

const CELL: f32 = 34.0;
const PAD: f32 = 8.0;
/// Programlar simgelerini 16 birimlik verir; büyütülürse bulanıklaşır.
const ICON: f32 = 16.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Tray,
    Volume,
    Media,
    Toast,
}

pub struct Pop {
    pub panel: Panel,
    pub kind: Kind,
    pub volume: Option<(f32, bool)>,
    pub drag: bool,
    /// (başlık, metin)
    pub toast: (String, String),
    icons: Vec<Icon>,
    images: HashMap<(isize, u32, [u8; 16]), (u32, Image)>,
    last: Option<(usize, Instant)>,
    pub tray_context: Option<Instant>,
    media_art: Option<(u32, Image)>,
}

impl Pop {
    pub fn new(panel: Panel) -> Self {
        Self { panel, kind: Kind::Tray, volume: None, drag: false, toast: Default::default(), icons: Vec::new(), images: HashMap::new(), last: None, tray_context: None, media_art: None }
    }

    /// Açılmaya hazırlar; kutunun boyutunu döndürür.
    pub fn open(&mut self, kind: Kind) -> (f32, f32) {
        (self.kind, self.drag, self.volume, self.last) = (kind, false, (kind == Kind::Volume).then(sys::volume).flatten(), None);
        if kind != Kind::Media {
            self.media_art = None;
        }
        self.tray_context = None;
        self.panel.items.clear();
        self.panel.begin();
        if kind == Kind::Tray {
            self.collect();
        }
        self.size()
    }

    pub fn size(&self) -> (f32, f32) {
        match self.kind {
            Kind::Tray => (2.0 * PAD + self.cols() as f32 * CELL, 2.0 * PAD + self.icons.len().div_ceil(self.cols()).max(1) as f32 * CELL + 20.0),
            Kind::Volume => (340.0, 60.0),
            Kind::Media => (440.0, 58.0),
            Kind::Toast => (340.0, 92.0),
        }
    }

    fn cols(&self) -> usize {
        self.icons.len().clamp(5, 7)
    }

    /// Simge listesini yeniler.
    pub fn collect(&mut self) {
        self.icons = tray::icons();
        for i in &self.icons {
            if let Some(pixels) = i.image.as_ref().filter(|_| self.images.get(&i.key()).is_none_or(|x| x.0 != i.rev)) {
                self.images.insert(i.key(), (i.rev, Image::from_icon(pixels.clone())));
            }
        }
        self.images.retain(|k, _| self.icons.iter().any(|i| i.key() == *k));
    }

    pub fn click(&mut self, p: (f32, f32), right: bool, media: Option<&sys::Media>) -> Option<Act> {
        match self.panel.hit(p)? {
            Hit::Tray(n) => {
                let i = self.icons.get(n)?.clone();
                let twice = self.last.take().is_some_and(|(l, t)| l == n && t.elapsed() < Duration::from_millis(450));
                if !right && !twice {
                    self.last = Some((n, Instant::now()));
                }
                let cell = self.panel.rect_of(Hit::Tray(n))?;
                let r = super::floating::bounds(self.panel.hwnd)?;
                let k = super::scale(self.panel.hwnd);
                let place = windows::Win32::Foundation::RECT {
                    left: r.left + (cell.x * k).round() as i32,
                    top: r.top + (cell.y * k).round() as i32,
                    right: r.left + ((cell.x + cell.w) * k).round() as i32,
                    bottom: r.top + ((cell.y + cell.h) * k).round() as i32,
                };
                self.tray_context = right.then(Instant::now);
                Some(Act::TrayIcon(i, if right { Button::Right } else if twice { Button::Double } else { Button::Left }, place))
            }
            Hit::Mute => Some(Act::Mute),
            Hit::MediaLock => {
                let locked = sys::reg_get("MediaBarLocked").unwrap_or(1) != 0;
                sys::reg_set("MediaBarLocked", Some(u32::from(!locked)));
                None
            }
            hit @ (Hit::MediaPrev | Hit::MediaToggle | Hit::MediaNext) if !right && media.is_some_and(|m| m.can_control) => {
                Some(Act::Media(match hit {
                    Hit::MediaPrev => sys::MediaCmd::Prev,
                    Hit::MediaNext => sys::MediaCmd::Next,
                    _ => sys::MediaCmd::Toggle,
                }))
            }
            Hit::Settings => {
                self.panel.hide();
                Some(Act::Launch(super::SOUND_SETTINGS.into()))
            }
            Hit::Toast => {
                self.panel.hide();
                Some(Act::Center)
            }
            _ => None,
        }
    }

    pub fn paint(&mut self, st: &Style, dt: f32, media: Option<&sys::Media>) -> bool {
        let (w, h) = self.panel.canvas.size();
        let cols = self.cols();
        let cell = |i: usize| Rect::new(PAD + (i % cols) as f32 * CELL, PAD + (i / cols) as f32 * CELL, CELL, CELL);
        let media_buttons = [Hit::MediaPrev, Hit::MediaToggle, Hit::MediaNext].map(|hit| {
            let offset = match hit { Hit::MediaPrev => 0.0, Hit::MediaNext => 72.0, _ => 36.0 };
            (Rect::new(w - 142.0 + offset, 11.0, 34.0, 36.0), hit)
        });
        let controllable = media.is_some_and(|m| m.can_control);
        let lock = Rect::new(w - 32.0, 13.0, 26.0, 30.0);
        if self.kind == Kind::Media {
            let art = media.and_then(|m| m.art.as_ref().map(|pixels| (m.art_id, pixels)));
            if self.media_art.as_ref().map(|(id, _)| *id) != art.map(|(id, _)| id) {
                self.media_art = art.map(|(id, pixels)| (id, Image::from_shared_bgra(pixels.clone())));
            }
        }
        self.panel.items = match self.kind {
            Kind::Tray => (0..self.icons.len()).map(|i| (cell(i), Hit::Tray(i))).collect(),
            Kind::Volume => volume_items(w - 36.0, 14.0).into_iter().chain([(Rect::new(w - 48.0, 14.0, 32.0, 32.0), Hit::Settings)]).collect(),
            Kind::Media => [(lock, Hit::MediaLock)].into_iter()
                .chain(media_buttons.into_iter().filter(|_| controllable)).collect(),
            Kind::Toast => vec![(Rect::new(0.0, 0.0, w, h), Hit::Toast)],
        };
        let busy = self.panel.step(dt);
        let (hot, volume, kind, zoom) = (self.panel.hot(), self.volume, self.kind, self.panel.zoom());
        let (icons, images, toast) = (&self.icons, &self.images, &self.toast);
        let art = self.media_art.as_ref().map(|(_, art)| art);
        let (fg, sub) = (rgb(st.text, 1.0), rgb(st.text, 0.65));
        self.panel.frame(st, |c| match kind {
            Kind::Tray => {
                for (n, i) in icons.iter().enumerate() {
                    let r = cell(n);
                    let z = zoom.get(&Hit::Tray(n)).copied().unwrap_or(0.0);
                    let size = ICON + 5.0 * z;
                    if hot == Some(Hit::Tray(n)) {
                        c.rect(r.center(CELL - 2.0, CELL - 2.0), 6.0, rgb(st.text, 0.12));
                    }
                    if let Some((_, img)) = images.get(&i.key()) {
                        if z > 0.0 {
                            c.image_moving(img, r.center(size, size), ICON + 5.0, 1.0);
                        } else {
                            c.image(img, r.center(ICON, ICON), 0.0, 1.0);
                        }
                    } else {
                        c.glyph('\u{E738}', r, ICON, fg);
                    }
                }
                // İpucu ayrı pencere yerine kutunun altında.
                let tip = match hot {
                    Some(Hit::Tray(n)) => icons.get(n).map_or("", |i| i.tip.lines().next().unwrap_or("")),
                    _ if icons.is_empty() => "Bildirim simgesi yok",
                    _ => "",
                };
                c.text(tip, Rect::new(PAD, h - 26.0, w - 2.0 * PAD, 20.0), 11.5, false, Align::Center, sub);
            }
            Kind::Volume => {
                for hit in [Hit::Mute, Hit::Settings] {
                    if hot == Some(hit) {
                        let x = if hit == Hit::Mute { 16.0 } else { w - 48.0 };
                        c.rect(Rect::new(x, 14.0, 32.0, 32.0), 6.0, rgb(st.text, 0.12));
                    }
                }
                draw_volume(c, st, w - 36.0, 14.0, volume.unwrap_or_default());
                c.glyph('\u{E713}', Rect::new(w - 48.0, 14.0, 32.0, 32.0), 14.0, fg);
            }
            Kind::Media => {
                let cover = Rect::new(9.0, 9.0, 40.0, 40.0);
                if let Some(img) = art {
                    c.image(img, cover, 7.0, 1.0);
                } else {
                    c.rect(cover, 7.0, rgb(st.accent, 0.19));
                    c.glyph('\u{E8D6}', cover, 18.0, fg);
                }
                let title = media.map_or("Etkin medya yok", |m| m.title.as_str());
                let subtitle = media.map_or("", |m| m.artist.as_str());
                let text_width = (w - 205.0).max(0.0);
                c.text(title, Rect::new(58.0, 8.0, text_width, 21.0), 13.0, true, Align::Left, fg);
                c.text(subtitle, Rect::new(58.0, 29.0, text_width, 19.0), 11.5, false, Align::Left, sub);
                if let Some(m) = media.filter(|m| m.length > 0.0) {
                    let track = Rect::new(58.0, 51.0, text_width, 2.0);
                    c.rect(track, 1.0, rgb(st.text, 0.14));
                    c.rect(Rect { w: track.w * (m.position() / m.length).clamp(0.0, 1.0) as f32, ..track }, 1.0, rgb(st.accent, 1.0));
                }
                for (r, hit) in media_buttons {
                    if hot == Some(hit) {
                        c.rect(r, 8.0, rgb(st.text, 0.12));
                    }
                    let glyph = match hit {
                        Hit::MediaPrev => '\u{E892}',
                        Hit::MediaNext => '\u{E893}',
                        _ if media.is_some_and(|m| m.playing) => '\u{E769}',
                        _ => '\u{E768}',
                    };
                    c.glyph(glyph, r, 15.0, if controllable { fg } else { rgb(st.text, 0.28) });
                }
                if hot == Some(Hit::MediaLock) {
                    c.rect(lock, 6.0, rgb(st.text, 0.12));
                }
                let locked = sys::reg_get("MediaBarLocked").unwrap_or(1) != 0;
                c.glyph(if locked { '\u{E72E}' } else { '\u{E785}' }, lock, 13.0, sub);
            }
            Kind::Toast => {
                c.text(&toast.0, Rect::new(16.0, 12.0, w - 32.0, 22.0), 13.5, true, Align::Left, fg);
                c.para(&toast.1, Rect::new(16.0, 36.0, w - 32.0, 44.0), 12.5, sub);
            }
        });
        busy
    }
}
