//! Masaüstü widget'ları: saat, medya denetimi, sistem durumu. Tek pencerede alt alta kartlar; masaüstünde,
//! bütün pencerelerin arkasında durur ve sürüklenebilir.

use chrono::{Datelike, Local};
use windows::Win32::Foundation::HWND;

use super::gfx::{ease, rgb, Align, Canvas, Color, Image, Rect};
use super::sys::{Cpu, Media, MediaCmd};
use super::Style;

pub const CLOCK: u8 = 1;
pub const MEDIA: u8 = 2;
pub const SYSTEM: u8 = 4;

pub const WIDTH: f32 = 300.0;
const GAP: f32 = 12.0;
const CARDS: [(u8, f32); 3] = [(CLOCK, 112.0), (MEDIA, 148.0), (SYSTEM, 128.0)];

pub fn height(mask: u8) -> f32 {
    CARDS.iter().filter(|c| mask & c.0 != 0).map(|c| c.1 + GAP).sum::<f32>() - GAP
}

/// Kartın yeri; kapalıysa None.
fn card(mask: u8, which: u8) -> Option<Rect> {
    let mut y = 0.0;
    for (bit, h) in CARDS.iter().filter(|c| mask & c.0 != 0) {
        if *bit == which {
            return Some(Rect::new(0.0, y, WIDTH, *h));
        }
        y += h + GAP;
    }
    None
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Prev,
    Play,
    Next,
    Seek,
}

pub struct Widgets {
    pub hwnd: HWND,
    canvas: Canvas,
    mask: u8,
    pub hot: Option<Hit>,
    pub art: Option<Image>,
    cpu: Cpu,
    /// CPU, bellek, disk doluluğu (0–1). Bilerek animasyonsuz: her saniye kaydırmak sürekli çizim demekti.
    load: [f32; 3],
    notes: [String; 3],
    glow: [f32; 3],
}

impl Widgets {
    pub fn new(hwnd: HWND, canvas: Canvas, mask: u8) -> Self {
        let mut s = Self { hwnd, canvas, mask, hot: None, art: None, cpu: Cpu::default(), load: Default::default(), notes: Default::default(), glow: Default::default() };
        s.tick();
        s
    }

    /// Saniyede bir: sistem ölçümleri.
    pub fn tick(&mut self) {
        if self.mask & SYSTEM == 0 {
            return;
        }
        let gb = |b: u64| b as f64 / (1u64 << 30) as f64;
        let (total, free) = crate::platform::tune::memory();
        let (dt, df) = super::sys::system_disk();
        let cpu = self.cpu.sample();
        let used = |t: u64, f: u64| if t == 0 { 0.0 } else { (t - f) as f32 / t as f32 };
        self.load = [cpu, used(total, free), used(dt, df)];
        self.notes = [format!("%{:.0}", cpu * 100.0), format!("{:.1} GB boş", gb(free)), format!("{:.0} GB boş", gb(df))];
    }

    fn controls(&self) -> Option<[(Hit, Rect); 4]> {
        let r = card(self.mask, MEDIA)?;
        let y = r.y + 104.0;
        let b = |dx: f32, s: f32| Rect::new(r.w / 2.0 + dx, y, 0.0, 34.0).center(s, s);
        Some([(Hit::Prev, b(-52.0, 34.0)), (Hit::Play, b(0.0, 38.0)), (Hit::Next, b(52.0, 34.0)), (Hit::Seek, Rect::new(16.0, r.y + 84.0, r.w - 32.0, 16.0))])
    }

    pub fn hit(&self, p: (f32, f32)) -> Option<Hit> {
        self.controls()?.into_iter().find(|(_, r)| r.has(p)).map(|(h, _)| h)
    }

    pub fn click(&self, p: (f32, f32), m: &Media) -> Option<MediaCmd> {
        if !m.can_control {
            return None;
        }
        Some(match self.hit(p)? {
            Hit::Prev => MediaCmd::Prev,
            Hit::Play => MediaCmd::Toggle,
            Hit::Next => MediaCmd::Next,
            Hit::Seek if m.length > 0.0 => MediaCmd::Seek(((p.0 - 16.0) / (WIDTH - 32.0)).clamp(0.0, 1.0) as f64 * m.length),
            Hit::Seek => return None,
        })
    }

