//! Ana içerik alanı: klasör görünümleri, Giriş, Bu bilgisayar, Geri Dönüşüm Kutusu.

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Galley, Rect, RichText, Sense, Vec2};

use crate::gui::app::{Action, App, DragPaths, Loc, UiStyle, ViewMode, COLS, COL_NAMES};
use crate::gui::kristal;
use crate::engine::fsops::{self, Entry, SortKey};
use crate::gui::icons::IconKey;
use crate::gui::ui::{drop_mode, g};
use crate::platform::win;

pub const STATUS_COL: usize = 100;

const UV: Rect = Rect { min: pos2(0.0, 0.0), max: pos2(1.0, 1.0) };

/// Belirli genişlikte, en fazla `rows` satıra sığdırılmış ve gerekirse "…" ile kısaltılmış metin.
pub fn galley(ui: &egui::Ui, text: &str, font: FontId, color: Color32, width: f32, rows: usize) -> Arc<Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_string(), font, color, width.max(1.0));
    job.wrap = egui::text::TextWrapping {
        max_width: width.max(1.0),
        max_rows: rows,
        break_anywhere: rows == 1,
        overflow_character: Some('…'),
    };
    ui.fonts(|f| f.layout_job(job))
}

fn galley_centered(ui: &egui::Ui, text: &str, font: FontId, color: Color32, width: f32, rows: usize) -> Arc<Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_string(), font, color, width.max(1.0));
    job.halign = egui::Align::Center;
    job.wrap = egui::text::TextWrapping { max_width: width.max(1.0), max_rows: rows, break_anywhere: true, overflow_character: Some('…') };
    ui.fonts(|f| f.layout_job(job))
}

/// Öğe yerleşimi (içerik koordinatlarında).
struct Lay {
    cell: Vec2,
    cols: usize,
    rows: usize,
    n: usize,
    column_major: bool,
    pad: f32,
    /// Gruplamada her öğenin konumu ve grup başlıkları (yoksa formülle hesaplanır).
    rects: Option<Vec<Rect>>,
    headers: Vec<(Rect, String)>,
    end_y: f32,
}

impl Lay {
    fn new(view: ViewMode, n: usize, avail: Vec2, details_w: f32, row_h: f32, groups: &[(usize, String)], style: UiStyle) -> Self {
        let pad = 4.0;
        let kristal = style == UiStyle::Kristal;
        let (cell, column_major) = match (kristal, kristal::kmode(view)) {
            (true, kristal::KMode::Cards(s)) => (kristal::card_size(s) + vec2(10.0, 10.0), false),
            (true, kristal::KMode::List) => (vec2(details_w, row_h), false),
            _ => match view {
            ViewMode::Details => (vec2(details_w, row_h), false),
            ViewMode::List => (vec2(260.0, row_h), true),
            ViewMode::Small => (vec2(230.0, row_h), false),
            ViewMode::Medium => (vec2(104.0, 100.0), false),
            ViewMode::Large => (vec2(140.0, 146.0), false),
            ViewMode::ExtraLarge => (vec2(276.0, 304.0), false),
            ViewMode::Tiles => (vec2(290.0, 66.0), false),
            ViewMode::Content => (vec2((avail.x - 2.0 * pad).max(400.0), 64.0), false),
            },
        };
        let (cols, rows) = if column_major {
            let rows = (((avail.y - 2.0 * pad - 14.0) / cell.y).floor() as usize).max(1);
            (n.div_ceil(rows).max(1), rows)
        } else {
            let cols = (((avail.x - 2.0 * pad) / cell.x).floor() as usize).max(1);
            let one = if kristal { kristal::kmode(view) == kristal::KMode::List } else { matches!(view, ViewMode::Details | ViewMode::Content) };
            let cols = if one { 1 } else { cols };
            (cols, n.div_ceil(cols))
        };
        let mut lay = Self { cell, cols, rows, n, column_major, pad, rects: None, headers: Vec::new(), end_y: 0.0 };
        if !column_major && !groups.is_empty() {
            const HH: f32 = 36.0;
            let mut rects = Vec::with_capacity(n);
            let mut y = pad;
            let mut col = 0;
            let mut gi = 0;
            for i in 0..n {
                if gi < groups.len() && groups[gi].0 == i {
                    if col != 0 {
                        y += cell.y;
                        col = 0;
                    }
                    let next = groups.get(gi + 1).map(|g| g.0).unwrap_or(n);
                    lay.headers.push((Rect::from_min_size(pos2(pad, y), vec2(cols as f32 * cell.x, HH)), format!("{}  ({})", groups[gi].1, next - i)));
                    y += HH;
                    gi += 1;
                }
                rects.push(Rect::from_min_size(pos2(pad + col as f32 * cell.x, y), cell));
                col += 1;
                if col == cols {
                    col = 0;
                    y += cell.y;
                }
            }
            if col != 0 {
                y += cell.y;
            }
            lay.end_y = y + pad;
            lay.rects = Some(rects);
        }
        lay
    }

    fn total(&self) -> Vec2 {
        let h = if self.rects.is_some() { self.end_y + 56.0 } else { self.rows as f32 * self.cell.y + 2.0 * self.pad + if self.column_major { 0.0 } else { 56.0 } };
        vec2(self.cols as f32 * self.cell.x + 2.0 * self.pad, h)
    }

    fn rect(&self, i: usize) -> Rect {
        if let Some(r) = &self.rects {
            return r[i];
        }
        let (c, r) = if self.column_major { (i / self.rows, i % self.rows) } else { (i % self.cols, i / self.cols) };
        Rect::from_min_size(pos2(self.pad + c as f32 * self.cell.x, self.pad + r as f32 * self.cell.y), self.cell)
    }

    fn visible(&self, vp: Rect) -> std::ops::Range<usize> {
        if self.n == 0 {
            return 0..0;
        }
        if let Some(r) = &self.rects {
            let a = r.partition_point(|x| x.max.y < vp.min.y);
            let b = r.partition_point(|x| x.min.y <= vp.max.y);
            return a..b.max(a);
        }
        if self.column_major {
            let c0 = ((vp.min.x - self.pad) / self.cell.x).floor().max(0.0) as usize;
            let c1 = ((vp.max.x - self.pad) / self.cell.x).ceil().max(0.0) as usize + 1;
            (c0 * self.rows).min(self.n)..(c1 * self.rows).min(self.n)
        } else {
            let r0 = ((vp.min.y - self.pad) / self.cell.y).floor().max(0.0) as usize;
            let r1 = ((vp.max.y - self.pad) / self.cell.y).ceil().max(0.0) as usize + 1;
            (r0 * self.cols).min(self.n)..(r1 * self.cols).min(self.n)
        }
    }

    fn page(&self, avail: Vec2) -> usize {
        if self.column_major {
            self.rows
        } else {
            ((avail.y / self.cell.y).floor() as usize).max(1)
        }
    }
}

/// Tür şekli: klasör altıgen, görüntü daire, belge üçgen, metin eğik kare, arşiv elmas, uygulama beşgen, diğer kare.
pub fn kristal_shape(p: &egui::Painter, k: kristal::Kind, c: egui::Pos2, r: f32, alpha: f32) {
    use kristal::Kind;
    let col = kristal::kind_color(k).gamma_multiply(alpha);
    let fill = col.gamma_multiply(0.16);
    let stroke = egui::Stroke::new((r / 9.0).clamp(1.2, 2.5), col);
    let pts = match k {
        Kind::Image => {
            p.circle(c, r * 0.92, fill, stroke);
            return;
        }
        Kind::Dir => kristal::hex_flat(c, r),
        Kind::Doc => kristal::regular(3, c + vec2(0.0, r * 0.12), r * 1.05, -90.0),
        Kind::Text => kristal::regular(4, c, r * 0.95, -45.0),
        Kind::Archive => kristal::regular(4, c, r, -90.0),
        Kind::App => kristal::regular(5, c, r, -90.0),
        Kind::Other => kristal::regular(4, c, r * 0.85, 45.0),
    };
    p.add(egui::Shape::convex_polygon(pts, fill, stroke));
}

fn col_sort_key(c: usize) -> Option<SortKey> {
    match c {
        0 => Some(SortKey::Name),
        1 => Some(SortKey::Modified),
        2 => Some(SortKey::Type),
        3 => Some(SortKey::Size),
        4 => Some(SortKey::Created),
        _ => None,
    }
}

impl App {
    pub fn draw_main(&mut self, ui: &mut egui::Ui) {
        let a = self.active;
        if self.tabs[a].searching() {
            return self.draw_folder(ui);
        }
        match self.tabs[a].loc.clone() {
            Loc::Home => self.draw_home(ui),
            Loc::ThisPc => self.draw_this_pc(ui),
            Loc::Recycle => self.draw_bin(ui),
            l if crate::gui::gallery::is_gallery(&l) => self.draw_gallery(ui),
            Loc::Dir(_) | Loc::Shell(..) => self.draw_folder(ui),
        }
    }

    fn visible_cols(&self) -> Vec<usize> {
        let searching = self.tab().searching();
        let mut v: Vec<usize> = (0..COLS)
            .filter(|c| if *c == 6 { searching } else { *c == 0 || self.settings.col_visible[*c] })
            .collect();
        // Bulut klasörlerinde Gezgin'deki gibi "Durum" sütunu (addan hemen sonra)
        let cloud = match self.tab().dir() {
            Some(d) => self.cloud.dir_in_cloud(d),
            None => false,
        };
        if cloud || (searching && self.tab().items.iter().take(200).any(|e| win::has_cloud_attrs(e.attrs))) {
            v.insert(1, STATUS_COL);
        }
        v
    }

