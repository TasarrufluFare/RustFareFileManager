//! Explorer olmadan masaüstü: duvar kâğıdı ve simgeler (ADR 0019). Yalnızca ana ekranı kaplar.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::core::Interface;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{GetSysColor, COLOR_BACKGROUND};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, IServiceProvider, CLSCTX_ALL};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::gfx::{rgb, Canvas, Image, Rect};
use super::panel::Icons;
use super::{sys, Act, Style};
use crate::platform::win;

const ICON: f32 = 48.0;
const RECYCLE_BIN: &str = "::{645FF040-5081-101B-9F08-00AA002F954E}";

#[derive(Clone, Debug, PartialEq)]
struct Item {
    name: String,
    /// Kabuk ayrıştırma adı; dosyalarda tam yol
    parse: String,
    file: bool,
    folder: bool,
    /// Izgaradaki (sütun, satır)
    cell: (i32, i32),
}

/// Kayıtlı yerleşim: hücre boyutu ve öğe başına hücre.
#[derive(Default, Debug, PartialEq)]
struct Layout {
    cell: (f32, f32),
    at: Vec<(String, (i32, i32))>,
}

fn layout_file() -> PathBuf {
    super::apps::pins_file().with_file_name("desktop_icons.txt")
}

impl Layout {
    fn parse(s: &str) -> Self {
        let mut l = Self { cell: (76.0, 100.0), at: Vec::new() };
        for line in s.lines() {
            let v: Vec<&str> = line.split('\t').collect();
            let [name, a, b] = v[..] else { continue };
            if name == "*" {
                l.cell = (a.parse().unwrap_or(76.0f32).clamp(60.0, 200.0), b.parse().unwrap_or(100.0f32).clamp(76.0, 240.0));
            } else if let (Ok(a), Ok(b)) = (a.parse(), b.parse()) {
                l.at.push((name.to_string(), (a, b)));
            }
        }
        l
    }

    fn text(&self) -> String {
        let mut s = format!("*\t{}\t{}\n", self.cell.0, self.cell.1);
        self.at.iter().for_each(|(n, (x, y))| s += &format!("{n}\t{x}\t{y}\n"));
        s
    }

    fn load() -> Self {
        Self::parse(&std::fs::read_to_string(layout_file()).unwrap_or_default())
    }

    fn save(&self) {
        let p = layout_file();
        let _ = p.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(p, self.text());
    }
}

/// Yeri kayıtlı olanlar yerine, kalanlar yukarıdan aşağı, soldan sağa ilk boş hücreye. Ekrana sığmayan ya da dolu yer
/// boş sayılır.
fn place(items: &mut [Item], saved: &[(String, (i32, i32))], cols: i32, rows: i32) {
    let mut used = HashSet::new();
    let mut rest = Vec::new();
    for (i, it) in items.iter_mut().enumerate() {
        match saved.iter().find(|s| s.0.eq_ignore_ascii_case(&it.parse)).map(|s| s.1).filter(|c| c.0 >= 0 && c.1 >= 0 && c.0 < cols && c.1 < rows && used.insert(*c)) {
            Some(c) => it.cell = c,
            None => rest.push(i),
        }
    }
    let mut free = (0..cols.max(1) * rows.max(1)).map(|n| (n / rows.max(1), n % rows.max(1)));
    for i in rest {
        items[i].cell = free.by_ref().find(|c| used.insert(*c)).unwrap_or((0, 0));
    }
}

/// Explorer'ın masaüstündeki simgelerin yerlerini kaydeder: kendi masaüstümüzde aynı yerde dursunlar.
pub fn save_explorer_layout() -> windows::core::Result<()> {
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        let mut hwnd = 0;
        let d = windows.FindWindowSW(&VARIANT::from(0i32), &VARIANT::default(), SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)?;
        let browser: IShellBrowser = d.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
        let view: IFolderView2 = browser.QueryActiveShellView()?.cast()?;
        let mut step = POINT::default();
        let _ = view.GetSpacing(&mut step);
        let mut l = Layout { cell: (step.x.max(1) as f32, step.y.max(1) as f32), at: Vec::new() };
        for i in 0..view.ItemCount(SVGIO_ALLVIEW)? {
            let item: IShellItem = view.GetItem(i)?;
            let name = item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING)?;
            let text = name.to_string().unwrap_or_default();
            CoTaskMemFree(Some(name.0 as *const _));
            let id = view.Item(i)?;
            let p = view.GetItemPosition(id);
            CoTaskMemFree(Some(id as *const _));
            let p = p?;
            l.at.push((text, (p.x / step.x.max(1), p.y / step.y.max(1))));
        }
        // Hücre ölçüsü 96 DPI'a göre saklanır.
        let k = super::scale(HWND(hwnd as usize as *mut _)).max(1.0);
        l.cell = (l.cell.0 / k, l.cell.1 / k);
        l.save();
        Ok(())
    }
}