    pub fn paint(&mut self, st: &Style, media: Option<&Media>, dt: f32) -> bool {
        let mut busy = false;
        for (g, h) in self.glow.iter_mut().zip([Hit::Prev, Hit::Play, Hit::Next]) {
            busy |= ease(g, (self.hot == Some(h)) as u8 as f32, dt);
        }
        let (mask, controls, load, notes, glow, art) = (self.mask, self.controls(), &self.load, &self.notes, self.glow, &self.art);
        let (fg, sub) = (rgb(st.text, 1.0), rgb(st.text, 0.65));
        self.canvas.frame(Color::default(), |c| {
            let panel = |r: Rect| {
                if st.glass.enabled { c.glass(r, st, st.glass.widget); } else { c.rect(r, 16.0, rgb(st.bg, 0.90)); }
            };
            if let Some(r) = card(mask, CLOCK) {
                panel(r);
                let n = Local::now();
                c.text(&n.format("%H:%M").to_string(), Rect::new(r.x + 18.0, r.y + 12.0, r.w - 36.0, 58.0), 48.0, true, Align::Left, fg);
                c.text(&date_text(n.day(), n.month(), n.weekday().num_days_from_monday()), Rect::new(r.x + 20.0, r.y + 72.0, r.w - 40.0, 24.0), 15.0, false, Align::Left, sub);
            }
            if let (Some(r), Some(ctl)) = (card(mask, MEDIA), controls) {
                panel(r);
                let cover = Rect::new(16.0, r.y + 14.0, 60.0, 60.0);
                match (art, media) {
                    (Some(a), Some(_)) => c.image(a, cover, 10.0, 1.0),
                    _ => {
                        c.rect(cover, 10.0, rgb(st.accent, 0.30));
                        c.glyph('\u{E8D6}', cover, 24.0, fg);
                    }
                }
                let (title, artist) = media.map_or(("Çalan bir şey yok", ""), |m| (m.title.as_str(), m.artist.as_str()));
                let tw = r.w - 88.0 - 16.0;
                c.text(title, Rect::new(88.0, r.y + 18.0, tw, 26.0), 15.0, true, Align::Left, fg);
                c.text(artist, Rect::new(88.0, r.y + 44.0, tw, 22.0), 13.0, false, Align::Left, sub);
                let track = Rect::new(16.0, r.y + 90.0, r.w - 32.0, 4.0);
                c.rect(track, 2.0, rgb(st.text, 0.15));
                if let Some(m) = media.filter(|m| m.length > 0.0) {
                    let pos = m.position();
                    c.rect(Rect { w: track.w * (pos / m.length) as f32, ..track }, 2.0, rgb(st.accent, 1.0));
                    let ty = r.y + 104.0;
                    c.text(&mmss(pos), Rect::new(16.0, ty, 60.0, 34.0), 11.5, false, Align::Left, sub);
                    c.text(&mmss(m.length), Rect::new(r.w - 76.0, ty, 60.0, 34.0), 11.5, false, Align::Right, sub);
                }
                let a = if media.is_some_and(|m| m.can_control) { 1.0 } else { 0.35 };
                for (i, (hit, b)) in ctl.into_iter().take(3).enumerate() {
                    let (icon, size) = match hit {
                        Hit::Prev => ('\u{E892}', 14.0),
                        Hit::Next => ('\u{E893}', 14.0),
                        _ if media.is_some_and(|m| m.playing) => ('\u{E769}', 17.0),
                        _ => ('\u{E768}', 17.0),
                    };
                    c.rect(b, b.w / 2.0, rgb(st.text, (if hit == Hit::Play { 0.10 } else { 0.0 }) + 0.12 * glow[i] * a));
                    c.glyph(icon, b, size, rgb(st.text, a));
                }
            }
            if let Some(r) = card(mask, SYSTEM) {
                panel(r);
                for (i, name) in ["İşlemci", "Bellek", "Disk"].iter().enumerate() {
                    let y = r.y + 12.0 + i as f32 * 36.0;
                    c.text(name, Rect::new(16.0, y, 120.0, 20.0), 13.0, false, Align::Left, fg);
                    c.text(&notes[i], Rect::new(r.w - 136.0, y, 120.0, 20.0), 12.5, false, Align::Right, sub);
                    let track = Rect::new(16.0, y + 23.0, r.w - 32.0, 4.0);
                    c.rect(track, 2.0, rgb(st.text, 0.15));
                    let v = load[i].clamp(0.0, 1.0);
                    // %90 üstü dikkat çeker
                    let col = if v > 0.9 { rgb([232, 72, 56], 1.0) } else { rgb(st.accent, 1.0) };
                    c.rect(Rect { w: track.w * v, ..track }, 2.0, col);
                }
            }
        });
        busy
    }
}

fn mmss(s: f64) -> String {
    let s = s as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

pub const MONTHS: [&str; 12] = ["Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim", "Kasım", "Aralık"];

/// `weekday`: 0 = Pazartesi
pub fn date_text(day: u32, month: u32, weekday: u32) -> String {
    const D: [&str; 7] = ["Pazartesi", "Salı", "Çarşamba", "Perşembe", "Cuma", "Cumartesi", "Pazar"];
    format!("{day} {}, {}", MONTHS[month as usize - 1], D[weekday as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_stack_without_gaps_for_hidden_ones() {
        assert_eq!(card(CLOCK | SYSTEM, SYSTEM).unwrap().y, 112.0 + GAP);
        assert!(card(CLOCK, MEDIA).is_none());
        let all = card(CLOCK | MEDIA | SYSTEM, SYSTEM).unwrap();
        assert_eq!(all.y + all.h, height(CLOCK | MEDIA | SYSTEM));
    }

    #[test]
    fn texts() {
        assert_eq!(date_text(26, 12, 5), "26 Aralık, Cumartesi");
        assert_eq!((mmss(65.4).as_str(), mmss(3725.0).as_str()), ("1:05", "1:02:05"));
    }
}
