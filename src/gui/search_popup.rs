//! Gezgin Fare arama penceresi (ADR 0005, 0007, 0008): görev çubuğundaki "Gezgin Ara" düğmesiyle (`--search`)
//! açılan pencere; Windows aramasına dokunmaz. Ana pencereyle aynı egui bağlamını paylaşır; tema kendiliğinden uygulanır, arka plan efekti
//! (Akrilik/Mika) ve panel saydamlığı ana pencereden alınır.
//!
//! - Arama kutusu boşken: Sabitlenenler, Uygulamalar (`shell:AppsFolder`), Son kullanılanlar.
//! - Yazınca: önce eşleşen uygulamalar, sonra tüm bilgisayar dizininden (`engine::index`) dosyalar.
//! - Kısayollar: ↑/↓ seç, Enter aç, Ctrl+Enter ana pencerede konumunu göster, Esc / odak kaybı kapat.
//!   Sağ tık: Sabitle / Sabitlemeyi kaldır.
//! - Neon parıltı ve köşe yarıçapı Ayarlar'dan (`search_neon*`, `search_corner_radius`).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use eframe::egui::{self, pos2, vec2, Color32, CornerRadius, Key, Pos2, Rect, Stroke, StrokeKind, TextureHandle, Vec2, ViewportBuilder, ViewportId};

use crate::engine::fsops::SearchHandle;
use crate::engine::index;
use crate::gui::app::{App, Loc};
use crate::gui::colors::Area;
use crate::gui::search_commands;
use crate::platform::win;

/// Pencere başlığı: görev çubuğunda görünmez, yalnızca pencereyi bulmak için kullanılır.
const TITLE: &str = "Gezgin Fare Arama";
/// Pencere boyutu (nokta).
pub const SIZE: Vec2 = vec2(760.0, 560.0);
/// Satır yüksekliği ve satırdaki simge boyutu (nokta).
const ROW_H: f32 = 44.0;
const ICON: f32 = 22.0;
/// Yazarken gösterilen en fazla uygulama sayısı.
const APP_MATCHES: usize = 6;
/// Boş durumda gösterilen son kullanılan öğe sayısı.
const RECENT_COUNT: usize = 15;

/// Listedeki bir öğe: uygulama, klasör ya da dosya.
#[derive(Clone, Debug, PartialEq)]
struct Item {
    name: String,
    /// İkinci satır: dosyanın klasörü (uygulamada boş).
    sub: String,
    /// Açılacak hedef: dosya yolu ya da `shell:AppsFolder\<kimlik>`.
    target: PathBuf,
    kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    App,
    Dir,
    File,
    /// Sistem komutu, Windows Ayarları sayfası ya da web araması (`search_commands`).
    Cmd,
}

impl Item {
    /// Dosya sistemi yolu için öğe. `is_dir` bilinmiyorsa diske sorulur (yalnızca az sayıda öğe için:
    /// arama sonuçlarında bu bilgi zaten gelir, binlerce sonuçta disk sorgusu donma yaratır).
    fn from_path(p: &Path, is_dir: Option<bool>) -> Self {
        let name = p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string());
        let sub = p.parent().map(|d| d.display().to_string()).unwrap_or_default();
        let dir = is_dir.unwrap_or_else(|| p.is_dir());
        Item { name, sub, target: p.to_path_buf(), kind: if dir { Kind::Dir } else { Kind::File } }
    }
}

/// `shell:AppsFolder\<kimlik>` mi (uygulama hedefi)?
fn is_app(p: &Path) -> bool {
    p.to_string_lossy().starts_with("shell:AppsFolder\\")
}

/// Büyük/küçük harf ve Türkçe İ/ı/I/i farkını siler: `"İ".to_lowercase()` "i" + birleşik nokta (U+0307)
/// verir; nokta atılır, ı da i'ye katlanır.
fn fold(s: &str) -> String {
    search_commands::fold(s)
}

/// Arama penceresinde bir seçim: bu aramada bu hedef kaç kez açıldı (Flow Launcher'ın `UserSelectedRecord` fikri).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SearchPick {
    pub query: String,
    pub target: PathBuf,
    pub count: u32,
}

/// Saklanan en fazla seçim; aşılınca en eskisi düşer.
const PICKS_MAX: usize = 300;

/// `query` aramasında `target` açıldı: sayacını artırır ve en yeniye taşır.
fn record_pick(picks: &mut Vec<SearchPick>, query: &str, target: &Path) {
    let query = fold(query.trim());
    if query.is_empty() {
        return;
    }
    let count = match picks.iter().position(|p| p.query == query && p.target == target) {
        Some(i) => picks.remove(i).count + 1,
        None => 1,
    };
    picks.push(SearchPick { query, target: target.to_path_buf(), count });
    if picks.len() > PICKS_MAX {
        picks.remove(0);
    }
}

/// Hedef başına öne alma puanı: aynı aramada seçildiyse 4×, biri ötekinin başıysa ("rap" / "rapor") 2×, başka bir
/// aramada seçildiyse 1× sayısı.
fn pick_boosts<'a>(picks: &'a [SearchPick], q: &str) -> HashMap<&'a Path, u32> {
    let q = fold(q.trim());
    let mut m: HashMap<&Path, u32> = HashMap::new();
    for p in picks {
        let w = if p.query == q {
            4
        } else if p.query.starts_with(&q) || q.starts_with(&p.query) {
            2
        } else {
            1
        };
        *m.entry(p.target.as_path()).or_default() += w * p.count;
    }
    m
}

// ---------------------------------------------------------------------------
// Uygulama listesi ve simge önbelleği: süreç boyunca bir kez yüklenir, arka planda.

static APPS: Mutex<Option<Vec<Item>>> = Mutex::new(None);
static APPS_LOADING: AtomicBool = AtomicBool::new(false);
/// Önceden çarpılmış RGBA simgeler; `None` = istendi ama yok (henüz ya da hiç).
static ICONS: Mutex<Option<HashMap<PathBuf, Option<(usize, usize, Vec<u8>)>>>> = Mutex::new(None);
static ICON_TX: OnceLock<Mutex<Sender<PathBuf>>> = OnceLock::new();
static ROOT: OnceLock<egui::Context> = OnceLock::new();