/// Masaüstündeki öğeler: kullanıcının ve ortak masaüstü klasörü; dosya olmayanlardan Explorer'da görünenler (ilk
/// kullanımda Geri Dönüşüm Kutusu).
fn read(saved: &Layout) -> Vec<Item> {
    let dirs = [win::known_folder(&FOLDERID_Desktop), win::known_folder(&FOLDERID_PublicDesktop)];
    let special = |p: &str| if saved.at.is_empty() { p.eq_ignore_ascii_case(RECYCLE_BIN) } else { saved.at.iter().any(|s| s.0.eq_ignore_ascii_case(p)) };
    let mut v: Vec<Item> = win::shell_children("shell:Desktop")
        .unwrap_or_default()
        .into_iter()
        .filter(|c| match &c.fs {
            Some(f) if dirs.iter().flatten().any(|d| f.parent() == Some(d)) => !c.hidden,
            _ => special(&c.parse),
        })
        .map(|c| Item { name: c.name, parse: c.parse, file: c.fs.is_some(), folder: c.folder, cell: (0, 0) })
        .collect();
    v.sort_by(|a, b| a.file.cmp(&b.file).then(b.folder.cmp(&a.folder)).then_with(|| crate::engine::fsops::natural_cmp(&a.name, &b.name)));
    v
}

enum Drag {
    /// Basılan yer; `true`: eşik aşıldı, simgeler taşınıyor
    Move((f32, f32), bool),
    /// Boş yerden seçim dikdörtgeni
    Band((f32, f32)),
}

pub struct Desk {
    pub hwnd: HWND,
    canvas: Canvas,
    wall: Option<Image>,
    items: Vec<Item>,
    sel: HashSet<String>,
    icons: Icons,
    cell: (f32, f32),
    mouse: (f32, f32),
    drag: Option<Drag>,
    last: Option<(String, Instant)>,
    loaded: Arc<Mutex<(Option<Vec<Item>>, Option<Option<Image2>>)>>,
    msg: u32,
    _watch: Option<notify::RecommendedWatcher>,
}

type Image2 = (u32, u32, Vec<u8>);

impl Desk {
    /// `msg`: `wParam` 0 = simge geldi, 1 = öğeler okundu, 2 = klasör değişti.
    pub fn new(hwnd: HWND, canvas: Canvas, msg: u32) -> Self {
        use notify::Watcher;
        let h = hwnd.0 as isize;
        let mut watch = notify::recommended_watcher(move |_: notify::Result<notify::Event>| {
            let _ = unsafe { PostMessageW(Some(HWND(h as *mut _)), msg, WPARAM(2), LPARAM(0)) };
        })
        .ok();
        for d in [&FOLDERID_Desktop, &FOLDERID_PublicDesktop].into_iter().filter_map(win::known_folder) {
            if let Some(w) = &mut watch {
                let _ = w.watch(&d, notify::RecursiveMode::NonRecursive);
            }
        }
        let icons = Icons::start(hwnd, msg, super::bar::icon_source(ICON * super::scale(hwnd)));
        let d = Self { hwnd, canvas, wall: None, items: Vec::new(), sel: HashSet::new(), icons, cell: Layout::load().cell, mouse: (0.0, 0.0), drag: None, last: None, loaded: Default::default(), msg, _watch: watch };
        d.load();
        d
    }

