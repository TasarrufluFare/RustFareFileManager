//! Bildirim paneli: takvim, hızlı ayarlar, ses ve Windows bildirimleri.

use chrono::{Datelike, Local, Months, NaiveDate, TimeZone};

use super::gfx::{rgb, Align, Rect};
use super::notes::{Cmd, Net, State};
use super::panel::{Hit, Icons, Panel};
use super::{widgets, Act, Style};

pub const W: f32 = 390.0;
pub const H: f32 = 860.0;
const CARD: f32 = 96.0;
const CELL: f32 = 28.0;

pub struct Center {
    pub panel: Panel,
    pub state: State,
    /// Gösterilen ay: bu aydan uzaklığı
    month: i32,
}

/// Ayın ilk gününü içeren haftanın pazartesisi.
fn grid_start(first: NaiveDate) -> NaiveDate {
    first - chrono::Days::new(first.weekday().num_days_from_monday() as u64)
}

fn shifted(today: NaiveDate, by: i32) -> NaiveDate {
    let first = today.with_day(1).unwrap_or(today);
    let m = Months::new(by.unsigned_abs());
    if by < 0 { first.checked_sub_months(m) } else { first.checked_add_months(m) }.unwrap_or(first)
}

/// Bugünse saat, değilse gün.
fn when(t: i64, now: chrono::DateTime<Local>) -> String {
    let Some(d) = Local.timestamp_opt(t, 0).single() else { return String::new() };
    d.format(if d.date_naive() == now.date_naive() { "%H:%M" } else { "%d.%m" }).to_string()
}

impl Center {
    pub fn new(panel: Panel) -> Self {
        Self { panel, state: State::default(), month: 0 }
    }

    pub fn open(&mut self) {
        self.month = 0;
        self.panel.to_top();
        self.panel.begin();
    }

    pub fn click(&mut self, p: (f32, f32)) -> Option<Act> {
        Some(match self.panel.hit(p)? {
            Hit::Note(id) => {
                let n = self.state.notes.iter().find(|n| n.id == id && !n.target.is_empty())?;
                let act = Act::Launch(n.target.clone());
                self.panel.hide();
                act
            }
            Hit::Dismiss(id) => {
                self.state.notes.retain(|n| n.id != id);
                Act::Note(Cmd::Remove(id))
            }
            Hit::Clear => Act::Note(Cmd::Clear(self.state.notes.drain(..).map(|n| n.id).collect())),
            Hit::Radio(i) => Act::Note(Cmd::Radio(i)),
            Hit::Month(0) => {
                self.month = 0;
                return None;
            }
            Hit::Month(d) => {
                self.month = (self.month + d).clamp(-1200, 1200);
                return None;
            }
            h @ (Hit::Snip | Hit::Settings | Hit::Net) => {
                self.panel.hide();
                let t = match h {
                    Hit::Snip => "ms-screenclip:",
                    Hit::Net => super::NET_SETTINGS,
                    _ => "ms-settings:",
                };
                Act::Launch(t.into())
            }
            _ => return None,
        })
    }

