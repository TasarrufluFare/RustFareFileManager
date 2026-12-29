//! Kullanıcının kendi temaları (ADR 0045): görünümü adıyla kaydetme, paylaşım kodu, dosyaya aktarma
//! ve Windows'un açık/koyu moduna göre iki tema arasında geçiş.

use base64::Engine as _;
use eframe::egui::{self, Color32};
use serde::{Deserialize, Serialize};

use crate::gui::app::{App, Backdrop, Settings, UiStyle};
use crate::gui::colors::{auto_text, default_area, luminance, presets, rgb, Area, Colors, Preset, Rgb};
use crate::gui::slash::CloseFx;
use crate::platform::win;

/// Bir temanın taşıdığı ayarlar. Yerleşim (satır yüksekliği, ölçek, bölmeler) temaya girmez.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub ui_style: UiStyle,
    pub dark: Option<bool>,
    pub accent: Option<Rgb>,
    pub colors: Colors,
    pub window_opacity: f32,
    pub panel_opacity: f32,
    pub side_opacity: f32,
    pub backdrop: Backdrop,
    pub corner_radius: u8,
    pub tab_close_fx: CloseFx,
}

impl Default for Look {
    fn default() -> Self {
        Settings::default().look()
    }
}

impl Look {
    /// Dışarıdan gelen değerleri Ayarlar'daki kaydırıcıların sınırlarına çeker.
    fn sanitized(mut self) -> Self {
        let unit = |v: f32| if v.is_nan() { 1.0 } else { v.clamp(0.0, 1.0) };
        self.window_opacity = unit(self.window_opacity).max(0.3);
        self.panel_opacity = unit(self.panel_opacity);
        self.side_opacity = unit(self.side_opacity);
        self.colors.tint_strength = unit(self.colors.tint_strength);
        self.corner_radius = self.corner_radius.min(12);
        self
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Theme {
    pub name: String,
    pub look: Look,
}

/// Dışa aktarılan dosyanın biçimi.
#[derive(Serialize, Deserialize)]
struct Bundle {
    themes: Vec<Theme>,
}

const CODE_PREFIX: &str = "GEZGINFARE-TEMA-1:";
const MAX_NAME: usize = 40;
const MAX_THEMES: usize = 200;
const MAX_FILE: u64 = 1 << 20;

/// `null` alanları atar: kod kısalır, eksik alan zaten varsayılanı alır.
fn compact(v: serde_json::Value) -> serde_json::Value {
    match v {
        serde_json::Value::Object(m) => serde_json::Value::Object(m.into_iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k, compact(v))).collect()),
        v => v,
    }
}

impl Theme {
    /// Sohbete yapıştırılabilen tek satırlık kod.
    pub fn code(&self) -> String {
        let json = serde_json::to_value(self).map(|v| compact(v).to_string()).unwrap_or_default();
        format!("{CODE_PREFIX}{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json))
    }
}

pub fn to_file_text(themes: &[Theme]) -> String {
    serde_json::to_string_pretty(&Bundle { themes: themes.to_vec() }).unwrap_or_default()
}

/// Paylaşım kodunu ya da dışa aktarılmış dosyanın metnini okur. Kodun çevresindeki yazı ve boşluklar yok sayılır.
pub fn parse(text: &str) -> Result<Vec<Theme>, String> {
    let text = text.trim_start_matches('\u{feff}');
    let themes = if let Some(i) = text.find(CODE_PREFIX) {
        let data: String = text[i + CODE_PREFIX.len()..].chars().filter(|c| !c.is_whitespace()).take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect();
        let json = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(data).map_err(|_| "Tema kodu eksik ya da bozuk.")?;
        vec![serde_json::from_slice::<Theme>(&json).map_err(|_| "Tema kodu eksik ya da bozuk.")?]
    } else {
        serde_json::from_str::<Bundle>(text).map_err(|_| "Burada Gezgin Fare teması bulunamadı.")?.themes
    };
    Ok(themes.into_iter().map(|t| Theme { name: clean_name(&t.name), look: t.look.sanitized() }).collect())
}

fn clean_name(name: &str) -> String {
    let n: String = name.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(MAX_NAME).collect();
    if n.is_empty() { "Temam".into() } else { n }
}

fn preset_dark(p: &Preset) -> Option<bool> {
    // Koyu temalı paneller için arayüz denetimleri de koyu olur.
    p.colors.content.map(|c| luminance(rgb(c)) < 0.2)
}

/// Hazır tema yalnızca renkleri belirler; saydamlık, arayüz biçimi vb. `cur`'dan kalır.
fn preset_look(p: &Preset, cur: &Look) -> Look {
    Look { dark: preset_dark(p), accent: p.accent, colors: p.colors.clone(), tab_close_fx: p.fx.unwrap_or(cur.tab_close_fx), ..cur.clone() }
}

impl Settings {
    pub fn look(&self) -> Look {
        Look {
            ui_style: self.ui_style,
            dark: self.dark,
            accent: self.accent,
            colors: self.colors.clone(),
            window_opacity: self.window_opacity,
            panel_opacity: self.panel_opacity,
            side_opacity: self.side_opacity,
            backdrop: self.backdrop,
            corner_radius: self.corner_radius,
            tab_close_fx: self.tab_close_fx,
        }
    }

