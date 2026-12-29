//! Başlat paneli: arama, sabitlenenler, bütün uygulamalar, klasörler ve güç menüsü.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use super::apps::{read_pins, APPS_FOLDER};
use super::gfx::{rgb, Align, Canvas, Rect};
use super::panel::{Hit, Icons, Panel};
use super::{Act, Style};
use crate::platform::win;

pub const W: f32 = 660.0;
pub const H: f32 = 720.0;
const TILES: usize = 6;
const COLS: usize = 3;
const ROW: f32 = 42.0;
const TILE: f32 = 90.0;

pub const FOLDERS: [(&str, char, &windows::core::GUID); 3] = [
    ("Belgeler", '\u{E8A5}', &windows::Win32::UI::Shell::FOLDERID_Documents),
    ("İndirilenler", '\u{E896}', &windows::Win32::UI::Shell::FOLDERID_Downloads),
    ("Resimler", '\u{E8B9}', &windows::Win32::UI::Shell::FOLDERID_Pictures),
];

#[derive(Clone)]
pub struct Item {
    pub name: String,
    fold: String,
    pub target: String,
}

impl Item {
    fn new(name: String, target: String) -> Self {
        Self { fold: fold(&name), name, target }
    }
}

/// Aramada büyük/küçük harf ve Türkçe harf farkı gözetilmez.
fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| *c != '\u{307}')
        .map(|c| match c {
            'ı' => 'i',
            'ş' => 's',
            'ç' => 'c',
            'ğ' => 'g',
            'ü' => 'u',
            'ö' => 'o',
            c => c,
        })
        .collect()
}

/// Eşleşme derecesi (küçük = daha iyi): ad başı, sözcük başı, herhangi bir yer.
fn rank(name: &str, q: &str) -> Option<u8> {
    let i = name.find(q)?;
    Some(if i == 0 {
        0
    } else if name.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(q)) {
        1
    } else {
        2
    })
}

pub struct Start {
    pub panel: Panel,
    pins: Vec<Item>,
    apps: Vec<Item>,
    loaded: Arc<Mutex<Option<Vec<Item>>>>,
    query: String,
    /// Aramaya uyan uygulamalar (`apps` sırası) ve seçili satır
    found: Vec<usize>,
    sel: usize,
    user: String,
}

fn pins_file() -> PathBuf {
    super::apps::pins_file().with_file_name("start_pins.txt")
}

impl Start {
    pub fn new(panel: Panel) -> Self {
        let user = std::env::var("USERNAME").unwrap_or_default();
        Self { panel, pins: Vec::new(), apps: Vec::new(), loaded: Default::default(), query: String::new(), found: Vec::new(), sel: 0, user }
    }

    /// Uygulama listesini arka planda okur; bitince `msg` gelir. Eldeki liste o zamana dek kullanılır.
    pub fn load(&self, notify: HWND, msg: u32) {
        let (out, h) = (self.loaded.clone(), notify.0 as isize);
        std::thread::spawn(move || {
            let Ok(v) = win::shell_children("shell:AppsFolder") else { return };
            let mut v: Vec<Item> = v.into_iter().filter(|c| !c.name.is_empty()).map(|c| Item::new(c.name, format!("{APPS_FOLDER}{}", c.parse))).collect();
            v.sort_by(|a, b| a.fold.cmp(&b.fold));
            v.dedup_by(|a, b| a.target == b.target);
            *out.lock().unwrap() = Some(v);
            let _ = unsafe { PostMessageW(Some(HWND(h as *mut _)), msg, WPARAM(0), LPARAM(0)) };
        });
    }