    pub fn paint(&mut self, st: &Style, icons: &mut Icons, dt: f32) -> bool {
        let (w, h) = self.panel.canvas.size();
        let now = Local::now();
        let today = now.date_naive();
        let first = shifted(today, self.month);
        let mut items: Vec<(Rect, Hit)> = vec![
            (Rect::new(w - 84.0, 60.0, 32.0, 30.0), Hit::Month(-1)),
            (Rect::new(w - 50.0, 60.0, 32.0, 30.0), Hit::Month(1)),
            (Rect::new(16.0, 60.0, 200.0, 30.0), Hit::Month(0)),
        ];
        let cal = 94.0;

        // Hızlı ayarlar
        let mut y = cal + 24.0 + 6.0 * CELL + 12.0;
        let mut quick: Vec<(Hit, char, &str, bool)> = Vec::new();
        for (i, (blue, on)) in self.state.radios.iter().enumerate() {
            quick.push(if *blue { (Hit::Radio(i), '\u{E702}', "Bluetooth", *on) } else { (Hit::Radio(i), '\u{E701}', "Wi-Fi", *on) });
        }
        // Wi-Fi'nin kendi düğmesi var
        if self.state.net != Net::Wifi {
            quick.push((Hit::Net, self.state.net.icon(), self.state.net.name(), self.state.net != Net::Off));
        }
        quick.push((Hit::Snip, '\u{F406}', "Ekran alıntısı", false));
        quick.push((Hit::Settings, '\u{E713}', "Ayarlar", false));
        let qw = (w - 32.0 + 8.0) / quick.len() as f32;
        let q0 = y;
        items.extend(quick.iter().enumerate().map(|(i, q)| (Rect::new(16.0 + i as f32 * qw, q0, qw - 8.0, 58.0), q.0)));
        y += 58.0 + 10.0;
        let head = y;
        if !self.state.notes.is_empty() {
            items.push((Rect::new(w - 136.0, y, 120.0, 28.0), Hit::Clear));
        }
        let view = Rect::new(12.0, y + 34.0, w - 24.0, h - y - 34.0 - 12.0);

        self.panel.max = (self.state.notes.len() as f32 * CARD - view.h).max(0.0);
        let busy = self.panel.step(dt);
        let at = self.panel.at;
        let mut cards = Vec::new();
        for (i, n) in self.state.notes.iter().enumerate() {
            let r = Rect::new(view.x, view.y + i as f32 * CARD - at, view.w, CARD - 8.0);
            if r.y + r.h <= view.y || r.y >= view.y + view.h {
                continue;
            }
            icons.want(&n.target);
            let x = Rect::new(r.x + r.w - 34.0, r.y + 6.0, 26.0, 26.0);
            for (r, hit) in [(r, Hit::Note(n.id)), (x, Hit::Dismiss(n.id))] {
                let top = r.y.max(view.y);
                items.push((Rect { y: top, h: (r.y + r.h).min(view.y + view.h) - top, ..r }, hit));
            }
            cards.push((r, x, n));
        }
        self.panel.items = items;

        let hot = self.panel.hot();
        let max = self.panel.max;
        let on_note = |id| hot == Some(Hit::Note(id)) || hot == Some(Hit::Dismiss(id));
        let (state, items) = (&self.state, self.panel.items.clone());
        let (fg, sub, accent) = (rgb(st.text, 1.0), rgb(st.text, 0.6), rgb(st.accent, 1.0));
        // Vurgu renginin üstünde okunan yazı (sarıda siyah, lacivertte beyaz)
        let bright = st.accent[0] as u32 * 3 + st.accent[1] as u32 * 6 + st.accent[2] as u32;
        let on_accent = rgb(if bright > 1500 { [0; 3] } else { [255; 3] }, 1.0);
        self.panel.frame(st, |c| {
            for (r, h) in items.iter().filter(|(_, h)| hot == Some(*h) && matches!(h, Hit::Month(_) | Hit::Mute | Hit::Clear)) {
                c.rect(*r, 6.0, rgb(st.text, if *h == Hit::Clear { 0.12 } else { 0.10 }));
            }
            c.text(&widgets::date_text(today.day(), today.month(), today.weekday().num_days_from_monday()), Rect::new(20.0, 16.0, w - 40.0, 34.0), 21.0, true, Align::Left, fg);
            c.text(&format!("{} {}", widgets::MONTHS[first.month0() as usize], first.year()), Rect::new(22.0, 60.0, 200.0, 30.0), 13.5, true, Align::Left, fg);
            c.glyph('\u{E70E}', Rect::new(w - 84.0, 60.0, 32.0, 30.0), 11.0, fg);
            c.glyph('\u{E70D}', Rect::new(w - 50.0, 60.0, 32.0, 30.0), 11.0, fg);
            let cw = (w - 32.0) / 7.0;
            for (i, d) in ["Pt", "Sa", "Ça", "Pe", "Cu", "Ct", "Pz"].iter().enumerate() {
                c.text(d, Rect::new(16.0 + i as f32 * cw, cal, cw, 22.0), 11.5, false, Align::Center, sub);
            }
            for (i, d) in grid_start(first).iter_days().take(42).enumerate() {
                let r = Rect::new(16.0 + (i % 7) as f32 * cw, cal + 24.0 + (i / 7) as f32 * CELL, cw, CELL);
                if d == today {
                    c.rect(r.center(26.0, 26.0), 13.0, accent);
                }
                let col = if d == today { on_accent } else { rgb(st.text, if d.month() == first.month() { 1.0 } else { 0.35 }) };
                c.text(&d.day().to_string(), r, 12.5, d == today, Align::Center, col);
            }

            for (hit, icon, name, on) in &quick {
                let Some((r, _)) = items.iter().find(|x| x.1 == *hit) else { continue };
                c.rect(*r, 10.0, if *on { accent } else { rgb(st.text, 0.08) });
                if hot == Some(*hit) {
                    c.rect(*r, 10.0, rgb(st.text, 0.08));
                }
                let col = if *on { on_accent } else { fg };
                c.glyph(*icon, Rect::new(r.x, r.y + 6.0, r.w, 26.0), 17.0, col);
                c.text(name, Rect::new(r.x + 4.0, r.y + 33.0, r.w - 8.0, 18.0), 11.5, false, Align::Center, col);
            }

            let title = if state.notes.is_empty() { "Bildirimler".to_string() } else { format!("Bildirimler ({})", state.notes.len()) };
            c.text(&title, Rect::new(20.0, head, 200.0, 28.0), 13.5, true, Align::Left, fg);
            if state.notes.is_empty() {
                let t = if state.denied { "Windows bildirimleri okumaya izin vermiyor (Ayarlar > Gizlilik > Bildirimler)" } else { "Yeni bildirim yok" };
                c.para(t, Rect::new(20.0, head + 40.0, w - 40.0, 40.0), 12.5, sub);
            } else {
                c.text("Tümünü temizle", Rect::new(w - 136.0, head, 120.0, 28.0), 12.0, false, Align::Center, sub);
            }
            c.clipped(view, || {
                for (r, x, n) in &cards {
                    c.rect(*r, 10.0, rgb(st.text, if on_note(n.id) { 0.11 } else { 0.06 }));
                    let icon = Rect::new(r.x + 12.0, r.y + 10.0, 16.0, 16.0);
                    match icons.get(&n.target) {
                        Some(i) => c.image(i, icon, 0.0, 1.0),
                        None => c.glyph('\u{E7E7}', icon, 13.0, sub),
                    }
                    c.text(if n.app.is_empty() { "Uygulama" } else { &n.app }, Rect::new(r.x + 36.0, r.y + 8.0, r.w - 130.0, 20.0), 11.5, false, Align::Left, sub);
                    if on_note(n.id) {
                        if hot == Some(Hit::Dismiss(n.id)) {
                            c.rect(*x, 6.0, rgb(st.text, 0.15));
                        }
                        c.glyph('\u{E711}', *x, 10.0, fg);
                    } else {
                        c.text(&when(n.time, now), Rect::new(r.x + r.w - 72.0, r.y + 8.0, 60.0, 20.0), 11.5, false, Align::Right, sub);
                    }
                    c.text(&n.title, Rect::new(r.x + 12.0, r.y + 29.0, r.w - 24.0, 20.0), 13.0, true, Align::Left, fg);
                    c.para(&n.body, Rect::new(r.x + 12.0, r.y + 49.0, r.w - 24.0, 34.0), 12.0, rgb(st.text, 0.8));
                }
            });
            Panel::bar(c, st, Rect { w: view.w + 6.0, ..view }, at, max);
        });
        busy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_weeks_start_on_monday() {
        let d = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        assert_eq!(grid_start(d(2026, 12, 1)), d(2026, 11, 30));
        assert_eq!(grid_start(d(2026, 6, 1)), d(2026, 6, 1), "ay pazartesi başlıyorsa kayma yok");
        assert_eq!(shifted(d(2026, 12, 31), 2), d(2027, 2, 1));
        assert_eq!(shifted(d(2027, 1, 15), -1), d(2026, 12, 1));
    }
}
