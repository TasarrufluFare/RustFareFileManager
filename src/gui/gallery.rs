//! Galeri: Windows 11 Gezgini'ndeki gibi koleksiyon klasörlerindeki fotoğraf ve
//! videoları tarihe göre (ay ay) gruplanmış, iki yana yaslı bir ızgarada gösterir.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering as AO};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use chrono::Datelike;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, RichText, Sense};

use crate::gui::app::{Action, App, DragPaths, Loc};
use crate::engine::fsops::{self, Entry};
use crate::gui::icons::IconKey;
use crate::platform::win;

pub const IMAGE_EXT: &[&str] = &[
    "jpg", "jpeg", "jfif", "png", "gif", "bmp", "webp", "heic", "heif", "avif", "tif", "tiff", "jxr", "jxl", "dng", "cr2",
    "cr3", "nef", "arw", "orf", "rw2", "raf",
];
pub const VIDEO_EXT: &[&str] = &["mp4", "mov", "m4v", "avi", "mkv", "wmv", "3gp", "webm", "mts", "m2ts"];

const MONTHS: [&str; 12] =
    ["Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim", "Kasım", "Aralık"];

#[derive(Clone, Debug)]
pub struct GalleryItem {
    pub path: PathBuf,
    pub name: String,
    pub date: SystemTime,
    pub size: u64,
    /// Görüntü dosyası başlığından okunan boyut (EXIF döndürmesi hariç).
    pub dims: Option<(u32, u32)>,
    #[allow(dead_code)]
    pub video: bool,
}

pub struct Gallery {
    pub found: Arc<Mutex<Vec<GalleryItem>>>,
    pub scanning: Arc<AtomicBool>,
    pub cancel: Arc<AtomicBool>,
    pub seen: usize,
    /// Tarihe göre (yeniden eskiye) sıralı öğeler.
    pub items: Vec<GalleryItem>,
    pub folders: Vec<PathBuf>,
    /// Küçük resimden öğrenilen gerçek en/boy oranı (döndürülmüş fotoğraflar için).
    pub aspects: HashMap<PathBuf, f32>,
    pub scroll_to: Option<f32>,
}

impl Gallery {
    pub fn start(folders: Vec<PathBuf>, ctx: &egui::Context) -> Self {
        let found = Arc::new(Mutex::new(Vec::new()));
        let scanning = Arc::new(AtomicBool::new(true));
        let cancel = Arc::new(AtomicBool::new(false));
        let (f2, s2, c2, ctx2, dirs) = (found.clone(), scanning.clone(), cancel.clone(), ctx.clone(), folders.clone());
        std::thread::spawn(move || {
            let mut batch = Vec::new();
            let mut seen_paths: HashSet<PathBuf> = HashSet::new();
            let mut last = std::time::Instant::now();
            for root in dirs {
                for e in walkdir::WalkDir::new(&root).into_iter().filter_entry(|e| !is_hidden_dir(e)).flatten() {
                    if c2.load(AO::Relaxed) {
                        break;
                    }
                    if !e.file_type().is_file() {
                        continue;
                    }
                    let name = e.file_name().to_string_lossy().to_string();
                    let ext = fsops::ext_of(&name);
                    let video = VIDEO_EXT.contains(&ext.as_str());
                    if !video && !IMAGE_EXT.contains(&ext.as_str()) {
                        continue;
                    }
                    if !seen_paths.insert(e.path().to_path_buf()) {
                        continue; // çakışan koleksiyon klasörleri
                    }
                    let Ok(md) = e.metadata() else { continue };
                    let date = md.modified().or_else(|_| md.created()).unwrap_or(SystemTime::UNIX_EPOCH);
                    let dims = if video {
                        None
                    } else {
                        imagesize::size(e.path()).ok().map(|s| (s.width as u32, s.height as u32))
                    };
                    batch.push(GalleryItem { path: e.path().to_path_buf(), name, date, size: md.len(), dims, video });
                    if last.elapsed().as_millis() > 250 {
                        f2.lock().unwrap().append(&mut batch);
                        last = std::time::Instant::now();
                        ctx2.request_repaint();
                    }
                }
            }
            f2.lock().unwrap().append(&mut batch);
            s2.store(false, AO::Relaxed);
            ctx2.request_repaint();
        });
        Self { found, scanning, cancel, seen: 0, items: Vec::new(), folders, aspects: HashMap::new(), scroll_to: None }
    }