    /// Öğeleri ve duvar kâğıdını arka planda okur.
    pub fn load(&self) {
        let (out, h, msg, size) = (self.loaded.clone(), self.hwnd.0 as isize, self.msg, super::monitor(self.hwnd));
        std::thread::spawn(move || {
            let ready = || unsafe { PostMessageW(Some(HWND(h as *mut _)), msg, WPARAM(1), LPARAM(0)) };
            // Simgeler, büyük bir duvar kâğıdının okunmasını beklemesin.
            let items = read(&Layout::load());
            out.lock().unwrap().0 = Some(items);
            let _ = ready();
            let wall = wallpaper((size.right - size.left) as u32, (size.bottom - size.top) as u32);
            out.lock().unwrap().1 = Some(wall);
            let _ = ready();
        });
    }

    pub fn collect(&mut self) {
        self.icons.collect();
        let (items, wall) = std::mem::take(&mut *self.loaded.lock().unwrap());
        if let Some(wall) = wall {
            self.wall = wall.map(|(w, h, b)| Image::from_bgra(w, h, b));
        }
        let Some(mut items) = items else { return };
        let (cols, rows) = self.grid();
        // Taşınmış simge dosyaya yazılmadan önce okunmuş olabilir: ekrandaki yer önceliklidir.
        let mut at: Vec<_> = self.items.iter().map(|i| (i.parse.clone(), i.cell)).collect();
        at.extend(Layout::load().at);
        place(&mut items, &at, cols, rows);
        self.items = items;
        self.sel.retain(|s| self.items.iter().any(|i| i.parse == *s));
    }

    fn grid(&self) -> (i32, i32) {
        let (w, h) = self.canvas.size();
        ((w / self.cell.0) as i32, ((h - super::bar::HEIGHT - 2.0 * super::bar::GAP) / self.cell.1) as i32)
    }

    fn rect(&self, c: (i32, i32)) -> Rect {
        Rect::new(c.0 as f32 * self.cell.0, c.1 as f32 * self.cell.1, self.cell.0, self.cell.1)
    }

    fn hit(&self, p: (f32, f32)) -> Option<&Item> {
        self.items.iter().find(|i| {
            let r = self.rect(i.cell);
            Rect::new(r.x + 4.0, r.y + 2.0, r.w - 8.0, r.h - 8.0).has(p)
        })
    }

    fn save(&self) {
        // Artık masaüstünde olmayanların yeri de kalır: dosya geri gelirse eski yerine döner.
        let mut l = Layout::load();
        l.cell = self.cell;
        l.at.retain(|a| !self.items.iter().any(|i| i.parse.eq_ignore_ascii_case(&a.0)));
        l.at.extend(self.items.iter().map(|i| (i.parse.clone(), i.cell)));
        l.save();
    }

    fn open_selected(&self) -> Option<Act> {
        let v: Vec<Act> = self.items.iter().filter(|i| self.sel.contains(&i.parse)).map(open).collect();
        (!v.is_empty()).then_some(Act::Many(v))
    }