    /// Görünümü değiştirir. Elle yapılmış, kaydedilmemiş bir görünüm silinecekse `last_look`'ta saklanır.
    fn set_look(&mut self, new: Look) {
        let cur = self.look();
        let reachable = cur == new || self.my_themes.iter().any(|t| t.look == cur) || presets().iter().any(|p| preset_look(p, &new) == cur);
        if !reachable {
            self.last_look = Some(cur);
        }
        self.ui_style = new.ui_style;
        self.dark = new.dark;
        self.accent = new.accent;
        self.colors = new.colors;
        self.window_opacity = new.window_opacity;
        self.panel_opacity = new.panel_opacity;
        self.side_opacity = new.side_opacity;
        self.backdrop = new.backdrop;
        self.corner_radius = new.corner_radius;
        self.tab_close_fx = new.tab_close_fx;
    }

    fn look_named(&self, name: &str) -> Option<Look> {
        self.my_themes
            .iter()
            .find(|t| t.name == name)
            .map(|t| t.look.clone())
            .or_else(|| presets().iter().find(|p| p.name == name).map(|p| preset_look(p, &self.look())))
    }

    /// Ekrandaki görünüm hâlâ bu tema mı? Hazır temada yalnızca renkler sayılır.
    fn shows(&self, name: &str) -> bool {
        match self.my_themes.iter().find(|t| t.name == name) {
            Some(t) => t.look == self.look(),
            None => presets().iter().any(|p| p.name == name && p.colors == self.colors && p.accent == self.accent && preset_dark(p) == self.dark),
        }
    }

    /// Hazır temalarla ve `skip` dışındaki kayıtlı temalarla çakışmayan ad.
    fn free_name(&self, name: &str, skip: Option<usize>) -> String {
        let base = clean_name(name);
        let taken = |n: &str| {
            let n = n.to_lowercase();
            presets().iter().any(|p| p.name.to_lowercase() == n) || self.my_themes.iter().enumerate().any(|(i, t)| Some(i) != skip && t.name.to_lowercase() == n)
        };
        std::iter::once(base.clone()).chain((2..).map(|i| format!("{base} ({i})"))).find(|n| !taken(n)).unwrap_or(base)
    }

    /// Kaç yeni temanın eklendiğini döndürür; birebir aynısı olanlar atlanır.
    fn add_themes(&mut self, themes: Vec<Theme>) -> usize {
        let before = self.my_themes.len();
        for t in themes {
            if self.my_themes.len() < MAX_THEMES && !self.my_themes.contains(&t) {
                let name = self.free_name(&t.name, None);
                self.my_themes.push(Theme { name, look: t.look });
            }
        }
        self.my_themes.len() - before
    }

    fn rename_theme(&mut self, i: usize, name: &str) {
        let name = self.free_name(name, Some(i));
        let old = std::mem::replace(&mut self.my_themes[i].name, name.clone());
        for slot in [&mut self.theme_light, &mut self.theme_dark] {
            if *slot == old {
                *slot = name.clone();
            }
        }
    }

    fn delete_theme(&mut self, i: usize) {
        let t = self.my_themes.remove(i);
        for slot in [&mut self.theme_light, &mut self.theme_dark] {
            if *slot == t.name {
                slot.clear();
                self.theme_follow = false;
            }
        }
    }