    /// Tarayıcıdan gelen yeni öğeleri alır. Değişiklik olduysa true.
    pub fn poll(&mut self) -> bool {
        let n = self.found.lock().unwrap().len();
        let done = !self.scanning.load(AO::Relaxed);
        if n == self.seen {
            return false;
        }
        // Tarama sürerken sık sıralamayı önlemek için en az 300 yeni öğe veya bitiş beklenir.
        if !done && n - self.seen < 300 && self.seen > 0 {
            return false;
        }
        self.seen = n;
        let mut v = self.found.lock().unwrap().clone();
        v.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.name.cmp(&b.name)));
        self.items = v;
        true
    }

    pub fn stop(&self) {
        self.cancel.store(true, AO::Relaxed);
    }

    pub fn entries(&self, filter: Option<&Path>) -> Vec<Entry> {
        self.items
            .iter()
            .filter(|g| filter.is_none_or(|f| fsops::is_inside(&g.path, f)))
            .map(|g| Entry {
                ext: fsops::ext_of(&g.name),
                path: g.path.clone(),
                name: g.name.clone(),
                is_dir: false,
                size: g.size,
                modified: Some(g.date),
                created: None,
                accessed: None,
                attrs: 0,
                is_link: false,
                virt: false,
            })
            .collect()
    }

    fn aspect(&self, e: &Entry, video: bool) -> f32 {
        if let Some(a) = self.aspects.get(&e.path) {
            return *a;
        }
        if video {
            return 16.0 / 9.0;
        }
        match self.items.iter().find(|g| g.path == e.path).and_then(|g| g.dims) {
            Some((w, h)) if w > 0 && h > 0 => (w as f32 / h as f32).clamp(0.25, 4.0),
            _ => 4.0 / 3.0,
        }
    }
}

fn is_hidden_dir(e: &walkdir::DirEntry) -> bool {
    if e.depth() == 0 || !e.file_type().is_dir() {
        return false;
    }
    let n = e.file_name().to_string_lossy();
    if n.starts_with('.') || n.starts_with('$') {
        return true;
    }
    e.metadata().map(|m| {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & fsops::ATTR_HIDDEN != 0
    }).unwrap_or(false)
}

pub fn is_gallery(loc: &Loc) -> bool {
    matches!(loc, Loc::Shell(p, _) if p.eq_ignore_ascii_case(win::GALLERY_PARSE))
}

fn month_label(t: SystemTime) -> (i32, u32, String) {
    let d: chrono::DateTime<chrono::Local> = t.into();
    (d.year(), d.month(), format!("{} {}", MONTHS[d.month0() as usize], d.year()))
}

/// Yerleşim: başlıklar ve öğe dikdörtgenleri (içerik koordinatlarında).
struct GLayout {
    headers: Vec<(Rect, String, i32)>,
    cells: Vec<Rect>,
    height: f32,
}

impl App {
    pub fn gallery_folders(&self) -> Vec<PathBuf> {
        // Test/geliştirme: RUSTFARE_GALLERY_FOLDERS=klasör1;klasör2 koleksiyonu geçersiz kılar.
        if let Ok(v) = std::env::var("RUSTFARE_GALLERY_FOLDERS") {
            return v.split(';').filter(|s| !s.is_empty()).map(PathBuf::from).collect();
        }
        if self.settings.gallery_folders.is_empty() {
            win::pictures_library_folders()
        } else {
            self.settings.gallery_folders.clone()
        }
    }

