//! Dosya seçici: başka bir programın dosya açma penceresi yerine açılan pencere (egui ikinci viewport; ADR 0042–0044).
//! İçeriği ana pencerenin kendisidir: seçicinin kendi sekmesi (`Tab`) vardır ve çizilirken ana pencerenin durumuyla yer
//! değiştirir; adres satırı, komutlar, kenar çubuğu, dosya alanı ve klasör görünümleri aynı kodla çizilir.
//! Yalnızca başlık ve alttaki dosya bölümü (ad, tür, Aç, İptal) buraya özgüdür.
//! Windows penceresiyle ilgili her şey `platform::pick` içindedir.
//!
//! Odak arama kutusundadır: yaz ara, ↑/↓ gez, Enter aç/gönder, tam yol yazıp Enter, Esc aramayı temizle/iptal.

use std::collections::HashSet;
use std::mem::swap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use eframe::egui::{self, pos2, vec2, Align, FontFamily, FontId, Key, Layout, Margin, Modifiers, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2, ViewportBuilder, ViewportCommand, ViewportId};

use crate::gui::app::{loc_for, Action, App, Dialog, DialogKind, FolderPrefs, Loc, Tab, Toast, UiStyle};
use crate::gui::colors::{auto_text, Area};
use crate::gui::kristal;
use crate::gui::ui::g;
use crate::gui::views::galley;
use crate::platform::pick::{self, PickReq, TITLE};
use crate::platform::win;

const SIZE: Vec2 = vec2(1100.0, 700.0);
/// Bu süre içinde odak alınamazsa pencere yeniden öne getirilir.
const FOCUS_GRACE: Duration = Duration::from_millis(900);

/// Seçicinin sekmesinde yalnızca uygun öğeler listelenir (`Tab::only`).
#[derive(Clone, Debug, PartialEq)]
pub struct Only {
    /// Klasör seçiliyor: dosyalar gösterilmez.
    folder: bool,
    exts: Vec<String>,
}

impl Only {
    fn of(req: &PickReq) -> Self {
        Only { folder: req.folder, exts: req.filters.get(req.filter).map(|f| f.exts.clone()).unwrap_or_default() }
    }
    pub fn shows(&self, name: &str, is_dir: bool) -> bool {
        is_dir || (!self.folder && pick::matches(&self.exts, name))
    }
}

pub struct Picker {
    req: PickReq,
    ready: bool,
    pos: Pos2,
    size: Vec2,
    opened_at: Instant,
    styled: bool,
    /// Son dosyanın klasörü ilk kez yükleniyor.
    first_load: bool,
    /// Aramanın kendiliğinden seçtiği ilk sonuç; Ctrl ile başka dosya eklenince seçimden düşer.
    auto: Option<PathBuf>,
    // Çizim sırasında `App` içindeki karşılıklarıyla yer değiştirenler (`swap_pick`).
    tabs: Vec<Tab>,
    active: usize,
    split: Option<[usize; 2]>,
    actions: Vec<Action>,
    dialog: Option<Dialog>,
    toasts: Vec<Toast>,
    recent_sel: HashSet<PathBuf>,
    bin_selected: HashSet<usize>,
    prefs: FolderPrefs,
    pref_key: Option<String>,
    pref_snapshot: Option<FolderPrefs>,
    text_focus: bool,
    text_focus_now: bool,
    settings_open: bool,
}

impl Picker {
    fn new(req: PickReq, pos: Pos2, size: Vec2, prefs: FolderPrefs, last: Option<&Path>) -> Self {
        let mut tab = Tab::new(start_loc(last));
        tab.only = Some(Only::of(&req));
        tab.pending_select = last.map(Path::to_path_buf).into_iter().collect();
        Picker {
            req,
            ready: false,
            pos,
            size,
            opened_at: Instant::now(),
            styled: false,
            first_load: true,
            auto: None,
            tabs: vec![tab],
            active: 0,
            split: None,
            actions: Vec::new(),
            dialog: None,
            toasts: Vec::new(),
            recent_sel: HashSet::new(),
            bin_selected: HashSet::new(),
            prefs,
            pref_key: None,
            pref_snapshot: None,
            text_focus: true,
            text_focus_now: true,
            settings_open: false,
        }
    }