    /// Açık/koyu tema çifti: `mode` en son uygulanan Windows modu (koyu mu). Mod değişince öbür tema
    /// uygulanır; kullanıcı görünümü elle değiştirdiyse değişikliği ezmemek için izleme kapanır.
    fn follow_tick(&mut self, mode: &mut Option<bool>, system_dark: bool) -> Follow {
        if !self.theme_follow {
            *mode = None;
            return Follow::Idle;
        }
        let name = if system_dark { self.theme_dark.clone() } else { self.theme_light.clone() };
        if *mode == Some(system_dark) {
            if self.shows(&name) {
                return Follow::Idle;
            }
            self.theme_follow = false;
            return Follow::Stopped;
        }
        // Bu oturumdaki ilk kare ve Windows modu kapalıyken değişmediyse görünüm zaten doğrudur.
        *mode = Some(system_dark);
        if self.shows(&name) {
            return Follow::Idle;
        }
        match self.look_named(&name) {
            Some(l) => {
                self.set_look(l);
                Follow::Applied
            }
            None => {
                self.theme_follow = false;
                Follow::Stopped
            }
        }
    }
}

#[derive(PartialEq, Debug)]
enum Follow {
    Idle,
    Applied,
    Stopped,
}

/// Temalar bölümünün geçici durumu.
#[derive(Default)]
pub struct ThemeUi {
    name: String,
    code: String,
    rename: Option<(usize, String)>,
    follow_mode: Option<bool>,
}

enum Act {
    Apply(Look),
    Save,
    Overwrite(usize),
    Rename(usize, String),
    Delete(usize),
    Copy(usize),
    Export(Vec<Theme>),
    ImportText,
    ImportFile,
}

/// Küçük önizleme: başlık şeridi, gezinti bölmesi, dosya alanı, klasör adı ve tema adı.
fn card(ui: &mut egui::Ui, name: &str, c: &Colors, dark: bool, selected: bool) -> egui::Response {
    let sw = |o: Option<Rgb>, a: Area| o.map(rgb).unwrap_or_else(|| default_area(a, dark));
    let (title, nav, content) = (sw(c.title, Area::Title), sw(c.nav, Area::Nav), sw(c.content, Area::Content));
    let folder = c.folder_text.map(rgb).unwrap_or_else(|| auto_text(content));
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(118.0, 62.0), egui::Sense::click());
    let painter = ui.painter();
    let inner = rect.shrink(4.0);
    painter.rect_filled(inner, 4.0, content);
    painter.rect_filled(egui::Rect::from_min_size(inner.min, egui::vec2(inner.width(), 10.0)), egui::CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 }, title);
    painter.rect_filled(egui::Rect::from_min_size(inner.min + egui::vec2(0.0, 10.0), egui::vec2(30.0, inner.height() - 10.0)), egui::CornerRadius { sw: 4, ..Default::default() }, nav);
    painter.text(inner.min + egui::vec2(36.0, 14.0), egui::Align2::LEFT_TOP, "Klasör", egui::FontId::proportional(11.0), folder);
    let clip = painter.with_clip_rect(inner.shrink(2.0));
    clip.text(inner.min + egui::vec2(36.0, 30.0), egui::Align2::LEFT_TOP, name, egui::FontId::proportional(11.0), auto_text(content));
    let vis = ui.visuals();
    let stroke = if selected {
        egui::Stroke::new(2.0_f32, vis.selection.stroke.color)
    } else if resp.hovered() {
        egui::Stroke::new(1.0_f32, vis.widgets.hovered.fg_stroke.color)
    } else {
        egui::Stroke::new(1.0_f32, vis.widgets.noninteractive.bg_stroke.color)
    };
    painter.rect_stroke(rect.shrink(1.0), 6.0, stroke, egui::StrokeKind::Inside);
    resp.on_hover_text(name)
}

impl App {
    fn apply_look(&mut self, look: Look) {
        self.settings.set_look(look);
        self.sync_theme_preference();
    }

    fn sync_theme_preference(&self) {
        self.ctx.set_theme(match self.settings.dark {
            Some(true) => egui::ThemePreference::Dark,
            Some(false) => egui::ThemePreference::Light,
            None => egui::ThemePreference::System,
        });
    }

    /// Her karede: Windows'un açık/koyu modu değiştiyse tema çiftinin öbürüne geçer.
    pub fn sync_theme_pair(&mut self) {
        let dark = self.settings.theme_follow && win::system_dark();
        match self.settings.follow_tick(&mut self.theme_ui.follow_mode, dark) {
            Follow::Idle => {}
            Follow::Applied => self.sync_theme_preference(),
            Follow::Stopped => self.toast("Görünüm değiştiği için açık/koyu tema geçişi kapatıldı (Ayarlar > Renkler)"),
        }
    }

