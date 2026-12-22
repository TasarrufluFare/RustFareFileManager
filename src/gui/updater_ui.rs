//! Güncelleme arayüzü (ADR 0014): Ayarlar → Sürüm sekmesi, açılışta günde en fazla bir kez sessiz denetim ve
//! "Güncelleme var" penceresi. Ağ işleri `platform::update` ile arka plan iş parçacığında yapılır.

use std::sync::{Arc, Mutex};

use eframe::egui::{self, RichText};

use crate::gui::app::App;
use crate::platform::update::{self, Release};

/// Güncellemenin o anki durumu (arka plan iş parçacıklarıyla paylaşılır).
#[derive(Clone, Debug, Default)]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Downloading { got: u64, total: u64 },
    Installing,
    Failed(String),
}

#[derive(Default)]
pub struct Updater {
    pub phase: Arc<Mutex<Phase>>,
    /// "Güncelleme var" penceresi açık mı.
    pub prompt: bool,
    /// Açılış denetimi bu oturumda yapıldı mı.
    pub auto_done: bool,
    /// Sessiz denetim: hata ya da "güncel" sonucu pencere açmaz.
    silent: Arc<std::sync::atomic::AtomicBool>,
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

impl App {
    /// Her karede çağrılır: açılışta (ayar açıksa ve günü geldiyse) bir kez sessiz denetim başlatır; sessiz denetim yeni
    /// sürüm bulursa soruyu açar.
    pub fn update_tick(&mut self) {
        if !self.updater.auto_done {
            self.updater.auto_done = true;
            if self.settings.auto_update_check && update::due(self.settings.last_update_check, now()) {
                self.start_update_check(true);
            }
        }
        let available = matches!(&*self.updater.phase.lock().unwrap(), Phase::Available(_));
        if available && self.updater.silent.swap(false, std::sync::atomic::Ordering::Relaxed) {
            self.updater.prompt = true;
        }
    }

    pub fn start_update_check(&mut self, silent: bool) {
        if matches!(&*self.updater.phase.lock().unwrap(), Phase::Checking | Phase::Downloading { .. } | Phase::Installing) {
            return;
        }
        self.settings.last_update_check = Some(now());
        self.updater.silent.store(silent, std::sync::atomic::Ordering::Relaxed);
        *self.updater.phase.lock().unwrap() = Phase::Checking;
        let (phase, ctx) = (self.updater.phase.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let next = match update::fetch_latest() {
                Ok(r) if update::is_newer(&r.version, update::CURRENT) => Phase::Available(r),
                Ok(_) => Phase::UpToDate,
                Err(e) => Phase::Failed(e),
            };
            *phase.lock().unwrap() = next;
            ctx.request_repaint();
        });
    }