    pub fn collect(&mut self) {
        let Some(v) = self.loaded.lock().unwrap().take() else { return };
        self.apps = v;
        // İlk seferde görev çubuğundakiler; sonra kullanıcının kendi listesi.
        let targets = match std::fs::read_to_string(pins_file()) {
            Ok(s) => s.lines().filter(|l| !l.is_empty()).map(str::to_string).collect(),
            Err(_) => read_pins(),
        };
        self.pins = targets
            .into_iter()
            .map(|t| {
                let name = self.apps.iter().find(|a| a.target == t).map(|a| a.name.clone());
                Item::new(name.unwrap_or_else(|| Path::new(&t).file_stem().unwrap_or_default().to_string_lossy().to_string()), t)
            })
            .collect();
        self.search();
    }

    pub fn open(&mut self) {
        self.query.clear();
        self.search();
        self.panel.begin();
    }

    fn search(&mut self) {
        let q = fold(self.query.trim());
        let mut v: Vec<(u8, usize)> = self.apps.iter().enumerate().filter_map(|(i, a)| Some((rank(&a.fold, &q)?, i))).collect();
        v.sort();
        self.found = if q.is_empty() { Vec::new() } else { v.into_iter().map(|x| x.1).take(40).collect() };
        self.sel = 0;
        self.panel.to_top();
    }

    pub fn item(&self, h: Hit) -> Option<&Item> {
        match h {
            Hit::Pin(i) => self.pins.get(i),
            Hit::App(i) => self.apps.get(i),
            _ => None,
        }
    }

    pub fn pinned(&self, target: &str) -> bool {
        self.pins.iter().any(|p| p.target == target)
    }

    pub fn toggle_pin(&mut self, it: Item) {
        if self.pinned(&it.target) {
            self.pins.retain(|p| p.target != it.target);
        } else {
            self.pins.push(it);
        }
        let p = pins_file();
        let _ = p.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(p, self.pins.iter().map(|p| p.target.as_str()).collect::<Vec<_>>().join("\n"));
    }

    pub fn click(&mut self, p: (f32, f32)) -> Option<Act> {
        let h = self.panel.hit(p)?;
        let act = match h {
            Hit::Files => Act::Search,
            Hit::Folder(i) => Act::Folder(win::known_folder(FOLDERS[i].2)?),
            Hit::Settings => Act::Launch("ms-settings:".into()),
            Hit::Power => return Some(Act::Power),
            h => Act::Launch(self.item(h)?.target.clone()),
        };
        self.panel.hide();
        Some(act)
    }

    pub fn typed(&mut self, c: char) {
        match c {
            '\u{8}' => {
                self.query.pop();
            }
            '\u{7f}' => self.query.clear(), // Ctrl+Backspace
            c if !c.is_control() => self.query.push(c),
            _ => return,
        }
        self.search();
    }

    pub fn key(&mut self, vk: VIRTUAL_KEY) -> Option<Act> {
        match vk {
            // Önce aramayı temizler, sonra kapatır.
            VK_ESCAPE if !self.query.is_empty() => {
                self.query.clear();
                self.search();
            }
            VK_ESCAPE => self.panel.hide(),
            VK_DOWN | VK_UP if !self.query.is_empty() => {
                self.sel = if vk == VK_DOWN { (self.sel + 1).min(self.found.len()) } else { self.sel.saturating_sub(1) };
                let view = self.view();
                self.panel.reveal(self.sel as f32 * ROW, ROW, view.h);
            }
            VK_DOWN => self.panel.wheel(-1.0),
            VK_UP => self.panel.wheel(1.0),
            VK_RETURN if !self.query.trim().is_empty() => {
                let act = match self.found.get(self.sel) {
                    Some(i) => Act::Launch(self.apps[*i].target.clone()),
                    None => Act::Search,
                };
                self.panel.hide();
                return Some(act);
            }
            _ => {}
        }
        None
    }

    fn view(&self) -> Rect {
        let (w, h) = self.panel.canvas.size();
        Rect::new(16.0, 76.0, w - 32.0, h - 76.0 - 64.0)
    }