    /// Çizilmediği sırada ana pencerenin dosya sistemi olaylarını ve iş sonuçlarını ilettiği sekme.
    pub fn tab(&self) -> &Tab {
        &self.tabs[0]
    }
    pub fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[0]
    }
}

/// Seçicinin nasıl kapanacağı.
enum End {
    Files(Vec<PathBuf>),
    Folder(PathBuf),
    /// Eski tarz pencereyi bu klasöre götür.
    Goto(PathBuf),
    Native,
    Cancel,
}

/// Yazılan metin bir yol mu ("C:\…", "\\sunucu\…")?
fn typed_path(text: &str) -> Option<PathBuf> {
    let t = text.trim().trim_matches('"');
    let b = t.as_bytes();
    let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/');
    (drive || t.starts_with(r"\\")).then(|| PathBuf::from(t))
}

/// Seçicinin açılacağı yer: son gönderilenin klasörü.
fn start_loc(last: Option<&Path>) -> Loc {
    last.and_then(|p| p.parent()).map_or(Loc::Home, |d| Loc::Dir(d.to_path_buf()))
}

/// Seçili dosyalar ya da (klasör seçilirken) seçili klasör, yoksa açık klasör.
fn chosen(tab: &Tab, recent: &[PathBuf], folder: bool) -> Vec<PathBuf> {
    let home = tab.loc == Loc::Home && !tab.searching();
    let mut v: Vec<PathBuf> = tab.selected_entries().into_iter().filter(|e| e.is_dir == folder && !e.virt).map(|e| e.path.clone()).collect();
    if home && !recent.is_empty() {
        v = recent.to_vec();
    }
    if folder {
        v.truncate(1);
        if v.is_empty() {
            v.extend(tab.dir().map(Path::to_path_buf));
        }
    }
    v
}

/// Tek seçimde yalnızca son tıklanan kalır; aramanın kendiliğinden seçtiği dosya Ctrl ile eklenenlere katılmaz.
fn tidy(tab: &mut Tab, multi: bool, auto: &mut Option<PathBuf>, ctrl: bool) {
    if let Some(a) = auto.take() {
        if tab.selected.len() > 1 && ctrl {
            tab.selected.remove(&a);
        } else if tab.selected.len() == 1 && tab.selected.contains(&a) {
            *auto = Some(a);
        }
    }
    if !multi && tab.selected.len() > 1 {
        let keep = tab.cursor.and_then(|c| tab.items.get(c)).map(|e| e.path.clone());
        tab.selected.retain(|p| Some(p) == keep.as_ref());
    }
}

impl App {
    pub fn begin_pick(&mut self, req: PickReq) {
        let work = win::work_area_at_cursor().map(|v| v as f32 / self.ctx.native_pixels_per_point().unwrap_or(1.0));
        let size = SIZE.min(vec2(work[2] - work[0], work[3] - work[1]) - Vec2::splat(20.0));
        let pos = pos2((work[0] + work[2] - size.x) / 2.0, (work[1] + work[3] - size.y) / 2.0);
        let s = &self.settings;
        let prefs = FolderPrefs { view: s.view, sort_key: s.sort_key, sort_asc: s.sort_asc, group_by: s.group_by };
        let last = s.last_pick.clone();
        let mut p = Picker::new(req, pos, size, prefs, last.as_deref());
        self.swap_pick(&mut p);
        self.load_tab(0, false);
        self.swap_pick(&mut p);
        self.pick = Some(p);
        self.load_recent();
        self.refresh_drives(false);
        self.ctx.request_repaint();
    }

