//! Pencere iskeleti: sekme şeridi, adres/arama çubuğu, komut çubuğu, gezinti
//! bölmesi, önizleme bölmesi, durum çubuğu, iş ilerlemesi ve iletişim kutuları.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering as AO;
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Color32, Layout, RichText, Sense, Vec2};

use crate::gui::app::{Action, App, Dialog, DialogKind, DragPaths, Loc, UiStyle, ViewMode, COL_NAMES};
use crate::gui::kristal;
use crate::gui::colors::Area;
use crate::engine::fsops::{self, Conflict, SortKey, TransferMode};
use crate::gui::icons::IconKey;
use crate::platform::win;

/// Segoe Fluent / MDL2 simge kodları.
pub mod g {
    pub const BACK: char = '\u{E72B}';
    pub const FORWARD: char = '\u{E72A}';
    pub const UP: char = '\u{E74A}';
    pub const REFRESH: char = '\u{E72C}';
    pub const SEARCH: char = '\u{E721}';
    pub const ADD: char = '\u{E710}';
    pub const CUT: char = '\u{E8C6}';
    pub const COPY: char = '\u{E8C8}';
    pub const PASTE: char = '\u{E77F}';
    pub const RENAME: char = '\u{E8AC}';
    pub const DELETE: char = '\u{E74D}';
    pub const SORT: char = '\u{E8CB}';
    pub const VIEW: char = '\u{E8A9}';
    pub const MORE: char = '\u{E712}';
    pub const CHEV_DOWN: char = '\u{E70D}';
    pub const CHEV_RIGHT: char = '\u{E76C}';




    pub const INFO: char = '\u{E946}';
    pub const UNDO: char = '\u{E7A7}';
    pub const REDO: char = '\u{E7A6}';
    pub const LIST: char = '\u{E8FD}';
    pub const CLOSE: char = '\u{E711}';
    pub const RESTORE: char = '\u{E777}';
    pub const PREVIEW: char = '\u{E8A1}';
    pub const FOLDER: char = '\u{E8B7}';
    pub const PC: char = '\u{E977}';
}

/// Windows 11'de "Giriş", Windows 10'da "Hızlı erişim" kabuk klasörü.
pub fn home_parse() -> &'static str {
    if crate::platform::win::is_win11() {
        "::{F874310E-B6B7-47DC-BC84-B9E6B38F5903}"
    } else {
        "::{679F85CB-0220-4080-B29B-5540CC05AAB6}"
    }
}

pub fn home_title() -> &'static str {
    if crate::platform::win::is_win11() { "Giriş" } else { "Hızlı erişim" }
}
pub const PC_PARSE: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
pub const BIN_PARSE: &str = "::{645FF040-5081-101B-9F08-00AA002F954E}";

impl App {
    pub fn ic(&self, glyph: char, fallback: &str) -> RichText {
        if self.has_icon_font {
            RichText::new(glyph.to_string()).family(egui::FontFamily::Name("icons".into())).size(14.0)
        } else {
            RichText::new(fallback)
        }
    }

    fn ic_label(&self, glyph: char, text: &str) -> egui::WidgetText {
        if self.has_icon_font {
            let mut job = egui::text::LayoutJob::default();
            let color = Color32::PLACEHOLDER;
            job.append(
                &glyph.to_string(),
                0.0,
                egui::TextFormat {
                    font_id: egui::FontId::new(14.0, egui::FontFamily::Name("icons".into())),
                    color,
                    valign: Align::Center,
                    ..Default::default()
                },
            );
            job.append(
                text,
                6.0,
                egui::TextFormat { font_id: egui::FontId::proportional(14.0), color, valign: Align::Center, ..Default::default() },
            );
            job.into()
        } else {
            text.into()
        }
    }

    fn icon_button(&self, ui: &mut egui::Ui, glyph: char, fallback: &str, tip: &str, enabled: bool) -> egui::Response {
        let b = egui::Button::new(self.ic(glyph, fallback)).frame(false).min_size(Vec2::new(30.0, 28.0));
        ui.add_enabled(enabled, b).on_hover_text(tip)
    }