    pub fn settings_themes(&mut self, ui: &mut egui::Ui) {
        let dark = self.theme_dark();
        let cur = self.settings.look();
        let mut act = None;

        Self::section(ui, "Hazır renk temaları");
        ui.horizontal_wrapped(|ui| {
            for p in presets() {
                let selected = cur.colors == p.colors && cur.accent == p.accent;
                if card(ui, p.name, &p.colors, dark, selected).clicked() {
                    act = Some(Act::Apply(preset_look(&p, &cur)));
                }
            }
        });

        Self::section(ui, "Temalarım");
        if self.settings.my_themes.is_empty() {
            ui.weak("Beğendiğiniz görünümü adıyla kaydedin; renkler, saydamlık, köşeler ve arayüz biçimi birlikte saklanır.");
        } else {
            ui.weak("Uygulamak için tıklayın; düzenlemek ve paylaşmak için sağ tıklayın.");
            ui.horizontal_wrapped(|ui| {
                for (i, t) in self.settings.my_themes.iter().enumerate() {
                    let resp = card(ui, &t.name, &t.look.colors, t.look.dark.unwrap_or(dark), t.look == cur);
                    if resp.clicked() {
                        act = Some(Act::Apply(t.look.clone()));
                    }
                    resp.context_menu(|ui| {
                        if ui.button("Paylaşım kodunu kopyala").clicked() {
                            act = Some(Act::Copy(i));
                            ui.close();
                        }
                        if ui.button("Dosyaya aktar…").clicked() {
                            act = Some(Act::Export(vec![t.clone()]));
                            ui.close();
                        }
                        ui.separator();
                        if ui.add_enabled(t.look != cur, egui::Button::new("Şu anki görünümle güncelle")).clicked() {
                            act = Some(Act::Overwrite(i));
                            ui.close();
                        }
                        if ui.button("Yeniden adlandır…").clicked() {
                            self.theme_ui.rename = Some((i, t.name.clone()));
                            ui.close();
                        }
                        ui.menu_button("Sil", |ui| {
                            if ui.button(format!("“{}” kalıcı olarak silinsin", t.name)).clicked() {
                                act = Some(Act::Delete(i));
                                ui.close();
                            }
                        });
                    });
                }
            });
        }
        if let Some((i, mut name)) = self.theme_ui.rename.take() {
            let mut keep = true;
            ui.horizontal(|ui| {
                ui.label("Yeni ad:");
                let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(180.0).char_limit(MAX_NAME));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button("Yeniden adlandır").clicked() || enter {
                    act = Some(Act::Rename(i, name.clone()));
                    keep = false;
                }
                keep &= !ui.button("Vazgeç").clicked();
            });
            if keep {
                self.theme_ui.rename = Some((i, name));
            }
        }
        ui.horizontal(|ui| {
            let full = self.settings.my_themes.len() >= MAX_THEMES;
            let r = ui.add(egui::TextEdit::singleline(&mut self.theme_ui.name).hint_text("Tema adı").desired_width(180.0).char_limit(MAX_NAME));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.add_enabled(!full, egui::Button::new("Şu anki görünümü kaydet")).clicked() || (enter && !full) {
                act = Some(Act::Save);
            }
            if let Some(l) = self.settings.last_look.clone().filter(|l| *l != cur) {
                if ui.button("Önceki görünüme dön").on_hover_text("Tema seçmeden önceki, kaydedilmemiş görünümünüz").clicked() {
                    act = Some(Act::Apply(l));
                }
            }
        });
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.theme_ui.code).hint_text("Paylaşım kodunu yapıştırın").desired_width(180.0));
            if ui.add_enabled(!self.theme_ui.code.trim().is_empty(), egui::Button::new("Koddan ekle")).clicked() {
                act = Some(Act::ImportText);
            }
            if ui.button("Dosyadan al…").clicked() {
                act = Some(Act::ImportFile);
            }
            if !self.settings.my_themes.is_empty() && ui.button("Tümünü aktar…").clicked() {
                act = Some(Act::Export(self.settings.my_themes.clone()));
            }
        });

        Self::section(ui, "Windows'un açık/koyu moduyla değiştir");
        let names: Vec<String> = self.settings.my_themes.iter().map(|t| t.name.clone()).chain(presets().iter().map(|p| p.name.to_string())).collect();
        let st = &mut self.settings;
        let mut changed = false;
        egui::Grid::new("theme_pair").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            for (label, slot) in [("Açık modda:", &mut st.theme_light), ("Koyu modda:", &mut st.theme_dark)] {
                ui.label(label);
                egui::ComboBox::from_id_salt(label).selected_text(if slot.is_empty() { "Seçin" } else { slot.as_str() }).show_ui(ui, |ui| {
                    for n in &names {
                        changed |= ui.selectable_value(slot, n.clone(), n).changed();
                    }
                });
                ui.end_row();
            }
        });
        let ready = !st.theme_light.is_empty() && !st.theme_dark.is_empty();
        changed |= ui.add_enabled(ready, egui::Checkbox::new(&mut st.theme_follow, "Bu iki tema arasında kendiliğinden geç")).changed();
        ui.weak("Görünümü elle değiştirirseniz geçiş kapanır; değişikliğiniz kaybolmaz. Hazır temalar yalnızca renkleri değiştirir.");
        if changed {
            // Yeni seçim bir sonraki karede uygulanır.
            self.theme_ui.follow_mode = None;
        }

        if let Some(a) = act {
            self.theme_act(a);
        }
    }

    fn theme_act(&mut self, act: Act) {
        match act {
            Act::Apply(l) => self.apply_look(l),
            Act::Save => {
                let name = self.settings.free_name(&std::mem::take(&mut self.theme_ui.name), None);
                self.toast(format!("“{name}” kaydedildi"));
                let look = self.settings.look();
                self.settings.my_themes.push(Theme { name, look });
            }
            Act::Overwrite(i) => self.settings.my_themes[i].look = self.settings.look(),
            Act::Rename(i, name) => self.settings.rename_theme(i, &name),
            Act::Delete(i) => {
                self.theme_ui.rename = None;
                self.settings.delete_theme(i);
            }
            Act::Copy(i) => {
                self.ctx.copy_text(self.settings.my_themes[i].code());
                self.toast("Paylaşım kodu panoya kopyalandı");
            }
            Act::Export(themes) => {
                let name = if let [t] = &themes[..] { t.name.replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], "_") } else { "Gezgin Fare temaları".into() };
                if let Some(p) = win::theme_file(Some(&format!("{name}.json"))) {
                    match std::fs::write(&p, to_file_text(&themes)) {
                        Ok(()) => self.toast(format!("Kaydedildi: {}", p.display())),
                        Err(e) => self.error(format!("Tema dosyası yazılamadı: {e}")),
                    }
                }
            }
            Act::ImportText => {
                let code = std::mem::take(&mut self.theme_ui.code);
                if !self.import_themes(&code) {
                    self.theme_ui.code = code;
                }
            }
            Act::ImportFile => {
                let Some(p) = win::theme_file(None) else { return };
                let read = || {
                    if std::fs::metadata(&p)?.len() > MAX_FILE {
                        return Err(std::io::Error::other("dosya çok büyük"));
                    }
                    std::fs::read_to_string(&p)
                };
                match read() {
                    Ok(t) => {
                        self.import_themes(&t);
                    }
                    Err(e) => self.error(format!("Tema dosyası okunamadı: {e}")),
                }
            }
        }
    }

    fn import_themes(&mut self, text: &str) -> bool {
        match parse(text) {
            Ok(t) => {
                match self.settings.add_themes(t) {
                    0 => self.toast("Yeni tema yok; bu temalar zaten kayıtlı"),
                    n => self.toast(format!("{n} tema Temalarım'a eklendi")),
                }
                true
            }
            Err(e) => {
                self.error(e);
                false
            }
        }
    }
}