    fn col_w(&self, c: usize) -> f32 {
        if c == STATUS_COL {
            64.0
        } else {
            self.settings.col_widths[c]
        }
    }

    fn details_header(&mut self, ui: &mut egui::Ui) {
        let cols = self.visible_cols();
        let h = 28.0;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
        let vis = ui.visuals().clone();
        let mut x = rect.left() + 4.0 + 6.0;
        for c in cols {
            let w = self.col_w(c);
            let r = Rect::from_min_size(pos2(x, rect.top()), vec2(w, h));
            let resp = ui.interact(r.shrink2(vec2(3.0, 0.0)), ui.id().with(("hdr", c)), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(r, 2.0, vis.widgets.hovered.weak_bg_fill);
            }
            let mut label = if c == STATUS_COL { "Durum".to_string() } else { COL_NAMES[c].to_string() };
            if col_sort_key(c) == Some(self.settings.sort_key) {
                label.push_str(if self.settings.sort_asc { "  ˄" } else { "  ˅" });
            }
            let gal = galley(ui, &label, FontId::proportional(13.0), vis.weak_text_color(), w - 12.0, 1);
            ui.painter().galley(pos2(r.left() + 6.0, r.center().y - gal.size().y / 2.0), gal, vis.weak_text_color());
            ui.painter().vline(r.right(), r.y_range().shrink(6.0), vis.widgets.noninteractive.bg_stroke);
            if resp.clicked() {
                if let Some(k) = col_sort_key(c) {
                    self.actions.push(Action::SortBy(k));
                }
            }
            resp.context_menu(|ui| self.columns_menu(ui));
            if c == STATUS_COL {
                x += w;
                continue;
            }
            // Boyutlandırma tutamacı
            let handle = Rect::from_center_size(pos2(r.right(), r.center().y), vec2(8.0, h));
            let hr = ui.interact(handle, ui.id().with(("hdr_resize", c)), Sense::drag());
            if hr.hovered() || hr.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if hr.dragged() {
                self.settings.col_widths[c] = (self.settings.col_widths[c] + hr.drag_delta().x).clamp(50.0, 1200.0);
            }
            if hr.double_clicked() {
                self.settings.col_widths[c] = crate::gui::app::Settings::default().col_widths[c];
            }
            x += w;
        }
        ui.painter().hline(rect.x_range(), rect.bottom(), vis.widgets.noninteractive.bg_stroke);
    }