    /// Kabuk simgesini (ayrıştırma adı veya yol) çiz.
    pub fn shell_icon(&mut self, ui: &mut egui::Ui, parse: &Path, size: f32) {
        let key = IconKey::PathIcon { path: parse.to_path_buf(), size: 32 };
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        if let Some(t) = self.icons.get(&key) {
            ui.painter().image(t, rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        }
    }

    pub fn draw(&mut self, ctx: &egui::Context) {
        self.draw_tabs(ctx);
        self.draw_address(ctx);
        self.draw_commands(ctx);
        if self.settings.show_status {
            self.draw_status(ctx);
        }
        self.draw_panes(ctx);
        self.draw_jobs(ctx);
        self.draw_toasts(ctx);
        self.draw_settings(ctx);
        self.draw_dialog(ctx);
        self.handle_external_drop(ctx);
    }

    /// Kenar çubuğu, önizleme ve dosya alanı (dosya seçicide de aynısı).
    pub(super) fn draw_panes(&mut self, ctx: &egui::Context) {
        if self.settings.show_nav {
            let side_fill = self.settings.area_fill(Area::Nav, self.theme_dark());
            egui::SidePanel::left("nav")
                .frame(egui::Frame::side_top_panel(&ctx.style()).fill(side_fill))
                .resizable(true)
                .default_width(230.0)
                .width_range(150.0..=500.0)
                .show(ctx, |ui| {
                    self.apply_area_text(ui, Area::Nav);
                    self.draw_nav(ui)
                });
        }
        if self.settings.show_preview {
            let side_fill = self.settings.area_fill(Area::Preview, self.theme_dark());
            egui::SidePanel::right("preview")
                .frame(egui::Frame::side_top_panel(&ctx.style()).fill(side_fill))
                .resizable(true)
                .default_width(300.0)
                .width_range(200.0..=700.0)
                .show(ctx, |ui| {
                    self.apply_area_text(ui, Area::Preview);
                    self.draw_preview(ui)
                });
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(&ctx.style()).fill(self.settings.area_fill(Area::Content, self.theme_dark())).inner_margin(0.0))
            .show(ctx, |ui| {
                self.apply_area_text(ui, Area::Content);
                match self.split {
                    Some(panes) => self.draw_split(ui, panes),
                    None => self.draw_main(ui),
                }
            });
    }

    /// Bölünmüş görünüm: iki sekme yan yana. Her bölme çizilirken etkin sekme geçici olarak o bölmenin sekmesidir;
    /// bir bölmeye tıklamak onu etkin yapar (araç çubuğu, adres çubuğu ve klavye etkin bölmeye göre çalışır).
    fn draw_split(&mut self, ui: &mut egui::Ui, mut panes: [usize; 2]) {
        if panes.iter().any(|&p| p >= self.tabs.len()) || panes[0] == panes[1] {
            self.split = None;
            return self.draw_main(ui);
        }
        // Sekme şeridinden başka bir sekme seçildiyse etkin taraftaki bölmede açılır.
        if !panes.contains(&self.active) {
            panes[self.split_side] = self.active;
            self.split = Some(panes);
        }
        self.split_side = usize::from(self.active == panes[1]);
        let real_active = self.active;
        let full = ui.available_rect_before_wrap();
        let mid = full.center().x;
        let rects = [egui::Rect::from_min_max(full.min, egui::pos2(mid - 1.0, full.max.y)), egui::Rect::from_min_max(egui::pos2(mid + 1.0, full.min.y), full.max)];
        let accent = ui.visuals().selection.stroke.color;
        let mut focus = None;
        for side in 0..2 {
            let r = rects[side];
            // Yalnızca bölmenin kendisine tıklama: üstündeki açık menüye/pencereye tıklama bölme değiştirmez.
            let layer = ui.layer_id();
            let press = ui.input(|i| i.pointer.interact_pos().filter(|_| i.pointer.any_pressed()));
            if press.is_some_and(|p| r.contains(p) && ui.ctx().layer_id_at(p) == Some(layer)) {
                focus = Some(panes[side]);
            }
            self.active = panes[side];
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r).id_salt(("split-pane", side)));
            child.set_clip_rect(r);
            self.draw_main(&mut child);
            if panes[side] == real_active {
                ui.painter().rect_stroke(r.shrink(1.0), 0.0, egui::Stroke::new(1.5_f32, accent), egui::StrokeKind::Inside);
            }
        }
        ui.painter().vline(mid, full.y_range(), ui.visuals().widgets.noninteractive.bg_stroke);
        ui.allocate_rect(full, Sense::hover());
        self.active = focus.unwrap_or(real_active);
    }

    // -----------------------------------------------------------------------

    /// Sekme şeridi = başlık çubuğu (Windows 11 Gezgini gibi). Özel başlık çubuğu
    /// açıksa sağda simge durumuna küçült / büyüt / kapat düğmeleri çizilir ve boş
    /// alanlar pencereyi sürüklemek için Windows'a bildirilir.
    fn draw_tabs(&mut self, ctx: &egui::Context) {
        let custom = self.settings.custom_titlebar;
        let title_h = if custom { 42.0 } else { 38.0 };
        let dark = self.theme_dark();
        let fill = self.settings.area_fill(Area::Title, dark);
        let active_fill = self.settings.area_fill(Area::Toolbar, dark);
        let active_text = self.settings.area_text(Area::Toolbar, dark);
        egui::TopBottomPanel::top("tabs")
            .exact_height(title_h)
            .frame(egui::Frame::new().fill(fill))
            .show_separator_line(false)
            .show(ctx, |ui| {
                self.apply_area_text(ui, Area::Title);
                let full = ui.max_rect();
                let ppp = ctx.pixels_per_point();
                let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
                let maximized = win::is_maximized();
                let vis = ui.visuals().clone();
                let fg = if focused { vis.text_color() } else { vis.weak_text_color() };

                let btn_w = 46.0;
                let caption_w = if custom { btn_w * 3.0 } else { 0.0 };
                let left_pad = 8.0;
                let tab_h = 34.0;
                let tab_top = full.bottom() - tab_h;
                let new_btn_w = 36.0;
                let min_drag = if custom { 56.0 } else { 0.0 };
                let n = self.tabs.len();
                let avail = full.width() - caption_w - left_pad - new_btn_w - min_drag - 8.0;
                let w = (avail / n as f32 - 2.0).clamp(56.0, 240.0);

                let mut x = full.left() + left_pad;
                self.tab_rects.clear();
                for i in 0..n {
                    let active = i == self.active;
                    // Etkin sekme adres çubuğu renginde olduğundan yazısı da ona göre
                    let fg = if active { active_text.map(|c| if focused { c } else { c.gamma_multiply(0.6) }).unwrap_or(fg) } else { fg };
                    let rect = egui::Rect::from_min_size(egui::pos2(x, tab_top), Vec2::new(w, tab_h));
                    self.tab_rects.push(rect);
                    x += w + 2.0;
                    let resp = ui.interact(rect, ui.id().with(("tab", i)), Sense::click());
                    let bg = if active {
                        active_fill
                    } else if resp.hovered() {
                        vis.widgets.hovered.weak_bg_fill
                    } else {
                        Color32::TRANSPARENT
                    };
                    if self.settings.ui_style == UiStyle::Kristal {
                        // Kesik köşeli sekme; etkin olanın kenarı vurgu renginde.
                        let pts = kristal::cut_corners(rect.shrink2(Vec2::new(1.0, 2.0)), 9.0);
                        let stroke = if active { egui::Stroke::new(1.2_f32, kristal::palette(vis.dark_mode, self.settings.accent).accent) } else { egui::Stroke::NONE };
                        ui.painter().add(egui::Shape::convex_polygon(pts, bg, stroke));
                    } else {
                        ui.painter().rect_filled(rect, egui::CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }, bg);
                    }
                    // Etkin olmayan sekmeler arasında ince ayraç
                    if !active && i + 1 != self.active && i + 1 < n {
                        ui.painter().vline(rect.right() + 1.0, rect.y_range().shrink(9.0), vis.widgets.noninteractive.bg_stroke);
                    }
                    let close_rect = egui::Rect::from_center_size(egui::pos2(rect.right() - 17.0, rect.center().y), Vec2::splat(22.0));
                    let text_rect = egui::Rect::from_min_max(rect.min + Vec2::new(34.0, 0.0), egui::pos2(close_rect.left() - 2.0, rect.bottom()));
                    let icon_rect = egui::Rect::from_center_size(egui::pos2(rect.left() + 18.0, rect.center().y), Vec2::splat(16.0));
                    let key = IconKey::PathIcon { path: self.tabs[i].loc.icon_parse(), size: 32 };
                    if let Some(t) = self.icons.get(&key) {
                        ui.painter().image(t, icon_rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                    }
                    let title = self.tabs[i].loc.title();
                    let galley = crate::gui::views::galley(ui, &title, egui::FontId::proportional(13.0), fg, text_rect.width(), 1);
                    ui.painter().galley(egui::pos2(text_rect.left(), rect.center().y - galley.size().y / 2.0), galley, fg);
                    let close = ui.interact(close_rect, ui.id().with(("tabclose", i)), Sense::click());
                    if close.hovered() {
                        ui.painter().rect_filled(close_rect, 4.0, vis.widgets.hovered.bg_fill);
                    }
                    if resp.hovered() || active || close.hovered() {
                        ui.painter().text(
                            close_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            if self.has_icon_font { g::CLOSE.to_string() } else { "×".into() },
                            egui::FontId::new(9.0, egui::FontFamily::Name("icons".into())),
                            fg,
                        );
                    }
                    if close.clicked() || resp.middle_clicked() {
                        self.actions.push(Action::CloseTab(i));
                    } else if resp.clicked() {
                        self.actions.push(Action::SelectTab(i));
                    }
                    if resp.dnd_hover_payload::<DragPaths>().is_some() && !active {
                        self.actions.push(Action::SelectTab(i));
                    }
                    resp.on_hover_text(match &self.tabs[i].loc {
                        Loc::Dir(p) => p.display().to_string(),
                        l => l.title(),
                    });
                }
                // Yeni sekme düğmesi
                let nb = egui::Rect::from_center_size(egui::pos2(x + new_btn_w / 2.0, tab_top + tab_h / 2.0 - 1.0), Vec2::new(32.0, 28.0));
                let nr = ui.interact(nb, ui.id().with("newtab"), Sense::click());
                if nr.hovered() {
                    ui.painter().rect_filled(nb, 6.0, vis.widgets.hovered.weak_bg_fill);
                }
                ui.painter().text(nb.center(), egui::Align2::CENTER_CENTER, if self.has_icon_font { g::ADD.to_string() } else { "+".into() }, egui::FontId::new(12.0, egui::FontFamily::Name("icons".into())), fg);
                if nr.on_hover_text("Yeni sekme (Ctrl+T)").clicked() {
                    self.actions.push(Action::NewTab(Loc::Home));
                }

                if !custom {
                    win::set_title_regions(win::TitleRegions::default());
                    return;
                }

                // --- Pencere düğmeleri (Windows 11 tarzı)
                let caption_left = full.right() - caption_w;
                let to_px = |r: egui::Rect| windows::Win32::Foundation::RECT {
                    left: (r.left() * ppp).round() as i32,
                    top: (r.top() * ppp).round() as i32,
                    right: (r.right() * ppp).round() as i32,
                    bottom: (r.bottom() * ppp).round() as i32,
                };
                let min_r = egui::Rect::from_min_size(egui::pos2(caption_left, full.top()), Vec2::new(btn_w, title_h));
                let max_r = min_r.translate(Vec2::new(btn_w, 0.0));
                let close_r = max_r.translate(Vec2::new(btn_w, 0.0));
                let hover_fill = if vis.dark_mode { Color32::from_white_alpha(18) } else { Color32::from_black_alpha(14) };
                let press_fill = if vis.dark_mode { Color32::from_white_alpha(10) } else { Color32::from_black_alpha(8) };
                let glyph = |c: char, fallback: &str| -> String { if self.has_icon_font { c.to_string() } else { fallback.to_string() } };
                let icon_font = egui::FontId::new(10.0, egui::FontFamily::Name("icons".into()));

                // Simge durumuna küçült
                let mr = ui.interact(min_r, ui.id().with("cap_min"), Sense::click());
                if mr.is_pointer_button_down_on() {
                    ui.painter().rect_filled(min_r, 0.0, press_fill);
                } else if mr.hovered() {
                    ui.painter().rect_filled(min_r, 0.0, hover_fill);
                }
                ui.painter().text(min_r.center(), egui::Align2::CENTER_CENTER, glyph('\u{E921}', "—"), icon_font.clone(), fg);
                if mr.on_hover_text("Simge durumuna küçült").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }

                // Büyüt / Önceki boyut (Windows yaslama düzenleri için HTMAXBUTTON)
                let st = win::max_button_state();
                let xr = ui.interact(max_r, ui.id().with("cap_max"), Sense::click());
                if st == 2 || xr.is_pointer_button_down_on() {
                    ui.painter().rect_filled(max_r, 0.0, press_fill);
                } else if st == 1 || xr.hovered() {
                    ui.painter().rect_filled(max_r, 0.0, hover_fill);
                }
                let mg = if maximized { glyph('\u{E923}', "❐") } else { glyph('\u{E922}', "☐") };
                ui.painter().text(max_r.center(), egui::Align2::CENTER_CENTER, mg, icon_font.clone(), fg);
                if xr.clicked() {
                    win::toggle_maximize();
                }

                // Kapat
                let cr = ui.interact(close_r, ui.id().with("cap_close"), Sense::click());
                let close_hot = cr.hovered() || cr.is_pointer_button_down_on();
                if cr.is_pointer_button_down_on() {
                    ui.painter().rect_filled(close_r, egui::CornerRadius { ne: if maximized { 0 } else { 8 }, ..Default::default() }, Color32::from_rgb(148, 20, 22));
                } else if cr.hovered() {
                    ui.painter().rect_filled(close_r, egui::CornerRadius { ne: if maximized { 0 } else { 8 }, ..Default::default() }, Color32::from_rgb(196, 43, 28));
                }
                ui.painter().text(close_r.center(), egui::Align2::CENTER_CENTER, glyph('\u{E8BB}', "✕"), icon_font, if close_hot { Color32::WHITE } else { fg });
                if cr.on_hover_text("Kapat").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }

                // Sürüklenebilir alanlar: sekmelerin üstündeki şerit ve "+" ile düğmeler arası boşluk
                let drag_top = egui::Rect::from_min_max(full.min, egui::pos2(caption_left, tab_top));
                let drag_gap = egui::Rect::from_min_max(egui::pos2(nb.right() + 4.0, full.top()), egui::pos2(caption_left, full.bottom()));
                let mut drag = vec![to_px(drag_top)];
                if drag_gap.width() > 4.0 {
                    drag.push(to_px(drag_gap));
                }
                win::set_title_regions(win::TitleRegions { drag, max_button: Some(to_px(max_r)) });
            });
    }

    pub(super) fn draw_address(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("address")
            .frame(egui::Frame::side_top_panel(&ctx.style()).fill(self.settings.area_fill(Area::Toolbar, self.theme_dark())).inner_margin(egui::Margin::symmetric(6, 6)))
            .show(ctx, |ui| {
                self.apply_area_text(ui, Area::Toolbar);
                ui.horizontal(|ui| {
                    let a = self.active;
                    let can_back = !self.tabs[a].back.is_empty();
                    let can_fwd = !self.tabs[a].fwd.is_empty();
                    let can_up = self.tabs[a].loc != Loc::Home;
                    let b = self.icon_button(ui, g::BACK, "←", "Geri (Alt+Sol ok)", can_back);
                    if b.clicked() {
                        self.actions.push(Action::Back);
                    }
                    let b = self.icon_button(ui, g::FORWARD, "→", "İleri (Alt+Sağ ok)", can_fwd);
                    if b.clicked() {
                        self.actions.push(Action::Forward);
                    }
                    let b = self.icon_button(ui, g::UP, "↑", "Üst klasör (Alt+Yukarı ok)", can_up);
                    if b.clicked() {
                        self.actions.push(Action::Up);
                    }
                    let b = self.icon_button(ui, g::REFRESH, "⟳", "Yenile (F5)", true);
                    if b.clicked() {
                        self.actions.push(Action::Refresh);
                    }
                    let search_w = (ui.available_width() * 0.26).clamp(150.0, 340.0);
                    let scope_w = self.search_scope_width(ui);
                    let kristal_ui = self.settings.ui_style == UiStyle::Kristal;
                    let toggle_w = if kristal_ui { 2.0 * 30.0 + 2.0 * ui.spacing().item_spacing.x } else { 0.0 };
                    let addr_w = ui.available_width() - search_w - scope_w - toggle_w - 3.0 * ui.spacing().item_spacing.x - 4.0;
                    self.draw_breadcrumb(ui, addr_w);
                    if kristal_ui {
                        // Izgara / liste: hatırlanan kart boyutu ya da liste türü korunur (kristal::grid_button/list_button).
                        let v = self.settings.view;
                        let list = kristal::kmode(v) == kristal::KMode::List;
                        if ui.add(egui::Button::new("▦").selected(!list).min_size(Vec2::new(30.0, 28.0))).on_hover_text("Izgara (kartlar)").clicked() {
                            self.actions.push(Action::SetView(kristal::grid_button(v)));
                        }
                        if ui.add(egui::Button::new("☰").selected(list).min_size(Vec2::new(30.0, 28.0))).on_hover_text("Liste").clicked() {
                            self.actions.push(Action::SetView(kristal::list_button(v)));
                        }
                    }
                    self.draw_search_scope(ui, scope_w);
                    self.draw_search_box(ui, search_w);
                });
            });
    }

    fn draw_breadcrumb(&mut self, ui: &mut egui::Ui, width: f32) {
        let a = self.active;
        let h = 30.0;
        let (rect, bg_resp) = ui.allocate_exact_size(Vec2::new(width, h), Sense::click());
        let vis = ui.visuals().clone();
        ui.painter().rect(rect, 4.0, vis.extreme_bg_color, vis.widgets.inactive.bg_stroke, egui::StrokeKind::Inside);

        if let Some(mut text) = self.tabs[a].address_edit.take() {
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(6.0, 4.0))));
            let id = egui::Id::new(("address", a));
            let out = egui::TextEdit::singleline(&mut text).id(id).frame(false).desired_width(rect.width() - 12.0).vertical_align(Align::Center).show(&mut child);
            let resp = out.response;
            if self.tabs[a].address_focus {
                resp.request_focus();
                let mut st = out.state;
                st.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(text.chars().count()),
                )));
                st.store(ui.ctx(), id);
                self.tabs[a].address_focus = false;
            }
            if resp.has_focus() {
                self.text_focus_now = true;
            }
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if resp.lost_focus() && enter {
                let t = text.trim().to_string();
                let loc = match t.to_lowercase().as_str() {
                    "giriş" | "home" => Loc::Home,
                    "bu bilgisayar" | "this pc" | "shell:mycomputerfolder" => Loc::ThisPc,
                    "geri dönüşüm kutusu" | "recycle bin" | "shell:recyclebinfolder" => Loc::Recycle,
                    "ağ" | "network" | "shell:networkplacesfolder" => Loc::Shell(win::NETWORK_PARSE.into(), "Ağ".into()),
                    "linux" | "wsl" => Loc::Shell(win::LINUX_PARSE.into(), "Linux".into()),
                    "galeri" | "gallery" => Loc::Shell(win::GALLERY_PARSE.into(), "Galeri".into()),
                    _ => Loc::Dir(PathBuf::from(t)),
                };
                self.actions.push(Action::Navigate(loc));
            } else if !(resp.lost_focus() || esc) {
                self.tabs[a].address_edit = Some(text);
            }
            return;
        }

        // Kırıntı (breadcrumb) görünümü
        let inner = rect.shrink2(Vec2::new(4.0, 2.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(Layout::left_to_right(Align::Center)));
        let loc = self.tabs[a].loc.clone();
        let mut segs: Vec<(String, Loc)> = Vec::new();
        match &loc {
            Loc::Home => segs.push(("Giriş".into(), Loc::Home)),
            Loc::Recycle => segs.push(("Geri Dönüşüm Kutusu".into(), Loc::Recycle)),
            Loc::ThisPc => segs.push(("Bu bilgisayar".into(), Loc::ThisPc)),
            Loc::Shell(parse, title) => {
                if parse.starts_with("\\\\") {
                    segs.push(("Ağ".into(), Loc::Shell(win::NETWORK_PARSE.into(), "Ağ".into())));
                }
                segs.push((title.clone(), loc.clone()));
            }
            Loc::Dir(p) => {
                let mut anc: Vec<&Path> = p.ancestors().collect();
                anc.reverse();
                // Kök: Linux (WSL), Ağ (UNC), OneDrive / bulut klasörü veya Bu bilgisayar
                let cloud_root = self
                    .nav_items
                    .lock()
                    .unwrap()
                    .iter()
                    .filter_map(|n| n.fs.clone().map(|f| (n.title.clone(), f)))
                    .find(|(_, f)| fsops::is_inside(p, f));
                let unc = crate::gui::app::unc_parts(p);
                if let Some((server, _)) = &unc {
                    if crate::gui::app::is_wsl_server(server) {
                        segs.push(("Linux".into(), Loc::Shell(win::LINUX_PARSE.into(), "Linux".into())));
                    } else {
                        segs.push(("Ağ".into(), Loc::Shell(win::NETWORK_PARSE.into(), "Ağ".into())));
                        segs.push((server.clone(), Loc::Shell(format!("\\\\{server}"), server.clone())));
                    }
                } else if let Some((title, root)) = &cloud_root {
                    segs.push((title.clone(), Loc::Dir(root.clone())));
                } else {
                    segs.push(("Bu bilgisayar".into(), Loc::ThisPc));
                }
                for (k, ap) in anc.into_iter().enumerate() {
                    if let Some((_, root)) = &cloud_root {
                        if unc.is_none() && fsops::is_inside(root, ap) {
                            continue; // bulut kökü ve üstleri zaten gösterildi
                        }
                    }
                    let name = match ap.file_name() {
                        Some(n) => n.to_string_lossy().to_string(),
                        None => match &unc {
                            Some((_, share)) => share.clone(),
                            None => {
                                let root = ap.to_string_lossy().trim_end_matches('\\').to_string();
                                if k == 0 {
                                    self.drive_label(ap).unwrap_or(root)
                                } else {
                                    root
                                }
                            }
                        },
                    };
                    if name.is_empty() {
                        continue;
                    }
                    segs.push((name, Loc::Dir(ap.to_path_buf())));
                }
            }
        }
        egui::ScrollArea::horizontal().stick_to_right(true).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(&mut child, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let icon_key = loc.icon_parse();
                ui.add_space(4.0);
                self.shell_icon(ui, &icon_key, 16.0);
                ui.add_space(4.0);
                let n = segs.len();
                for (k, (name, l)) in segs.into_iter().enumerate() {
                    let r = ui.add(egui::Button::new(RichText::new(&name).size(13.0)).frame(false).min_size(Vec2::new(0.0, 24.0)));
                    if r.clicked() {
                        self.actions.push(Action::Navigate(l.clone()));
                    }
                    if r.middle_clicked() {
                        self.actions.push(Action::NewTab(l.clone()));
                    }
                    if let Some(pl) = r.dnd_release_payload::<DragPaths>() {
                        if let Loc::Dir(d) = &l {
                            let mode = drop_mode(ui, &pl.0, d);
                            self.actions.push(Action::Drop { paths: pl.0.clone(), dest: d.clone(), mode });
                        }
                    }
                    // Alt klasör açılır menüsü
                    let last = k + 1 == n;
                    if let Loc::Dir(d) = &l {
                        let chev = if self.settings.ui_style == UiStyle::Kristal {
                            // Yol zinciri: düzeyler arasında elmas düğüm; son düzeyde dolu, öncekilerde boş.
                            let acc = kristal::palette(ui.visuals().dark_mode, self.settings.accent).accent;
                            RichText::new(if last { "◆" } else { "◇" }).size(10.0).color(acc)
                        } else if self.has_icon_font {
                            RichText::new(g::CHEV_RIGHT.to_string()).family(egui::FontFamily::Name("icons".into())).size(9.0)
                        } else {
                            RichText::new("›")
                        };
                        let d = d.clone();
                        egui::containers::menu::MenuButton::from_button(egui::Button::new(chev).frame(false).min_size(Vec2::new(16.0, 24.0))).ui(ui, |ui| {
                            ui.set_max_height(400.0);
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                let mut subs: Vec<fsops::Entry> = fsops::read_dir(&d)
                                    .unwrap_or_default()
                                    .into_iter()
                                    .filter(|e| e.is_dir && fsops::visible(e, self.settings.show_hidden, self.settings.show_protected))
                                    .collect();
                                subs.sort_by(|a, b| fsops::natural_cmp(&a.name, &b.name));
                                if subs.is_empty() {
                                    ui.weak("(alt klasör yok)");
                                }
                                for s in subs.into_iter().take(500) {
                                    if ui.button(&s.name).clicked() {
                                        self.actions.push(Action::Navigate(Loc::Dir(s.path.clone())));
                                    }
                                }
                            });
                        });
                    } else if !last {
                        ui.label(RichText::new(" › ").weak());
                    }
                }
            });
        });
        // Boş alana tıklayınca düzenleme kipine geç.
        if bg_resp.clicked() {
            self.actions.push(Action::FocusAddress);
        }
    }

    pub fn drive_label(&self, root: &Path) -> Option<String> {
        let d = self.drives.lock().ok()?;
        d.iter().find(|x| fsops::same_path(&x.root, root)).map(|x| x.display())
    }

    /// Dar pencerelerde kapsam seçici yalnızca simge gösterir.
    fn search_scope_width(&self, ui: &egui::Ui) -> f32 {
        if ui.available_width() > 900.0 { 212.0 } else { 64.0 }
    }

    /// Arama kapsamı seçici: [Bu konum | Tüm bilgisayar] — tek tıkla geçiş.
    fn draw_search_scope(&mut self, ui: &mut egui::Ui, width: f32) {
        let a = self.active;
        let in_dir = matches!(self.tabs[a].loc, Loc::Dir(_));
        let global = !in_dir || self.settings.search_global;
        let wide = width > 100.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::hover());
        let vis = ui.visuals().clone();
        ui.painter().rect(rect, 4.0, vis.extreme_bg_color, vis.widgets.inactive.bg_stroke, egui::StrokeKind::Inside);
        let half = rect.width() / 2.0;
        let segs = [
            (false, g::FOLDER, "Bu konum", egui::Rect::from_min_size(rect.min, Vec2::new(half, rect.height()))),
            (true, g::PC, "Tüm bilgisayar", egui::Rect::from_min_size(rect.min + Vec2::new(half, 0.0), Vec2::new(half, rect.height()))),
        ];
        let accent = vis.selection.bg_fill;
        for (is_global, glyph, label, r) in segs {
            let active = is_global == global;
            let usable = if is_global { true } else { in_dir };
            let resp = ui.interact(r, ui.id().with(("scope", is_global)), if usable { Sense::click() } else { Sense::hover() });
            let inner = r.shrink(3.0);
            if active {
                ui.painter().rect_filled(inner, 3.0, accent.gamma_multiply(0.35));
                ui.painter().rect_stroke(inner, 3.0, egui::Stroke::new(1.0_f32, accent), egui::StrokeKind::Inside);
            } else if resp.hovered() && usable {
                ui.painter().rect_filled(inner, 3.0, vis.widgets.hovered.weak_bg_fill);
            }
            let color = if !usable {
                vis.weak_text_color().gamma_multiply(0.6)
            } else if active {
                vis.strong_text_color()
            } else {
                vis.text_color()
            };
            let icon_font = if self.has_icon_font { egui::FontId::new(13.0, egui::FontFamily::Name("icons".into())) } else { egui::FontId::proportional(13.0) };
            let icon = if self.has_icon_font { glyph.to_string() } else if is_global { "PC".into() } else { "📁".into() };
            if wide {
                let gl = ui.painter().layout_no_wrap(label.to_string(), egui::FontId::proportional(13.0), color);
                let total = 18.0 + gl.size().x;
                let x0 = inner.center().x - total / 2.0;
                ui.painter().text(egui::pos2(x0 + 7.0, inner.center().y), egui::Align2::CENTER_CENTER, icon, icon_font, color);
                ui.painter().galley(egui::pos2(x0 + 18.0, inner.center().y - gl.size().y / 2.0), gl, color);
            } else {
                ui.painter().text(inner.center(), egui::Align2::CENTER_CENTER, icon, icon_font, color);
            }
            let tip = match (is_global, usable) {
                (true, _) if !self.settings.index_enabled => "Tüm bilgisayarda ara — şu an kapalı, tıklayınca Ayarlar > Arama açılır".to_string(),
                (true, _) => "Tüm bilgisayarda ara (Everything gibi, anında) — Ctrl+Shift+F".to_string(),
                (false, true) => format!("Yalnızca bu konumda ara: {} ve alt klasörleri", self.tabs[a].loc.title()),
                (false, false) => "Bu konumda klasör araması yok; burada arama tüm bilgisayarda yapılır".to_string(),
            };
            let resp = resp.on_hover_text(tip);
            if resp.clicked() && usable && !active {
                self.actions.push(Action::SetSearchScope(is_global));
            }
        }
        ui.painter().vline(rect.center().x, rect.y_range().shrink(6.0), vis.widgets.noninteractive.bg_stroke);
    }

    fn draw_search_box(&mut self, ui: &mut egui::Ui, width: f32) {
        let a = self.active;
        let in_dir = matches!(self.tabs[a].loc, Loc::Dir(_));
        let index_on = self.settings.index_enabled;
        // Klasörde: klasör araması veya (düğmeyle) tüm bilgisayar. Giriş / Bu bilgisayar: tüm bilgisayar.
        let enabled = in_dir || (index_on && matches!(self.tabs[a].loc, Loc::Home | Loc::ThisPc));
        let global = !in_dir || self.settings.search_global;
        let hint = if global { "Tüm bilgisayarda ara".to_string() } else { format!("Ara: {}", self.tabs[a].loc.title()) };
        let id = egui::Id::new(("search", a));
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::hover());
        let vis = ui.visuals().clone();
        ui.painter().rect(rect, 4.0, vis.extreme_bg_color, vis.widgets.inactive.bg_stroke, egui::StrokeKind::Inside);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(6.0, 4.0))).layout(Layout::left_to_right(Align::Center)));
        child.add_enabled_ui(enabled, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let mut text = self.tabs[a].search_text.clone();
            let w = ui.available_width() - 26.0;
            let resp = ui.add(egui::TextEdit::singleline(&mut text).id(id).frame(false).hint_text(hint).desired_width(w).vertical_align(Align::Center));
            if resp.has_focus() {
                self.text_focus_now = true;
            }
            if resp.changed() {
                self.tabs[a].search_text = text.clone();
                if text.trim().is_empty() {
                    self.clear_search(a);
                } else {
                    // Dizin aramaları anında (Everything gibi yazarken); klasör taraması biraz bekler.
                    let delay = if global { 120 } else { 450 };
                    self.tabs[a].search_due = Some(Instant::now() + Duration::from_millis(delay));
                }
            }
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.start_search(a);
            }
            if resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.clear_search(a);
            }
            if !self.tabs[a].search_text.is_empty() {
                if ui.add(egui::Button::new(self.ic(g::CLOSE, "×")).frame(false)).on_hover_text("Aramayı temizle").clicked() {
                    self.clear_search(a);
                }
            } else {
                ui.label(self.ic(g::SEARCH, "⌕"));
            }
        });
    }

    // -----------------------------------------------------------------------

    pub(super) fn draw_commands(&mut self, ctx: &egui::Context) {
        let fill = self.settings.area_fill(Area::Toolbar, self.theme_dark());
        egui::TopBottomPanel::top("commands").frame(egui::Frame::side_top_panel(&ctx.style()).fill(fill)).show(ctx, |ui| {
            self.apply_area_text(ui, Area::Toolbar);
            if self.settings.ui_style == UiStyle::Kristal {
                // Eylem şeridi: köşeli düğmeler, üzerine gelince vurgu kenarı.
                let acc = kristal::palette(ui.visuals().dark_mode, self.settings.accent).accent;
                let w = &mut ui.visuals_mut().widgets;
                for st in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
                    st.corner_radius = egui::CornerRadius::ZERO;
                }
                w.hovered.bg_stroke = egui::Stroke::new(1.0_f32, acc);
            }
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                let a = self.active;
                let loc = self.tabs[a].loc.clone();
                let has_sel = !self.tabs[a].selected.is_empty();
                let in_dir = matches!(loc, Loc::Dir(_));

                if loc == Loc::Recycle {
                    let bs = !self.bin_selected.is_empty();
                    if ui.add_enabled(bs, egui::Button::new(self.ic_label(g::RESTORE, "Seçilenleri geri yükle"))).clicked() {
                        self.actions.push(Action::BinRestore);
                    }
                    if ui.add_enabled(bs, egui::Button::new(self.ic_label(g::DELETE, "Kalıcı olarak sil"))).clicked() {
                        self.actions.push(Action::BinPurge);
                    }
                    if ui.add_enabled(!self.bin.is_empty(), egui::Button::new(self.ic_label(g::DELETE, "Geri Dönüşüm Kutusunu boşalt"))).clicked() {
                        self.actions.push(Action::BinEmpty);
                    }
                    if ui.button(self.ic_label(g::REFRESH, "Yenile")).clicked() {
                        self.actions.push(Action::BinRefresh);
                    }
                    ui.separator();
                    if ui.button("Tümünü seç").clicked() {
                        self.actions.push(Action::SelectAll);
                    }
                    return;
                }

                // Yeni
                ui.add_enabled_ui(in_dir, |ui| {
                    ui.menu_button(self.ic_label(g::ADD, "Yeni"), |ui| self.new_menu(ui));
                });
                ui.separator();
                let cut = ui.add_enabled(has_sel && in_dir, egui::Button::new(self.ic(g::CUT, "Kes")).frame(false).min_size(Vec2::new(32.0, 28.0))).on_hover_text("Kes (Ctrl+X)");
                if cut.clicked() {
                    self.actions.push(Action::Cut);
                }
                let cp = ui.add_enabled(has_sel, egui::Button::new(self.ic(g::COPY, "Kopyala")).frame(false).min_size(Vec2::new(32.0, 28.0))).on_hover_text("Kopyala (Ctrl+C)");
                if cp.clicked() {
                    self.actions.push(Action::Copy);
                }
                let can_paste = in_dir && win::clipboard_has_files();
                let ps = ui.add_enabled(can_paste, egui::Button::new(self.ic(g::PASTE, "Yapıştır")).frame(false).min_size(Vec2::new(32.0, 28.0))).on_hover_text("Yapıştır (Ctrl+V)");
                if ps.clicked() {
                    self.actions.push(Action::Paste);
                }
                let rn = ui.add_enabled(has_sel && in_dir, egui::Button::new(self.ic(g::RENAME, "Ad")).frame(false).min_size(Vec2::new(32.0, 28.0))).on_hover_text("Yeniden adlandır (F2)");
                if rn.clicked() {
                    self.actions.push(Action::StartRename);
                }
                let dl = ui.add_enabled(has_sel && in_dir, egui::Button::new(self.ic(g::DELETE, "Sil")).frame(false).min_size(Vec2::new(32.0, 28.0))).on_hover_text("Sil (Del) — Shift+Del kalıcı siler");
                if dl.clicked() {
                    let permanent = ui.input(|i| i.modifiers.shift);
                    self.actions.push(Action::Delete { permanent });
                }
                let pr = ui.add_enabled(in_dir || has_sel, egui::Button::new(self.ic(g::INFO, "Özellikler")).frame(false).min_size(Vec2::new(32.0, 28.0))).on_hover_text("Özellikler (Alt+Enter)");
                if pr.clicked() {
                    self.actions.push(Action::Properties);
                }
                ui.separator();
                ui.menu_button(self.ic_label(g::SORT, "Sırala"), |ui| self.sort_menu(ui));
                ui.menu_button(self.ic_label(g::VIEW, "Görünüm"), |ui| self.view_menu(ui));
                ui.separator();
                ui.menu_button(self.ic(g::MORE, "..."), |ui| self.more_menu(ui));

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let picking = self.tab().only.is_some();
                    if !picking && ui.add(egui::Button::new(self.ic('\u{E713}', "Ayarlar")).frame(false).min_size(Vec2::new(32.0, 28.0))).on_hover_text("Ayarlar (Ctrl+,)").clicked() {
                        self.settings_open = !self.settings_open;
                    }
                    let label = if self.settings.show_preview { "Önizlemeyi gizle" } else { "Ayrıntılar" };
                    if ui.add(egui::Button::new(self.ic_label(g::PREVIEW, label)).selected(self.settings.show_preview)).on_hover_text("Önizleme / ayrıntılar bölmesi (Alt+P)").clicked() {
                        self.actions.push(Action::TogglePreview);
                    }
                });
            });
            ui.add_space(3.0);
        });
    }

    pub fn new_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button(self.ic_label(g::FOLDER, "Klasör")).on_hover_text("Ctrl+Shift+N").clicked() {
            self.actions.push(Action::NewFolder);
        }
        if ui.button("Metin Belgesi").clicked() {
            self.actions.push(Action::NewTextFile);
        }
        if ui.button("Sıkıştırılmış (zip) Klasör").clicked() {
            self.actions.push(Action::NewZip);
        }
        if ui.button("Diğer dosya…").clicked() {
            self.actions.push(Action::NewEmptyFile);
        }
        ui.separator();
        if ui.add_enabled(win::clipboard_has_files(), egui::Button::new("Kısayol yapıştır")).on_hover_text("Ctrl+Shift+V").clicked() {
            self.actions.push(Action::PasteShortcut);
        }
        if ui.button("Windows \"Yeni\" menüsü (Word, Excel...)").clicked() {
            self.actions.push(Action::NativeMenu { background: true });
        }
    }

    pub fn sort_menu(&mut self, ui: &mut egui::Ui) {
        let keys = [
            (SortKey::Name, "Ad"),
            (SortKey::Modified, "Değiştirme tarihi"),
            (SortKey::Type, "Tür"),
            (SortKey::Size, "Boyut"),
            (SortKey::Created, "Oluşturma tarihi"),
        ];
        for (k, n) in keys {
            if ui.radio(self.settings.sort_key == k, n).clicked() {
                if self.settings.sort_key != k {
                    self.actions.push(Action::SortBy(k));
                }
                ui.close();
            }
        }
        ui.separator();
        if ui.radio(self.settings.sort_asc, "Artan").clicked() {
            self.actions.push(Action::SortAsc(true));
            ui.close();
        }
        if ui.radio(!self.settings.sort_asc, "Azalan").clicked() {
            self.actions.push(Action::SortAsc(false));
            ui.close();
        }
        ui.separator();
        ui.menu_button("Grupla", |ui| {
            for g in fsops::GroupBy::ALL {
                if ui.radio(self.settings.group_by == g, g.label()).clicked() {
                    self.actions.push(Action::GroupBy(g));
                    ui.close();
                }
            }
        });
        if let Some(d) = self.tab().dir() {
            ui.separator();
            let has = self.settings.folder_prefs.contains_key(&crate::gui::app::folder_key(d));
            ui.weak("Ayarlar yalnızca bu klasör için kaydedilir.");
            if ui.add_enabled(has, egui::Button::new("Bu klasörü varsayılana döndür")).clicked() {
                self.actions.push(Action::ResetFolderPrefs);
                ui.close();
            }
        }
    }

    pub fn view_menu(&mut self, ui: &mut egui::Ui) {
        if self.settings.ui_style == UiStyle::Kristal {
            // Kristal'de yalnızca farklı görünen dört seçenek.
            let cur = kristal::kmode(self.settings.view);
            for (label, v) in [("Liste", ViewMode::Details), ("Küçük kartlar", ViewMode::Small), ("Orta kartlar", ViewMode::Medium), ("Büyük kartlar", ViewMode::Large)] {
                if ui.radio(cur == kristal::kmode(v), label).clicked() {
                    self.actions.push(Action::SetView(v));
                    ui.close();
                }
            }
        }
        for v in ViewMode::ALL.into_iter().filter(|_| self.settings.ui_style == UiStyle::Classic) {
            let r = ui.radio(self.settings.view == v, v.label()).on_hover_text(v.shortcut());
            if r.clicked() {
                self.actions.push(Action::SetView(v));
                ui.close();
            }
        }
        ui.separator();
        ui.menu_button("Göster", |ui| {
            if ui.checkbox(&mut self.settings.show_nav.clone(), "Gezinti bölmesi").clicked() {
                self.actions.push(Action::ToggleNav);
            }
            if ui.checkbox(&mut self.settings.show_preview.clone(), "Önizleme / ayrıntılar bölmesi").clicked() {
                self.actions.push(Action::TogglePreview);
            }
            if ui.checkbox(&mut self.split.is_some(), "Bölünmüş görünüm (Ctrl+Shift+S)").clicked() {
                self.actions.push(Action::ToggleSplit);
            }
            if ui.checkbox(&mut self.settings.show_ext.clone(), "Dosya adı uzantıları").clicked() {
                self.actions.push(Action::ToggleExt);
            }
            if ui.checkbox(&mut self.settings.show_hidden.clone(), "Gizli öğeler").clicked() {
                self.actions.push(Action::ToggleHidden);
            }
        });
        if self.split.is_some() && ui.button("İki klasörü karşılaştır").on_hover_text("Öbür tarafta olmayan ya da farklı olan öğeleri seçer").clicked() {
            self.actions.push(Action::CompareSplit);
            ui.close();
        }
        if self.settings.view == ViewMode::Details {
            ui.menu_button("Sütunlar", |ui| self.columns_menu(ui));
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Yakınlaştırma:");
            if ui.button("−").clicked() {
                let z = (ui.ctx().zoom_factor() - 0.1).max(0.6);
                ui.ctx().set_zoom_factor(z);
            }
            ui.label(format!("%{:.0}", ui.ctx().zoom_factor() * 100.0));
            if ui.button("+").clicked() {
                let z = (ui.ctx().zoom_factor() + 0.1).min(2.5);
                ui.ctx().set_zoom_factor(z);
            }
        });
    }

    pub fn columns_menu(&mut self, ui: &mut egui::Ui) {
        for c in 1..COL_NAMES.len() - 1 {
            let mut v = self.settings.col_visible[c];
            if ui.checkbox(&mut v, COL_NAMES[c]).changed() {
                self.settings.col_visible[c] = v;
            }
        }
    }

    fn more_menu(&mut self, ui: &mut egui::Ui) {
        let a = self.active;
        let has_sel = !self.tabs[a].selected.is_empty();
        let dir = self.tabs[a].dir().map(|p| p.to_path_buf());
        let in_dir = dir.is_some();
        let undo_tip = self.undo.last().map(|u| u.describe()).unwrap_or_default();
        let redo_tip = self.redo.last().map(|u| u.describe()).unwrap_or_default();
        if ui.add_enabled(!self.undo.is_empty(), egui::Button::new(self.ic_label(g::UNDO, "Geri al")).shortcut_text("Ctrl+Z")).on_hover_text(undo_tip).clicked() {
            self.actions.push(Action::Undo);
        }
        if ui.add_enabled(!self.redo.is_empty(), egui::Button::new(self.ic_label(g::REDO, "Yinele")).shortcut_text("Ctrl+Y")).on_hover_text(redo_tip).clicked() {
            self.actions.push(Action::Redo);
        }
        ui.separator();
        if ui.add(egui::Button::new("Tümünü seç").shortcut_text("Ctrl+A")).clicked() {
            self.actions.push(Action::SelectAll);
        }
        if ui.button("Hiçbirini seçme").clicked() {
            self.actions.push(Action::SelectNone);
        }
        if ui.button("Seçimi ters çevir").clicked() {
            self.actions.push(Action::InvertSelection);
        }
        ui.separator();
        if ui.add(egui::Button::new("Yolu kopyala").shortcut_text("Ctrl+Shift+C")).clicked() {
            self.actions.push(Action::CopyPath);
        }
        if ui.add_enabled(has_sel && in_dir, egui::Button::new("Kısayol oluştur")).clicked() {
            self.actions.push(Action::CreateShortcut);
        }
        if ui.add_enabled(has_sel && in_dir, egui::Button::new("ZIP dosyasına sıkıştır")).clicked() {
            self.actions.push(Action::Compress);
        }
        let images = has_sel
            && in_dir
            && self.tabs[a].selected_paths().iter().all(|p| p.extension().is_some_and(|e| crate::platform::imaging::is_image_ext(&e.to_string_lossy().to_lowercase())));
        if images {
            ui.menu_button("Görüntüyü dönüştür", |ui| {
                for (i, (name, ext, _)) in crate::platform::imaging::TARGETS.iter().enumerate() {
                    if ui.button(format!("{name} (.{ext})")).clicked() {
                        self.actions.push(Action::Convert(i));
                        ui.close();
                    }
                }
            });
        }
        if ui.add_enabled(self.tabs[a].selected.len() > 1, egui::Button::new("Toplu yeniden adlandır…")).clicked() {
            self.actions.push(Action::ShowDialog(DialogKind::BatchRename));
        }
        ui.separator();
        if let Some(d) = dir.clone() {
            if ui.button("Terminalde aç").clicked() {
                self.actions.push(Action::Terminal(d.clone()));
            }
            if ui.button("PowerShell'i burada aç").clicked() {
                self.actions.push(Action::PowerShell(d.clone()));
            }
            if ui.add(egui::Button::new("Yeni pencerede aç").shortcut_text("Ctrl+N")).clicked() {
                self.actions.push(Action::NewWindow(d.clone()));
            }
            let pinned = self.is_pinned(&d);
            if ui.button(if pinned { "Hızlı erişimden kaldır" } else { "Bu klasörü Hızlı erişime sabitle" }).clicked() {
                self.actions.push(if pinned { Action::Unpin(d) } else { Action::Pin(d) });
            }
        }
        ui.separator();
        if ui.button("Ağ sürücüsüne bağlan…").clicked() {
            self.actions.push(Action::MapDrive);
        }
        if ui.button("Ağ sürücüsü bağlantısını kes…").clicked() {
            self.actions.push(Action::DisconnectDrive);
        }
        ui.separator();
        if ui.add(egui::Button::new("Ayarlar…").shortcut_text("Ctrl+,")).clicked() {
            self.actions.push(Action::ShowDialog(DialogKind::Options));
        }
        if ui.add(egui::Button::new("Klavye kısayolları").shortcut_text("F1")).clicked() {
            self.actions.push(Action::ShowDialog(DialogKind::Shortcuts));
        }
    }

    // -----------------------------------------------------------------------
    // Gezinti bölmesi

    fn nav_row(&mut self, ui: &mut egui::Ui, depth: usize, label: &str, icon: IconKey, loc: Loc, expand: Option<PathBuf>) -> egui::Response {
        let h = 26.0;
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
        let a = self.active;
        let selected = self.tabs[a].loc == loc || matches!((&self.tabs[a].loc, &loc), (Loc::Dir(x), Loc::Dir(y)) if fsops::same_path(x, y));
        let vis = ui.visuals().clone();
        let drop_hover = resp.dnd_hover_payload::<DragPaths>().is_some() && matches!(loc, Loc::Dir(_));
        let (sel_fill, hover_fill) = self.area_selection(Area::Nav, &vis);
        let kristal_ui = self.settings.ui_style == UiStyle::Kristal;
        if kristal_ui {
            // Kristal ray: kesik köşeli seçim zemini.
            let pts = kristal::cut_corners(rect.shrink2(Vec2::new(2.0, 1.0)), 7.0);
            if selected {
                ui.painter().add(egui::Shape::convex_polygon(pts, sel_fill, egui::Stroke::NONE));
            } else if resp.hovered() || drop_hover {
                ui.painter().add(egui::Shape::convex_polygon(pts, hover_fill, egui::Stroke::NONE));
            }
        } else if selected {
            ui.painter().rect_filled(rect, 4.0, sel_fill);
        } else if resp.hovered() || drop_hover {
            ui.painter().rect_filled(rect, 4.0, hover_fill);
        }
        let x0 = rect.left() + 4.0 + depth as f32 * 14.0;
        // Genişletme oku
        let mut toggled = false;
        if let Some(p) = &expand {
            let chev_rect = egui::Rect::from_min_size(egui::pos2(x0, rect.top()), Vec2::new(16.0, h));
            let open = self.tree_open.contains(p);
            let has_children = self.tree_children.get(p).map(|c| !c.is_empty()).unwrap_or(true);
            if has_children && kristal_ui {
                // Açılır satırda elmas: kapalıyken boş, açıkken 45° dönmüş ve dolu.
                let acc = kristal::palette(vis.dark_mode, self.settings.accent).accent;
                let pts = kristal::regular(4, chev_rect.center(), 4.5, if open { -45.0 } else { 0.0 });
                let fill = if open { acc } else { Color32::TRANSPARENT };
                ui.painter().add(egui::Shape::convex_polygon(pts, fill, egui::Stroke::new(1.2_f32, acc)));
            } else if has_children {
                let glyph = if open { g::CHEV_DOWN } else { g::CHEV_RIGHT };
                let txt = if self.has_icon_font { glyph.to_string() } else if open { "▾".into() } else { "▸".into() };
                ui.painter().text(chev_rect.center(), egui::Align2::CENTER_CENTER, txt, egui::FontId::new(9.0, egui::FontFamily::Name("icons".into())), vis.weak_text_color());
            }
            if resp.clicked() && ui.input(|i| i.pointer.interact_pos()).is_some_and(|pos| chev_rect.contains(pos)) {
                toggled = true;
                if open {
                    self.tree_open.remove(p);
                } else {
                    self.tree_open.insert(p.clone());
                }
            }
        }
        let icon_rect = egui::Rect::from_center_size(egui::pos2(x0 + 26.0, rect.center().y), Vec2::splat(18.0));
        if let Some(t) = self.icons.get(&icon) {
            ui.painter().image(t, icon_rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        }
        let text_x = icon_rect.right() + 8.0;
        let tc = self.settings.name_color(true, vis.text_color());
        let galley = crate::gui::views::galley(ui, label, egui::FontId::proportional(13.5), tc, rect.right() - text_x - 4.0, 1);
        ui.painter().galley(egui::pos2(text_x, rect.center().y - galley.size().y / 2.0), galley, tc);

        if resp.clicked() && !toggled {
            self.actions.push(Action::Navigate(loc.clone()));
        }
        if resp.middle_clicked() {
            self.actions.push(Action::NewTab(loc.clone()));
        }
        if let Loc::Dir(d) = &loc {
            if let Some(pl) = resp.dnd_release_payload::<DragPaths>() {
                let mode = drop_mode(ui, &pl.0, d);
                self.actions.push(Action::Drop { paths: pl.0.clone(), dest: d.clone(), mode });
            }
        }
        let loc2 = loc.clone();
        resp.context_menu(|ui| {
            if ui.button(RichText::new("Aç").strong()).clicked() {
                self.actions.push(Action::Navigate(loc2.clone()));
            }
            if ui.button("Yeni sekmede aç").clicked() {
                self.actions.push(Action::NewTab(loc2.clone()));
            }
            if let Loc::Shell(parse, _) = &loc2 {
                ui.separator();
                if ui.button("Daha fazla seçenek göster").clicked() {
                    self.actions.push(Action::NativeMenuFor(vec![PathBuf::from(parse)]));
                }
            }
            if let Loc::Dir(d) = &loc2 {
                if ui.button("Yeni pencerede aç").clicked() {
                    self.actions.push(Action::NewWindow(d.clone()));
                }
                let pinned = self.is_pinned(d);
                if ui.button(if pinned { "Hızlı erişimden kaldır" } else { "Hızlı erişime sabitle" }).clicked() {
                    self.actions.push(if pinned { Action::Unpin(d.clone()) } else { Action::Pin(d.clone()) });
                }
                ui.separator();
                if ui.add_enabled(win::clipboard_has_files(), egui::Button::new("Yapıştır")).clicked() {
                    self.actions.push(Action::PasteInto(d.clone()));
                }
                if ui.button("Yolu kopyala").clicked() {
                    let _ = win::clipboard_set_text(&format!("\"{}\"", d.display()));
                }
                if ui.button("Terminalde aç").clicked() {
                    self.actions.push(Action::Terminal(d.clone()));
                }
                ui.separator();
                if ui.button("Özellikler").clicked() {
                    self.actions.push(Action::PropertiesOf(vec![d.clone()]));
                }
                if ui.button("Daha fazla seçenek göster").clicked() {
                    self.actions.push(Action::NativeMenuFor(vec![d.clone()]));
                }
            }
            if loc2 == Loc::Recycle && ui.button("Geri Dönüşüm Kutusunu boşalt").clicked() {
                self.actions.push(Action::BinEmpty);
            }
            if loc2 == Loc::ThisPc {
                if ui.button("Ağ sürücüsüne bağlan…").clicked() {
                    self.actions.push(Action::MapDrive);
                }
                if ui.button("Ağ sürücüsü bağlantısını kes…").clicked() {
                    self.actions.push(Action::DisconnectDrive);
                }
            }
        });
        resp
    }

    fn tree_children_of(&mut self, p: &Path) -> Vec<PathBuf> {
        if let Some(c) = self.tree_children.get(p) {
            return c.clone();
        }
        let mut v: Vec<fsops::Entry> = fsops::read_dir(p)
            .unwrap_or_default()
            .into_iter()
            .filter(|e| e.is_dir && fsops::visible(e, self.settings.show_hidden, self.settings.show_protected))
            .collect();
        v.sort_by(|a, b| fsops::natural_cmp(&a.name, &b.name));
        let c: Vec<PathBuf> = v.into_iter().map(|e| e.path).collect();
        self.tree_children.insert(p.to_path_buf(), c.clone());
        c
    }

    fn tree(&mut self, ui: &mut egui::Ui, path: PathBuf, label: String, depth: usize) {
        self.nav_row(ui, depth, &label, IconKey::PathIcon { path: path.clone(), size: 32 }, Loc::Dir(path.clone()), Some(path.clone()));
        if self.tree_open.contains(&path) && depth < 30 {
            for c in self.tree_children_of(&path) {
                let name = c.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                self.tree(ui, c, name, depth + 1);
            }
        }
    }

    /// Ad alanı öğesi: dosya sistemi yolu varsa (OneDrive, Dropbox...) genişletilebilir
    /// klasör ağacı, yoksa (Ağ, Linux, Galeri) sanal klasör satırı.
    fn nav_extra_row(&mut self, ui: &mut egui::Ui, n: &win::NavItem) {
        match &n.fs {
            Some(p) if p.is_dir() => self.tree(ui, p.clone(), n.title.clone(), 0),
            _ => {
                let icon = IconKey::PathIcon { path: PathBuf::from(&n.parse), size: 32 };
                self.nav_row(ui, 0, &n.title, icon, Loc::Shell(n.parse.clone(), n.title.clone()), None);
            }
        }
    }

    fn draw_nav(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(4.0);
            self.nav_row(ui, 0, home_title(), IconKey::PathIcon { path: home_parse().into(), size: 32 }, Loc::Home, None);
            // Galeri, OneDrive ve diğer bulut sağlayıcıları (Gezgin'deki sırayla)
            let nav = self.nav_items.lock().unwrap().clone();
            for n in nav.iter().filter(|n| matches!(n.kind, win::NavKind::Gallery | win::NavKind::OneDrive | win::NavKind::Other)) {
                self.nav_extra_row(ui, n);
            }
            ui.add_space(6.0);
            let pinned = self.settings.pinned.clone();
            for p in pinned {
                let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| p.display().to_string());
                self.tree(ui, p, name, 0);
            }
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(4.0);
            let pc_open = self.tree_open.contains(Path::new(PC_PARSE));
            let r = self.nav_row(ui, 0, "Bu bilgisayar", IconKey::PathIcon { path: PC_PARSE.into(), size: 32 }, Loc::ThisPc, Some(PC_PARSE.into()));
            let _ = r;
            if pc_open {
                if self.drives.lock().unwrap().is_empty() {
                    self.refresh_drives(false);
                }
                let uf = self.user_folders.clone();
                for (n, p) in uf {
                    self.tree(ui, p, n.to_string(), 1);
                }
                let drives = self.drives.lock().unwrap().clone();
                for d in drives {
                    self.tree(ui, d.root.clone(), d.display(), 1);
                }
            }
            for n in nav.iter().filter(|n| matches!(n.kind, win::NavKind::Network | win::NavKind::Linux)) {
                self.nav_extra_row(ui, n);
            }
            ui.add_space(4.0);
            self.nav_row(ui, 0, "Geri Dönüşüm Kutusu", IconKey::PathIcon { path: BIN_PARSE.into(), size: 32 }, Loc::Recycle, None);
            ui.add_space(8.0);
            if self.settings.ui_style == UiStyle::Kristal {
                self.kristal_disk_rings(ui);
            }
        });
    }

    /// Kristal ray altı: her sürücü bir doluluk halkası (%90 üstü kırmızı), ortada harf, altında kullanılan/toplam.
    /// Tıklayınca o sürücüye gider.
    fn kristal_disk_rings(&mut self, ui: &mut egui::Ui) {
        if self.drives.lock().unwrap().is_empty() {
            self.refresh_drives(false);
        }
        let drives = self.drives.lock().unwrap().clone();
        if drives.is_empty() {
            return;
        }
        let pal = kristal::palette(ui.visuals().dark_mode, self.settings.accent);
        ui.add_space(4.0);
        ui.label(RichText::new("DİSKLER").size(10.5).strong().color(pal.text_weak));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for d in drives.iter().filter(|d| d.total > 0) {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(64.0, 74.0), Sense::click());
                let c = egui::pos2(rect.center().x, rect.top() + 24.0);
                let used = 1.0 - d.free as f32 / d.total as f32;
                let col = if used > 0.9 { Color32::from_rgb(0xff, 0x6f, 0x6f) } else { pal.accent };
                let p = ui.painter();
                p.circle_stroke(c, 19.0, egui::Stroke::new(5.0_f32, pal.edge));
                let steps = (used * 48.0).round() as usize;
                let arc: Vec<egui::Pos2> = (0..=steps)
                    .map(|i| {
                        let a = (-90.0 + 360.0 * i as f32 / 48.0).to_radians();
                        egui::pos2(c.x + 19.0 * a.cos(), c.y + 19.0 * a.sin())
                    })
                    .collect();
                if arc.len() > 1 {
                    p.add(egui::Shape::line(arc, egui::Stroke::new(5.0_f32, col)));
                }
                let letter = d.root.to_string_lossy().trim_end_matches('\\').to_string();
                p.text(c, egui::Align2::CENTER_CENTER, &letter, egui::FontId::proportional(11.5), pal.text);
                let gb = |b: u64| format!("{:.0}", b as f64 / 1e9);
                p.text(egui::pos2(c.x, rect.bottom() - 8.0), egui::Align2::CENTER_CENTER, format!("{}/{} GB", gb(d.total - d.free), gb(d.total)), egui::FontId::proportional(10.0), pal.text_weak);
                let resp = resp.on_hover_text(d.display());
                if resp.clicked() {
                    self.actions.push(Action::Navigate(Loc::Dir(d.root.clone())));
                }
            }
        });
    }

    // -----------------------------------------------------------------------
    // Durum çubuğu, işler, bildirimler

    pub(super) fn draw_status(&mut self, ctx: &egui::Context) {
        let fill = self.settings.area_fill(Area::Status, self.theme_dark());
        let kristal_ui = self.settings.ui_style == UiStyle::Kristal;
        let frame = if kristal_ui {
            egui::Frame::new().inner_margin(egui::Margin::symmetric(14, 7))
        } else {
            egui::Frame::side_top_panel(&ctx.style()).fill(fill)
        };
        egui::TopBottomPanel::bottom("status").frame(frame).show_separator_line(!kristal_ui).show(ctx, |ui| {
            self.apply_area_text(ui, Area::Status);
            if kristal_ui {
                // HUD: kesik köşeli şerit; tıklayınca İşlemler penceresi öne gelir.
                let pal = kristal::palette(ui.visuals().dark_mode, self.settings.accent);
                let r = ui.max_rect().expand2(Vec2::new(10.0, 4.0));
                ui.painter().add(egui::Shape::convex_polygon(kristal::cut_corners(r, 10.0), fill, egui::Stroke::new(1.0_f32, pal.accent.gamma_multiply(0.7))));
                if ui.interact(r, ui.id().with("hud"), Sense::click()).clicked() {
                    self.jobs_raise = true;
                }
            }
            ui.horizontal(|ui| {
                if kristal_ui {
                    ui.label(RichText::new("◈").color(kristal::palette(ui.visuals().dark_mode, self.settings.accent).accent));
                }
                ui.spacing_mut().item_spacing.x = 14.0;
                let a = self.active;
                let tab = &self.tabs[a];
                match tab.loc {
                    Loc::Recycle => {
                        ui.label(format!("{} öğe", self.bin.len()));
                        if !self.bin_selected.is_empty() {
                            ui.label(format!("{} öğe seçildi", self.bin_selected.len()));
                        }
                    }
                    Loc::ThisPc if !tab.searching() => {
                        ui.label(format!("{} öğe", self.drives.lock().unwrap().len() + self.user_folders.len()));
                    }
                    _ => {
                        ui.label(format!("{} öğe", fsops::group_thousands(tab.items.len() as u64)));
                        let sel = tab.selected_entries();
                        if !sel.is_empty() {
                            let files: Vec<_> = sel.iter().filter(|e| !e.is_dir).collect();
                            let size: u64 = files.iter().map(|e| e.size).sum();
                            if files.is_empty() {
                                ui.label(format!("{} öğe seçildi", sel.len()));
                            } else {
                                ui.label(format!("{} öğe seçildi  {}", sel.len(), fsops::format_size(size)));
                            }
                        }
                    }
                }
                if tab.loading.is_some() {
                    ui.spinner();
                }
                if let Some(h) = tab.search.as_ref().filter(|h| h.global) {
                    let st = crate::engine::index::status();
                    let total = h.total.load(AO::Relaxed) as usize;
                    if h.done.load(AO::Relaxed) && total > tab.items.len() && total > h.results.lock().unwrap().len() {
                        ui.label(format!("{} eşleşme — ilk {} gösteriliyor, aramayı daraltın", fsops::group_thousands(total as u64), fsops::group_thousands(tab.items.len() as u64)));
                    }
                    if st.scanning {
                        ui.spinner();
                        ui.label(format!("Dizin oluşturuluyor… {} öğe", fsops::group_thousands(st.count)))
                            .on_hover_text("Sonuçlar tarama ilerledikçe kendiliğinden güncellenir.");
                    } else {
                        ui.label(format!("Tüm bilgisayar — {} öğe dizinde", fsops::group_thousands(st.count)));
                    }
                } else if let Some(h) = &tab.search {
                    let done = h.done.load(AO::Relaxed);
                    let scanned = h.scanned.load(AO::Relaxed);
                    if done {
                        ui.label(format!("Arama tamamlandı — {} öğe tarandı", fsops::group_thousands(scanned)));
                    } else {
                        ui.spinner();
                        ui.label(format!("Aranıyor… {} öğe tarandı", fsops::group_thousands(scanned)));
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let v = self.settings.view;
                    if ui.add(egui::Button::new(self.ic(g::VIEW, "▦")).selected(v == ViewMode::Large).frame(false)).on_hover_text("Büyük simgeler").clicked() {
                        self.actions.push(Action::SetView(ViewMode::Large));
                    }
                    if ui.add(egui::Button::new(self.ic(g::LIST, "☰")).selected(v == ViewMode::Details).frame(false)).on_hover_text("Ayrıntılar").clicked() {
                        self.actions.push(Action::SetView(ViewMode::Details));
                    }
                    if self.jobs.busy() && kristal_ui {
                        // İlk iş: ilerleme çubuğu, yüzde, ad (+N iş).
                        let j = &self.jobs.active[0];
                        let f = j.progress.fraction();
                        let acc = kristal::palette(ui.visuals().dark_mode, self.settings.accent).accent;
                        ui.add_space(12.0);
                        let (bar, _) = ui.allocate_exact_size(Vec2::new(150.0, 8.0), Sense::hover());
                        ui.painter().rect_filled(bar, 2.0, acc.gamma_multiply(0.2));
                        ui.painter().rect_filled(egui::Rect::from_min_size(bar.min, Vec2::new(bar.width() * f, bar.height())), 2.0, acc);
                        let more = if self.jobs.active.len() > 1 { format!("  +{} iş", self.jobs.active.len() - 1) } else { String::new() };
                        ui.label(format!("⟳ {}  %{:.0}{more}", kristal::fit_name(&j.title, 48), f * 100.0));
                    } else if self.jobs.busy() {
                        ui.add_space(12.0);
                        ui.spinner();
                        ui.label(format!("{} işlem sürüyor", self.jobs.active.len()));
                    }
                });
            });
        });
    }

    fn draw_jobs(&mut self, ctx: &egui::Context) {
        // Kısa işlerde pencere göstermemek için 400 ms bekle.
        let visible: Vec<usize> = self
            .jobs
            .active
            .iter()
            .enumerate()
            .filter(|(_, j)| j.started.elapsed() > Duration::from_millis(400))
            .map(|(i, _)| i)
            .collect();
        if visible.is_empty() {
            return;
        }
        if std::mem::take(&mut self.jobs_raise) {
            ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, egui::Id::new("İşlemler")));
        }
        egui::Window::new("İşlemler")
            .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-16.0, -36.0))
            .collapsible(true)
            .resizable(false)
            .default_width(380.0)
            .show(ctx, |ui| {
                for i in visible {
                    let j = &self.jobs.active[i];
                    ui.label(RichText::new(&j.title).strong());
                    let f = j.progress.fraction();
                    let done = j.progress.done_bytes.load(AO::Relaxed);
                    let total = j.progress.total_bytes.load(AO::Relaxed);
                    let txt = if total > 0 {
                        format!("%{:.0}  —  {} / {}", f * 100.0, fsops::format_size(done), fsops::format_size(total))
                    } else {
                        format!("%{:.0}", f * 100.0)
                    };
                    ui.add(egui::ProgressBar::new(f).text(txt).desired_width(360.0));
                    let cur = j.progress.current.lock().map(|c| c.clone()).unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.add(egui::Label::new(RichText::new(cur).small().weak()).truncate());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("İptal").clicked() {
                                j.progress.cancel.store(true, AO::Relaxed);
                            }
                        });
                    });
                    ui.add_space(6.0);
                }
            });
    }

    pub(super) fn draw_toasts(&mut self, ctx: &egui::Context) {
        if self.toasts.is_empty() {
            return;
        }
        egui::Area::new(egui::Id::new("toasts"))
            .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -40.0))
            .order(egui::Order::Tooltip)
            .show(ctx, |ui| {
                let mut remove = None;
                for (k, t) in self.toasts.iter().enumerate().rev().take(4) {
                    let fill = if t.error { Color32::from_rgb(196, 43, 28) } else { Color32::from_rgb(45, 45, 48) };
                    let r = egui::Frame::new()
                        .fill(fill)
                        .corner_radius(6.0)
                        .inner_margin(egui::Margin::symmetric(14, 8))
                        .show(ui, |ui| {
                            ui.set_max_width(560.0);
                            ui.label(RichText::new(&t.text).color(Color32::WHITE));
                        })
                        .response
                        .interact(Sense::click());
                    if r.clicked() {
                        remove = Some(k);
                    }
                    ui.add_space(4.0);
                }
                if let Some(k) = remove {
                    self.toasts.remove(k);
                }
            });
    }

    // -----------------------------------------------------------------------
    // Önizleme / ayrıntılar bölmesi

    fn draw_preview(&mut self, ui: &mut egui::Ui) {
        let a = self.active;
        let sel: Vec<fsops::Entry> = self.tabs[a].selected_entries().into_iter().cloned().collect();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(8.0);
            if sel.is_empty() {
                match &self.tabs[a].loc {
                    Loc::Dir(d) => {
                        let d = d.clone();
                        let e = fsops::entry_from_path(&d).ok();
                        ui.heading(self.tabs[a].loc.title());
                        ui.label(format!("{} öğe", self.tabs[a].items.len()));
                        if let Some(e) = e {
                            ui.add_space(8.0);
                            self.details_grid(ui, &e);
                        }
                        ui.add_space(12.0);
                        ui.weak("Önizlemek için bir dosya seçin.");
                    }
                    _ => {
                        ui.weak("Önizlemek için bir dosya seçin.");
                    }
                }
                return;
            }
            if sel.len() > 1 {
                ui.heading(format!("{} öğe seçildi", sel.len()));
                let files: u64 = sel.iter().filter(|e| !e.is_dir).map(|e| e.size).sum();
                ui.label(format!("Dosyaların toplam boyutu: {}", fsops::format_size(files)));
                let dirs: Vec<PathBuf> = sel.iter().filter(|e| e.is_dir).map(|e| e.path.clone()).collect();
                if !dirs.is_empty() {
                    self.size_rows(ui, &dirs);
                }
                return;
            }
            let e = sel[0].clone();
            // Büyük küçük resim
            let w = (ui.available_width() - 16.0).min(480.0);
            let key = IconKey::Thumb { path: e.path.clone(), size: 512 };
            let tex = self.icons.get(&key);
            let kristal_ui = self.settings.ui_style == UiStyle::Kristal;
            ui.vertical_centered(|ui| {
                if let Some(t) = tex {
                    let size = ui.ctx().tex_manager().read().meta(t).map(|m| m.size).unwrap_or([256, 256]);
                    let aspect = size[1] as f32 / size[0].max(1) as f32;
                    let s = Vec2::new(w, (w * aspect).min(420.0));
                    let s = if s.y >= 420.0 { Vec2::new(420.0 / aspect, 420.0) } else { s };
                    let r = ui.add(egui::Image::new((t, s))).rect;
                    if kristal_ui {
                        // Kristal önizleme: kesik köşeli vurgu çerçevesi ve ince tarama çizgileri.
                        let acc = kristal::palette(ui.visuals().dark_mode, self.settings.accent).accent;
                        let p = ui.painter();
                        let mut y = r.top();
                        while y < r.bottom() {
                            p.hline(r.x_range(), y, egui::Stroke::new(1.0_f32, Color32::from_white_alpha(10)));
                            y += 4.0;
                        }
                        p.add(egui::Shape::closed_line(kristal::cut_corners(r.expand(4.0), 12.0), egui::Stroke::new(1.2_f32, acc)));
                    }
                } else {
                    ui.add_space(64.0);
                    ui.spinner();
                    ui.add_space(64.0);
                }
            });
            ui.add_space(8.0);
            ui.add(egui::Label::new(RichText::new(&e.name).size(16.0).strong()).wrap());
            ui.weak(App::type_name(&e));
            ui.add_space(8.0);
            self.details_grid(ui, &e);
            if e.is_dir {
                self.size_rows(ui, &[e.path.clone()]);
            }
            // Öznitelikler (düzenlenebilir)
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let mut ro = e.readonly();
                if ui.checkbox(&mut ro, "Salt okunur").changed() {
                    self.actions.push(Action::SetAttr { path: e.path.clone(), attr: fsops::ATTR_READONLY, on: ro });
                }
                let mut hid = e.hidden();
                if ui.checkbox(&mut hid, "Gizli").changed() {
                    self.actions.push(Action::SetAttr { path: e.path.clone(), attr: fsops::ATTR_HIDDEN, on: hid });
                }
            });
            ui.add_space(4.0);
            if ui.button("Windows Özellikler penceresi…").clicked() {
                self.actions.push(Action::PropertiesOf(vec![e.path.clone()]));
            }
            // Metin önizlemesi
            if !e.is_dir && (fsops::is_text_ext(&e.ext) || e.ext.is_empty()) && e.size < 50 * 1024 * 1024 {
                let need = !matches!(&self.preview_text, Some((p, _)) if *p == e.path);
                if need {
                    self.preview_text = Some((e.path.clone(), fsops::read_text_preview(&e.path, 64 * 1024)));
                }
                if let Some((_, Some(text))) = &self.preview_text {
                    ui.add_space(10.0);
                    ui.separator();
                    ui.label(RichText::new("İçerik önizlemesi").strong());
                    egui::Frame::new().fill(ui.visuals().extreme_bg_color).inner_margin(6.0).corner_radius(4.0).show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(text.as_str()).monospace().size(12.0)).wrap());
                    });
                }
            }
        });
    }

    /// Hızlı önizleme (Space): seçili tek öğenin büyük küçük resmi ya da metni, pencerenin ortasında. Ok tuşlarıyla
    /// seçim değişince önizleme de değişir; Space, Esc ya da dışına tıklama kapatır.
    pub fn draw_quick_look(&mut self, ctx: &egui::Context) {
        if !self.quick_look {
            return;
        }
        let a = self.active;
        let sel: Vec<fsops::Entry> = self.tabs[a].selected_entries().into_iter().cloned().collect();
        let [e] = sel.as_slice() else {
            self.quick_look = false;
            return;
        };
        let e = e.clone();
        let screen = ctx.screen_rect();
        let size = screen.size() * 0.8;
        let fill = self.settings.area_fill(crate::gui::colors::Area::Popup, self.theme_dark()).to_opaque();
        // Arka planı karart; tıklayınca kapanır.
        let bg = egui::Area::new(egui::Id::new("quick-look-bg")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(140));
            resp.clicked()
        });
        if bg.inner {
            self.quick_look = false;
            return;
        }
        egui::Area::new(egui::Id::new("quick-look")).order(egui::Order::Tooltip).fixed_pos(screen.center() - size / 2.0).show(ctx, |ui| {
            egui::Frame::new().fill(fill).corner_radius(10.0).inner_margin(12.0).show(ui, |ui| {
                ui.set_min_size(size - Vec2::splat(24.0));
                ui.set_max_size(size - Vec2::splat(24.0));
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&e.name).size(16.0).strong());
                    ui.weak(format!("{} · {}", App::type_name(&e), if e.is_dir { String::new() } else { fsops::format_size(e.size) }));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Kapat").on_hover_text("Space / Esc").clicked() {
                            self.quick_look = false;
                        }
                        if ui.button("Aç").clicked() {
                            self.actions.push(Action::OpenSelected);
                            self.quick_look = false;
                        }
                    });
                });
                ui.separator();
                let avail = ui.available_size();
                let text_ext = !e.is_dir && (fsops::is_text_ext(&e.ext) || e.ext.is_empty()) && e.size < 50 * 1024 * 1024;
                if text_ext {
                    if !matches!(&self.preview_text, Some((p, _)) if *p == e.path) {
                        self.preview_text = Some((e.path.clone(), fsops::read_text_preview(&e.path, 256 * 1024)));
                    }
                    if let Some((_, Some(text))) = &self.preview_text {
                        egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
                            ui.add(egui::Label::new(RichText::new(text.as_str()).monospace().size(13.0)).extend());
                        });
                        return;
                    }
                }
                let key = IconKey::Thumb { path: e.path.clone(), size: 1024 };
                match self.icons.get(&key) {
                    Some(t) => {
                        let ts = ctx.tex_manager().read().meta(t).map(|m| m.size).unwrap_or([256, 256]);
                        let (tw, th) = (ts[0].max(1) as f32, ts[1].max(1) as f32);
                        // Küçük görüntüyü büyütme; büyüğü sığdır.
                        let k = (avail.x / tw).min(avail.y / th).min(1.0);
                        ui.centered_and_justified(|ui| ui.add(egui::Image::new((t, Vec2::new(tw * k, th * k)))));
                    }
                    None => {
                        ui.centered_and_justified(|ui| ui.spinner());
                    }
                }
            });
        });
    }

    fn details_grid(&mut self, ui: &mut egui::Ui, e: &fsops::Entry) {
        egui::Grid::new(("details", e.path.to_string_lossy().to_string())).num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
            ui.weak("Konum");
            ui.add(egui::Label::new(e.path.parent().map(|p| p.display().to_string()).unwrap_or_default()).wrap());
            ui.end_row();
            if !e.is_dir {
                ui.weak("Boyut");
                ui.label(format!("{} ({} bayt)", fsops::format_size(e.size), fsops::group_thousands(e.size)));
                ui.end_row();
            }
            ui.weak("Değiştirme");
            ui.label(fsops::format_time_long(e.modified));
            ui.end_row();
            ui.weak("Oluşturma");
            ui.label(fsops::format_time_long(e.created));
            ui.end_row();
            ui.weak("Erişim");
            ui.label(fsops::format_time_long(e.accessed));
            ui.end_row();
            ui.weak("Öznitelikler");
            let s = fsops::attr_string(e.attrs);
            ui.label(if s.is_empty() { "-".into() } else { s });
            ui.end_row();
            if let Some(st) = self.cloud.state(e) {
                ui.weak("Durum");
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    crate::gui::cloud::paint_badge(ui.painter(), r.center(), 7.0, st, ui.visuals().dark_mode, self.has_icon_font);
                    ui.label(st.label());
                });
                ui.end_row();
            }
        });
    }

    fn size_rows(&mut self, ui: &mut egui::Ui, dirs: &[PathBuf]) {
        let mut all_done = true;
        let (mut b, mut f, mut d) = (0u64, 0u64, 0u64);
        let mut any = false;
        for p in dirs {
            match self.size_calc.get(p) {
                Some(slot) => {
                    any = true;
                    match *slot.lock().unwrap() {
                        Some((bb, ff, dd)) => {
                            b += bb;
                            f += ff;
                            d += dd;
                        }
                        None => all_done = false,
                    }
                }
                None => all_done = false,
            }
        }
        if !any {
            if ui.button("Klasör boyutunu hesapla").clicked() {
                self.actions.push(Action::CalcSize(dirs.to_vec()));
            }
        } else if !all_done {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Boyut hesaplanıyor…");
            });
        } else {
            ui.label(format!(
                "Klasör boyutu: {} — {} dosya, {} klasör",
                fsops::format_size(b),
                fsops::group_thousands(f),
                fsops::group_thousands(d)
            ));
            if ui.small_button("Yeniden hesapla").clicked() {
                for p in dirs {
                    self.size_calc.remove(p);
                }
                self.actions.push(Action::CalcSize(dirs.to_vec()));
            }
        }
    }

    // -----------------------------------------------------------------------
    // Dış uygulamalardan sürükle-bırak

    fn handle_external_drop(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if dropped.is_empty() {
            return;
        }
        let a = self.active;
        let Some(dest) = self.tabs[a].dir().map(|p| p.to_path_buf()) else {
            self.error("Dosyaları bırakmak için bir klasör açın.");
            return;
        };
        let mode = drop_mode_mods(ctx.input(|i| i.modifiers), &dropped, &dest);
        self.actions.push(Action::Drop { paths: dropped, dest, mode });
        self.apply_actions();
    }

    // -----------------------------------------------------------------------
    // İletişim kutuları

    pub(super) fn draw_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dlg) = self.dialog.take() else { return };
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::new("dialog")).show(ctx, |ui| {
            ui.set_max_width(520.0);
            match &mut dlg {
                Dialog::Conflict { sources, dest, mode, from_cut, names } => {
                    ui.heading(if *mode == TransferMode::Copy { "Dosyaları kopyala" } else { "Dosyaları taşı" });
                    ui.add_space(6.0);
                    ui.label(format!("Hedefte ({}) aynı ada sahip {} öğe var:", dest.display(), names.len()));
                    egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                        for n in names.iter() {
                            ui.label(format!("• {n}"));
                        }
                    });
                    ui.add_space(8.0);
                    let mut choice = None;
                    if ui.button("Hedefteki dosyaları değiştir").clicked() {
                        choice = Some(Conflict::Replace);
                    }
                    if ui.button("Bu dosyaları atla").clicked() {
                        choice = Some(Conflict::Skip);
                    }
                    if ui.button("İkisini de sakla (yeni ad ver)").clicked() {
                        choice = Some(Conflict::KeepBoth);
                    }
                    ui.add_space(4.0);
                    if ui.button("İptal").clicked() {
                        close = true;
                    }
                    if let Some(c) = choice {
                        let (s, d, m, fc) = (sources.clone(), dest.clone(), *mode, *from_cut);
                        self.run_transfer(s, d, m, c, fc);
                        close = true;
                    }
                }
                Dialog::ConfirmDelete { paths, permanent } => {
                    ui.heading(if *permanent { "Kalıcı olarak sil" } else { "Sil" });
                    ui.add_space(6.0);
                    let what = if paths.len() == 1 {
                        format!("'{}'", paths[0].file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())
                    } else {
                        format!("Bu {} öğeyi", paths.len())
                    };
                    if *permanent {
                        ui.label(format!("{what} kalıcı olarak silmek istediğinizden emin misiniz?"));
                        ui.colored_label(Color32::from_rgb(196, 43, 28), "Bu işlem geri alınamaz.");
                    } else {
                        ui.label(format!("{what} Geri Dönüşüm Kutusu'na taşımak istiyor musunuz?"));
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Evet").clicked() {
                            let (p, perm) = (paths.clone(), *permanent);
                            self.run_delete(p, perm);
                            close = true;
                        }
                        if ui.button("Hayır").clicked() {
                            close = true;
                        }
                    });
                }
                Dialog::ConfirmEmptyBin => {
                    ui.heading("Geri Dönüşüm Kutusunu boşalt");
                    ui.label(format!("{} öğeyi kalıcı olarak silmek istediğinizden emin misiniz?", self.bin.len()));
                    ui.colored_label(Color32::from_rgb(196, 43, 28), "Bu işlem geri alınamaz.");
                    ui.horizontal(|ui| {
                        if ui.button("Evet").clicked() {
                            let items: Vec<trash::TrashItem> = self.bin.iter().map(|b| b.item.clone()).collect();
                            self.jobs.spawn("Geri Dönüşüm Kutusu boşaltılıyor", move |_p| {
                                let mut out = crate::engine::jobs::JobOutput::new();
                                if let Err(e) = trash::os_limited::purge_all(items) {
                                    out.errors.push(format!("Boşaltılamadı: {e}"));
                                }
                                out.bin_changed = true;
                                out
                            });
                            close = true;
                        }
                        if ui.button("Hayır").clicked() {
                            close = true;
                        }
                    });
                }
                Dialog::ConfirmClearRecent => {
                    ui.heading("Son kullanılanları temizle");
                    ui.label(format!("Son kullanılan {} öğe Hızlı erişim listesinden kaldırılacak.", self.recent.len()));
                    ui.weak("Dosyaların kendisi silinmez; yalnızca Windows'un \"Son kullanılanlar\" kısayolları temizlenir\n(Dosya Gezgini'ndeki liste de etkilenir).");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Temizle").clicked() {
                            self.recent_clear();
                            close = true;
                        }
                        if ui.button("İptal").clicked() {
                            close = true;
                        }
                    });
                }
                Dialog::ConfirmPurge { ids } => {
                    ui.heading("Kalıcı olarak sil");
                    ui.label(format!("{} öğeyi kalıcı olarak silmek istediğinizden emin misiniz?", ids.len()));
                    ui.colored_label(Color32::from_rgb(196, 43, 28), "Bu işlem geri alınamaz.");
                    ui.horizontal(|ui| {
                        if ui.button("Evet").clicked() {
                            let items: Vec<trash::TrashItem> = ids.iter().filter_map(|x| self.bin.get(*x)).map(|b| b.item.clone()).collect();
                            self.jobs.spawn("Kalıcı olarak siliniyor", move |_p| {
                                let mut out = crate::engine::jobs::JobOutput::new();
                                if let Err(e) = trash::os_limited::purge_all(items) {
                                    out.errors.push(format!("Silinemedi: {e}"));
                                }
                                out.bin_changed = true;
                                out
                            });
                            self.bin_selected.clear();
                            close = true;
                        }
                        if ui.button("Hayır").clicked() {
                            close = true;
                        }
                    });
                }
                Dialog::BatchRename { paths, text } => {
                    ui.heading("Toplu yeniden adlandır");
                    ui.label(format!("{} öğe \"ad (1)\", \"ad (2)\"… biçiminde adlandırılacak.", paths.len()));
                    let r = ui.add(egui::TextEdit::singleline(text).hint_text("Yeni ad").desired_width(400.0));
                    if r.has_focus() {
                        self.text_focus_now = true;
                    } else if !r.lost_focus() && text.is_empty() {
                        r.request_focus();
                    }
                    if let Err(e) = fsops::validate_name(text) {
                        if !text.is_empty() {
                            ui.colored_label(Color32::from_rgb(196, 43, 28), e);
                        }
                    }
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    ui.horizontal(|ui| {
                        if (ui.button("Yeniden adlandır").clicked() || enter) && fsops::validate_name(text).is_ok() {
                            let (done, errs) = fsops::batch_rename(paths, text.trim());
                            if !done.is_empty() {
                                self.undo.push(crate::engine::jobs::UndoAction::Rename(done.clone()));
                                self.redo.clear();
                                let i = self.active;
                                self.tabs[i].pending_select = done.into_iter().map(|(_, n)| n).collect();
                                self.load_tab(i, true);
                            }
                            self.errors(errs);
                            close = true;
                        }
                        if ui.button("İptal").clicked() {
                            close = true;
                        }
                    });
                }
                Dialog::NewFile { dir, text } => {
                    ui.heading("Yeni dosya");
                    ui.label("Dosya adı (uzantısıyla birlikte):");
                    let r = ui.add(egui::TextEdit::singleline(text).desired_width(400.0));
                    if r.has_focus() {
                        self.text_focus_now = true;
                    }
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if let Err(e) = fsops::validate_name(text) {
                        ui.colored_label(Color32::from_rgb(196, 43, 28), e);
                    }
                    ui.horizontal(|ui| {
                        if (ui.button("Oluştur").clicked() || enter) && fsops::validate_name(text).is_ok() {
                            match fsops::create_new(dir, text.trim(), false) {
                                Ok(p) => {
                                    self.undo.push(crate::engine::jobs::UndoAction::Retrash(vec![p.clone()]));
                                    self.redo.clear();
                                    let i = self.active;
                                    self.tabs[i].pending_select = vec![p];
                                    self.load_tab(i, true);
                                }
                                Err(e) => self.error(format!("Oluşturulamadı: {e}")),
                            }
                            close = true;
                        }
                        if ui.button("İptal").clicked() {
                            close = true;
                        }
                    });
                }
                Dialog::Options => {
                    ui.heading("Klasör seçenekleri");
                    ui.add_space(6.0);
                    let s = &mut self.settings;
                    let before = (s.show_hidden, s.show_protected);
                    ui.checkbox(&mut s.show_hidden, "Gizli dosya, klasör ve sürücüleri göster");
                    ui.checkbox(&mut s.show_protected, "Korunan işletim sistemi dosyalarını göster");
                    ui.checkbox(&mut s.show_ext, "Dosya adı uzantılarını göster");
                    ui.checkbox(&mut s.confirm_trash, "Geri Dönüşüm Kutusu'na taşımadan önce onay iste");
                    ui.checkbox(&mut s.single_click, "Öğeleri tek tıklamayla aç");
                    ui.checkbox(&mut s.show_nav, "Gezinti bölmesini göster");
                    ui.checkbox(&mut s.show_preview, "Önizleme / ayrıntılar bölmesini göster");
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("Tema:");
                        let mut t = match s.dark {
                            None => 0,
                            Some(false) => 1,
                            Some(true) => 2,
                        };
                        let old = t;
                        ui.radio_value(&mut t, 0, "Sistem");
                        ui.radio_value(&mut t, 1, "Açık");
                        ui.radio_value(&mut t, 2, "Koyu");
                        if t != old {
                            s.dark = match t {
                                1 => Some(false),
                                2 => Some(true),
                                _ => None,
                            };
                            ui.ctx().set_theme(match t {
                                1 => egui::ThemePreference::Light,
                                2 => egui::ThemePreference::Dark,
                                _ => egui::ThemePreference::System,
                            });
                        }
                    });
                    let after = (s.show_hidden, s.show_protected);
                    if before != after {
                        for i in 0..self.tabs.len() {
                            self.rebuild_items(i);
                        }
                        self.tree_children.clear();
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Hızlı erişimi varsayılana döndür").clicked() {
                            self.settings.pinned = crate::gui::app::Settings::default().pinned;
                        }
                        if ui.button("Tamam").clicked() {
                            close = true;
                        }
                    });
                }
                Dialog::Shortcuts => {
                    ui.heading("Klavye kısayolları");
                    egui::ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
                        egui::Grid::new("keys").num_columns(2).striped(true).spacing([20.0, 4.0]).show(ui, |ui| {
                            for (k, d) in SHORTCUTS {
                                ui.label(RichText::new(*k).monospace());
                                ui.label(*d);
                                ui.end_row();
                            }
                        });
                    });
                    if ui.button("Kapat").clicked() {
                        close = true;
                    }
                }
                Dialog::Errors(errs) => {
                    ui.heading("Bazı işlemler tamamlanamadı");
                    egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                        for e in errs.iter() {
                            ui.label(format!("• {e}"));
                        }
                    });
                    if ui.button("Tamam").clicked() {
                        close = true;
                    }
                }
                Dialog::Info(t) => {
                    ui.label(t.as_str());
                    if ui.button("Tamam").clicked() {
                        close = true;
                    }
                }
            }
        });
        if modal.should_close() && !matches!(dlg, Dialog::Conflict { .. }) {
            close = true;
        }
        if !close && self.dialog.is_none() {
            self.dialog = Some(dlg);
        }
    }
}