    pub fn paint(&mut self, st: &Style, icons: &mut Icons, dt: f32) -> bool {
        let view = self.view();
        let (w, h) = self.panel.canvas.size();
        // İçerik: (yer, tıklama) ve başlıklar; y içerik koordinatında
        let mut cells: Vec<(Rect, Hit)> = Vec::new();
        let mut heads: Vec<(f32, &str)> = Vec::new();
        let mut y = 0.0;
        if self.query.trim().is_empty() {
            let grid = |i: usize, n: usize, y: f32, h: f32| Rect::new(view.x + (i % n) as f32 * view.w / n as f32, y + (i / n) as f32 * h, view.w / n as f32, h);
            if !self.pins.is_empty() {
                heads.push((y, "Sabitlenenler"));
                y += 32.0;
                cells.extend((0..self.pins.len()).map(|i| (grid(i, TILES, y, TILE), Hit::Pin(i))));
                y += self.pins.len().div_ceil(TILES) as f32 * TILE + 10.0;
            }
            heads.push((y, if self.apps.is_empty() { "Uygulamalar yükleniyor…" } else { "Bütün uygulamalar" }));
            y += 32.0;
            cells.extend((0..self.apps.len()).map(|i| (grid(i, COLS, y, ROW), Hit::App(i))));
            y += self.apps.len().div_ceil(COLS) as f32 * ROW;
        } else {
            for hit in self.found.iter().map(|i| Hit::App(*i)).chain([Hit::Files]) {
                cells.push((Rect::new(view.x, y, view.w, ROW), hit));
                y += ROW;
            }
        }
        self.panel.max = (y - view.h).max(0.0);
        let busy = self.panel.step(dt);
        let at = self.panel.at;
        let selected = (!self.query.trim().is_empty()).then(|| cells[self.sel.min(cells.len() - 1)].1);

        // Yalnızca görünenler
        cells.retain_mut(|(r, _)| {
            r.y += view.y - at;
            r.y + r.h > view.y && r.y < view.y + view.h
        });
        for (_, h) in &cells {
            if let Some(t) = self.item(*h).map(|i| i.target.clone()) {
                icons.want(&t);
            }
        }
        let foot = h - 52.0;
        let mut buttons: Vec<(Rect, Hit, char)> = vec![(Rect::new(w - 56.0, foot, 40.0, 40.0), Hit::Power, '\u{E7E8}'), (Rect::new(w - 100.0, foot, 40.0, 40.0), Hit::Settings, '\u{E713}')];
        buttons.extend(FOLDERS.iter().enumerate().map(|(i, f)| (Rect::new(w - 232.0 + i as f32 * 44.0, foot, 40.0, 40.0), Hit::Folder(i), f.1)));
        // Kırpılan hücreler arama kutusunun ve alt satırın altında tıklanmasın.
        self.panel.items = cells
            .iter()
            .map(|(r, h)| {
                let top = r.y.max(view.y);
                (Rect { y: top, h: (r.y + r.h).min(view.y + view.h) - top, ..*r }, *h)
            })
            .chain(buttons.iter().map(|b| (b.0, b.1)))
            .collect();

        let hot = self.panel.hot();
        let zoom = self.panel.zoom();
        let max = self.panel.max;
        let (pins, apps, query, user) = (&self.pins, &self.apps, &self.query, &self.user);
        let (fg, sub) = (rgb(st.text, 1.0), rgb(st.text, 0.6));
        self.panel.frame(st, |c| {
            let field = Rect::new(20.0, 20.0, w - 40.0, 40.0);
            c.rect(field, 10.0, rgb(st.text, 0.08));
            c.rect(Rect::new(field.x + 10.0, field.y + 38.0, field.w - 20.0, 2.0), 1.0, rgb(st.accent, 1.0));
            c.glyph('\u{E721}', Rect::new(field.x + 4.0, field.y, 36.0, 40.0), 15.0, sub);
            let text = Rect::new(field.x + 44.0, field.y, field.w - 56.0, 40.0);
            if query.is_empty() {
                c.text("Aramak için yazmaya başla", text, 14.5, false, Align::Left, sub);
            } else {
                c.text(&format!("{query}|"), text, 14.5, false, Align::Left, fg);
            }
            c.clipped(view, || {
                for (y, t) in &heads {
                    c.text(t, Rect::new(view.x + 8.0, y + view.y - at, 300.0, 28.0), 13.0, true, Align::Left, sub);
                }
                for (r, h) in &cells {
                    if hot == Some(*h) || selected == Some(*h) {
                        c.rect(Rect::new(r.x + 2.0, r.y + 1.0, r.w - 4.0, r.h - 2.0), 8.0, rgb(st.text, 0.10));
                    }
                    let name = Rect::new(r.x + 50.0, r.y, r.w - 58.0, r.h);
                    let z = zoom.get(h).copied().unwrap_or(0.0);
                    let icon = |c: &Canvas, t: &str, r: Rect| match icons.get(t) {
                        Some(i) if z > 0.0 => c.image_moving(i, r.center(r.w * (1.0 + 0.16 * z), r.h * (1.0 + 0.16 * z)), r.w * 1.16, 1.0),
                        Some(i) => c.image(i, r, 0.0, 1.0),
                        None => c.rect(r, 6.0, rgb(st.text, 0.06)),
                    };
                    match h {
                        Hit::Pin(i) => {
                            icon(c, &pins[*i].target, Rect::new(r.x + (r.w - 36.0) / 2.0, r.y + 14.0, 36.0, 36.0));
                            c.text(&pins[*i].name, Rect::new(r.x + 6.0, r.y + 56.0, r.w - 12.0, 22.0), 12.0, false, Align::Center, fg);
                        }
                        Hit::App(i) => {
                            icon(c, &apps[*i].target, Rect::new(r.x + 12.0, r.y + 7.0, 28.0, 28.0));
                            c.text(&apps[*i].name, name, 13.0, false, Align::Left, fg);
                        }
                        _ => {
                            c.glyph('\u{E721}', Rect::new(r.x + 12.0, r.y + 7.0, 28.0, 28.0), 15.0, sub);
                            c.text("Dosya ve klasörlerde ara (Gezgin Ara)", name, 13.0, false, Align::Left, fg);
                        }
                    }
                }
            });
            Panel::bar(c, st, Rect { w: view.w + 10.0, ..view }, at, max);
            c.rect(Rect::new(1.0, h - 60.0, w - 2.0, 1.0), 0.0, rgb(st.text, 0.08));
            c.glyph('\u{E77B}', Rect::new(18.0, foot, 34.0, 40.0), 16.0, fg);
            // Fare bir düğmedeyken adını göster.
            let tip = match hot {
                Some(Hit::Folder(i)) => FOLDERS[i].0,
                Some(Hit::Settings) => "Windows Ayarları",
                Some(Hit::Power) => "Güç",
                _ => "",
            };
            c.text(user, Rect::new(56.0, foot, 200.0, 40.0), 13.0, false, Align::Left, fg);
            c.text(tip, Rect::new(260.0, foot, w - 260.0 - 244.0, 40.0), 12.0, false, Align::Right, sub);
            for (r, h, g) in &buttons {
                if hot == Some(*h) {
                    c.rect(*r, 8.0, rgb(st.text, 0.10));
                }
                c.glyph(*g, *r, 16.0, fg);
            }
        });
        busy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_ignores_turkish_letters_and_prefers_prefixes() {
        assert_eq!(fold("İşlem ÇIĞ"), "islem cig");
        assert_eq!(rank(&fold("Hesap Makinesi"), "hes"), Some(0));
        assert_eq!(rank(&fold("Hesap Makinesi"), "mak"), Some(1));
        assert_eq!(rank(&fold("Hesap Makinesi"), "esa"), Some(2));
        assert_eq!(rank("steam", "x"), None);
    }
}