    /// `None`: ortak yola devam.
    pub fn message(&mut self, msg: u32, wp: WPARAM, at: (f32, f32)) -> Option<Option<Act>> {
        let held = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
        match msg {
            WM_LBUTTONDOWN => {
                self.mouse = at;
                unsafe { SetCapture(self.hwnd) };
                let ctrl = held(VK_CONTROL);
                match self.hit(at).cloned() {
                    Some(i) => {
                        let twice = self.last.take().is_some_and(|(p, t)| p == i.parse && t.elapsed() < Duration::from_millis(unsafe { GetDoubleClickTime() } as u64));
                        if twice && !ctrl {
                            return Some(Some(open(&i)));
                        }
                        if ctrl {
                            if !self.sel.remove(&i.parse) {
                                self.sel.insert(i.parse.clone());
                            }
                        } else if !self.sel.contains(&i.parse) {
                            self.sel = HashSet::from([i.parse.clone()]);
                        }
                        self.last = Some((i.parse, Instant::now()));
                        self.drag = Some(Drag::Move(at, false));
                    }
                    None => {
                        if !ctrl {
                            self.sel.clear();
                        }
                        self.drag = Some(Drag::Band(at));
                    }
                }
            }
            WM_MOUSEMOVE => {
                self.mouse = at;
                match &mut self.drag {
                    Some(Drag::Move(from, moving)) => {
                        *moving |= (at.0 - from.0).abs() + (at.1 - from.1).abs() > 6.0;
                        if !*moving {
                            return Some(None);
                        }
                        self.last = None;
                    }
                    Some(Drag::Band(from)) => {
                        let b = span(*from, at);
                        self.sel = self.items.iter().filter(|i| overlaps(self.rect(i.cell), b)).map(|i| i.parse.clone()).collect();
                    }
                    None => return Some(None),
                }
            }
            WM_LBUTTONUP => {
                let _ = unsafe { ReleaseCapture() };
                if let Some(Drag::Move(from, true)) = self.drag.take() {
                    self.drop_at((at.0 - from.0, at.1 - from.1));
                    self.save();
                }
            }
            WM_CAPTURECHANGED => self.drag = None,
            WM_RBUTTONUP => {
                let on = self.hit(at).map(|i| i.parse.clone());
                match on {
                    Some(p) if !self.sel.contains(&p) => self.sel = HashSet::from([p]),
                    None => self.sel.clear(),
                    _ => {}
                }
                super::redraw(self.hwnd);
                let folder = win::known_folder(&FOLDERID_Desktop)?;
                return Some(Some(Act::ShellMenu(self.items.iter().filter(|i| self.sel.contains(&i.parse)).map(|i| PathBuf::from(&i.parse)).collect(), folder)));
            }
            WM_KEYDOWN => match VIRTUAL_KEY(wp.0 as u16) {
                VK_RETURN => return Some(self.open_selected()),
                VK_ESCAPE => self.sel.clear(),
                VK_F5 => self.load(),
                VK_A if held(VK_CONTROL) => self.sel = self.items.iter().map(|i| i.parse.clone()).collect(),
                VK_DELETE => {
                    let v = self.items.iter().filter(|i| i.file && self.sel.contains(&i.parse)).map(|i| PathBuf::from(&i.parse)).collect();
                    return Some(Some(Act::Recycle(v)));
                }
                _ => return None,
            },
            _ => return None,
        }
        super::redraw(self.hwnd);
        Some(None)
    }

    /// Seçilenleri `by` kadar kaydırıp en yakın boş hücreye oturtur.
    fn drop_at(&mut self, by: (f32, f32)) {
        let (cols, rows) = self.grid();
        let mut saved = Vec::new();
        for i in &self.items {
            let c = if self.sel.contains(&i.parse) {
                let r = self.rect(i.cell);
                (((r.x + by.0) / self.cell.0).round() as i32, ((r.y + by.1) / self.cell.1).round() as i32)
            } else {
                i.cell
            };
            saved.push((i.parse.clone(), (c.0.clamp(0, cols - 1), c.1.clamp(0, rows - 1))));
        }
        // Bırakılan yer doluysa hiçbir şey yerinden oynamaz.
        let mut seen = HashSet::new();
        if saved.iter().all(|s| seen.insert(s.1)) {
            place(&mut self.items, &saved, cols, rows);
        }
    }