    /// Galeri taramasını başlatır (gerekirse yeniden).
    pub fn ensure_gallery(&mut self, force: bool) {
        let folders = self.gallery_folders();
        let same = self.gallery.as_ref().is_some_and(|g| g.folders == folders);
        if same && !force {
            return;
        }
        if let Some(g) = &self.gallery {
            g.stop();
        }
        let mut g = Gallery::start(folders, &self.ctx);
        if let Some(old) = self.gallery.take() {
            g.aspects = old.aspects;
        }
        self.gallery = Some(g);
    }

    pub fn gallery_entries(&self) -> Vec<Entry> {
        match &self.gallery {
            Some(g) => g.entries(self.gallery_filter.as_deref()),
            None => Vec::new(),
        }
    }

    /// Her karede: yeni bulunan öğeleri galeri sekmelerine aktar.
    pub fn poll_gallery(&mut self) {
        let changed = self.gallery.as_mut().is_some_and(|g| g.poll());
        if changed {
            for i in 0..self.tabs.len() {
                if is_gallery(&self.tabs[i].loc) {
                    self.rebuild_items(i);
                }
            }
        }
        if self.gallery.as_ref().is_some_and(|g| g.scanning.load(AO::Relaxed)) {
            self.ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
    }

    fn gallery_layout(&self, entries: &[Entry], width: f32, target_h: f32) -> GLayout {
        let g = self.gallery.as_ref();
        let gap = 4.0;
        let mut headers = Vec::new();
        let mut cells = vec![Rect::NOTHING; entries.len()];
        let mut y = 0.0;
        let mut i = 0;
        while i < entries.len() {
            // Aynı aya ait öğe aralığı
            let (yr, mo, label) = month_label(entries[i].modified.unwrap_or(SystemTime::UNIX_EPOCH));
            let mut j = i;
            while j < entries.len() {
                let (y2, m2, _) = month_label(entries[j].modified.unwrap_or(SystemTime::UNIX_EPOCH));
                if (y2, m2) != (yr, mo) {
                    break;
                }
                j += 1;
            }
            headers.push((Rect::from_min_size(pos2(0.0, y), vec2(width, 44.0)), label, yr));
            y += 44.0;
            // İki yana yaslı satırlar
            let mut k = i;
            while k < j {
                let mut row = Vec::new();
                let mut w_sum = 0.0;
                while k < j {
                    let video = VIDEO_EXT.contains(&entries[k].ext.as_str());
                    let a = g.map(|g| g.aspect(&entries[k], video)).unwrap_or(4.0 / 3.0);
                    row.push((k, a));
                    w_sum += a * target_h;
                    k += 1;
                    if w_sum + gap * (row.len() as f32 - 1.0) >= width {
                        break;
                    }
                }
                let gaps = gap * (row.len() as f32 - 1.0);
                let full = w_sum + gaps >= width;
                let h = if full { ((width - gaps) / (w_sum / target_h)).min(target_h * 1.6) } else { target_h };
                let mut x = 0.0;
                for (idx, a) in row {
                    let w = a * h;
                    cells[idx] = Rect::from_min_size(pos2(x, y), vec2(w, h));
                    x += w + gap;
                }
                y += h + gap;
            }
            y += 8.0;
            i = j;
        }
        GLayout { headers, cells, height: y + 16.0 }
    }

    pub fn draw_gallery(&mut self, ui: &mut egui::Ui) {
        let a = self.active;
        self.ensure_gallery(false);

        // --- Üst çubuk: koleksiyon, klasör ekle/kaldır, boyut
        egui::Frame::new().inner_margin(egui::Margin::symmetric(12, 6)).show(ui, |ui| {
            ui.horizontal(|ui| {
                let folders = self.gallery.as_ref().map(|g| g.folders.clone()).unwrap_or_default();
                let label = match &self.gallery_filter {
                    Some(f) => f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| f.display().to_string()),
                    None => "Tüm koleksiyon".into(),
                };
                ui.label(RichText::new("Koleksiyon:").weak());
                let mut new_filter = None;
                egui::ComboBox::from_id_salt("gallery_coll").selected_text(label).width(200.0).show_ui(ui, |ui| {
                    if ui.selectable_label(self.gallery_filter.is_none(), "Tüm koleksiyon").clicked() {
                        new_filter = Some(None);
                    }
                    for f in &folders {
                        let n = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| f.display().to_string());
                        let sel = self.gallery_filter.as_ref() == Some(f);
                        if ui.selectable_label(sel, n).on_hover_text(f.display().to_string()).clicked() {
                            new_filter = Some(Some(f.clone()));
                        }
                    }
                });
                if let Some(f) = new_filter {
                    self.gallery_filter = f;
                    self.rebuild_items(a);
                }
                ui.menu_button("Koleksiyonu yönet", |ui| {
                    if ui.button("Klasör ekle…").clicked() {
                        if let Some(p) = win::pick_folder("Galeriye klasör ekle") {
                            let mut list = self.gallery_folders();
                            if !list.iter().any(|x| fsops::same_path(x, &p)) {
                                list.push(p);
                            }
                            self.settings.gallery_folders = list;
                            self.ensure_gallery(true);
                        }
                    }
                    ui.separator();
                    for f in folders.clone() {
                        if ui.button(format!("Kaldır: {}", f.display())).clicked() {
                            let mut list = self.gallery_folders();
                            list.retain(|x| !fsops::same_path(x, &f));
                            self.settings.gallery_folders = list;
                            if self.gallery_filter.as_ref() == Some(&f) {
                                self.gallery_filter = None;
                            }
                            self.ensure_gallery(true);
                        }
                    }
                    ui.separator();
                    if ui.button("Resimler kitaplığına döndür").clicked() {
                        self.settings.gallery_folders.clear();
                        self.gallery_filter = None;
                        self.ensure_gallery(true);
                    }
                });
                if let Some(g) = &self.gallery {
                    if g.scanning.load(AO::Relaxed) {
                        ui.spinner();
                        ui.weak(format!("Taranıyor… {} öğe", g.found.lock().unwrap().len()));
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(egui::Slider::new(&mut self.settings.gallery_size, 90.0..=360.0).show_value(false))
                        .on_hover_text("Küçük resim boyutu (Ctrl + fare tekerleği)");
                    ui.weak("Boyut");
                });
            });
        });
        ui.separator();