    /// Ana pencerenin durumuyla seçicininkini değiş tokuş eder. İkinci çağrı eski hâline getirir; arada ana pencere
    /// kodu seçicinin sekmesiyle çalışır.
    fn swap_pick(&mut self, p: &mut Picker) {
        swap(&mut self.tabs, &mut p.tabs);
        swap(&mut self.active, &mut p.active);
        swap(&mut self.split, &mut p.split);
        swap(&mut self.actions, &mut p.actions);
        swap(&mut self.dialog, &mut p.dialog);
        swap(&mut self.toasts, &mut p.toasts);
        swap(&mut self.recent_sel, &mut p.recent_sel);
        swap(&mut self.bin_selected, &mut p.bin_selected);
        swap(&mut self.pref_key, &mut p.pref_key);
        swap(&mut self.pref_snapshot, &mut p.pref_snapshot);
        swap(&mut self.text_focus, &mut p.text_focus);
        swap(&mut self.text_focus_now, &mut p.text_focus_now);
        swap(&mut self.settings_open, &mut p.settings_open);
        let s = &mut self.settings;
        swap(&mut s.view, &mut p.prefs.view);
        swap(&mut s.sort_key, &mut p.prefs.sort_key);
        swap(&mut s.sort_asc, &mut p.prefs.sort_asc);
        swap(&mut s.group_by, &mut p.prefs.group_by);
    }

    /// Açıksa dosya seçiciyi çizer ve sonucu uygular (her karede çağrılır).
    pub fn show_picker(&mut self, ctx: &egui::Context) {
        let Some(mut p) = self.pick.take() else { return };
        // Pencere kapandı ya da seçim Windows penceresine geri bırakıldı.
        if !pick::active(p.req.dlg) {
            return;
        }
        let (backdrop, dark) = (self.settings.effective_backdrop().dwm_value(), self.theme_dark());
        let builder = ViewportBuilder::default()
            .with_title(TITLE)
            .with_decorations(false)
            .with_resizable(false)
            .with_inner_size(p.size)
            .with_position(p.pos)
            .with_transparent(true)
            .with_active(true);
        self.swap_pick(&mut p);
        let mut end = None;
        ctx.show_viewport_immediate(ViewportId::from_hash_of("rf-picker"), builder, |ctx, _| {
            let me = win::find_own_window(TITLE);
            if me != 0 && !p.styled {
                win::style_popup_window(me, backdrop, dark);
                p.styled = true;
            }
            let age = p.opened_at.elapsed();
            if age < FOCUS_GRACE && win::foreground_window() != me {
                win::bring_to_front(me);
            }
            // Ana pencere tepsideyken çizim döngüsü kendiliğinden uyanmaz.
            ctx.request_repaint_after(Duration::from_millis(if age < FOCUS_GRACE { 50 } else { 250 }));
            end = self.picker_frame(&mut p, ctx);
        });
        self.swap_pick(&mut p);
        if !std::mem::replace(&mut p.ready, true) {
            pick::ready(p.req.dlg);
        }
        let Some(end) = end else {
            self.pick = Some(p);
            return;
        };
        if let Some(h) = p.tab_mut().search.take() {
            h.stop();
        }
        let dlg = p.req.dlg;
        match end {
            End::Files(f) => {
                self.settings.last_pick = f.last().cloned();
                pick::send_files(dlg, f);
            }
            End::Folder(d) => {
                self.settings.last_pick = Some(d.clone());
                pick::send_folder(dlg, d);
            }
            End::Goto(d) => pick::goto(dlg, d),
            End::Native => pick::use_native(dlg),
            End::Cancel => pick::cancel(dlg),
        }
    }