/// Uygulama listesi (yüklenmediyse arka planda yüklemeyi başlatır ve boş döner).
fn apps() -> Vec<Item> {
    if let Some(v) = APPS.lock().unwrap().as_ref() {
        return v.clone();
    }
    if !APPS_LOADING.swap(true, Ordering::SeqCst) {
        std::thread::spawn(|| {
            let mut v: Vec<Item> = win::shell_children("shell:AppsFolder")
                .unwrap_or_default()
                .into_iter()
                .filter(|c| !c.name.is_empty())
                .map(|c| Item { name: c.name, sub: String::new(), target: PathBuf::from(format!("shell:AppsFolder\\{}", c.parse)), kind: Kind::App })
                .collect();
            v.sort_by_key(|i| i.name.to_lowercase());
            v.dedup_by(|a, b| a.target == b.target);
            for i in &v {
                request_icon(&i.target);
            }
            *APPS.lock().unwrap() = Some(v);
            if let Some(c) = ROOT.get() {
                c.request_repaint();
            }
        });
    }
    Vec::new()
}

/// Simgeyi (henüz istenmediyse) arka planda yükletir.
fn request_icon(p: &Path) {
    {
        let mut g = ICONS.lock().unwrap();
        let m = g.get_or_insert_with(HashMap::new);
        if m.contains_key(p) {
            return;
        }
        m.insert(p.to_path_buf(), None);
    }
    let tx = ICON_TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<PathBuf>();
        std::thread::spawn(move || {
            win::com_init_sta();
            for p in rx {
                let img = win::shell_image(&p, 32, true);
                ICONS.lock().unwrap().get_or_insert_with(HashMap::new).insert(p, img);
                if let Some(c) = ROOT.get() {
                    c.request_repaint();
                }
            }
        });
        Mutex::new(tx)
    });
    let _ = tx.lock().unwrap().send(p.to_path_buf());
}

// ---------------------------------------------------------------------------
// Pencere durumu

/// Arama penceresinin durumu (`App::search_popup`). Pencere kapalıyken de yaşar: simge dokuları korunur.
#[derive(Default)]
pub struct SearchPopup {
    open: bool,
    close_requested: bool,
    text: String,
    handle: Option<SearchHandle>,
    sel: usize,
    pos: Pos2,
    /// Büyütecin ekran koordinatı (egui noktaları).
    pub(super) anchor: Option<Pos2>,
    /// Pencere en az bir kez odak aldı mı (odak kaybında kapanmak için).
    focused_once: bool,
    /// Çizilen kare sayısı: ilk karelerde odak bilgisi ana pencereden gelir ve güvenilmez.
    frames: u32,
    /// Arka plan efekti/köşe bu açılışta pencereye uygulandı mı.
    styled: bool,
    /// Bu karede klavyeyle (↑/↓/←/→) gezildi mi: seçili satır görünür alana kaydırılır.
    nav: bool,
    /// Açılış anı: ilk anlarda odak kaybı (Windows araması kapanırken odağı başka pencereye verir)
    /// kapatma sebebi sayılmaz.
    opened_at: Option<Instant>,
    /// Odak hiç alınamadıysa, beklemeye başlandığında öndeki pencere: kullanıcı başka bir pencereye
    /// geçerse (bu değişirse) kapanılır.
    unfocused_fg: Option<isize>,
    /// Son kurulan listeler ve onları belirleyen anahtar: liste her karede değil, değişince kurulur.
    cache: Option<(String, Arc<Lists>)>,
    tex: HashMap<PathBuf, TextureHandle>,
}

/// Pencerenin sol üst köşesi (nokta). `work`: çalışma alanı [sol, üst, sağ, alt] nokta cinsinden;
/// `top`: ekranın üst ortası, yoksa görev çubuğunun hemen üstü (Windows araması gibi).
pub fn popup_pos(work: [f32; 4], size: Vec2, top: bool) -> Pos2 {
    let x = (work[0] + work[2]) / 2.0 - size.x / 2.0;
    let y = if top { work[1] + (work[3] - work[1]) * 0.12 } else { work[3] - size.y - 12.0 };
    pos2(x.max(work[0]), y.max(work[1]))
}

/// Bir öğenin sabitleme durumu: sabit değil, aramada sabitli (kaldırılabilir) ya da Gezgin Fare'nin
/// kendi sabitlediği klasör (buradan kaldırılamaz).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Pin {
    No,
    Search,
    Gf,
}

/// Sağ tık menüsü: sabitle / aramadaki sabitlemeyi kaldır; Gezgin Fare'nin sabitlediği klasörlerde pasif.
fn pin_menu(r: &egui::Response, item: &Item, pin: Pin, action: &mut Option<Action>) {
    if item.kind == Kind::Cmd {
        return;
    }
    r.context_menu(|ui| match pin {
        Pin::Gf => {
            ui.add_enabled(false, egui::Button::new("Gezgin Fare'de sabitli"));
        }
        _ => {
            if ui.button(if pin == Pin::Search { "Sabitlemeyi kaldır" } else { "Sabitle" }).clicked() {
                *action = Some(Action::TogglePin(item.target.clone()));
                ui.close();
            }
        }
    });
}

/// Boş arama kutusunda ←/→ sonrası seçim: sabit kutucuklar arasında gezer; uygulamalardan "Son kullanılanlar"
/// sütununa (→) ve geri (←) geçer. Seçim sırası: sabitler, uygulamalar, son kullanılanlar.
fn horizontal(sel: usize, np: usize, na: usize, nr: usize, right: bool) -> usize {
    if sel < np {
        if right { (sel + 1).min(np - 1) } else { sel.saturating_sub(1) }
    } else if sel < np + na {
        if right && nr > 0 { np + na } else { sel }
    } else if !right && na > 0 {
        np
    } else {
        sel
    }
}

