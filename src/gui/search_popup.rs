//! Gezgin Fare arama penceresi (ADR 0004): Windows araması (Win+S, görev çubuğu) yerine açılan,
//! Everything benzeri küçük pencere. Ana pencereyle aynı egui bağlamını paylaşır; tema
//! (`apply_style`) kendiliğinden uygulanır, zemin `Area::Popup` rengindedir.
//!
//! Kısayollar: ↑/↓ seç, Enter aç, Ctrl+Enter ana pencerede konumunu göster, Esc ya da odak
//! kaybı kapat. Sonuçlar tüm bilgisayar dizininden (`engine::index`) gelir.

use std::path::PathBuf;

use eframe::egui::{self, pos2, vec2, Key, Pos2, Vec2, ViewportBuilder, ViewportId};

use crate::engine::fsops::SearchHandle;
use crate::engine::index;
use crate::gui::app::{App, Loc};
use crate::gui::colors::Area;
use crate::platform::win;

/// Pencere başlığı: görev çubuğunda görünmez, yalnızca pencereyi bulmak için kullanılır.
const TITLE: &str = "Gezgin Fare Arama";
/// Pencere boyutu (nokta).
pub const SIZE: Vec2 = vec2(640.0, 440.0);

/// Açık arama penceresinin durumu (`App::search_popup`).
pub struct SearchPopup {
    text: String,
    handle: Option<SearchHandle>,
    sel: usize,
    pos: Pos2,
    /// Pencere en az bir kez odak aldı mı (odak kaybında kapanmak için).
    focused_once: bool,
    /// Çizilen kare sayısı. İlk karelerde odak bilgisi ana pencereden gelir ve güvenilmez;
    /// bu karelerde pencere öne getirilir, odak kaybı sayılmaz.
    frames: u32,
}

/// Pencerenin sol üst köşesi (nokta). `work`: çalışma alanı [sol, üst, sağ, alt] nokta cinsinden;
/// `top`: ekranın üst ortası, yoksa görev çubuğunun hemen üstü (Windows araması gibi).
pub fn popup_pos(work: [f32; 4], size: Vec2, top: bool) -> Pos2 {
    let x = (work[0] + work[2]) / 2.0 - size.x / 2.0;
    let y = if top { work[1] + (work[3] - work[1]) * 0.12 } else { work[3] - size.y - 12.0 };
    pos2(x.max(work[0]), y.max(work[1]))
}

/// Ne yapılacağı: pencere kapandıktan sonra `App` üzerinde uygulanır.
enum Action {
    Open(PathBuf),
    Reveal(PathBuf),
    Close,
}

impl App {
    /// Arama penceresini `text` ile açar (Windows aramasına yazılmış metin; boş olabilir).
    pub fn open_search_popup(&mut self, text: String) {
        let scale = self.ctx.native_pixels_per_point().unwrap_or(1.0);
        let w = win::work_area_at_cursor().map(|v| v as f32 / scale);
        let mut p = SearchPopup { text, handle: None, sel: 0, pos: popup_pos(w, SIZE, self.settings.search_popup_top), focused_once: false, frames: 0 };
        restart(&mut p, &self.ctx);
        self.search_popup = Some(p);
        self.ctx.request_repaint();
    }