    fn draw_folder(&mut self, ui: &mut egui::Ui) {
        let a = self.active;
        if let Some(err) = self.tabs[a].error.clone() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("Bu konuma erişilemiyor").size(18.0));
                ui.add_space(6.0);
                ui.label(err);
                ui.add_space(10.0);
                if ui.button("Yeniden dene").clicked() {
                    self.actions.push(Action::Refresh);
                }
            });
            return;
        }
        let style = self.settings.ui_style;
        // Kristal listesi ayrıntılar düzeniyle çizilir; kart kipinde üstte sıralama başlıkları.
        let view = match (style, kristal::kmode(self.settings.view)) {
            (UiStyle::Kristal, kristal::KMode::List) => ViewMode::Details,
            _ => self.settings.view,
        };
        if view == ViewMode::Details {
            self.details_header(ui);
        } else if style == UiStyle::Kristal {
            self.kristal_sort_header(ui);
        }
        let n = self.tabs[a].items.len();
        let avail = ui.available_size();
        let details_w: f32 = self.visible_cols().iter().map(|c| self.col_w(*c)).sum::<f32>() + 12.0;
        let groups = self.tabs[a].groups.clone();
        let lay = Lay::new(view, n, avail, details_w, self.settings.row_height.clamp(18.0, 40.0), &groups, style);
        {
            let t = &mut self.tabs[a];
            t.grid_cols = lay.cols;
            t.column_major = lay.column_major;
            t.grid_rows_visible = lay.page(avail);
        }

        let scroll = if lay.column_major { egui::ScrollArea::horizontal() } else { egui::ScrollArea::vertical() };
        scroll.auto_shrink([false, false]).id_salt(("files", a, format!("{:?}", self.tabs[a].loc))).show_viewport(ui, |ui, vp| {
            let total = lay.total();
            ui.set_min_size(total);
            let origin = ui.max_rect().min;
            let ov = origin.to_vec2();
            let bg_rect = Rect::from_min_size(origin, vec2(total.x.max(vp.max.x), total.y.max(vp.max.y)));
            let bg = ui.interact(bg_rect, ui.id().with("bg"), Sense::CLICK | Sense::DRAG);

            if n == 0 && self.tabs[a].loading.is_none() {
                let msg = if self.tabs[a].searching() {
                    let done = self.tabs[a].search.as_ref().is_some_and(|h| h.done.load(std::sync::atomic::Ordering::Relaxed));
                    if done { "Aramanızla eşleşen öğe yok." } else { "Aranıyor…" }
                } else {
                    match &self.tabs[a].loc {
                        Loc::Shell(p, _) if p == crate::platform::win::NETWORK_PARSE => {
                            "Ağda cihaz bulunamadı. Ağ bulma kapalı olabilir (Ayarlar > Ağ ve İnternet > Gelişmiş paylaşım)."
                        }
                        _ => "Bu klasör boş.",
                    }
                };
                ui.painter().text(pos2(origin.x + vp.width() / 2.0, origin.y + 40.0), Align2::CENTER_CENTER, msg, FontId::proportional(14.0), ui.visuals().weak_text_color());
            }

            let cols = self.visible_cols();
            let mods = ui.input(|i| i.modifiers);
            let cursor = self.tabs[a].cursor;
            let mut item_hovered = false;
            // Grup başlıkları
            for (hr, label) in &lay.headers {
                if hr.max.y < vp.min.y || hr.min.y > vp.max.y {
                    continue;
                }
                let r = hr.translate(ov);
                let color = ui.visuals().strong_text_color();
                let gl = galley(ui, label, FontId::new(15.0, egui::FontFamily::Name("bold".into())), color, r.width() - 12.0, 1);
                ui.painter().galley(pos2(r.left() + 6.0, r.center().y - gl.size().y / 2.0 + 2.0), gl, color);
                ui.painter().hline(r.x_range().shrink(4.0), r.bottom() - 3.0, ui.visuals().widgets.noninteractive.bg_stroke);
            }
            for i in lay.visible(vp) {
                let e = self.tabs[a].items[i].clone();
                let rect = lay.rect(i).translate(ov).shrink2(vec2(1.0, 1.0));
                let selected = self.tabs[a].selected.contains(&e.path);
                let resp = ui.interact(rect, ui.id().with(("item", &e.path)), Sense::CLICK | Sense::DRAG);
                item_hovered |= resp.hovered();
                let drop_hover = e.is_dir
                    && resp.dnd_hover_payload::<DragPaths>().is_some_and(|p| !p.0.contains(&e.path));
                self.paint_item(ui, rect, &e, view, &cols, selected, resp.hovered() || drop_hover, cursor == Some(i));

                // Etkileşim
                if resp.clicked() {
                    ui.memory_mut(|m| {
                        if let Some(f) = m.focused() {
                            m.surrender_focus(f)
                        }
                    });
                    let t = &mut self.tabs[a];
                    if mods.shift {
                        t.select_range(i, mods.ctrl);
                    } else if mods.ctrl {
                        t.toggle(i);
                    } else {
                        t.select_only(i);
                        if self.settings.single_click {
                            self.actions.push(Action::Open(e.path.clone()));
                        }
                    }
                }
                if resp.double_clicked() && !self.settings.single_click {
                    self.actions.push(Action::Open(e.path.clone()));
                }
                if resp.middle_clicked() && e.is_dir {
                    self.actions.push(Action::NewTab(crate::gui::app::loc_for(&e)));
                }
                if resp.secondary_clicked() && !selected {
                    self.tabs[a].select_only(i);
                }
                if resp.drag_started() {
                    if !self.tabs[a].selected.contains(&e.path) {
                        self.tabs[a].select_only(i);
                    }
                    let paths = self.tabs[a].selected_paths();
                    resp.dnd_set_drag_payload(DragPaths(paths));
                }
                if e.is_dir && !e.virt {
                    if let Some(pl) = resp.dnd_release_payload::<DragPaths>() {
                        if !pl.0.contains(&e.path) {
                            let mode = drop_mode(ui, &pl.0, &e.path);
                            self.actions.push(Action::Drop { paths: pl.0.clone(), dest: e.path.clone(), mode });
                        }
                    }
                }
                let ec = e.clone();
                let resp = match self.cloud.state(&e) {
                    Some(s) => resp.on_hover_text(format!("{}\nDurum: {}", e.name, s.label())),
                    None => resp,
                };
                resp.context_menu(|ui| self.item_menu(ui, &ec));

                // Yerinde yeniden adlandırma
                if self.tabs[a].rename.as_ref().is_some_and(|r| r.path == e.path) {
                    self.rename_editor(ui, rect, view);
                }
            }

            // Sürükleme sırasında bir öğe görünümü
            if let Some(pl) = egui::DragAndDrop::payload::<DragPaths>(ui.ctx()) {
                if let Some(pos) = ui.ctx().pointer_interact_pos() {
                    let txt = format!("{} öğe", pl.0.len());
                    let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("dragtip"));
                    let p = ui.ctx().layer_painter(layer);
                    let r = Rect::from_min_size(pos + vec2(14.0, 14.0), vec2(80.0, 24.0));
                    p.rect_filled(r, 4.0, ui.visuals().selection.bg_fill);
                    p.text(r.center(), Align2::CENTER_CENTER, txt, FontId::proportional(12.0), ui.visuals().strong_text_color());
                }
            }

            // Arka plan: tıklama, lastik bant seçimi, bağlam menüsü, bırakma
            let t = &mut self.tabs[a];
            if bg.clicked() && !item_hovered {
                ui.memory_mut(|m| {
                    if let Some(f) = m.focused() {
                        m.surrender_focus(f)
                    }
                });
                if !mods.ctrl {
                    t.selected.clear();
                }
            }
            if bg.drag_started() {
                if let Some(p) = bg.interact_pointer_pos() {
                    t.rubber = Some(p - ov);
                    t.rubber_base = if mods.ctrl { t.selected.clone() } else { Default::default() };
                    if !mods.ctrl {
                        t.selected.clear();
                    }
                }
            }
            if let (Some(start), true) = (t.rubber, bg.dragged()) {
                if let Some(p) = ui.ctx().pointer_latest_pos() {
                    let cur = p - ov;
                    let band = Rect::from_two_pos(start, cur);
                    let mut sel = t.rubber_base.clone();
                    let mut last = None;
                    for k in 0..t.items.len() {
                        if lay.rect(k).intersects(band) {
                            sel.insert(t.items[k].path.clone());
                            last = Some(k);
                        }
                    }
                    t.selected = sel;
                    if last.is_some() {
                        t.cursor = last;
                    }
                    let screen = band.translate(ov);
                    let accent = ui.visuals().selection.stroke.color;
                    ui.painter().rect(screen, 0.0, accent.gamma_multiply(0.15), egui::Stroke::new(1.0_f32, accent), egui::StrokeKind::Inside);
                    // Kenara yaklaşınca otomatik kaydır
                    let clip = ui.clip_rect();
                    let mut d = Vec2::ZERO;
                    if p.y > clip.bottom() - 20.0 {
                        d.y = -12.0;
                    } else if p.y < clip.top() + 20.0 {
                        d.y = 12.0;
                    }
                    if lay.column_major {
                        if p.x > clip.right() - 20.0 {
                            d.x = -12.0;
                        } else if p.x < clip.left() + 20.0 {
                            d.x = 12.0;
                        }
                    }
                    if d != Vec2::ZERO {
                        ui.scroll_with_delta(d);
                        ui.ctx().request_repaint();
                    }
                }
            }
            if bg.drag_stopped() {
                t.rubber = None;
            }
            if bg.secondary_clicked() && !item_hovered {
                t.selected.clear();
            }
            if !item_hovered {
                bg.context_menu(|ui| self.bg_menu(ui));
            }
            if let Some(pl) = bg.dnd_release_payload::<DragPaths>() {
                if let Some(dir) = self.tabs[a].dir().map(|p| p.to_path_buf()) {
                    let mode = drop_mode(ui, &pl.0, &dir);
                    self.actions.push(Action::Drop { paths: pl.0.clone(), dest: dir, mode });
                }
            }

            // İmleci görünür tut
            let t = &mut self.tabs[a];
            if t.scroll_to_cursor {
                t.scroll_to_cursor = false;
                if let Some(c) = t.cursor.filter(|c| *c < n) {
                    ui.scroll_to_rect(lay.rect(c).translate(ov), None);
                }
            }
        });
    }

    fn rename_editor(&mut self, ui: &mut egui::Ui, rect: Rect, view: ViewMode) {
        let a = self.active;
        // Kristal kartında ad satırı kartın altında (kart boyutundan bağımsız).
        let view = match (self.settings.ui_style, kristal::kmode(view)) {
            (UiStyle::Kristal, kristal::KMode::Cards(_)) => ViewMode::Large,
            _ => view,
        };
        let id = egui::Id::new(("rename", a));
        let r = match view {
            ViewMode::Details | ViewMode::List | ViewMode::Small => {
                let w = if view == ViewMode::Details { self.settings.col_widths[0] - 30.0 } else { rect.width() - 30.0 };
                Rect::from_min_size(pos2(rect.left() + 32.0, rect.top() + 1.0), vec2(w.max(60.0), rect.height() - 2.0))
            }
            ViewMode::Tiles | ViewMode::Content => Rect::from_min_size(pos2(rect.left() + 64.0, rect.top() + 6.0), vec2(rect.width() - 70.0, 24.0)),
            _ => Rect::from_min_size(pos2(rect.left() + 2.0, rect.bottom() - 40.0), vec2(rect.width() - 4.0, 24.0)),
        };
        let Some(state) = self.tabs[a].rename.as_mut() else { return };
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
        let out = egui::TextEdit::singleline(&mut state.text).id(id).desired_width(r.width()).show(&mut child);
        if state.init {
            state.init = false;
            out.response.request_focus();
            let is_dir = state.path.is_dir();
            let len = state.text.chars().count();
            let stem = if is_dir { len } else { state.text.rfind('.').map(|b| state.text[..b].chars().count()).filter(|n| *n > 0).unwrap_or(len) };
            let mut st = out.state;
            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(stem))));
            st.store(ui.ctx(), id);
            self.text_focus_now = true;
            return;
        }
        let resp = out.response;
        if resp.has_focus() {
            self.text_focus_now = true;
            if let Err(e) = fsops::validate_name(&state.text) {
                let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("rename_err"));
                let p = ui.ctx().layer_painter(layer);
                let gl = galley(ui, &e, FontId::proportional(12.0), Color32::WHITE, 360.0, 3);
                let br = Rect::from_min_size(r.left_bottom() + vec2(0.0, 4.0), gl.size() + vec2(12.0, 8.0));
                p.rect_filled(br, 4.0, Color32::from_rgb(196, 43, 28));
                p.galley(br.min + vec2(6.0, 4.0), gl, Color32::WHITE);
            }
        }
        if resp.lost_focus() {
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.actions.push(Action::CancelRename);
            } else {
                self.actions.push(Action::CommitRename);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_item(&mut self, ui: &egui::Ui, rect: Rect, e: &Entry, view: ViewMode, cols: &[usize], selected: bool, hovered: bool, focused: bool) {
        let kristal = self.settings.ui_style == UiStyle::Kristal;
        if kristal {
            if let kristal::KMode::Cards(_) = kristal::kmode(view) {
                return self.paint_card(ui, rect, e, selected, hovered, focused);
            }
        }
        let vis = ui.visuals();
        let (sel_fill, hover_fill) = self.area_selection(crate::gui::colors::Area::Content, vis);
        let p = ui.painter();
        if kristal {
            // Kristal liste satırı: kesik köşeli seçim/üzerine gelme zemini, odakta vurgu kenarı.
            let pal = kristal::palette(vis.dark_mode, self.settings.accent);
            let shape = kristal::cut_corners(rect.shrink2(vec2(2.0, 0.5)), 6.0);
            if selected {
                p.add(egui::Shape::convex_polygon(shape.clone(), pal.accent.gamma_multiply(0.22), egui::Stroke::NONE));
            } else if hovered && self.settings.hover_highlight {
                p.add(egui::Shape::convex_polygon(shape.clone(), pal.accent.gamma_multiply(0.08), egui::Stroke::NONE));
            }
            if focused {
                p.add(egui::Shape::closed_line(shape, egui::Stroke::new(1.2_f32, pal.accent)));
            }
        } else if selected {
            p.rect_filled(rect, 3.0, sel_fill);
        } else if hovered && self.settings.hover_highlight {
            p.rect_filled(rect, 3.0, hover_fill);
        }
        if focused {
            p.rect_stroke(rect, 3.0, egui::Stroke::new(1.0_f32, vis.selection.stroke.color.gamma_multiply(0.6)), egui::StrokeKind::Inside);
        }
        let dim = e.hidden() || self.cut_paths.contains(&e.path);
        let tint = if dim { Color32::from_white_alpha(120) } else { Color32::WHITE };
        // Klasör / dosya adı ve ikincil yazı renkleri (Ayarlar > Renkler)
        let name_c = self.settings.name_color(e.is_dir, vis.text_color());
        let text_color = if dim { name_c.gamma_multiply(0.55) } else { name_c };
        let weak = self.settings.secondary_color(vis.weak_text_color());
        let show_ext = self.settings.show_ext;
        let name = e.display_name(show_ext);
        let renaming = self.tab().rename.as_ref().is_some_and(|r| r.path == e.path);
        let font = FontId::proportional(13.5);
        let small = FontId::proportional(12.0);
        let cstate = self.cloud.state(e);
        let (dark, has_icons) = (vis.dark_mode, self.has_icon_font);
        // Bulut durumu rozeti (simgenin sol alt köşesi)
        let badge = |r: Rect, rad: f32| {
            if let Some(s) = cstate {
                crate::gui::cloud::paint_badge(ui.painter(), pos2(r.left() + rad - 1.0, r.bottom() - rad + 1.0), rad, s, dark, has_icons);
            }
        };

        let draw_icon = |this: &mut App, r: Rect, size: f32| {
            let thumbs = this.settings.thumbnails;
            if let Some(t) = this.icons.entry_icon(e, size, thumbs) {
                // Oranı koru
                let tsize = ui.ctx().tex_manager().read().meta(t).map(|m| m.size).unwrap_or([1, 1]);
                let (tw, th) = (tsize[0] as f32, tsize[1] as f32);
                let scale = (r.width() / tw).min(r.height() / th);
                let s = if size <= 32.0 { vec2(size, size) } else { vec2(tw * scale, th * scale) };
                let ir = Rect::from_center_size(r.center(), s);
                ui.painter().image(t, ir, UV, tint);
                if e.is_link || e.ext == "lnk" {
                    // kısayol oku kabuk simgesine zaten dahil
                }
            }
        };

        match view {
            ViewMode::Details => {
                let mut x = rect.left() + 6.0;
                for &c in cols {
                    let w = self.col_w(c);
                    let cr = Rect::from_min_size(pos2(x, rect.top()), vec2(w, rect.height()));
                    match c {
                        STATUS_COL => {
                            if let Some(s) = cstate {
                                crate::gui::cloud::paint_badge(ui.painter(), pos2(cr.left() + 16.0, cr.center().y), 7.5, s, dark, has_icons);
                            }
                        }
                        0 => {
                            let ir = Rect::from_center_size(pos2(cr.left() + 12.0, cr.center().y), vec2(18.0, 18.0));
                            if kristal {
                                let k = kristal::kind_of(e);
                                kristal_shape(ui.painter(), k, ir.center(), 8.0, if dim { 0.5 } else { 1.0 });
                                badge(ir, 5.0);
                            } else {
                                draw_icon(self, ir, 18.0);
                            }
                            if !renaming {
                                let gl = galley(ui, &name, font.clone(), text_color, w - 34.0, 1);
                                ui.painter().galley(pos2(cr.left() + 28.0, cr.center().y - gl.size().y / 2.0), gl, text_color);
                            }
                        }
                        _ => {
                            let s = match c {
                                1 => fsops::format_time(e.modified),
                                2 => App::type_name(e),
                                3 => {
                                    if e.is_dir {
                                        String::new()
                                    } else {
                                        fsops::format_kb(e.size)
                                    }
                                }
                                4 => fsops::format_time(e.created),
                                5 => fsops::attr_string(e.attrs),
                                6 => e.path.parent().map(|p| p.display().to_string()).unwrap_or_default(),
                                _ => String::new(),
                            };
                            let gl = galley(ui, &s, small.clone(), weak, w - 12.0, 1);
                            let px = if c == 3 { cr.right() - 12.0 - gl.size().x } else { cr.left() + 6.0 };
                            if kristal && c == 3 && !e.is_dir {
                                // Boyut çubuğu (logaritmik): büyük dosyalar tek bakışta.
                                let bw = (((e.size as f32 / 1000.0) + 1.0).log10() * 12.0).clamp(2.0, (w - 70.0).max(10.0) * 0.5);
                                let y = cr.center().y;
                                let c0 = kristal::kind_color(kristal::kind_of(e));
                                ui.painter().rect_filled(Rect::from_min_size(pos2(cr.left() + 6.0, y - 2.0), vec2(bw, 4.0)), 2.0, c0.gamma_multiply(0.7));
                            }
                            ui.painter().galley(pos2(px, cr.center().y - gl.size().y / 2.0), gl, weak);
                        }
                    }
                    x += w;
                }
            }
            ViewMode::List | ViewMode::Small => {
                let ir = Rect::from_center_size(pos2(rect.left() + 14.0, rect.center().y), vec2(18.0, 18.0));
                draw_icon(self, ir, 18.0);
                badge(ir, 5.0);
                if !renaming {
                    let gl = galley(ui, &name, font, text_color, rect.width() - 34.0, 1);
                    ui.painter().galley(pos2(rect.left() + 30.0, rect.center().y - gl.size().y / 2.0), gl, text_color);
                }
            }
            ViewMode::Medium | ViewMode::Large | ViewMode::ExtraLarge => {
                let isz = match view {
                    ViewMode::Medium => 48.0,
                    ViewMode::Large => 96.0,
                    _ => 256.0,
                };
                let ir = Rect::from_min_size(pos2(rect.center().x - isz / 2.0, rect.top() + 6.0), vec2(isz, isz));
                draw_icon(self, ir, isz);
                badge(ir, (isz / 7.0).clamp(7.0, 14.0));
                if !renaming {
                    let gl = galley_centered(ui, &name, font, text_color, rect.width() - 8.0, 2);
                    ui.painter().galley(pos2(rect.center().x, ir.bottom() + 4.0), gl, text_color);
                }
            }
            ViewMode::Tiles | ViewMode::Content => {
                let ir = Rect::from_min_size(pos2(rect.left() + 8.0, rect.center().y - 24.0), vec2(48.0, 48.0));
                draw_icon(self, ir, 48.0);
                badge(ir, 8.0);
                let tx = rect.left() + 64.0;
                let tw = if view == ViewMode::Content { rect.width() * 0.5 } else { rect.width() - 70.0 };
                let mut y = rect.top() + 8.0;
                if !renaming {
                    let gl = galley(ui, &name, font, text_color, tw, 1);
                    let h = gl.size().y;
                    ui.painter().galley(pos2(tx, y), gl, text_color);
                    y += h + 2.0;
                } else {
                    y += 26.0;
                }
                let line2 = App::type_name(e);
                let gl = galley(ui, &line2, small.clone(), weak, tw, 1);
                let h = gl.size().y;
                ui.painter().galley(pos2(tx, y), gl, weak);
                y += h + 1.0;
                if view == ViewMode::Tiles {
                    if !e.is_dir {
                        let gl = galley(ui, &fsops::format_size(e.size), small, weak, tw, 1);
                        ui.painter().galley(pos2(tx, y), gl, weak);
                    }
                } else {
                    let rx = rect.left() + rect.width() * 0.62;
                    let s1 = format!("Değiştirme tarihi: {}", fsops::format_time(e.modified));
                    let gl = galley(ui, &s1, small.clone(), weak, rect.right() - rx - 8.0, 1);
                    ui.painter().galley(pos2(rx, rect.top() + 10.0), gl, weak);
                    if !e.is_dir {
                        let s2 = format!("Boyut: {}", fsops::format_size(e.size));
                        let gl = galley(ui, &s2, small, weak, rect.right() - rx - 8.0, 1);
                        ui.painter().galley(pos2(rx, rect.top() + 30.0), gl, weak);
                    }
                    ui.painter().hline(rect.x_range(), rect.bottom(), vis.widgets.noninteractive.bg_stroke);
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Bağlam menüleri

    /// Kristal kartı: kesik köşeli zemin, ortada tür şekli (görüntüde küçük resim), altta ad ve boyut.
    fn paint_card(&mut self, ui: &egui::Ui, rect: Rect, e: &Entry, selected: bool, hovered: bool, focused: bool) {
        let vis = ui.visuals();
        let pal = kristal::palette(vis.dark_mode, self.settings.accent);
        let card = rect.shrink(4.0);
        let k = (card.width() * 0.12).clamp(8.0, 16.0);
        let shape = kristal::cut_corners(card, k);
        let p = ui.painter();
        let fill = if selected {
            pal.accent.gamma_multiply(0.22)
        } else if hovered && self.settings.hover_highlight {
            pal.panel.gamma_multiply(0.95).blend(pal.accent.gamma_multiply(0.06))
        } else {
            pal.panel.gamma_multiply(0.85)
        };
        let edge = if focused { pal.accent } else if selected { pal.accent.gamma_multiply(0.6) } else { pal.edge };
        if focused {
            // Durağan parıltı: dışa doğru iki yarı saydam çizgi.
            p.add(egui::Shape::closed_line(kristal::cut_corners(card.expand(2.0), k + 1.0), egui::Stroke::new(3.0_f32, pal.accent.gamma_multiply(0.25))));
        }
        p.add(egui::Shape::convex_polygon(shape, fill, egui::Stroke::new(if focused { 2.0_f32 } else { 1.0 }, edge)));
        let dim = e.hidden() || self.cut_paths.contains(&e.path);
        let alpha = if dim { 0.5 } else { 1.0 };
        let kind = kristal::kind_of(e);
        let r = (card.width().min(card.height()) * 0.28).max(14.0);
        let c = pos2(card.center().x, card.top() + card.height() * 0.40);
        let thumb = if kind == kristal::Kind::Image && self.settings.thumbnails { self.icons.entry_icon(e, r * 2.0, true) } else { None };
        if let Some(t) = thumb {
            let ts = ui.ctx().tex_manager().read().meta(t).map(|m| m.size).unwrap_or([1, 1]);
            let s = (2.0 * r * 0.95) / (ts[0].max(ts[1]) as f32).max(1.0);
            let ir = Rect::from_center_size(c, vec2(ts[0] as f32 * s, ts[1] as f32 * s));
            p.image(t, ir, UV, Color32::WHITE.gamma_multiply(alpha));
            p.circle_stroke(c, r, egui::Stroke::new(2.0_f32, kristal::kind_color(kind).gamma_multiply(alpha)));
        } else {
            kristal_shape(p, kind, c, r, alpha);
        }
        if let Some(s) = self.cloud.state(e) {
            crate::gui::cloud::paint_badge(p, pos2(c.x + r * 0.75, c.y + r * 0.75), 7.0, s, vis.dark_mode, self.has_icon_font);
        }
        if selected {
            p.add(egui::Shape::convex_polygon(kristal::regular(4, pos2(card.right() - 12.0, card.top() + 12.0), 5.0, 0.0), pal.accent, egui::Stroke::NONE));
        }
        let renaming = self.tab().rename.as_ref().is_some_and(|rn| rn.path == e.path);
        if !renaming {
            let name_c = self.settings.name_color(e.is_dir, pal.text).gamma_multiply(alpha);
            let gl = galley_centered(ui, &e.display_name(self.settings.show_ext), FontId::proportional(12.5), name_c, card.width() - 10.0, 1);
            p.galley(pos2(card.center().x - gl.size().x / 2.0, card.bottom() - 38.0), gl, name_c);
        }
        let sub = if e.is_dir { App::type_name(e) } else { fsops::format_size(e.size) };
        let weak = self.settings.secondary_color(pal.text_weak);
        let gl = galley_centered(ui, &sub, FontId::proportional(10.5), weak, card.width() - 10.0, 1);
        p.galley(pos2(card.center().x - gl.size().x / 2.0, card.bottom() - 19.0), gl, weak);
    }

    /// Kristal kart kipinde sıralama başlıkları: AD / TARİH / TÜR / BOYUT (etkin olan vurgulu, ok yönüyle).
    fn kristal_sort_header(&mut self, ui: &mut egui::Ui) {
        let pal = kristal::palette(ui.visuals().dark_mode, self.settings.accent);
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            for (label, key) in [("AD", SortKey::Name), ("TARİH", SortKey::Modified), ("TÜR", SortKey::Type), ("BOYUT", SortKey::Size)] {
                let on = self.settings.sort_key == key;
                let text = if on { format!("{label} {}", if self.settings.sort_asc { "▲" } else { "▼" }) } else { label.to_string() };
                let rt = RichText::new(text).size(11.0).strong().color(if on { pal.accent } else { pal.text_weak });
                if ui.add(egui::Button::new(rt).frame(false)).clicked() {
                    self.actions.push(Action::SortBy(key));
                }
                ui.add_space(6.0);
            }
        });
    }

    pub fn item_menu(&mut self, ui: &mut egui::Ui, e: &Entry) {
        let a = self.active;
        let sel = self.tabs[a].selected_paths();
        let multi = sel.len() > 1;
        let searching = self.tabs[a].searching();
        ui.set_min_width(240.0);

        // Sanal kabuk öğesi (ağdaki bilgisayar, Linux dağıtımı kökü...): sınırlı menü
        if e.virt {
            if ui.add(egui::Button::new(RichText::new("Aç").strong()).shortcut_text("Enter")).clicked() {
                self.actions.push(Action::Open(e.path.clone()));
            }
            if e.is_dir && ui.button("Yeni sekmede aç").clicked() {
                self.actions.push(Action::NewTab(crate::gui::app::loc_for(e)));
            }
            ui.separator();
            if ui.button("Özellikler").clicked() {
                self.actions.push(Action::PropertiesOf(vec![e.path.clone()]));
            }
            if ui.button("Daha fazla seçenek göster").on_hover_text("Windows bağlam menüsü (ağ sürücüsüne bağla, paylaşımlar…)").clicked() {
                self.actions.push(Action::NativeMenuFor(vec![e.path.clone()]));
            }
            return;
        }

        if ui.add(egui::Button::new(RichText::new("Aç").strong()).shortcut_text("Enter")).clicked() {
            self.actions.push(Action::OpenSelected);
        }
        if e.is_dir {
            if ui.add(egui::Button::new("Yeni sekmede aç").shortcut_text("Ctrl+Enter")).clicked() {
                for p in sel.iter().filter(|p| p.is_dir()) {
                    self.actions.push(Action::NewTab(Loc::Dir(p.clone())));
                }
            }
            if ui.button("Yeni pencerede aç").clicked() {
                self.actions.push(Action::NewWindow(e.path.clone()));
            }
        } else {
            if ui.button("Birlikte aç…").clicked() {
                self.actions.push(Action::OpenWith(e.path.clone()));
            }
            if matches!(e.ext.as_str(), "exe" | "msi" | "bat" | "cmd" | "com" | "lnk") && ui.button("Yönetici olarak çalıştır").clicked() {
                self.actions.push(Action::RunAsAdmin(e.path.clone()));
            }
            if matches!(e.ext.as_str(), "txt" | "bat" | "cmd" | "ps1" | "ini" | "log" | "reg") && ui.button("Düzenle").clicked() {
                let _ = win::open_verb(&e.path, "edit");
            }
        }
        if !e.is_dir && fsops::is_archive(&e.name.to_lowercase()) && !multi && ui.button("Tümünü ayıkla").clicked() {
            self.actions.push(Action::Extract(e.path.clone()));
        }
        if (searching || crate::gui::gallery::is_gallery(&self.tabs[a].loc)) && ui.button("Dosya konumunu aç").clicked() {
            self.actions.push(Action::OpenLocation(e.path.clone()));
        }
        if e.is_dir {
            let pinned = self.is_pinned(&e.path);
            if ui.button(if pinned { "Hızlı erişimden kaldır" } else { "Hızlı erişime sabitle" }).clicked() {
                self.actions.push(if pinned { Action::Unpin(e.path.clone()) } else { Action::Pin(e.path.clone()) });
            }
        }
        ui.separator();
        if ui.add(egui::Button::new(self.ic_label_pub(g::CUT, "Kes")).shortcut_text("Ctrl+X")).clicked() {
            self.actions.push(Action::Cut);
        }
        if ui.add(egui::Button::new(self.ic_label_pub(g::COPY, "Kopyala")).shortcut_text("Ctrl+C")).clicked() {
            self.actions.push(Action::Copy);
        }
        if e.is_dir && !multi && ui.add_enabled(win::clipboard_has_files(), egui::Button::new(self.ic_label_pub(g::PASTE, "Bu klasöre yapıştır"))).clicked() {
            self.actions.push(Action::PasteInto(e.path.clone()));
        }
        if ui.button("Kısayol oluştur").clicked() {
            self.actions.push(Action::CreateShortcut);
        }
        if ui.add(egui::Button::new(self.ic_label_pub(g::RENAME, if multi { "Toplu yeniden adlandır…" } else { "Yeniden adlandır" })).shortcut_text("F2")).clicked() {
            self.actions.push(Action::StartRename);
        }
        if ui.add(egui::Button::new(self.ic_label_pub(g::DELETE, "Sil")).shortcut_text("Del")).clicked() {
            self.actions.push(Action::Delete { permanent: false });
        }
        if ui.add(egui::Button::new("Kalıcı olarak sil").shortcut_text("Shift+Del")).clicked() {
            self.actions.push(Action::Delete { permanent: true });
        }
        if self.cloud.in_cloud(e) {
            ui.separator();
            let st = self.cloud.state(e);
            if ui.add_enabled(st != Some(win::CloudState::Pinned), egui::Button::new("Bu cihazda her zaman tut")).on_hover_text("Dosyaları indirir ve çevrimdışıyken de kullanılabilir tutar").clicked() {
                self.actions.push(Action::CloudPin(true));
            }
            if ui.add_enabled(st != Some(win::CloudState::OnlineOnly), egui::Button::new("Alan boşalt")).on_hover_text("Yerel kopyayı siler; dosya bulutta kalır ve açınca yeniden indirilir").clicked() {
                self.actions.push(Action::CloudPin(false));
            }
        }
        ui.separator();
        if ui.button("ZIP dosyasına sıkıştır").clicked() {
            self.actions.push(Action::Compress);
        }
        if ui.add(egui::Button::new("Yol olarak kopyala").shortcut_text("Ctrl+Shift+C")).clicked() {
            self.actions.push(Action::CopyPath);
        }
        if e.is_dir && !multi && ui.button("Terminalde aç").clicked() {
            self.actions.push(Action::Terminal(e.path.clone()));
        }
        ui.separator();
        if ui.add(egui::Button::new(self.ic_label_pub(g::INFO, "Özellikler")).shortcut_text("Alt+Enter")).clicked() {
            self.actions.push(Action::Properties);
        }
        if ui.add(egui::Button::new("Daha fazla seçenek göster").shortcut_text("Shift+F10")).on_hover_text("Windows bağlam menüsü: Gönder, Paylaş, Birlikte aç, 3. parti uygulamalar…").clicked() {
            self.actions.push(Action::NativeMenu { background: false });
        }
    }

    pub fn ic_label_pub(&self, glyph: char, text: &str) -> egui::WidgetText {
        if self.has_icon_font {
            let mut job = egui::text::LayoutJob::default();
            job.append(
                &glyph.to_string(),
                0.0,
                egui::TextFormat { font_id: FontId::new(13.0, egui::FontFamily::Name("icons".into())), color: Color32::PLACEHOLDER, valign: egui::Align::Center, ..Default::default() },
            );
            job.append(text, 8.0, egui::TextFormat { font_id: FontId::proportional(14.0), color: Color32::PLACEHOLDER, valign: egui::Align::Center, ..Default::default() });
            job.into()
        } else {
            text.into()
        }
    }

    pub fn bg_menu(&mut self, ui: &mut egui::Ui) {
        let a = self.active;
        let dir = self.tabs[a].dir().map(|p| p.to_path_buf());
        ui.set_min_width(240.0);
        ui.menu_button("Görünüm", |ui| self.view_menu(ui));
        ui.menu_button("Sıralama ölçütü", |ui| self.sort_menu(ui));
        if ui.add(egui::Button::new("Yenile").shortcut_text("F5")).clicked() {
            self.actions.push(Action::Refresh);
        }
        ui.separator();
        let has = win::clipboard_has_files();
        if ui.add_enabled(has, egui::Button::new(self.ic_label_pub(g::PASTE, "Yapıştır")).shortcut_text("Ctrl+V")).clicked() {
            self.actions.push(Action::Paste);
        }
        if ui.add_enabled(has, egui::Button::new("Kısayol yapıştır").shortcut_text("Ctrl+Shift+V")).clicked() {
            self.actions.push(Action::PasteShortcut);
        }
        let undo_label = match self.undo.last() {
            Some(u) => format!("Geri al: {}", u.describe()),
            None => "Geri al".into(),
        };
        if ui.add_enabled(!self.undo.is_empty(), egui::Button::new(undo_label).shortcut_text("Ctrl+Z")).clicked() {
            self.actions.push(Action::Undo);
        }
        ui.separator();
        ui.menu_button(self.ic_label_pub(g::ADD, "Yeni"), |ui| self.new_menu(ui));
        ui.separator();
        if let Some(d) = dir {
            if ui.button("Terminalde aç").clicked() {
                self.actions.push(Action::Terminal(d.clone()));
            }
            let pinned = self.is_pinned(&d);
            if ui.button(if pinned { "Hızlı erişimden kaldır" } else { "Hızlı erişime sabitle" }).clicked() {
                self.actions.push(if pinned { Action::Unpin(d.clone()) } else { Action::Pin(d.clone()) });
            }
            if ui.add(egui::Button::new(self.ic_label_pub(g::INFO, "Özellikler")).shortcut_text("Alt+Enter")).clicked() {
                self.actions.push(Action::PropertiesOf(vec![d]));
            }
        }
        if ui.button("Daha fazla seçenek göster").clicked() {
            self.actions.push(Action::NativeMenu { background: true });
        }
    }

    // -----------------------------------------------------------------------
    // Giriş

    fn section_title(ui: &mut egui::Ui, t: &str) {
        ui.add_space(10.0);
        ui.label(RichText::new(t).size(15.0).strong());
        ui.add_space(4.0);
    }

    /// Simge + iki satır metinli tıklanabilir döşeme.
    fn tile(&mut self, ui: &mut egui::Ui, w: f32, key: IconKey, title: &str, sub: &str, bar: Option<f32>, selected: bool) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(vec2(w, 64.0), Sense::click());
        let vis = ui.visuals().clone();
        if selected {
            ui.painter().rect_filled(rect, 4.0, vis.selection.bg_fill);
        } else if resp.hovered() || resp.dnd_hover_payload::<DragPaths>().is_some() {
            ui.painter().rect_filled(rect, 4.0, vis.widgets.hovered.weak_bg_fill);
        }
        let ir = Rect::from_min_size(pos2(rect.left() + 8.0, rect.center().y - 20.0), vec2(40.0, 40.0));
        if let Some(t) = self.icons.get(&key) {
            ui.painter().image(t, ir, UV, Color32::WHITE);
        }
        let tx = ir.right() + 10.0;
        let tw = rect.right() - tx - 8.0;
        let gl = galley(ui, title, FontId::proportional(13.5), vis.text_color(), tw, 1);
        ui.painter().galley(pos2(tx, rect.top() + 8.0), gl, vis.text_color());
        if let Some(f) = bar {
            let br = Rect::from_min_size(pos2(tx, rect.top() + 30.0), vec2(tw, 6.0));
            ui.painter().rect_filled(br, 2.0, vis.widgets.inactive.bg_fill);
            let col = if f > 0.9 { Color32::from_rgb(218, 38, 38) } else { Color32::from_rgb(38, 160, 218) };
            ui.painter().rect_filled(Rect::from_min_size(br.min, vec2(tw * f.clamp(0.0, 1.0), 6.0)), 2.0, col);
            let gl = galley(ui, sub, FontId::proportional(11.5), vis.weak_text_color(), tw, 1);
            ui.painter().galley(pos2(tx, rect.top() + 40.0), gl, vis.weak_text_color());
        } else {
            let gl = galley(ui, sub, FontId::proportional(11.5), vis.weak_text_color(), tw, 1);
            ui.painter().galley(pos2(tx, rect.top() + 30.0), gl, vis.weak_text_color());
        }
        resp
    }

    fn folder_tile_menu(&mut self, ui: &mut egui::Ui, p: &PathBuf, pinned_section: bool) {
        if ui.button(RichText::new("Aç").strong()).clicked() {
            self.actions.push(Action::Navigate(Loc::Dir(p.clone())));
        }
        if ui.button("Yeni sekmede aç").clicked() {
            self.actions.push(Action::NewTab(Loc::Dir(p.clone())));
        }
        if ui.button("Yeni pencerede aç").clicked() {
            self.actions.push(Action::NewWindow(p.clone()));
        }
        let pinned = self.is_pinned(p);
        if (pinned_section || !pinned) && ui.button(if pinned { "Hızlı erişimden kaldır" } else { "Hızlı erişime sabitle" }).clicked() {
            self.actions.push(if pinned { Action::Unpin(p.clone()) } else { Action::Pin(p.clone()) });
        }
        ui.separator();
        if ui.add_enabled(win::clipboard_has_files(), egui::Button::new("Yapıştır")).clicked() {
            self.actions.push(Action::PasteInto(p.clone()));
        }
        if ui.button("Yolu kopyala").clicked() {
            let _ = win::clipboard_set_text(&format!("\"{}\"", p.display()));
        }
        if ui.button("Özellikler").clicked() {
            self.actions.push(Action::PropertiesOf(vec![p.clone()]));
        }
        if ui.button("Daha fazla seçenek göster").clicked() {
            self.actions.push(Action::NativeMenuFor(vec![p.clone()]));
        }
    }

    fn tiles_grid<T: Clone>(&mut self, ui: &mut egui::Ui, items: &[T], mut f: impl FnMut(&mut App, &mut egui::Ui, &T, f32)) {
        let w = 280.0;
        let cols = ((ui.available_width() / (w + 8.0)).floor() as usize).max(1);
        for row in items.chunks(cols) {
            ui.horizontal(|ui| {
                for it in row {
                    f(self, ui, it, w);
                }
            });
        }
    }

    fn draw_home(&mut self, ui: &mut egui::Ui) {
        if self.settings.ui_style == UiStyle::Kristal {
            return self.kristal_home(ui);
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(4.0);
            egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 8)).show(ui, |ui| {
                Self::section_title(ui, "Hızlı erişim");
                let items = self.tabs[self.active].items.clone();
                if items.is_empty() {
                    ui.weak("Sabitlenmiş klasör yok. Bir klasöre sağ tıklayıp \"Hızlı erişime sabitle\"yi seçin.");
                }
                self.tiles_grid(ui, &items, |this, ui, e, w| {
                    let sub = e.path.parent().map(|p| p.display().to_string()).unwrap_or_default();
                    let sel = this.tabs[this.active].selected.contains(&e.path);
                    let r = this.tile(ui, w, IconKey::Thumb { path: e.path.clone(), size: 96 }, &e.name, &sub, None, sel);
                    if r.clicked() {
                        let idx = this.tabs[this.active].index_of(&e.path);
                        if let Some(i) = idx {
                            this.tabs[this.active].select_only(i);
                        }
                    }
                    if r.double_clicked() || (r.clicked() && this.settings.single_click) {
                        this.actions.push(Action::Navigate(Loc::Dir(e.path.clone())));
                    }
                    if r.middle_clicked() {
                        this.actions.push(Action::NewTab(Loc::Dir(e.path.clone())));
                    }
                    if let Some(pl) = r.dnd_release_payload::<DragPaths>() {
                        let mode = drop_mode(ui, &pl.0, &e.path);
                        this.actions.push(Action::Drop { paths: pl.0.clone(), dest: e.path.clone(), mode });
                    }
                    let p = e.path.clone();
                    r.context_menu(|ui| this.folder_tile_menu(ui, &p, true));
                });

                self.draw_recent(ui);
            });
        });
    }

    /// Kristal Giriş: ilk 12 sabit klasör altıgen petek gözlerinde (klasik kutucukla aynı eylemler), sonda "+ Sabitle"
    /// gözü (bırakılan klasörleri sabitler), fazlası klasik kutucuklarla, altında son kullanılanlar.
    fn kristal_home(&mut self, ui: &mut egui::Ui) {
        const MAX: usize = 12;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 8)).show(ui, |ui| {
                Self::section_title(ui, "Sabitlenenler");
                let items = self.tabs[self.active].items.clone();
                let pal = kristal::palette(ui.visuals().dark_mode, self.settings.accent);
                let r = 48.0;
                let step = 1.5 * r + 6.0;
                let cells = items.len().min(MAX) + 1;
                let per_row = (((ui.available_width() - 2.0 * r) / step).floor() as usize + 1).max(2);
                let rows = cells.div_ceil(per_row);
                let row_h = 3f32.sqrt() * r * 1.5 + 14.0;
                let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), rows as f32 * row_h + 6.0), Sense::hover());
                for i in 0..cells {
                    let origin = area.min + vec2(r + 2.0, 3f32.sqrt() * r / 2.0 + 4.0 + (i / per_row) as f32 * row_h);
                    let c = kristal::hive_center(i % per_row, origin, r);
                    let hit = Rect::from_center_size(c, vec2(1.7 * r, 1.6 * r));
                    let resp = ui.interact(hit, ui.id().with(("hive", i)), Sense::click());
                    let drop = resp.dnd_hover_payload::<DragPaths>().is_some();
                    let p = ui.painter();
                    if i == cells - 1 {
                        // "+ Sabitle": kesikli çerçeve; üstüne bırakılan klasörler sabitlenir.
                        let mut pts = kristal::hex_flat(c, r - 2.0);
                        pts.push(pts[0]);
                        let col = if drop || resp.hovered() { pal.accent } else { pal.edge };
                        p.extend(egui::Shape::dashed_line(&pts, egui::Stroke::new(1.5_f32, col), 6.0, 5.0));
                        p.text(c, egui::Align2::CENTER_CENTER, "+ Sabitle", FontId::proportional(12.5), pal.text_weak);
                        if let Some(pl) = resp.dnd_release_payload::<DragPaths>() {
                            for d in pl.0.iter().filter(|d| d.is_dir()) {
                                self.actions.push(Action::Pin(d.clone()));
                            }
                        }
                        if resp.clicked() {
                            self.toast("Bir klasörü buraya sürükleyin ya da klasöre sağ tıklayıp Sabitle'yi seçin.");
                        }
                        continue;
                    }
                    let e = &items[i];
                    let sel = self.tabs[self.active].selected.contains(&e.path);
                    let fill = if sel { pal.accent.gamma_multiply(0.22) } else if resp.hovered() || drop { pal.accent.gamma_multiply(0.08) } else { pal.panel.gamma_multiply(0.85) };
                    let stroke = egui::Stroke::new(if sel { 2.0_f32 } else { 1.2 }, if sel || drop { pal.accent } else { pal.edge });
                    p.add(egui::Shape::convex_polygon(kristal::hex_flat(c, r - 2.0), fill, stroke));
                    kristal_shape(p, kristal::Kind::Dir, c - vec2(0.0, 13.0), 11.0, 1.0);
                    let gl = galley_centered(ui, &e.name, FontId::proportional(12.0), pal.text, 1.5 * r, 1);
                    p.galley(pos2(c.x - gl.size().x / 2.0, c.y + 8.0), gl, pal.text);
                    let resp = resp.on_hover_text(e.path.display().to_string());
                    if resp.clicked() {
                        if let Some(ix) = self.tabs[self.active].index_of(&e.path) {
                            self.tabs[self.active].select_only(ix);
                        }
                    }
                    if resp.double_clicked() || (resp.clicked() && self.settings.single_click) {
                        self.actions.push(Action::Navigate(Loc::Dir(e.path.clone())));
                    }
                    if resp.middle_clicked() {
                        self.actions.push(Action::NewTab(Loc::Dir(e.path.clone())));
                    }
                    if let Some(pl) = resp.dnd_release_payload::<DragPaths>() {
                        let mode = drop_mode(ui, &pl.0, &e.path);
                        self.actions.push(Action::Drop { paths: pl.0.clone(), dest: e.path.clone(), mode });
                    }
                    let path = e.path.clone();
                    resp.context_menu(|ui| self.folder_tile_menu(ui, &path, true));
                }
                if items.len() > MAX {
                    let rest = items[MAX..].to_vec();
                    self.tiles_grid(ui, &rest, |this, ui, e, w| {
                        let sel = this.tabs[this.active].selected.contains(&e.path);
                        let sub = e.path.parent().map(|p| p.display().to_string()).unwrap_or_default();
                        let r = this.tile(ui, w, IconKey::Thumb { path: e.path.clone(), size: 96 }, &e.name, &sub, None, sel);
                        if r.double_clicked() || (r.clicked() && this.settings.single_click) {
                            this.actions.push(Action::Navigate(Loc::Dir(e.path.clone())));
                        }
                        let p = e.path.clone();
                        r.context_menu(|ui| this.folder_tile_menu(ui, &p, true));
                    });
                }
                ui.add_space(10.0);
                self.draw_recent(ui);
            });
        });
    }

    fn draw_recent(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            Self::section_title(ui, "Son kullanılan dosyalar");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.settings.show_recent {
                    if ui.add_enabled(!self.recent.is_empty(), egui::Button::new("Tümünü temizle").frame(false))
                        .on_hover_text("Son kullanılanlar listesini temizler (dosyalar silinmez)")
                        .clicked()
                    {
                        self.actions.push(Action::RecentClear);
                    }
                    if !self.recent_sel.is_empty() && ui.add(egui::Button::new(format!("Listeden kaldır ({})", self.recent_sel.len())).frame(false)).on_hover_text("Del").clicked() {
                        self.actions.push(Action::RecentRemove(self.recent_sel.iter().cloned().collect()));
                    }
                }
                if ui.add(egui::Button::new(if self.settings.show_recent { "Gizle" } else { "Göster" }).frame(false))
                    .on_hover_text("Hızlı erişimde son kullanılan dosyaları göster/gizle")
                    .clicked()
                {
                    self.settings.show_recent = !self.settings.show_recent;
                    self.recent_sel.clear();
                }
            });
        });
        if !self.settings.show_recent {
            ui.weak("Son kullanılan dosyalar gizli.");
            return;
        }
        let recent = self.recent.clone();
        self.recent_sel.retain(|p| recent.iter().any(|e| &e.path == p));
        if recent.is_empty() {
            ui.weak("Son kullanılan dosya yok.");
            return;
        }
        let targets = self.recent_targets.lock().unwrap().clone();
        let w = ui.available_width();
        // Sütun başlıkları
        {
            let (rect, _) = ui.allocate_exact_size(vec2(w, 22.0), Sense::hover());
            let wc = ui.visuals().weak_text_color();
            let f = FontId::proportional(12.0);
            ui.painter().text(pos2(rect.left() + 32.0, rect.center().y), Align2::LEFT_CENTER, "Ad", f.clone(), wc);
            ui.painter().text(pos2(rect.left() + w * 0.45, rect.center().y), Align2::LEFT_CENTER, "Konum", f.clone(), wc);
            ui.painter().text(pos2(rect.left() + w * 0.78, rect.center().y), Align2::LEFT_CENTER, "Kullanma tarihi", f, wc);
        }
        let mods = ui.input(|i| i.modifiers);
        for e in recent {
            let (rect, r) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
            let sel = self.recent_sel.contains(&e.path);
            if sel {
                ui.painter().rect_filled(rect, 3.0, ui.visuals().selection.bg_fill.gamma_multiply(0.55));
            } else if r.hovered() {
                ui.painter().rect_filled(rect, 3.0, ui.visuals().widgets.hovered.weak_bg_fill);
            }
            let ir = Rect::from_center_size(pos2(rect.left() + 14.0, rect.center().y), vec2(18.0, 18.0));
            if let Some(t) = self.icons.get(&IconKey::PathIcon { path: e.path.clone(), size: 32 }) {
                ui.painter().image(t, ir, UV, Color32::WHITE);
            }
            let name = e.name.trim_end_matches(".lnk").to_string();
            let tc = ui.visuals().text_color();
            let gl = galley(ui, &name, FontId::proportional(13.5), tc, w * 0.45 - 40.0, 1);
            ui.painter().galley(pos2(rect.left() + 32.0, rect.center().y - gl.size().y / 2.0), gl, tc);
            let wc = ui.visuals().weak_text_color();
            let target = targets.get(&e.path).cloned();
            let loc = target.as_ref().and_then(|t| t.parent()).map(|p| p.display().to_string()).unwrap_or_default();
            let gl = galley(ui, &loc, FontId::proportional(12.0), wc, w * 0.33 - 8.0, 1);
            ui.painter().galley(pos2(rect.left() + w * 0.45, rect.center().y - gl.size().y / 2.0), gl, wc);
            let gl = galley(ui, &fsops::format_time(e.modified), FontId::proportional(12.0), wc, w * 0.22, 1);
            ui.painter().galley(pos2(rect.left() + w * 0.78, rect.center().y - gl.size().y / 2.0), gl, wc);
            let r = match &target {
                Some(t) => r.on_hover_text(t.display().to_string()),
                None => r,
            };
            if r.clicked() {
                if mods.ctrl {
                    if !self.recent_sel.remove(&e.path) {
                        self.recent_sel.insert(e.path.clone());
                    }
                } else {
                    self.recent_sel.clear();
                    self.recent_sel.insert(e.path.clone());
                }
            }
            if r.secondary_clicked() && !sel {
                self.recent_sel.clear();
                self.recent_sel.insert(e.path.clone());
            }
            if r.double_clicked() || (r.clicked() && self.settings.single_click && !mods.ctrl) {
                self.actions.push(Action::Open(e.path.clone()));
            }
            let p = e.path.clone();
            let is_dir_target = target.as_ref().is_some_and(|t| t.is_dir());
            r.context_menu(|ui| {
                ui.set_min_width(230.0);
                let sel: Vec<PathBuf> = if self.recent_sel.len() > 1 && self.recent_sel.contains(&p) {
                    self.recent_sel.iter().cloned().collect()
                } else {
                    vec![p.clone()]
                };
                if ui.button(RichText::new("Aç").strong()).clicked() {
                    self.actions.push(Action::Open(p.clone()));
                }
                if ui.button("Dosya konumunu aç").clicked() {
                    self.actions.push(Action::RecentOpenLocation(p.clone()));
                }
                if is_dir_target {
                    if let Some(t) = &target {
                        if ui.button("Hızlı erişime sabitle").clicked() {
                            self.actions.push(Action::Pin(t.clone()));
                        }
                    }
                }
                ui.separator();
                let label = if sel.len() > 1 { format!("Listeden kaldır ({} öğe)", sel.len()) } else { "Listeden kaldır".to_string() };
                if ui.add(egui::Button::new(label).shortcut_text("Del")).on_hover_text("Hızlı erişimdeki son kullanılanlar listesinden kaldırır; dosya silinmez").clicked() {
                    self.actions.push(Action::RecentRemove(sel.clone()));
                }
                if ui.button("Tüm son kullanılanları temizle…").clicked() {
                    self.actions.push(Action::RecentClear);
                }
                ui.separator();
                if let Some(t) = &target {
                    if ui.button("Yol olarak kopyala").clicked() {
                        ui.ctx().copy_text(format!("\"{}\"", t.display()));
                    }
                }
                if ui.button("Özellikler").clicked() {
                    let props = target.clone().filter(|t| t.exists()).unwrap_or(p.clone());
                    self.actions.push(Action::PropertiesOf(vec![props]));
                }
                if ui.button("Daha fazla seçenek göster").clicked() {
                    self.actions.push(Action::NativeMenuFor(vec![p.clone()]));
                }
            });
        }
        // Del: seçili son kullanılanları listeden kaldır
        if !self.recent_sel.is_empty() && !self.text_focus && ui.input(|i| i.key_pressed(egui::Key::Delete)) {
            self.actions.push(Action::RecentRemove(self.recent_sel.iter().cloned().collect()));
        }
    }

    fn draw_this_pc(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 8)).show(ui, |ui| {
                Self::section_title(ui, "Klasörler");
                let uf = self.user_folders.clone();
                self.tiles_grid(ui, &uf, |this, ui, (n, p), w| {
                    let r = this.tile(ui, w, IconKey::Thumb { path: p.clone(), size: 96 }, n, "", None, false);
                    if r.double_clicked() || r.clicked() && this.settings.single_click {
                        this.actions.push(Action::Navigate(Loc::Dir(p.clone())));
                    }
                    if r.middle_clicked() {
                        this.actions.push(Action::NewTab(Loc::Dir(p.clone())));
                    }
                    if let Some(pl) = r.dnd_release_payload::<DragPaths>() {
                        let mode = drop_mode(ui, &pl.0, p);
                        this.actions.push(Action::Drop { paths: pl.0.clone(), dest: p.clone(), mode });
                    }
                    let p = p.clone();
                    r.context_menu(|ui| this.folder_tile_menu(ui, &p, false));
                });
                Self::section_title(ui, "Aygıtlar ve sürücüler");
                let drives = self.drives.lock().unwrap().clone();
                if drives.is_empty() {
                    ui.spinner();
                }
                self.tiles_grid(ui, &drives, |this, ui, d, w| {
                    let used = if d.total > 0 { 1.0 - d.free as f32 / d.total as f32 } else { 0.0 };
                    let sub = if d.total > 0 {
                        format!("{} boş / {}", fsops::format_size(d.free), fsops::format_size(d.total))
                    } else {
                        d.fs.clone()
                    };
                    let r = this.tile(ui, w, IconKey::PathIcon { path: d.root.clone(), size: 48 }, &d.display(), &sub, (d.total > 0).then_some(used), false);
                    if r.double_clicked() || r.clicked() && this.settings.single_click {
                        this.actions.push(Action::Navigate(Loc::Dir(d.root.clone())));
                    }
                    if r.middle_clicked() {
                        this.actions.push(Action::NewTab(Loc::Dir(d.root.clone())));
                    }
                    if let Some(pl) = r.dnd_release_payload::<DragPaths>() {
                        let mode = drop_mode(ui, &pl.0, &d.root);
                        this.actions.push(Action::Drop { paths: pl.0.clone(), dest: d.root.clone(), mode });
                    }
                    let root = d.root.clone();
                    let info = format!("Dosya sistemi: {}  •  Kullanılan: %{:.0}", d.fs, used * 100.0);
                    r.on_hover_text(info).context_menu(|ui| {
                        if ui.button(RichText::new("Aç").strong()).clicked() {
                            this.actions.push(Action::Navigate(Loc::Dir(root.clone())));
                        }
                        if ui.button("Yeni sekmede aç").clicked() {
                            this.actions.push(Action::NewTab(Loc::Dir(root.clone())));
                        }
                        if ui.button("Yeni pencerede aç").clicked() {
                            this.actions.push(Action::NewWindow(root.clone()));
                        }
                        if ui.button("Hızlı erişime sabitle").clicked() {
                            this.actions.push(Action::Pin(root.clone()));
                        }
                        ui.separator();
                        if ui.button("Özellikler").clicked() {
                            this.actions.push(Action::PropertiesOf(vec![root.clone()]));
                        }
                        if ui.button("Daha fazla seçenek göster (Biçimlendir, Çıkar…)").clicked() {
                            this.actions.push(Action::NativeMenuFor(vec![root.clone()]));
                        }
                    });
                });
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui.button("Ağ sürücüsüne bağlan…").clicked() {
                        self.actions.push(Action::MapDrive);
                    }
                    if ui.button("Ağ sürücüsü bağlantısını kes…").clicked() {
                        self.actions.push(Action::DisconnectDrive);
                    }
                });
            });
        });
    }

    // -----------------------------------------------------------------------
    // Geri Dönüşüm Kutusu

    fn draw_bin(&mut self, ui: &mut egui::Ui) {
        if !self.bin_loaded && self.bin_loading.is_none() {
            self.load_bin();
        }
        let widths = [300.0, 320.0, 150.0, 100.0, 150.0];
        let names = ["Ad", "Özgün konum", "Silinme tarihi", "Boyut", "Tür"];
        let (hrect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
        let vis = ui.visuals().clone();
        let mut x = hrect.left() + 10.0;
        for (k, n) in names.iter().enumerate() {
            ui.painter().text(pos2(x + 6.0, hrect.center().y), Align2::LEFT_CENTER, *n, FontId::proportional(13.0), vis.weak_text_color());
            x += widths[k];
        }
        ui.painter().hline(hrect.x_range(), hrect.bottom(), vis.widgets.noninteractive.bg_stroke);
        if self.bin_loading.is_some() && self.bin.is_empty() {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| ui.spinner());
            return;
        }
        if self.bin.is_empty() {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| ui.weak("Geri Dönüşüm Kutusu boş."));
            return;
        }
        let n = self.bin.len();
        let mods = ui.input(|i| i.modifiers);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, 24.0, n, |ui, range| {
            for i in range {
                let w = ui.available_width();
                let (rect, r) = ui.allocate_exact_size(vec2(w, 24.0), Sense::click());
                let sel = self.bin_selected.contains(&i);
                if sel {
                    ui.painter().rect_filled(rect, 3.0, vis.selection.bg_fill);
                } else if r.hovered() {
                    ui.painter().rect_filled(rect, 3.0, vis.widgets.hovered.weak_bg_fill);
                }
                let b = &self.bin[i];
                let name = b.item.name.to_string_lossy().to_string();
                let ext = fsops::ext_of(&name);
                let key = if b.is_dir { IconKey::Ext { ext: String::new(), dir: true } } else { IconKey::Ext { ext: ext.clone(), dir: false } };
                let size = b.size;
                let is_dir = b.is_dir;
                let orig = b.item.original_parent.display().to_string();
                let deleted = chrono::DateTime::from_timestamp(b.item.time_deleted, 0)
                    .map(|d| d.with_timezone(&chrono::Local).format("%d.%m.%Y %H:%M").to_string())
                    .unwrap_or_default();
                let ir = Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), vec2(18.0, 18.0));
                if let Some(t) = self.icons.get(&key) {
                    ui.painter().image(t, ir, UV, Color32::WHITE);
                }
                let cols = [
                    name,
                    orig,
                    deleted,
                    size.map(fsops::format_kb).unwrap_or_default(),
                    win::type_name(&ext, is_dir),
                ];
                let mut x = rect.left() + 10.0;
                for (k, s) in cols.iter().enumerate() {
                    let off = if k == 0 { 24.0 } else { 6.0 };
                    let color = if k == 0 { vis.text_color() } else { vis.weak_text_color() };
                    let gl = galley(ui, s, FontId::proportional(if k == 0 { 13.5 } else { 12.0 }), color, widths[k] - off - 6.0, 1);
                    ui.painter().galley(pos2(x + off, rect.center().y - gl.size().y / 2.0), gl, color);
                    x += widths[k];
                }
                if r.clicked() {
                    if mods.ctrl {
                        if !self.bin_selected.remove(&i) {
                            self.bin_selected.insert(i);
                        }
                    } else if mods.shift {
                        let anchor = self.bin_selected.iter().min().copied().unwrap_or(i);
                        let (lo, hi) = if anchor <= i { (anchor, i) } else { (i, anchor) };
                        self.bin_selected = (lo..=hi).collect();
                    } else {
                        self.bin_selected.clear();
                        self.bin_selected.insert(i);
                    }
                }
                if r.secondary_clicked() && !sel {
                    self.bin_selected.clear();
                    self.bin_selected.insert(i);
                }
                r.context_menu(|ui| {
                    if ui.button(RichText::new("Geri yükle").strong()).clicked() {
                        self.actions.push(Action::BinRestore);
                    }
                    if ui.button("Kalıcı olarak sil").clicked() {
                        self.actions.push(Action::BinPurge);
                    }
                    ui.separator();
                    if ui.button("Geri Dönüşüm Kutusunu boşalt").clicked() {
                        self.actions.push(Action::BinEmpty);
                    }
                });
            }
        });
        // Del tuşu: kalıcı sil (Geri Dönüşüm Kutusu içinde)
        let _ = Sense::hover();
    }
}