    /// Seçicinin bir karesi; durum `swap_pick` ile yer değiştirmişken çağrılır.
    fn picker_frame(&mut self, p: &mut Picker, ctx: &egui::Context) -> Option<End> {
        self.sync_folder_prefs();
        self.poll_tab(0);
        self.poll_picker(p);
        self.text_focus = true; // arama kutusu odaktayken Del gibi tuşlar listeye gitmesin
        let mut end = self.picker_keys(p, ctx);
        if self.dialog.is_none() {
            self.wheel_view(ctx);
        }
        let (sel, recent) = (self.tabs[0].selected.clone(), self.recent_sel.clone());
        self.draw_picker(p, ctx, &mut end);
        // Giriş'te sabit klasör ile son kullanılan dosya aynı anda seçili kalmasın.
        if self.recent_sel != recent && !self.recent_sel.is_empty() {
            self.tabs[0].selected.clear();
            if !p.req.multi && self.recent_sel.len() > 1 {
                self.recent_sel.retain(|x| !recent.contains(x));
            }
        } else if self.tabs[0].selected != sel && !self.tabs[0].selected.is_empty() {
            self.recent_sel.clear();
        }
        // Sürükleme ana pencerenin dışarı taşıma kodunu tetiklemesin.
        egui::DragAndDrop::clear_payload(ctx);
        while !self.actions.is_empty() {
            for a in std::mem::take(&mut self.actions) {
                end = end.or(self.picker_action(p, a));
            }
        }
        tidy(&mut self.tabs[0], p.req.multi && !p.req.folder, &mut p.auto, ctx.input(|i| i.modifiers.ctrl));
        self.settings_open = false; // ayarlar yalnızca ana pencerede
        self.toasts.retain(|t| t.at.elapsed() < Duration::from_secs(if t.error { 8 } else { 3 }));
        // Arama öncelikli: başka bir alan kullanılmıyorsa odak arama kutusunda.
        let t = &self.tabs[0];
        let busy = self.dialog.is_some() || t.rename.is_some() || t.address_edit.is_some() || egui::Popup::is_any_open(ctx);
        if !busy && ctx.memory(|m| m.focused().is_none()) {
            ctx.memory_mut(|m| m.request_focus(egui::Id::new(("search", 0usize))));
        }
        end
    }

    fn poll_picker(&mut self, p: &mut Picker) {
        if self.tabs[0].reload_due.is_some_and(|d| Instant::now() >= d) && !self.tabs[0].searching() {
            self.tabs[0].reload_due = None;
            self.load_tab(0, false);
        }
        if p.first_load && self.tabs[0].loading.is_none() {
            p.first_load = false;
            if self.tabs[0].error.is_some() {
                // Son klasör artık yok.
                self.tabs[0].loc = Loc::Home;
                self.load_tab(0, false);
            } else {
                // Son dosyaya kaydır ama seçme: yanlışlıkla yeniden gönderilmesin.
                self.tabs[0].selected.clear();
            }
        }
        let t = &mut self.tabs[0];
        let done = t.search_due.is_none() && t.search.as_ref().is_some_and(|h| h.done.load(Ordering::Relaxed));
        if done && t.selected.is_empty() && t.cursor.is_none() && !t.items.is_empty() {
            t.select_only(0);
            t.scroll_to_cursor = true;
            p.auto = Some(t.items[0].path.clone());
        }
    }