    /// Açıksa arama penceresini çizer ve seçilen eylemi uygular (her karede çağrılır).
    pub fn show_search_popup(&mut self, ctx: &egui::Context) {
        // Zemin tam opak: pencerenin arkasında bulanıklık yok, saydam zemin üstünde yazı okunmaz.
        let fill = self.settings.area_fill(Area::Popup, self.theme_dark()).to_opaque();
        let root = self.ctx.clone();
        let Some(p) = self.search_popup.as_mut() else { return };
        let builder = ViewportBuilder::default()
            .with_title(TITLE)
            .with_decorations(false)
            .with_always_on_top()
            .with_resizable(false)
            .with_taskbar(false)
            .with_inner_size(SIZE)
            .with_position(p.pos)
            // İlk kare çizilene kadar siyah görünmesin.
            .with_transparent(true)
            .with_active(true);
        let mut action = None;
        ctx.show_viewport_immediate(ViewportId::from_hash_of("rf-search-popup"), builder, |ctx, _| {
            action = ui(p, ctx, &root, fill);
        });
        let Some(action) = action else { return };
        self.search_popup = None;
        match action {
            Action::Close => {}
            Action::Open(path) if path.is_dir() => {
                self.new_tab(Loc::Dir(path));
                crate::platform::tray::show_main();
            }
            Action::Open(path) => self.open_entry(&path, false),
            Action::Reveal(path) => {
                let Some(dir) = path.parent().map(|d| d.to_path_buf()) else { return };
                self.new_tab(Loc::Dir(dir));
                let a = self.active;
                self.tabs[a].pending_select = vec![path];
                crate::platform::tray::show_main();
            }
        }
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

fn ui(p: &mut SearchPopup, ctx: &egui::Context, root: &egui::Context, fill: egui::Color32) -> Option<Action> {
    // Odak: ilk karelerde pencereyi öne getir; odak alındıktan sonra kaybedilirse kapan.
    p.frames += 1;
    let focused = ctx.input(|i| i.viewport().focused);
    if p.frames <= 3 {
        win::bring_to_front(win::find_own_window(TITLE));
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    } else if focused == Some(true) {
        p.focused_once = true;
    } else if p.focused_once {
        return Some(Action::Close);
    } else if p.frames < 40 {
        // Windows ön plan kilidi reddettiyse kısa bir süre daha dene.
        win::bring_to_front(win::find_own_window(TITLE));
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    } else {
        // Hiç odak alınamadı: her şeyin üstünde takılı kalmasın.
        return Some(Action::Close);
    }
    if ctx.input(|i| i.viewport().close_requested()) || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
        return Some(Action::Close);
    }
    let results: Vec<(PathBuf, bool)> = p.handle.as_ref().map(|h| h.results.lock().unwrap().iter().map(|e| (e.path.clone(), e.is_dir)).collect()).unwrap_or_default();
    let n = results.len();
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::ArrowDown)) && n > 0 {
        p.sel = (p.sel + 1).min(n - 1);
    }
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::ArrowUp)) {
        p.sel = p.sel.saturating_sub(1);
    }
    let reveal = ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, Key::Enter));
    let open = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
    if let Some((path, _)) = results.get(p.sel) {
        if reveal {
            return Some(Action::Reveal(path.clone()));
        }
        if open {
            return Some(Action::Open(path.clone()));
        }
    }
    let mut action = None;
    egui::CentralPanel::default().frame(egui::Frame::new().fill(fill).inner_margin(10.0)).show(ctx, |ui| {
        let edit = ui.add(egui::TextEdit::singleline(&mut p.text).hint_text("Tüm bilgisayarda ara…").desired_width(f32::INFINITY));
        if !edit.has_focus() && !p.focused_once {
            edit.request_focus();
        }
        if edit.changed() {
            restart(p, root);
        }
        ui.add_space(6.0);
        if !index::enabled() {
            ui.weak("Tüm bilgisayar dizini kapalı. Gezgin Fare > Ayarlar > Arama bölümünden açabilirsiniz.");
            return;
        }
        let total = p.handle.as_ref().map(|h| h.total.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(0);
        if !p.text.trim().is_empty() {
            ui.weak(format!("{total} sonuç · Enter: aç · Ctrl+Enter: konumunu göster · Esc: kapat"));
        }
        let row_h = ui.text_style_height(&egui::TextStyle::Body) + 8.0;
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, row_h, n, |ui, range| {
            for i in range {
                let (path, is_dir) = &results[i];
                let name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string());
                let parent = path.parent().map(|d| d.display().to_string()).unwrap_or_default();
                let label = format!("{}{name}    {parent}", if *is_dir { "📁 " } else { "" });
                let r = ui.add_sized([ui.available_width(), row_h], egui::Button::selectable(i == p.sel, label).truncate());
                if i == p.sel && (ctx.input(|i| i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::ArrowUp))) {
                    r.scroll_to_me(None);
                }
                if r.clicked() {
                    p.sel = i;
                }
                if r.double_clicked() {
                    action = Some(Action::Open(path.clone()));
                }
            }
        });
    });
    action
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
}