/// `show_rows` yalnızca görünen satırları çizer; klavyeyle seçilen satır görünür alanın dışındaysa oraya
/// kaydırır (satır çizilmediği için kendi `scroll_to_me`'si çalışmaz).
fn keep_visible(ui: &egui::Ui, range: &std::ops::Range<usize>, sel: Option<usize>, nav: bool) {
    let Some(s) = sel else { return };
    if !nav || range.contains(&s) {
        return;
    }
    let step = ROW_H + ui.spacing().item_spacing.y;
    let top = ui.max_rect().top() + (s as f32 - range.start as f32) * step;
    ui.scroll_to_rect(Rect::from_min_size(pos2(ui.max_rect().left(), top), vec2(ui.max_rect().width(), ROW_H)), None);
}

/// Pencere kapandıktan sonra `App` üzerinde uygulanacak eylem.
enum Action {
    Open(Item),
    Reveal(PathBuf),
    TogglePin(PathBuf),
    Close,
}

/// Bir karede çizim için gereken, ayarlardan türetilmiş görünüm.
struct Look {
    fill: Color32,
    accent: Color32,
    /// Neon yoğunluğu (0 = kapalı).
    neon: f32,
    radius: u8,
}

/// Bir karede gösterilecek listeler; seçim (`sel`) bunların sırayla birleşimi üzerinde gezer.
struct Lists {
    pins: Vec<Item>,
    apps: Vec<Item>,
    /// Boş durumda son kullanılanlar, yazınca dosya sonuçları.
    rest: Vec<Item>,
}

impl Lists {
    fn len(&self) -> usize {
        self.pins.len() + self.apps.len() + self.rest.len()
    }
    fn get(&self, i: usize) -> Option<&Item> {
        let (p, a) = (self.pins.len(), self.apps.len());
        if i < p {
            self.pins.get(i)
        } else if i < p + a {
            self.apps.get(i - p)
        } else {
            self.rest.get(i - p - a)
        }
    }
}

impl App {
    /// Görev çubuğu düğmesi açık aramayı kapatır, kapalı aramayı açar.
    pub fn toggle_search_popup(&mut self) {
        if self.search_popup.open {
            self.search_popup.close_requested = true;
            self.ctx.request_repaint();
        } else {
            self.open_search_popup(String::new());
        }
    }

    /// Dock isteğinde kullanılan dikdörtgen fiziksel ekran pikselidir.
    pub fn open_search_at_dock(&mut self, anchor: &str) {
        if self.search_popup.open {
            self.toggle_search_popup();
            return;
        }
        let values: Vec<i32> = anchor.split(',').filter_map(|part| part.parse().ok()).collect();
        let [left, top, right, bottom, edge, rest @ ..] = values.as_slice() else {
            self.open_search_popup(String::new());
            return;
        };
        let scale = self.ctx.native_pixels_per_point().unwrap_or(1.0);
        let work = win::work_area_at_cursor().map(|v| v as f32 / scale);
        let bounds = [*left as f32 / scale, *top as f32 / scale, *right as f32 / scale, *bottom as f32 / scale];
        let x = match edge {
            0 => bounds[2] + 10.0,
            1 => bounds[0] - SIZE.x - 10.0,
            _ => (bounds[0] + bounds[2] - SIZE.x) / 2.0,
        };
        let y = match edge {
            0 | 1 => bounds[1],
            2 => bounds[3] + 10.0,
            _ => bounds[1] - SIZE.y - 10.0,
        };
        let (ax, ay) = match rest {
            [ax, ay] => (*ax as f32 / scale, *ay as f32 / scale),
            _ => ((*left + *right) as f32 / (2.0 * scale), (*top + *bottom) as f32 / (2.0 * scale)),
        };
        self.open_search_popup_with_anchor(String::new(), Some(pos2(ax, ay)));
        self.search_popup.pos = pos2(x.clamp(work[0], (work[2] - SIZE.x).max(work[0])), y.clamp(work[1], (work[3] - SIZE.y).max(work[1])));
        self.ctx.request_repaint();
    }

    /// Arama penceresini `text` ile açar (Windows aramasına yazılmış metin; boş olabilir).
    pub fn open_search_popup(&mut self, text: String) {
        self.open_search_popup_with_anchor(text, None);
    }

    fn open_search_popup_with_anchor(&mut self, text: String, anchor: Option<Pos2>) {
        if self.settings.search_liquid_flow || self.settings.search_open_flow {
            crate::shell::search_flow::prewarm();
        }
        let _ = ROOT.set(self.ctx.clone());
        let scale = self.ctx.native_pixels_per_point().unwrap_or(1.0);
        let w = win::work_area_at_cursor().map(|v| v as f32 / scale);
        let p = &mut self.search_popup;
        if p.open {
            // Zaten açık (Windows araması yeniden tetiklendi): metni koru, yalnızca öne getir.
            p.opened_at = Some(Instant::now());
            p.focused_once = false;
            self.ctx.request_repaint();
            return;
        }
        p.open = true;
        p.close_requested = false;
        p.text = text;
        p.pos = popup_pos(w, SIZE, self.settings.search_popup_top);
        p.focused_once = false;
        p.frames = 0;
        p.styled = false;
        p.opened_at = Some(Instant::now());
        p.anchor = anchor.or_else(|| win::search_button_center().or_else(|| {
            // UI Automation düğmeyi bulamazsa görev çubuğundaki tıklama konumunu kullan.
            win::cursor_position().filter(|&(x, y)| {
                (x as f32) < w[0] * scale || (x as f32) >= w[2] * scale
                    || (y as f32) < w[1] * scale || (y as f32) >= w[3] * scale
            })
        }).map(|(x, y)| pos2(x as f32 / scale, y as f32 / scale)));
        if p.anchor.is_none() {
            p.anchor = Some(pos2((w[0] + w[2]) * 0.5, w[3] + 8.0));
        }
        p.unfocused_fg = None;
        p.cache = None;
        restart(p, &self.ctx);
        let _ = apps();
        if self.recent.is_empty() {
            self.load_recent();
        }
        self.ctx.request_repaint();
    }