    pub fn paint(&mut self, st: &Style) {
        for i in &self.items {
            self.icons.want(&i.parse);
        }
        let cells: Vec<Rect> = self.items.iter().map(|i| self.rect(i.cell)).collect();
        let (by, band) = match &self.drag {
            Some(Drag::Move(f, true)) => (Some((self.mouse.0 - f.0, self.mouse.1 - f.1)), None),
            Some(Drag::Band(f)) => (None, Some(span(*f, self.mouse))),
            _ => (None, None),
        };
        let (items, sel, icons, wall) = (&self.items, &self.sel, &self.icons, &self.wall);
        let c = unsafe { GetSysColor(COLOR_BACKGROUND) };
        let ok = self.canvas.frame(rgb([c as u8, (c >> 8) as u8, (c >> 16) as u8], 1.0), |c| {
            let (w, h) = c.size();
            if let Some(i) = wall {
                c.image(i, Rect::new(0.0, 0.0, w, h), 0.0, 1.0);
            }
            let draw = |i: &Item, r: Rect, alpha: f32| {
                let icon = Rect::new(r.x + (r.w - ICON) / 2.0, r.y + 6.0, ICON, ICON);
                match icons.get(&i.parse) {
                    Some(img) => c.image(img, icon, 0.0, alpha),
                    None => c.glyph(if i.folder { '\u{E8B7}' } else { '\u{E7C3}' }, icon, 30.0, rgb([255; 3], 0.6 * alpha)),
                }
                let t = Rect::new(r.x + 2.0, r.y + 57.0, r.w - 4.0, r.h - 59.0);
                // Her duvar kâğıdında okunsun: koyu gölge.
                for (dx, dy) in [(0.0, 1.0), (1.0, 1.0), (-1.0, 0.0), (1.0, 0.0)] {
                    c.label(&i.name, Rect { x: t.x + dx, y: t.y + dy, ..t }, 12.0, rgb([0; 3], 0.55 * alpha));
                }
                c.label(&i.name, t, 12.0, rgb([255; 3], alpha));
            };
            for (i, r) in items.iter().zip(&cells) {
                if sel.contains(&i.parse) {
                    c.rect(Rect::new(r.x + 1.0, r.y + 1.0, r.w - 2.0, r.h - 2.0), 6.0, rgb(st.accent, 0.35));
                }
                draw(i, *r, if by.is_some() && sel.contains(&i.parse) { 0.4 } else { 1.0 });
            }
            if let Some((dx, dy)) = by {
                items.iter().zip(&cells).filter(|(i, _)| sel.contains(&i.parse)).for_each(|(i, r)| draw(i, Rect { x: r.x + dx, y: r.y + dy, ..*r }, 0.8));
            }
            if let Some(b) = band {
                c.rect(b, 2.0, rgb(st.accent, 0.25));
            }
        });
        if !ok {
            // Ekran kartı hedefi sıfırlandı (kilit ekranı, masaüstü geçişi): kısa süre sonra yeniden çizilir.
            unsafe { SetTimer(Some(self.hwnd), super::T_DESK, 300, None) };
        }
    }
}

fn open(i: &Item) -> Act {
    if i.file && i.folder { Act::Folder(PathBuf::from(&i.parse)) } else { Act::Launch(i.parse.clone()) }
}

fn span(a: (f32, f32), b: (f32, f32)) -> Rect {
    Rect::new(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs())
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// Duvar kâğıdı ekranı kaplayacak boyutta (Windows'un "Doldur"u); yoksa düz renk kalır.
/// Explorer duvar kâğıdının bir kopyasını saklar: özgün dosya silinmiş ya da taşınmış olabilir.
fn wallpaper(w: u32, h: u32) -> Option<Image2> {
    let mut b = [0u16; 520];
    unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, b.len() as u32, Some(b.as_mut_ptr() as *mut _), Default::default()) }.ok()?;
    let own = win::from_wide(&b);
    if own.is_empty() {
        return None; // düz renk
    }
    let copy = std::path::PathBuf::from(std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\Themes\TranscodedWallpaper");
    win::com_init_sta();
    [own.into(), copy].iter().find_map(|p: &std::path::PathBuf| sys::decode(&std::fs::read(p).ok()?, w, h).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_keep_their_cells_and_new_ones_fill_the_gaps() {
        let it = |p: &str| Item { name: p.into(), parse: p.into(), file: true, folder: false, cell: (0, 0) };
        let mut v = [it("yeni"), it("A"), it("B"), it("uzak")];
        let saved = [("a".to_string(), (0, 0)), ("B".to_string(), (0, 0)), ("uzak".to_string(), (50, 0))];
        place(&mut v, &saved, 3, 2);
        assert_eq!(v.map(|i| i.cell), [(0, 1), (0, 0), (1, 0), (1, 1)], "aynı hücre ve ekran dışı yeniden yerleşir");
    }

    /// Açık Explorer'ı okur (değiştirmez) ve gerçek yerleşim dosyasını yazar: elle çalıştırılır.
    #[test]
    #[ignore]
    fn explorer_layout_can_be_read() {
        win::com_init_sta();
        save_explorer_layout().unwrap();
        assert!(!Layout::load().at.is_empty());
    }

    #[test]
    fn layout_survives_the_file() {
        let l = Layout { cell: (76.0, 100.5), at: vec![(r"C:\a b.txt".into(), (3, 4)), (RECYCLE_BIN.into(), (0, 0))] };
        assert_eq!(Layout::parse(&l.text()), l);
        assert_eq!(Layout::parse("bozuk").cell, (76.0, 100.0));
    }
}