        // Ctrl + tekerlek: boyut
        let (zoom, ctrl) = ui.input(|i| (i.raw_scroll_delta.y, i.modifiers.ctrl));
        if ctrl && zoom != 0.0 && ui.rect_contains_pointer(ui.max_rect()) {
            self.settings.gallery_size = (self.settings.gallery_size * if zoom > 0.0 { 1.1 } else { 0.9 }).clamp(90.0, 360.0);
        }

        let entries = self.tabs[a].items.clone();
        if entries.is_empty() {
            let scanning = self.gallery.as_ref().is_some_and(|g| g.scanning.load(AO::Relaxed));
            ui.add_space(50.0);
            ui.vertical_centered(|ui| {
                if scanning {
                    ui.spinner();
                } else {
                    ui.label(RichText::new("Galeride fotoğraf yok").size(18.0));
                    ui.add_space(4.0);
                    ui.weak("Koleksiyona fotoğraf klasörleri ekleyin: \"Koleksiyonu yönet > Klasör ekle…\"");
                }
            });
            return;
        }

        // Sağda yıl zaman çizelgesi için yer bırak
        let timeline_w = 56.0;
        let pad = 12.0;
        let full = ui.available_rect_before_wrap();
        let width = (full.width() - timeline_w - 2.0 * pad).max(200.0);
        let target_h = self.settings.gallery_size;
        let lay = self.gallery_layout(&entries, width, target_h);
        {
            let t = &mut self.tabs[a];
            t.grid_cols = ((width / (target_h * 1.33)).round() as usize).max(1);
            t.grid_rows_visible = ((full.height() / target_h) as usize).max(1);
            t.column_major = false;
        }