    /// Boş durumdaki ve arama sırasındaki listeler; girdiler değişmediyse önbellekten.
    fn search_lists(&mut self) -> Arc<Lists> {
        let n_results = self.search_popup.handle.as_ref().map_or(0, |h| h.results.lock().unwrap().len());
        let n_apps = APPS.lock().unwrap().as_ref().map_or(0, |v| v.len());
        let key = format!("{}|{n_results}|{n_apps}|{}|{}|{}", self.search_popup.text, self.recent.len(), self.settings.pinned.len(), self.settings.search_pins.len());
        if let Some((k, l)) = &self.search_popup.cache {
            if *k == key {
                return l.clone();
            }
        }
        let selected = self.search_popup.cache.as_ref()
            .filter(|(old_key, _)| old_key.starts_with(&format!("{}|", self.search_popup.text)))
            .and_then(|(_, lists)| lists.get(self.search_popup.sel))
            .map(|item| item.target.clone());
        let l = Arc::new(self.build_lists());
        if let Some(target) = selected {
            if let Some(index) = l.pins.iter().chain(&l.apps).chain(&l.rest).position(|item| item.target == target) {
                self.search_popup.sel = index;
            }
        }
        self.search_popup.cache = Some((key, l.clone()));
        l
    }

    fn build_lists(&self) -> Lists {
        let q = self.search_popup.text.trim();
        let all_apps = apps();
        if q.is_empty() {
            let mut pins: Vec<Item> = self.settings.pinned.iter().chain(&self.settings.search_pins).map(|p| pin_item(p, &all_apps)).collect();
            let mut seen = HashSet::new();
            pins.retain(|i| seen.insert(i.target.clone()));
            let targets = self.recent_targets.lock().unwrap();
            let rest = self.recent.iter().filter_map(|e| targets.get(&e.path)).take(RECENT_COUNT).map(|t| Item::from_path(t, None)).collect();
            Lists { pins, apps: all_apps, rest }
        } else {
            // Sıra: önce sık seçilenler, sonra ada uyum (dizin sonuçları dizinden zaten uyuma göre gelir).
            let boost = pick_boosts(&self.settings.search_picks, q);
            let fq = fold(q);
            let mut apps: Vec<(u32, u32, Item)> = all_apps
                .into_iter()
                .filter_map(|a| {
                    let s = search_commands::score(&fold(&a.name), "", &fq)?;
                    Some((boost.get(a.target.as_path()).copied().unwrap_or(0), s, a))
                })
                .collect();
            // Sistem komutları ve Ayarlar sayfaları uygulamalarla aynı sütunda, aynı kurallarla.
            for (s, name, target) in search_commands::matches(&fq, fold) {
                let target = PathBuf::from(target);
                apps.push((boost.get(target.as_path()).copied().unwrap_or(0), s, Item { name: name.into(), sub: String::new(), target, kind: Kind::Cmd }));
            }
            apps.sort_by(|a, b| (b.0, b.1).cmp(&(a.0, a.1)));
            let mut apps: Vec<Item> = apps.into_iter().take(APP_MATCHES).map(|t| t.2).collect();
            // Web araması: önekle ("g …", "yt …") yazıldıysa en üstte, değilse en sonda.
            if let Some((name, url, prefixed)) = search_commands::web(q) {
                let item = Item { name, sub: String::new(), target: PathBuf::from(url), kind: Kind::Cmd };
                if prefixed {
                    apps.insert(0, item);
                } else {
                    apps.push(item);
                }
            }
            let mut rest: Vec<Item> = self.search_popup.handle.as_ref().map(|h| h.results.lock().unwrap().iter().map(|e| Item::from_path(&e.path, Some(e.is_dir))).collect()).unwrap_or_default();
            if !boost.is_empty() {
                rest.sort_by_key(|i| std::cmp::Reverse(boost.get(i.target.as_path()).copied().unwrap_or(0)));
            }
            Lists { pins: Vec::new(), apps, rest }
        }
    }

    /// Arama penceresinin ayarlardan türetilen görünümü.
    fn popup_look(&self) -> Look {
        let base = self.settings.area_fill(Area::Popup, self.theme_dark());
        // Arka plan efekti yoksa saydam zemin masaüstünü bulanıklaştırmadan gösterir: okunmaz, opak yap.
        let fill = if self.settings.effective_backdrop().dwm_value() > 1 { base } else { base.to_opaque() };
        Look {
            fill,
            accent: self.accent_color(),
            neon: if self.settings.search_neon { self.settings.search_neon_strength.clamp(0.0, 1.0) } else { 0.0 },
            radius: self.settings.search_corner_radius,
        }
    }