/// Sürükle-bırak işlem türü: Ctrl → kopyala, Shift → taşı; aksi halde aynı
/// sürücüde taşı, farklı sürücüde kopyala (Gezgin davranışı).
pub fn drop_mode(ui: &egui::Ui, paths: &[PathBuf], dest: &Path) -> TransferMode {
    drop_mode_mods(ui.input(|i| i.modifiers), paths, dest)
}

pub fn drop_mode_mods(m: egui::Modifiers, paths: &[PathBuf], dest: &Path) -> TransferMode {
    if m.ctrl {
        return TransferMode::Copy;
    }
    if m.shift {
        return TransferMode::Move;
    }
    let root = |p: &Path| p.components().next().map(|c| c.as_os_str().to_string_lossy().to_lowercase());
    if paths.first().map(|p| root(p)) == Some(root(dest)) {
        TransferMode::Move
    } else {
        TransferMode::Copy
    }
}

pub const SHORTCUTS: &[(&str, &str)] = &[
    ("Ctrl+T / Ctrl+W", "Yeni sekme / sekmeyi kapat"),
    ("Ctrl+Tab", "Sonraki sekme (Shift ile önceki)"),
    ("Ctrl+1…9", "Sekmeye git"),
    ("Ctrl+N", "Yeni pencere"),
    ("Alt+Sol / Backspace", "Geri"),
    ("Alt+Sağ", "İleri"),
    ("Alt+Yukarı", "Üst klasör"),
    ("F5 / Ctrl+R", "Yenile"),
    ("F4 / Alt+D / Ctrl+L", "Adres çubuğu"),
    ("Ctrl+F / Ctrl+E / F3", "Ara"),
    ("Enter", "Aç"),
    ("Ctrl+Enter", "Klasörü yeni sekmede aç"),
    ("Alt+Enter", "Özellikler"),
    ("F2", "Yeniden adlandır"),
    ("Ctrl+C / Ctrl+X / Ctrl+V", "Kopyala / Kes / Yapıştır (Gezgin ile uyumlu)"),
    ("Ctrl+Shift+V", "Kısayol yapıştır"),
    ("Ctrl+Shift+C", "Yolu kopyala"),
    ("Del / Ctrl+D", "Geri Dönüşüm Kutusu'na taşı"),
    ("Shift+Del", "Kalıcı olarak sil"),
    ("Ctrl+Shift+N", "Yeni klasör"),
    ("Ctrl+Z / Ctrl+Y", "Geri al / Yinele"),
    ("Ctrl+A", "Tümünü seç"),
    ("Ctrl+Boşluk", "Odaklı öğeyi seç / seçimi kaldır"),
    ("Shift+Yön tuşları", "Seçimi genişlet"),
    ("Shift+F10", "Windows bağlam menüsü"),
    ("Ctrl+Shift+1…8", "Görünüm (simgeler, liste, ayrıntılar, döşemeler…)"),
    ("Ctrl+Fare tekerleği", "Simge boyutunu değiştir"),
    ("Alt+P", "Önizleme bölmesi"),
    ("Ctrl+Shift+S", "Bölünmüş görünüm (iki klasör yan yana)"),
    ("Ctrl+,", "Ayarlar"),
    ("F11", "Tam ekran"),
    ("Harf tuşları", "Adı bu harflerle başlayan öğeye atla"),
    ("Esc", "Seçimi / aramayı temizle"),
];