#[cfg(test)]
mod kristal_tests {
    use super::Lay;
    use crate::gui::app::{UiStyle, ViewMode};
    use eframe::egui::{pos2, vec2, Rect};

    #[test]
    fn kristal_cards_wrap_by_width() {
        let l = Lay::new(ViewMode::Large, 25, vec2(800.0, 600.0), 0.0, 24.0, &[], UiStyle::Kristal);
        assert_eq!((l.cols, l.rows, l.column_major), (4, 7, false));
    }

    #[test]
    fn kristal_list_is_one_column() {
        let l = Lay::new(ViewMode::List, 25, vec2(800.0, 600.0), 700.0, 24.0, &[], UiStyle::Kristal);
        assert_eq!((l.cols, l.column_major), (1, false));
        let c = Lay::new(ViewMode::List, 25, vec2(800.0, 600.0), 700.0, 24.0, &[], UiStyle::Classic);
        assert!(c.column_major, "klasik liste sütun yönlü kalır");
    }

    #[test]
    fn kristal_groups_keep_headers() {
        let g = vec![(0, "A".to_string()), (3, "B".to_string())];
        let l = Lay::new(ViewMode::Medium, 5, vec2(800.0, 600.0), 0.0, 24.0, &g, UiStyle::Kristal);
        assert_eq!(l.headers.len(), 2);
        assert_eq!(l.rects.as_ref().map(|r| r.len()), Some(5));
    }

    #[test]
    fn kristal_visible_range_is_small() {
        let l = Lay::new(ViewMode::Medium, 10_000, vec2(800.0, 600.0), 0.0, 24.0, &[], UiStyle::Kristal);
        let vp = Rect::from_min_size(pos2(0.0, 30_000.0), vec2(800.0, 600.0));
        let r = l.visible(vp);
        assert!(!r.is_empty() && r.len() < 60, "{r:?}");
    }
}