    fn start_update_install(&mut self, r: Release) {
        *self.updater.phase.lock().unwrap() = Phase::Downloading { got: 0, total: 0 };
        let (phase, ctx) = (self.updater.phase.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            crate::platform::win::com_init_sta();
            let p2 = phase.clone();
            let c2 = ctx.clone();
            let progress = move |got: u64, total: u64| {
                *p2.lock().unwrap() = Phase::Downloading { got, total };
                c2.request_repaint();
            };
            let next = match update::download_verified(&r, &progress).and_then(|path| update::launch_installer(&path)) {
                Ok(()) => Phase::Installing,
                Err(e) => Phase::Failed(e),
            };
            *phase.lock().unwrap() = next;
            ctx.request_repaint();
        });
    }

    /// Durum satırı ve düğmeler (Sürüm sekmesi ile soru penceresi ortak).
    fn update_status_ui(&mut self, ui: &mut egui::Ui) {
        let phase = self.updater.phase.lock().unwrap().clone();
        match phase {
            Phase::Idle => {
                ui.label("Henüz denetlenmedi.");
            }
            Phase::Checking => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("GitHub'da yeni sürüm aranıyor…");
                });
            }
            Phase::UpToDate => {
                ui.label(format!("Gezgin Fare güncel ({}).", update::CURRENT));
            }
            Phase::Available(r) => {
                ui.label(RichText::new(format!("Gezgin Fare {} hazır (kurulu: {}). Yüklensin mi?", r.version, update::CURRENT)).strong());
                if !r.notes.trim().is_empty() {
                    egui::ScrollArea::vertical().max_height(140.0).id_salt("notes").show(ui, |ui| {
                        ui.label(r.notes.trim());
                    });
                }
                ui.horizontal(|ui| {
                    if ui.button(RichText::new("Yükle").strong()).on_hover_text("İndirir, SHA-256 özetini doğrular ve kurulum programını açar").clicked() {
                        self.start_update_install(r.clone());
                    }
                    if ui.button("Sonra").clicked() {
                        self.updater.prompt = false;
                    }
                    if !r.page.is_empty() && ui.button("Sürüm sayfası").clicked() {
                        let _ = crate::platform::win::open(std::path::Path::new(&r.page));
                    }
                });
            }
            Phase::Downloading { got, total } => {
                let f = if total > 0 { got as f32 / total as f32 } else { 0.0 };
                ui.label(format!("İndiriliyor… {:.1} / {:.1} MB", got as f64 / 1e6, total as f64 / 1e6));
                ui.add(egui::ProgressBar::new(f).show_percentage());
            }
            Phase::Installing => {
                ui.label("Kurulum programı açıldı. Kurulum sırasında Gezgin Fare kapanacak ve yeni sürüm açılacak.");
            }
            Phase::Failed(e) => {
                ui.colored_label(ui.visuals().warn_fg_color, e);
            }
        }
    }

    /// Ayarlar → Sürüm.
    pub fn settings_version(&mut self, ui: &mut egui::Ui) {
        ui.heading(format!("Gezgin Fare {}", update::CURRENT));
        ui.weak(format!("Güncellemeler GitHub'dan: github.com/{}", update::REPO));
        ui.add_space(8.0);
        ui.checkbox(&mut self.settings.auto_update_check, "Açılışta güncellemeleri otomatik denetle (günde en fazla bir kez)");
        if let Some(t) = self.settings.last_update_check {
            let when = chrono::DateTime::from_timestamp(t, 0).map(|d| d.with_timezone(&chrono::Local).format("%d.%m.%Y %H:%M").to_string()).unwrap_or_default();
            ui.weak(format!("Son denetim: {when}"));
        }
        ui.add_space(6.0);
        let busy = matches!(&*self.updater.phase.lock().unwrap(), Phase::Checking | Phase::Downloading { .. } | Phase::Installing);
        if ui.add_enabled(!busy, egui::Button::new("Güncellemeleri denetle")).clicked() {
            self.start_update_check(false);
        }
        ui.add_space(6.0);
        self.update_status_ui(ui);
        ui.add_space(10.0);
        ui.weak("Yeni sürüm yalnızca siz \"Yükle\" dediğinizde indirilir; dosyanın SHA-256 özeti GitHub'daki özetle doğrulanmadan kurulum başlatılmaz.");
        ui.add_space(10.0);
        // Lisans ve üçüncü taraf bildirimleri programla birlikte dağıtılır (MIT ve PolyForm bunu ister).
        ui.collapsing("Lisans: PolyForm Noncommercial 1.0.0 (ticari olmayan kullanım)", |ui| {
            egui::ScrollArea::vertical().max_height(260.0).id_salt("license").show(ui, |ui| {
                ui.label(RichText::new(include_str!("../../LICENSE")).monospace().size(11.0));
            });
        });
        ui.collapsing("Üçüncü taraf bildirimleri", |ui| {
            egui::ScrollArea::vertical().max_height(260.0).id_salt("notices").show(ui, |ui| {
                ui.label(RichText::new(include_str!("../../THIRD_PARTY_NOTICES.md")).monospace().size(11.0));
            });
        });
    }

    /// Açılış denetimi yeni sürüm bulunca çıkan soru penceresi.
    pub fn draw_update_prompt(&mut self, ctx: &egui::Context) {
        if !self.updater.prompt {
            return;
        }
        let mut open = true;
        egui::Window::new("Güncelleme var")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(420.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| self.update_status_ui(ui));
        if !open {
            self.updater.prompt = false;
        }
    }
}