    /// Açıksa arama penceresini çizer ve seçilen eylemi uygular (her karede çağrılır).
    pub fn show_search_popup(&mut self, ctx: &egui::Context) {
        if !self.search_popup.open {
            return;
        }
        let backdrop = self.settings.effective_backdrop();
        let look = self.popup_look();
        let dark = self.theme_dark();
        let lists = self.search_lists();
        let lists = lists.as_ref();
        let mut pinned: HashMap<PathBuf, Pin> = self.settings.pinned.iter().map(|p| (p.clone(), Pin::Gf)).collect();
        for p in &self.settings.search_pins {
            pinned.entry(p.clone()).or_insert(Pin::Search);
        }
        let root = self.ctx.clone();
        let p = &mut self.search_popup;
        let builder = ViewportBuilder::default()
            .with_title(TITLE)
            .with_decorations(false)
            .with_always_on_top()
            .with_resizable(false)
            .with_taskbar(false)
            .with_inner_size(SIZE)
            .with_position(p.pos)
            // İlk kare çizilene kadar siyah görünmesin; arka plan efekti de saydam yüzey ister.
            .with_transparent(true)
            .with_visible(p.styled)
            .with_active(true);
        let mut action = None;
        ctx.show_viewport_immediate(ViewportId::from_hash_of("rf-search-popup"), builder, |ctx, _| {
            if !p.styled {
                let h = win::find_own_window(TITLE);
                if h != 0 {
                    win::style_popup_window(h, backdrop.dwm_value(), dark);
                    win::round_popup_window(h, look.radius);
                    p.styled = true;
                    ctx.request_repaint();
                    let start = crate::shell::search_flow::visible_window(crate::shell::search_flow::START_TITLE);
                    let morphed = win::animations_on() && start != 0 && crate::shell::search_flow::morph(start, h);
                    if !morphed && self.settings.search_open_flow && win::animations_on() && crate::shell::search_flow::can_open() {
                        if let (Some(anchor), Some([left, top, right, bottom])) = (p.anchor, win::window_rect(h)) {
                            let local = anchor - p.pos;
                            let point = (
                                left + (local.x / SIZE.x * (right - left) as f32) as i32,
                                top + (local.y / SIZE.y * (bottom - top) as f32) as i32,
                            );
                            crate::shell::search_flow::play(h, point, true);
                        }
                    }
                }
            }
            action = ui(p, ctx, &root, &look, lists, &pinned);
        });
        let Some(action) = action else { return };
        if !matches!(action, Action::TogglePin(_)) {
            crate::shell::search_flow::cancel_opening(win::find_own_window(TITLE));
        }
        if !matches!(action, Action::TogglePin(_)) && crate::shell::search_flow::visible_window(crate::shell::search_flow::SEARCH_TITLE) != 0 {
            // Pencere hâlâ ekranda: görüntüsünü al, kapanırken saçılsın.
            let h = win::find_own_window(TITLE);
            if h != 0 {
                let pos = self.search_popup.pos;
                if self.settings.search_liquid_flow && win::animations_on() {
                    if let Some(anchor) = self.search_popup.anchor {
                        if let Some([left, top, right, bottom]) = win::window_rect(h) {
                            let local = anchor - pos;
                            let point = (
                                left + (local.x / SIZE.x * (right - left) as f32) as i32,
                                top + (local.y / SIZE.y * (bottom - top) as f32) as i32,
                            );
                            crate::shell::search_flow::play(h, point, false);
                        }
                    }
                } else {
                    self.start_burst(h, Rect::from_min_size(pos, SIZE));
                }
            }
        }
        match action {
            Action::TogglePin(t) => {
                // Gezgin Fare'nin klasör sabitlemesine dokunma; yalnızca aramadaki sabitlemeler.
                if let Some(i) = self.settings.search_pins.iter().position(|x| *x == t) {
                    self.settings.search_pins.remove(i);
                } else if !self.settings.pinned.contains(&t) {
                    self.settings.search_pins.push(t);
                }
                return;
            }
            Action::Close => {}
            Action::Open(item) => {
                record_pick(&mut self.settings.search_picks, &self.search_popup.text, &item.target);
                match item.kind {
                    Kind::App => {
                        if let Err(e) = win::open(&item.target) {
                            self.error(format!("Açılamadı: {e}"));
                        }
                    }
                    Kind::Dir => {
                        self.new_tab(Loc::Dir(item.target));
                        crate::platform::tray::show_main();
                    }
                    Kind::File => self.open_entry(&item.target, false),
                    Kind::Cmd => {
                        let t = item.target.to_string_lossy();
                        let r = if t.starts_with(search_commands::CMD_PREFIX) { search_commands::run(&t) } else { win::open(&item.target) };
                        if let Err(e) = r {
                            self.error(format!("Çalıştırılamadı: {e}"));
                        }
                    }
                }
            }
            Action::Reveal(path) => {
                if let Some(dir) = path.parent().map(|d| d.to_path_buf()) {
                    self.new_tab(Loc::Dir(dir));
                    let a = self.active;
                    self.tabs[a].pending_select = vec![path];
                    crate::platform::tray::show_main();
                }
            }
        }
        self.search_popup.open = false;
        if let Some(h) = self.search_popup.handle.take() {
            h.stop();
        }
    }
}

/// Sabitlenmiş hedefin öğesi (uygulamanın adı uygulama listesinden).
fn pin_item(p: &Path, apps: &[Item]) -> Item {
    if is_app(p) {
        apps.iter().find(|a| a.target == p).cloned().unwrap_or_else(|| Item { name: p.to_string_lossy().rsplit('\\').next().unwrap_or("").to_string(), sub: String::new(), target: p.to_path_buf(), kind: Kind::App })
    } else {
        Item::from_path(p, None)
    }
}

/// Sorguyu (yeniden) başlatır; sonuçlar gelince ana döngü yeniden çizilir.
fn restart(p: &mut SearchPopup, root: &egui::Context) {
    if let Some(h) = p.handle.take() {
        h.stop();
    }
    p.sel = 0;
    if !p.text.trim().is_empty() && index::enabled() {
        let c = root.clone();
        p.handle = Some(index::spawn_query(p.text.clone(), move || c.request_repaint()));
    }
}

/// Simge dokusu (önbellekte yoksa arka planda istenir, gelene kadar `None`).
fn icon(tex: &mut HashMap<PathBuf, TextureHandle>, ctx: &egui::Context, target: &Path) -> Option<TextureHandle> {
    if target.to_string_lossy().starts_with(search_commands::CMD_PREFIX) {
        return None;
    }
    if let Some(t) = tex.get(target) {
        return Some(t.clone());
    }
    let img = ICONS.lock().unwrap().as_ref().and_then(|m| m.get(target).cloned());
    match img {
        None => {
            request_icon(target);
            None
        }
        Some(None) => None,
        Some(Some((w, h, px))) => {
            let t = ctx.load_texture(target.to_string_lossy(), egui::ColorImage::from_rgba_premultiplied([w, h], &px), egui::TextureOptions::LINEAR);
            tex.insert(target.to_path_buf(), t.clone());
            Some(t)
        }
    }
}