        let main_rect = Rect::from_min_max(full.min, pos2(full.right() - timeline_w, full.bottom()));
        let tl_rect = Rect::from_min_max(pos2(full.right() - timeline_w, full.top()), full.max);
        let mut main_ui = ui.new_child(egui::UiBuilder::new().max_rect(main_rect));
        let mut scroll = egui::ScrollArea::vertical().id_salt(("gallery", a)).auto_shrink([false, false]);
        if let Some(y) = self.gallery.as_mut().and_then(|g| g.scroll_to.take()) {
            scroll = scroll.vertical_scroll_offset(y);
        }
        let mods = main_ui.input(|i| i.modifiers);
        let mut visible_year = None;
        let out = scroll.show_viewport(&mut main_ui, |ui, vp| {
            ui.set_min_size(vec2(width + 2.0 * pad, lay.height));
            let origin = ui.max_rect().min + vec2(pad, 0.0);
            let ov = origin.to_vec2();
            let vis = ui.visuals().clone();
            let accent = vis.selection.stroke.color;
            let bg = ui.interact(Rect::from_min_size(ui.max_rect().min, vec2(width + 2.0 * pad, lay.height.max(vp.height()))), ui.id().with("gbg"), Sense::click());

            for (r, label, yr) in &lay.headers {
                if r.max.y >= vp.min.y && r.min.y <= vp.max.y {
                    ui.painter().text(r.translate(ov).left_center() + vec2(0.0, 6.0), Align2::LEFT_CENTER, label, FontId::proportional(17.0), vis.strong_text_color());
                }
                if r.min.y <= vp.min.y + 60.0 {
                    visible_year = Some(*yr);
                }
            }
            let mut item_hovered = false;
            for (i, cell) in lay.cells.iter().enumerate() {
                if cell.max.y < vp.min.y || cell.min.y > vp.max.y {
                    continue;
                }
                let e = &entries[i];
                let rect = cell.translate(ov);
                let resp = ui.interact(rect, ui.id().with(("gi", &e.path)), Sense::CLICK | Sense::DRAG);
                item_hovered |= resp.hovered();
                let size = if target_h > 220.0 { 512 } else { 256 };
                let key = IconKey::Thumb { path: e.path.clone(), size };
                let tex = self.icons.get(&key);
                match tex {
                    Some(t) => {
                        // Gerçek en/boy oranını öğren (EXIF döndürmesi vb.)
                        if let Some(m) = ui.ctx().tex_manager().read().meta(t).map(|m| m.size) {
                            let ar = m[0] as f32 / m[1].max(1) as f32;
                            if let Some(g) = self.gallery.as_mut() {
                                let cur = g.aspects.get(&e.path).copied();
                                if cur.is_none_or(|c| (c - ar).abs() > 0.02) && (rect.width() / rect.height() - ar).abs() > 0.03 {
                                    g.aspects.insert(e.path.clone(), ar);
                                    ui.ctx().request_repaint();
                                }
                            }
                        }
                        let shape = egui::epaint::RectShape::filled(rect, 4.0, Color32::WHITE).with_texture(t, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)));
                        ui.painter().add(shape);
                    }
                    None => {
                        ui.painter().rect_filled(rect, 4.0, vis.faint_bg_color.gamma_multiply(2.0));
                    }
                }
                if VIDEO_EXT.contains(&e.ext.as_str()) {
                    let c = pos2(rect.left() + 18.0, rect.bottom() - 18.0);
                    ui.painter().circle_filled(c, 12.0, Color32::from_black_alpha(140));
                    ui.painter().text(c + vec2(1.0, 0.0), Align2::CENTER_CENTER, "▶", FontId::proportional(12.0), Color32::WHITE);
                }
                let selected = self.tabs[a].selected.contains(&e.path);
                if resp.hovered() && !selected {
                    ui.painter().rect_filled(rect, 4.0, Color32::from_black_alpha(30));
                }
                if selected || resp.hovered() {
                    // Seçim işareti (sağ üst köşe)
                    let c = pos2(rect.right() - 14.0, rect.top() + 14.0);
                    if selected {
                        ui.painter().circle_filled(c, 9.0, accent);
                        ui.painter().text(c, Align2::CENTER_CENTER, "✔", FontId::proportional(11.0), Color32::WHITE);
                    } else {
                        ui.painter().circle_stroke(c, 9.0, egui::Stroke::new(1.5_f32, Color32::WHITE));
                    }
                }
                if selected {
                    ui.painter().rect_stroke(rect, 4.0, egui::Stroke::new(3.0_f32, accent), egui::StrokeKind::Inside);
                }
                if self.tabs[a].cursor == Some(i) && !selected {
                    ui.painter().rect_stroke(rect, 4.0, egui::Stroke::new(1.0_f32, accent), egui::StrokeKind::Inside);
                }

                if resp.clicked() {
                    let t = &mut self.tabs[a];
                    if mods.shift {
                        t.select_range(i, mods.ctrl);
                    } else if mods.ctrl {
                        t.toggle(i);
                    } else {
                        t.select_only(i);
                    }
                }
                if resp.double_clicked() {
                    self.actions.push(Action::Open(e.path.clone()));
                }
                if resp.secondary_clicked() && !selected {
                    self.tabs[a].select_only(i);
                }
                if resp.drag_started() {
                    if !self.tabs[a].selected.contains(&e.path) {
                        self.tabs[a].select_only(i);
                    }
                    resp.dnd_set_drag_payload(DragPaths(self.tabs[a].selected_paths()));
                }
                let name = e.name.clone();
                let ec = e.clone();
                let resp = resp.on_hover_text(format!("{name}\n{}  •  {}", fsops::format_time(e.modified), fsops::format_size(e.size)));
                resp.context_menu(|ui| self.item_menu(ui, &ec));
            }
            if bg.clicked() && !item_hovered && !mods.ctrl {
                self.tabs[a].selected.clear();
            }
            let t = &mut self.tabs[a];
            if t.scroll_to_cursor {
                t.scroll_to_cursor = false;
                if let Some(c) = t.cursor.filter(|c| *c < lay.cells.len()) {
                    ui.scroll_to_rect(lay.cells[c].translate(ov), None);
                }
            }
        });
        let _ = out;

        // --- Zaman çizelgesi (yıllar): tıklayınca o yıla kaydır
        let mut years: Vec<(i32, f32)> = Vec::new();
        for (r, _, yr) in &lay.headers {
            if years.last().is_none_or(|(y, _)| y != yr) {
                years.push((*yr, r.min.y));
            }
        }
        if years.len() > 1 {
            let mut tl = ui.new_child(egui::UiBuilder::new().max_rect(tl_rect.shrink2(vec2(4.0, 8.0))));
            tl.vertical_centered(|ui| {
                for (yr, y) in years {
                    let current = visible_year == Some(yr);
                    let txt = RichText::new(yr.to_string()).size(12.0);
                    let txt = if current { txt.strong().color(ui.visuals().selection.stroke.color) } else { txt.weak() };
                    if ui.add(egui::Button::new(txt).frame(false)).clicked() {
                        if let Some(g) = self.gallery.as_mut() {
                            g.scroll_to = Some(y);
                        }
                    }
                }
            });
        }
        ui.allocate_rect(full, Sense::hover());
    }
}