    fn picker_keys(&mut self, p: &mut Picker, ctx: &egui::Context) -> Option<End> {
        if ctx.input(|i| i.viewport().close_requested()) {
            return Some(End::Cancel);
        }
        let t = &self.tabs[0];
        // Tuşlar açık menünün, iletişim kutusunun ya da düzenlenen alanın.
        if egui::Popup::is_any_open(ctx) || self.dialog.is_some() || t.rename.is_some() || t.address_edit.is_some() {
            return None;
        }
        let empty = t.search_text.is_empty();
        let hit = |m, k| ctx.input_mut(|i| i.consume_key(m, k));
        if hit(Modifiers::NONE, Key::Escape) {
            if empty {
                return Some(End::Cancel);
            }
            self.clear_search(0);
        }
        let ctrl_shift = Modifiers::CTRL | Modifiers::SHIFT;
        for (on, m, k, a) in [
            (true, Modifiers::ALT, Key::ArrowLeft, Action::Back),
            (true, Modifiers::ALT, Key::ArrowRight, Action::Forward),
            (true, Modifiers::ALT, Key::ArrowUp, Action::Up),
            (empty, Modifiers::NONE, Key::Backspace, Action::Back),
            (true, Modifiers::NONE, Key::F5, Action::Refresh),
            (true, Modifiers::NONE, Key::F2, Action::StartRename),
            (true, Modifiers::NONE, Key::F4, Action::FocusAddress),
            (true, Modifiers::ALT, Key::D, Action::FocusAddress),
            (true, ctrl_shift, Key::N, Action::NewFolder),
            (empty && p.req.multi, Modifiers::CTRL, Key::A, Action::SelectAll),
        ] {
            if on && hit(m, k) {
                self.actions.push(a);
            }
        }
        for (b, a) in [(egui::PointerButton::Extra1, Action::Back), (egui::PointerButton::Extra2, Action::Forward)] {
            if ctx.input(|i| i.pointer.button_pressed(b)) {
                self.actions.push(a);
            }
        }
        // Yana giden tuşlar, kutuda yazı varken yazınındır.
        let all = [Key::ArrowUp, Key::ArrowDown, Key::PageUp, Key::PageDown, Key::ArrowLeft, Key::ArrowRight, Key::Home, Key::End];
        let list = if empty { &all[..] } else { &all[..4] };
        self.handle_arrows(ctx, list);
        ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { key, .. } if list.contains(key))));
        if hit(Modifiers::NONE, Key::Enter) {
            if let Some(path) = typed_path(&self.tabs[0].search_text) {
                self.clear_search(0);
                self.actions.push(Action::Navigate(Loc::Dir(path)));
            } else if self.tabs[0].search_due.is_some() {
                self.start_search(0);
            } else {
                self.actions.push(Action::OpenSelected);
            }
        }
        None
    }

    /// Ana pencerenin eylemleri; dosya açmak burada dosyayı göndermektir.
    fn picker_action(&mut self, p: &Picker, a: Action) -> Option<End> {
        match a {
            Action::Open(path) => {
                // Son kullanılanlar kısayoldur: hedefi alınır.
                let target = self.recent_targets.lock().unwrap().get(&path).cloned();
                let path = target.unwrap_or(path);
                let virt = self.tabs[0].items.iter().find(|e| e.virt && e.path == path).map(|e| e.is_dir);
                if virt == Some(true) || (virt.is_none() && path.is_dir()) {
                    self.apply(Action::Open(path));
                    return None;
                }
                self.picker_files(p, vec![path])
            }
            Action::Navigate(Loc::Dir(f)) if f.is_file() => self.picker_files(p, vec![f]),
            Action::OpenSelected => {
                let dir = match self.tabs[0].selected_entries().as_slice() {
                    [one] if one.is_dir => Some(loc_for(one)),
                    _ => None,
                };
                match dir {
                    Some(d) => {
                        self.navigate(d);
                        None
                    }
                    None if p.req.folder => None,
                    None => self.picker_files(p, self.picker_chosen(p)),
                }
            }
            Action::NewTab(l) => {
                self.navigate(l);
                None
            }
            Action::CloseTab(_) | Action::SelectTab(_) => None,
            // Bunların penceresi ana pencereye bağlı açılır; ana pencere tepside olabilir.
            Action::NativeMenu { .. }
            | Action::NativeMenuFor(_)
            | Action::MapDrive
            | Action::DisconnectDrive
            | Action::ToggleSplit
            | Action::CompareSplit
            | Action::ShowDialog(DialogKind::Options) => {
                self.toast("Bu işlem dosya penceresinde yok; Gezgin Fare'nin ana penceresinden yapabilirsiniz.");
                None
            }
            a => {
                self.apply(a);
                None
            }
        }
    }

    fn picker_chosen(&self, p: &Picker) -> Vec<PathBuf> {
        let targets = self.recent_targets.lock().unwrap();
        let recent: Vec<PathBuf> = self.recent.iter().filter(|e| self.recent_sel.contains(&e.path)).filter_map(|e| targets.get(&e.path).cloned()).collect();
        chosen(&self.tabs[0], &recent, p.req.folder)
    }

    /// Dosyalar gönderilebilirse seçiciyi kapatır, yoksa nedenini gösterir.
    fn picker_files(&mut self, p: &Picker, files: Vec<PathBuf>) -> Option<End> {
        let last = files.last().cloned()?;
        if p.req.folder {
            self.toast("Bu program bir klasör istiyor.");
        } else if let [one] = files.as_slice() {
            if one.is_file() {
                return Some(End::Files(files));
            }
            if one.is_dir() {
                self.navigate(Loc::Dir(last));
            } else {
                self.error(format!("Dosya bulunamadı: {}", last.display()));
            }
        } else if let Some(gone) = files.iter().find(|f| !f.is_file()) {
            self.error(format!("Dosya bulunamadı: {}", gone.display()));
        } else if !p.req.replace && files.iter().any(|f| f.parent() != last.parent()) {
            // Eski tarz pencere farklı klasörlerdeki dosyaları birlikte kabul etmez.
            self.error("Bu program yalnızca aynı klasördeki dosyaları birlikte kabul ediyor.");
        } else {
            return Some(End::Files(files));
        }
        None
    }

    fn draw_picker(&mut self, p: &mut Picker, ctx: &egui::Context, end: &mut Option<End>) {
        let dark = self.theme_dark();
        if self.settings.effective_backdrop().dwm_value() <= 1 {
            // Arka plan efekti yoksa saydam alanların altından masaüstü görünmesin.
            let base = self.settings.area_fill(Area::Content, dark).to_opaque();
            ctx.layer_painter(egui::LayerId::background()).rect_filled(ctx.screen_rect(), 0.0, base);
        }
        let title = egui::Frame::new().fill(self.settings.area_fill(Area::Title, dark)).inner_margin(Margin::symmetric(12, 0));
        egui::TopBottomPanel::top("pick-title").exact_height(42.0).frame(title).show_separator_line(false).show(ctx, |ui| {
            self.apply_area_text(ui, Area::Title);
            self.picker_title(ui, p, end);
        });
        self.draw_address(ctx);
        self.draw_commands(ctx);
        let bottom = egui::Frame::new().fill(self.settings.area_fill(Area::Status, dark)).inner_margin(Margin::symmetric(14, 10));
        egui::TopBottomPanel::bottom("pick-bottom").frame(bottom).show(ctx, |ui| {
            self.apply_area_text(ui, Area::Status);
            self.picker_bottom(ui, p, end);
        });
        if self.settings.show_status {
            self.draw_status(ctx);
        }
        self.draw_panes(ctx);
        self.draw_toasts(ctx);
        self.draw_dialog(ctx);
        // Ana pencereden ayırt edilsin: vurgu renginde çerçeve.
        let border = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("pick-border")));
        border.rect_stroke(ctx.screen_rect(), 0.0, Stroke::new(1.5_f32, self.accent_color().gamma_multiply(0.8)), StrokeKind::Inside);
    }

    /// Başlık: ne penceresi olduğu, hangi program için açıldığı ve kapatma düğmesi. Boş yerinden sürüklenir.
    fn picker_title(&mut self, ui: &mut egui::Ui, p: &Picker, end: &mut Option<End>) {
        let full = ui.max_rect();
        if ui.interact(full, ui.id().with("drag"), Sense::drag()).drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        let accent = self.accent_color();
        let badge = if p.req.folder { "KLASÖR SEÇ" } else { "DOSYA AÇ" };
        let g = ui.painter().layout_no_wrap(badge.into(), FontId::new(12.5, FontFamily::Name("bold".into())), auto_text(accent));
        let r = Rect::from_min_size(pos2(full.left(), full.center().y - 12.0), vec2(g.size().x + 22.0, 24.0));
        if self.settings.ui_style == UiStyle::Kristal {
            ui.painter().add(egui::Shape::convex_polygon(kristal::cut_corners(r, 7.0), accent, Stroke::NONE));
        } else {
            ui.painter().rect_filled(r, 5.0, accent);
        }
        ui.painter().galley(r.center() - g.size() / 2.0, g, auto_text(accent));
        let close = Rect::from_center_size(pos2(full.right() - 8.0, full.center().y), vec2(32.0, 28.0));
        let what = match (p.req.folder, p.req.multi) {
            (true, _) => "bir klasör seçin",
            (_, true) => "bir ya da daha çok dosya seçin",
            _ => "bir dosya seçin",
        };
        let color = ui.visuals().text_color();
        let g = galley(ui, &format!("{} için {what}", p.req.title), FontId::proportional(14.0), color, close.left() - r.right() - 20.0, 1);
        ui.painter().galley(pos2(r.right() + 12.0, full.center().y - g.size().y / 2.0), g, color);
        if ui.put(close, egui::Button::new(self.ic(g::CLOSE, "×")).frame(false)).on_hover_text("İptal (Esc)").clicked() {
            *end = Some(End::Cancel);
        }
    }

    /// Dosya penceresinin alt bölümü: seçilen adlar, tür süzgeci, Aç ve İptal.
    fn picker_bottom(&mut self, ui: &mut egui::Ui, p: &mut Picker, end: &mut Option<End>) {
        let picked = self.picker_chosen(p);
        let (dir, files) = if p.req.folder { (picked.first().cloned(), Vec::new()) } else { (None, picked) };
        let name = |f: &PathBuf| f.file_name().map_or_else(|| f.display().to_string(), |n| n.to_string_lossy().into_owned());
        let shown = match (&dir, files.as_slice()) {
            (Some(d), _) => d.display().to_string(),
            (None, [one]) => name(one),
            (None, many) => many.iter().map(|f| format!("\"{}\"", name(f))).collect::<Vec<_>>().join(" "),
        };
        let accent = self.accent_color();
        let filter_w = if p.req.filters.is_empty() || p.req.folder { 0.0 } else { 230.0 };
        ui.spacing_mut().interact_size.y = 28.0;
        ui.horizontal(|ui| {
            ui.label(if p.req.folder { "Klasör:" } else { "Dosya adı:" });
            let gap = if filter_w > 0.0 { filter_w + ui.spacing().item_spacing.x } else { 0.0 };
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - gap, 28.0), Sense::hover());
            let vis = ui.visuals();
            ui.painter().rect(r, 4.0, vis.extreme_bg_color, vis.widgets.inactive.bg_stroke, StrokeKind::Inside);
            let (text, color) = if shown.is_empty() { ("Henüz seçilmedi", vis.weak_text_color()) } else { (shown.as_str(), vis.text_color()) };
            let g = galley(ui, text, FontId::proportional(13.5), color, r.width() - 16.0, 1);
            ui.painter().galley(pos2(r.left() + 8.0, r.center().y - g.size().y / 2.0), g, color);
            if filter_w > 0.0 {
                let mut f = p.req.filter;
                egui::ComboBox::from_id_salt("pick-filter").width(filter_w).truncate().selected_text(p.req.filters[f].label.as_str()).show_ui(ui, |ui| {
                    for (i, x) in p.req.filters.iter().enumerate() {
                        ui.selectable_value(&mut f, i, x.label.as_str());
                    }
                });
                if f != p.req.filter {
                    p.req.filter = f;
                    self.tabs[0].only = Some(Only::of(&p.req));
                    self.rebuild_items(0);
                }
            }
        });
        ui.add_space(8.0);
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 30.0), Layout::right_to_left(Align::Center), |ui| {
            if ui.add(egui::Button::new("İptal").min_size(vec2(96.0, 30.0))).on_hover_text("Esc").clicked() {
                *end = Some(End::Cancel);
            }
            let (label, on) = if p.req.folder {
                ("Klasörü seç".to_string(), dir.is_some())
            } else if files.len() > 1 {
                (format!("Aç ({})", files.len()), true)
            } else {
                ("Aç".to_string(), !files.is_empty() || self.tabs[0].selected.len() == 1)
            };
            let main = egui::Button::new(RichText::new(label).strong().color(auto_text(accent))).fill(accent).min_size(vec2(110.0, 30.0));
            if ui.add_enabled(on, main).clicked() {
                *end = match dir {
                    Some(d) => Some(End::Folder(d)),
                    None if files.is_empty() => self.picker_action(p, Action::OpenSelected),
                    None => self.picker_files(p, files),
                };
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if ui.add(egui::Button::new(RichText::new("Windows penceresini kullan").underline()).frame(false)).on_hover_text("Seçimi Windows'un kendi penceresinde sürdür").clicked() {
                    *end = Some(End::Native);
                }
                if let Some(d) = self.tabs[0].dir().filter(|_| !p.req.replace).map(Path::to_path_buf) {
                    // Eski tarz pencere kaydetme penceresi de olabilir.
                    if ui.button("Pencereyi bu klasöre götür").clicked() {
                        *end = Some(End::Goto(d));
                    }
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::fsops::{self, Entry};

    fn e(path: &str, is_dir: bool) -> Entry {
        let path = PathBuf::from(path);
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        Entry { ext: fsops::ext_of(&name), path, name, is_dir, size: 0, modified: None, created: None, accessed: None, attrs: 0, is_link: false, virt: false }
    }
    fn req(folder: bool) -> PickReq {
        PickReq { dlg: 0, title: String::new(), replace: true, folder, multi: true, filters: vec![pick::parse_filter("R (*.png)"), pick::parse_filter("Hepsi (*.*)")], filter: 0 }
    }
    fn tab() -> Tab {
        let mut t = Tab::new(Loc::Dir(r"C:\a".into()));
        t.items = vec![e(r"C:\a\alt", true), e(r"C:\a\1.png", false), e(r"C:\a\2.png", false)];
        t
    }
    fn paths(v: &[&str]) -> Vec<PathBuf> {
        v.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn folders_are_always_listed() {
        let png = Only::of(&req(false));
        assert!(png.shows("alt", true) && png.shows("EKRAN.PNG", false) && !png.shows("not.txt", false));
        assert!(Only::of(&PickReq { filter: 1, ..req(false) }).shows("not.txt", false));
        let dirs = Only::of(&req(true));
        assert!(dirs.shows("alt", true) && !dirs.shows("ekran.png", false));
    }

    #[test]
    fn what_gets_sent() {
        let mut t = tab();
        assert!(chosen(&t, &[], false).is_empty());
        assert_eq!(chosen(&t, &[], true), paths(&[r"C:\a"]), "seçim yoksa açık klasör");
        t.select_only(0);
        assert!(chosen(&t, &[], false).is_empty(), "klasör dosya olarak gönderilmez");
        assert_eq!(chosen(&t, &[], true), paths(&[r"C:\a\alt"]));
        t.select_range(2, false);
        assert_eq!(chosen(&t, &[], false), paths(&[r"C:\a\1.png", r"C:\a\2.png"]));
        t.loc = Loc::Home;
        assert_eq!(chosen(&t, &paths(&[r"D:\son.png"]), false), paths(&[r"D:\son.png"]));
    }

    #[test]
    fn selection_is_tidied() {
        let mut t = tab();
        t.select_only(1);
        t.toggle(2);
        tidy(&mut t, false, &mut None, true);
        assert_eq!(t.selected_paths(), paths(&[r"C:\a\2.png"]), "tek seçimde son tıklanan kalır");
        // Aramanın kendiliğinden seçtiği dosya, Ctrl ile başka dosya eklenince gönderilmez.
        t.select_only(1);
        let mut auto = Some(PathBuf::from(r"C:\a\1.png"));
        tidy(&mut t, true, &mut auto, false);
        assert!(auto.is_some());
        t.toggle(2);
        tidy(&mut t, true, &mut auto, true);
        assert_eq!(t.selected_paths(), paths(&[r"C:\a\2.png"]));
        t.toggle(1);
        tidy(&mut t, true, &mut auto, true);
        assert_eq!(t.selected.len(), 2, "sonradan elle eklenen kalır");
    }

    #[test]
    fn typed_paths_and_start_folder() {
        assert_eq!(typed_path(r#" "C:\a b\c.txt" "#), Some(PathBuf::from(r"C:\a b\c.txt")));
        assert!(typed_path(r"\\sunucu\pay").is_some());
        assert!(typed_path("rapor").is_none() && typed_path("c:").is_none() && typed_path("ı:x").is_none());
        assert!(start_loc(Some(Path::new(r"C:\a\b.txt"))) == Loc::Dir(PathBuf::from(r"C:\a")));
        assert!(start_loc(None) == Loc::Home);
    }
}