/// Rengi `bg` üzerinde `min` kontrasta ulaşana dek, tonunu koruyarak yalnızca gerektiği kadar koyultur ya da açar.
pub fn readable_on(c: Color32, bg: Color32, min: f32) -> Color32 {
    let end = auto_text(bg);
    (0..=20).map(|i| crate::gui::colors::lerp(c, end, i as f32 / 20.0)).find(|c| crate::gui::colors::contrast(*c, bg) >= min).unwrap_or(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn custom(name: &str) -> Theme {
        let colors = Colors { content: Some([10, 20, 30]), tint_strength: 0.35, ..Default::default() };
        Theme { name: name.into(), look: Look { dark: Some(true), accent: Some([1, 2, 3]), colors, panel_opacity: 0.4, corner_radius: 9, ui_style: UiStyle::Kristal, ..Look::default() } }
    }

    #[test]
    fn code_and_file_round_trip() {
        let t = custom("Çağrı'nın teması");
        assert_eq!(parse(&t.code()).unwrap(), [t.clone()]);
        // Sohbette sarılmış, bölünmüş ve çevresine yazı eklenmiş kod
        let c = t.code();
        let (a, b) = c.split_at(60);
        assert_eq!(parse(&format!("al bakalım: `{a}\r\n {b}` güzel")).unwrap(), [t.clone()]);
        let two = [t, custom("İki")];
        assert_eq!(parse(&format!("\u{feff}{}", to_file_text(&two))).unwrap(), two);
    }

    #[test]
    fn junk_is_refused_and_values_are_clamped() {
        let c = custom("a").code();
        for bad in ["", "merhaba", "{}", "[]", CODE_PREFIX, &c[..c.len() - 7]] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        let t = parse(r#"{"themes":[{"name":" \n ","look":{"window_opacity":0,"panel_opacity":-5,"side_opacity":1e30,"corner_radius":200}}]}"#).unwrap().remove(0);
        assert_eq!((t.name.as_str(), t.look.window_opacity, t.look.panel_opacity, t.look.side_opacity, t.look.corner_radius), ("Temam", 0.3, 0.0, 1.0, 12));
    }

    #[test]
    fn names_stay_unique_and_duplicates_are_skipped() {
        let mut s = Settings::default();
        assert_eq!(s.add_themes(vec![custom("Orman"), custom("Benim")]), 2);
        assert_eq!(s.my_themes[0].name, "Orman (2)"); // hazır temanın adı
        assert_eq!(s.add_themes(vec![custom("Benim")]), 0);
        s.rename_theme(0, "BENIM");
        s.rename_theme(1, "Benim"); // kendi adı çakışma sayılmaz
        assert_eq!([&s.my_themes[0].name, &s.my_themes[1].name], ["BENIM (2)", "Benim"]);
    }

    #[test]
    fn unsaved_look_survives_picking_themes() {
        let mut s = Settings { accent: Some([9, 9, 9]), ..Settings::default() };
        let mine = s.look();
        for n in ["Orman", "Sepya", "Siberpunk"] {
            let l = s.look_named(n).unwrap();
            s.set_look(l);
        }
        assert_eq!(s.last_look, Some(mine));
    }

    #[test]
    fn pair_follows_windows_and_never_overwrites_edits() {
        let mut s = Settings { my_themes: vec![custom("Gece")], theme_light: "Sepya".into(), theme_dark: "Gece".into(), theme_follow: true, ..Settings::default() };
        let mut mode = None;
        assert_eq!(s.follow_tick(&mut mode, true), Follow::Applied);
        assert_eq!(s.look(), custom("Gece").look);
        assert_eq!(s.follow_tick(&mut mode, true), Follow::Idle);
        assert_eq!(s.follow_tick(&mut mode, false), Follow::Applied);
        assert_eq!(s.dark, Some(false));
        // Hazır temada saydamlık ayarı renk değildir: geçiş sürer.
        s.panel_opacity = 0.9;
        assert_eq!(s.follow_tick(&mut mode, false), Follow::Idle);
        s.accent = Some([7, 7, 7]);
        assert_eq!(s.follow_tick(&mut mode, false), Follow::Stopped);
        assert_eq!((s.accent, s.theme_follow), (Some([7, 7, 7]), false));
        assert_eq!(s.follow_tick(&mut mode, true), Follow::Idle);
    }

    #[test]
    fn rename_and_delete_keep_the_pair_consistent() {
        let mut s = Settings { my_themes: vec![custom("Gece")], theme_light: "Sepya".into(), theme_dark: "Gece".into(), theme_follow: true, ..Settings::default() };
        s.rename_theme(0, "Karanlık");
        assert_eq!((s.theme_dark.as_str(), s.theme_follow), ("Karanlık", true));
        s.delete_theme(0);
        assert_eq!((s.theme_dark.as_str(), s.theme_follow), ("", false));
    }

    #[test]
    fn readable_colour_changes_only_as_needed() {
        use crate::gui::colors::contrast;
        let (white, yellow) = (Color32::WHITE, Color32::from_rgb(255, 220, 60));
        let y = readable_on(yellow, white, 4.5);
        assert!(contrast(y, white) >= 4.5 && y.r() > y.b(), "{y:?}");
        assert_eq!(readable_on(Color32::from_rgb(0, 60, 120), white, 4.5), Color32::from_rgb(0, 60, 120));
        assert!(contrast(readable_on(Color32::from_rgb(30, 30, 60), Color32::BLACK, 4.5), Color32::BLACK) >= 4.5);
    }
}