/// Vurgu renginde yumuşak parıltı: dışa (`outward`) ya da içe doğru sönen ince çizgiler.
fn glow(painter: &egui::Painter, rect: Rect, radius: u8, color: Color32, strength: f32, outward: bool) {
    if strength <= 0.0 {
        return;
    }
    for i in 0..6 {
        let d = i as f32 * 1.5;
        let a = strength * (1.0 - i as f32 / 6.0).powi(2);
        let r = if outward { rect.expand(d) } else { rect.shrink(d) };
        let cr = if outward { radius.saturating_add(d as u8) } else { radius.saturating_sub(d as u8) };
        painter.rect_stroke(r, CornerRadius::same(cr), Stroke::new(1.5_f32, color.gamma_multiply(a)), StrokeKind::Inside);
    }
}

/// Uygulamalar tek tıklamayla açılır; dosya ve klasörler çift tıklamayla açılır.
fn row(ui: &mut egui::Ui, p: &mut SearchPopup, item: &Item, idx: usize, look: &Look, pin: Pin, action: &mut Option<Action>) {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), egui::Sense::click());
    let selected = idx == p.sel;
    let cr = CornerRadius::same(look.radius.min(12));
    if selected {
        ui.painter().rect_filled(rect, cr, look.accent.gamma_multiply(0.22));
        ui.painter().rect_filled(Rect::from_center_size(pos2(rect.left() + 3.0, rect.center().y), vec2(3.0, 18.0)), CornerRadius::same(2), look.accent);
    } else if r.hovered() {
        ui.painter().rect_filled(rect, cr, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    let icon_rect = Rect::from_center_size(pos2(rect.left() + 12.0 + ICON / 2.0, rect.center().y), vec2(ICON, ICON));
    if let Some(t) = icon(&mut p.tex, ui.ctx(), &item.target) {
        ui.painter().image(t.id(), icon_rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    } else if item.kind == Kind::Cmd {
        // Kabuk simgesi olmayan komutlar için vurgu renginde işaret.
        ui.painter().circle_stroke(icon_rect.center(), ICON * 0.38, Stroke::new(2.0_f32, look.accent));
    }
    let text_x = icon_rect.right() + 10.0;
    let color = ui.visuals().text_color();
    let name = ui.painter().layout_no_wrap(item.name.clone(), egui::FontId::proportional(14.0), color);
    let name_h = name.size().y;
    let name_y = if item.sub.is_empty() { rect.center().y - name_h / 2.0 } else { rect.top() + 5.0 };
    ui.painter().with_clip_rect(rect).galley(pos2(text_x, name_y), name, color);
    if !item.sub.is_empty() {
        let weak = ui.visuals().weak_text_color();
        let sub = ui.painter().layout_no_wrap(item.sub.clone(), egui::FontId::proportional(12.0), weak);
        let x = text_x;
        if x < rect.right() - 20.0 {
            let clip = Rect::from_min_max(pos2(x, rect.top()), pos2(rect.right() - 8.0, rect.bottom()));
            let y = name_y + name_h + 1.0;
            ui.painter().with_clip_rect(clip).galley(pos2(x, y), sub, weak);
        }
    }
    // `p.nav`: ok tuşları `ui()` başında tüketildiği için `key_pressed` burada hep false olurdu.
    if selected && p.nav {
        r.scroll_to_me(None);
    }
    if r.clicked() {
        p.sel = idx;
        if item.kind == Kind::App || r.double_clicked() {
            *action = Some(Action::Open(item.clone()));
        }
    }
    pin_menu(&r, item, pin, action);
}

/// Sabitlenen öğe kutucuğu: büyük simge ve altında ad.
fn tile(ui: &mut egui::Ui, p: &mut SearchPopup, item: &Item, idx: usize, look: &Look, pin: Pin, action: &mut Option<Action>) {
    let (rect, r) = ui.allocate_exact_size(vec2(84.0, 76.0), egui::Sense::click());
    let cr = CornerRadius::same(look.radius);
    if idx == p.sel {
        ui.painter().rect_filled(rect, cr, look.accent.gamma_multiply(0.22));
        glow(ui.painter(), rect, look.radius, look.accent, look.neon, false);
    } else if r.hovered() {
        ui.painter().rect_filled(rect, cr, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    let ir = Rect::from_center_size(pos2(rect.center().x, rect.top() + 24.0), vec2(32.0, 32.0));
    if let Some(t) = icon(&mut p.tex, ui.ctx(), &item.target) {
        ui.painter().image(t.id(), ir, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }
    let color = ui.visuals().text_color();
    let name = ui.painter().layout(item.name.clone(), egui::FontId::proportional(12.0), color, rect.width() - 8.0);
    let clip = Rect::from_min_max(pos2(rect.left() + 4.0, ir.bottom() + 4.0), rect.max);
    let x = rect.center().x - name.size().x / 2.0;
    ui.painter().with_clip_rect(clip).galley(pos2(x, ir.bottom() + 4.0), name, color);
    if r.clicked() {
        p.sel = idx;
        if item.kind == Kind::App || r.double_clicked() {
            *action = Some(Action::Open(item.clone()));
        }
    }
    pin_menu(&r, item, pin, action);
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(10.0);
    ui.label(egui::RichText::new(text.to_uppercase()).size(11.0).strong().color(ui.visuals().weak_text_color()));
    ui.add_space(5.0);
}

/// Açılıştan sonra odak kaybının sayılmadığı süre: düğmeye basınca odak bir an başka pencerede kalabilir;
/// bu süre içinde pencere yeniden öne getirilir.
const FOCUS_GRACE: Duration = Duration::from_millis(800);

fn ui(p: &mut SearchPopup, ctx: &egui::Context, root: &egui::Context, look: &Look, lists: &Lists, pinned: &HashMap<PathBuf, Pin>) -> Option<Action> {
    // Kapanma kararı verilse de bu kare tam çizilir: kapanış animasyonu ekrandaki görüntüyü kullanır,
    // boş kare gösterilirse pikseller siyah çıkar. Karar en sonda döndürülür.
    let mut early = if p.close_requested { Some(Action::Close) } else { None };
    p.frames += 1;
    let age = p.opened_at.map_or(Duration::ZERO, |t| t.elapsed());
    // Açıkken girdi gecikmeden işlensin (tepsideyken çizim döngüsü kendiliğinden uyanmaz).
    ctx.request_repaint_after(Duration::from_millis(250));
    // Odak doğrudan Windows'tan okunur: egui'nin ikinci pencere için bildirdiği odak güvenilir değil
    // (ADR 0006: her açılış 2 sn sonra kapanıyordu).
    let me = win::find_own_window(TITLE);
    if p.styled && me != 0 && !unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(windows::Win32::Foundation::HWND(me as *mut _)) }.as_bool() && !crate::shell::search_flow::opening(me) {
        return Some(Action::Close);
    }
    let fg = win::foreground_window();
    if crate::shell::search_flow::opening(me) {
        ctx.request_repaint_after(Duration::from_millis(16));
    } else if me != 0 && fg == me {
        if age >= FOCUS_GRACE {
            p.focused_once = true;
        }
    } else if age < FOCUS_GRACE {
        // Yeni açıldı: kapanma, öne getirmeyi dene.
        win::bring_to_front(me);
        ctx.request_repaint_after(Duration::from_millis(50));
    } else if win::is_taskbar(fg) {
        // Görev çubuğuna basıldı (ör. açıkken Gezgin Ara düğmesinin kendisine): kapanma. Düğmenin isteği gelince
        // pencere yeniden öne gelir; kullanıcı başka bir uygulamaya geçerse aşağıdaki kurallarla kapanır.
    } else if p.focused_once {
        early = Some(Action::Close);
    } else {
        // Windows ön plan kilidi öne getirmeyi reddetti: pencere görünür, kullanıcı tıklayınca odak alır.
        // O zamana kadar açık kal; kullanıcı başka bir pencereye geçerse kapan.
        let waiting_on = *p.unfocused_fg.get_or_insert(fg);
        if fg != waiting_on {
            early = Some(Action::Close);
        }
    }
    if age < FOCUS_GRACE {
        ctx.request_repaint_after(Duration::from_millis(50));
    }
    let esc = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
    if ctx.input(|i| i.viewport().close_requested()) || esc {
        early = early.or(Some(Action::Close));
    }
    let n = lists.len();
    let down = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::ArrowDown));
    let up = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::ArrowUp));
    if down && n > 0 {
        p.sel = (p.sel + 1).min(n - 1);
    }
    if up {
        p.sel = p.sel.saturating_sub(1);
    }
    // ←/→ yalnızca arama kutusu boşken: yazarken metin imlecini oynatır.
    let (left, right) = if p.text.is_empty() {
        (ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::ArrowLeft)), ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::ArrowRight)))
    } else {
        (false, false)
    };
    if left || right {
        p.sel = horizontal(p.sel, lists.pins.len(), lists.apps.len(), lists.rest.len(), right);
    }
    p.nav = down || up || left || right;
    let reveal = ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, Key::Enter));
    let open = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
    if let Some(item) = lists.get(p.sel) {
        if reveal && !matches!(item.kind, Kind::App | Kind::Cmd) {
            early = early.or(Some(Action::Reveal(item.target.clone())));
        }
        if open {
            early = early.or(Some(Action::Open(item.clone())));
        }
    }
    let mut action = None;
    let frame = egui::Frame::new().fill(look.fill).corner_radius(CornerRadius::same(look.radius)).inner_margin(20.0);
    egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
        glow(ui.painter(), ctx.screen_rect(), look.radius, look.accent, look.neon * 0.8, false);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Gezgin Ara").size(21.0).strong());
            ui.add_space(4.0);
            ui.label(egui::RichText::new("DOSYA GEZGİNİ").size(10.0).strong().color(look.accent));
        });
        ui.add_space(10.0);
        // Arama alanı ve büyüteç simgesi
        let box_rect = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 48.0));
        let radius = CornerRadius::same(look.radius.min(16));
        ui.painter().rect_filled(box_rect, radius, ui.visuals().extreme_bg_color);
        let center = pos2(box_rect.left() + 22.0, box_rect.center().y - 2.0);
        ui.painter().circle_stroke(center, 6.5, Stroke::new(2.0_f32, look.accent));
        ui.painter().line_segment([center + vec2(5.0, 5.0), center + vec2(10.0, 10.0)], Stroke::new(2.0_f32, look.accent));
        let edit = egui::TextEdit::singleline(&mut p.text)
            .hint_text("Uygulama, dosya ya da klasör ara…")
            .font(egui::FontId::proportional(17.0))
            .margin(vec2(44.0, 13.0))
            .desired_width(f32::INFINITY)
            .frame(false);
        let er = ui.add(edit);
        ui.painter().rect_stroke(box_rect, radius, Stroke::new(1.0_f32, look.accent.gamma_multiply(0.65)), StrokeKind::Inside);
        if !er.has_focus() && !p.focused_once {
            er.request_focus();
        }
        if er.changed() {
            restart(p, root);
        }
        ui.add_space(6.0);
        let y = ui.cursor().min.y;
        ui.painter().line_segment([pos2(box_rect.left(), y), pos2(box_rect.right(), y)], Stroke::new(1.0_f32, look.accent.gamma_multiply(0.22)));
        let np = lists.pins.len();
        let na = lists.apps.len();
        let pin_of = |t: &Path| pinned.get(t).copied().unwrap_or(Pin::No);
        if p.text.trim().is_empty() {
            if np > 0 {
                heading(ui, "Sabitlenenler");
                egui::ScrollArea::horizontal().id_salt("pins").show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (i, item) in lists.pins.iter().enumerate() {
                            tile(ui, p, item, i, look, pin_of(&item.target), &mut action);
                        }
                    });
                });
            }
            ui.columns(2, |cols| {
                heading(&mut cols[0], "Uygulamalar");
                if na == 0 {
                    cols[0].weak("Yükleniyor…");
                }
                let sel_app = p.sel.checked_sub(np).filter(|i| *i < na);
                let nav = p.nav;
                egui::ScrollArea::vertical().id_salt("apps").auto_shrink(false).show_rows(&mut cols[0], ROW_H, na, |ui, range| {
                    keep_visible(ui, &range, sel_app, nav);
                    for i in range {
                        let item = &lists.apps[i];
                        row(ui, p, item, np + i, look, pin_of(&item.target), &mut action);
                    }
                });
                heading(&mut cols[1], "Son kullanılanlar");
                egui::ScrollArea::vertical().id_salt("recent").auto_shrink(false).show(&mut cols[1], |ui| {
                    if lists.rest.is_empty() {
                        ui.weak("Henüz yok.");
                    }
                    for (i, item) in lists.rest.iter().enumerate() {
                        row(ui, p, item, np + na + i, look, pin_of(&item.target), &mut action);
                    }
                });
            });
            return;
        }
        if na > 0 {
            heading(ui, "Uygulamalar ve komutlar");
            for (i, item) in lists.apps.iter().enumerate() {
                row(ui, p, item, i, look, pin_of(&item.target), &mut action);
            }
        }
        heading(ui, "Dosyalar");
        if !index::enabled() {
            ui.weak("Tüm bilgisayar dizini kapalı. Gezgin Fare > Ayarlar > Arama bölümünden açabilirsiniz.");
            return;
        }
        let total = p.handle.as_ref().map(|h| h.total.load(Ordering::Relaxed)).unwrap_or(0);
        ui.weak(format!("{total} sonuç · Enter: aç · Ctrl+Enter: konumunu göster · Esc: kapat"));
        let sel_file = p.sel.checked_sub(na).filter(|i| *i < lists.rest.len());
        let nav = p.nav;
        egui::ScrollArea::vertical().id_salt("files").auto_shrink(false).show_rows(ui, ROW_H, lists.rest.len(), |ui, range| {
            keep_visible(ui, &range, sel_file, nav);
            for i in range {
                let item = &lists.rest[i];
                row(ui, p, item, na + i, look, pin_of(&item.target), &mut action);
            }
        });
    });
    early.or(action)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popup_sits_above_taskbar_or_near_top_center() {
        let work = [0.0, 0.0, 1920.0, 1032.0];
        let size = vec2(640.0, 440.0);
        assert_eq!(popup_pos(work, size, false), pos2(640.0, 1032.0 - 440.0 - 12.0));
        assert_eq!(popup_pos(work, size, true), pos2(640.0, 1032.0 * 0.12));
        // Pencere ekrandan büyükse çalışma alanının sol üstüne yaslanır.
        assert_eq!(popup_pos([100.0, 50.0, 400.0, 300.0], size, false), pos2(100.0, 50.0));
    }

    #[test]
    fn horizontal_moves_between_pins_and_columns() {
        // 3 sabit, 5 uygulama, 4 son kullanılan: sıra 0-2 sabit, 3-7 uygulama, 8-11 son kullanılan
        assert_eq!(horizontal(0, 3, 5, 4, true), 1);
        assert_eq!(horizontal(2, 3, 5, 4, true), 2); // son kutucukta kalır
        assert_eq!(horizontal(1, 3, 5, 4, false), 0);
        assert_eq!(horizontal(5, 3, 5, 4, true), 8); // uygulamadan ilk son kullanılana
        assert_eq!(horizontal(10, 3, 5, 4, false), 3); // son kullanılandan ilk uygulamaya
        assert_eq!(horizontal(5, 3, 5, 0, true), 5); // son kullanılan yoksa yerinde
        assert_eq!(horizontal(0, 0, 5, 4, false), 0); // sabit yok
    }

    #[test]
    fn picks_count_move_to_newest_and_boost_by_query() {
        let mut picks = Vec::new();
        let (a, b) = (Path::new(r"C:\a.txt"), Path::new(r"C:\b.txt"));
        record_pick(&mut picks, " Rapor ", a);
        record_pick(&mut picks, "rapor", b);
        record_pick(&mut picks, "RAPOR", a);
        record_pick(&mut picks, "", a);
        assert_eq!(picks.len(), 2, "boş arama kaydedilmez; aynı arama+hedef birleşir");
        assert_eq!((picks[1].target.as_path(), picks[1].count), (a, 2), "en yenisi sonda");
        let m = pick_boosts(&picks, "rapor");
        assert_eq!((m[a], m[b]), (8, 4));
        assert_eq!(pick_boosts(&picks, "rap")[a], 4, "yazarken baş eşleşmesi de sayılır");
        assert_eq!(pick_boosts(&picks, "fatura")[a], 2);
        for i in 0..PICKS_MAX + 5 {
            record_pick(&mut picks, &format!("q{i}"), a);
        }
        assert_eq!(picks.len(), PICKS_MAX);
    }

    #[test]
    fn selection_walks_pins_then_apps_then_rest() {
        let it = |n: &str| Item { name: n.into(), sub: String::new(), target: PathBuf::from(n), kind: Kind::File };
        let l = Lists { pins: vec![it("p")], apps: vec![it("a1"), it("a2")], rest: vec![it("r")] };
        let names: Vec<_> = (0..l.len()).map(|i| l.get(i).unwrap().name.clone()).collect();
        assert_eq!(names, ["p", "a1", "a2", "r"]);
        assert!(l.get(4).is_none());
    }

    #[test]
    fn app_match_ignores_case_including_turkish() {
        assert!(fold("Hesap Makinesi").contains(&fold("makine")));
        assert!(fold("İnternet Seçenekleri").contains(&fold("internet")));
        assert!(fold("Işık").contains(&fold("işik")));
        assert!(is_app(Path::new("shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App")));
        assert!(!is_app(Path::new("C:\\Windows")));
    }
}
