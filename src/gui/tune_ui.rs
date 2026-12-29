//! Ayarlar → Hafifletme: Windows'u ağırlaştıranları gösterir ve geri alınabilir biçimde kapatır (`platform::tune`).

use std::sync::{Arc, Mutex};

use eframe::egui::{self, Color32, RichText};

use crate::gui::app::App;
use crate::platform::tune::{self, Anim, StartupItem, Usage};

/// Ayarlar'daki sekme sırası.
pub const TAB: u8 = 7;

#[derive(Clone, Default)]
struct Snap {
    startup: Vec<StartupItem>,
    usage: Vec<Usage>,
    memory: (u64, u64),
    anim: (bool, bool),
    search: Option<bool>,
}

#[derive(Default)]
struct Shared {
    snap: Option<Snap>,
    busy: bool,
    error: Option<String>,
}

#[derive(Default)]
pub struct Tune {
    shared: Arc<Mutex<Shared>>,
}

impl App {
    /// `change`'i (varsa) uygular, sonra durumu yeniden okur; ikisi de arka planda.
    fn tune_run(&self, change: Option<Box<dyn FnOnce() -> Result<(), String> + Send>>) {
        let (shared, ctx) = (self.tune.shared.clone(), self.ctx.clone());
        shared.lock().unwrap().busy = true;
        std::thread::spawn(move || {
            crate::platform::win::com_init_sta();
            let error = change.and_then(|c| c().err());
            let usage = tune::usage(); // 1 sn sürer; hizmet ayarının kayda yazılmasına da yeter
            let snap = Snap {
                usage,
                startup: tune::startup_items(),
                memory: tune::memory(),
                anim: (tune::anim(Anim::Windows), tune::anim(Anim::Controls)),
                search: tune::search_service(),
            };
            *shared.lock().unwrap() = Shared { snap: Some(snap), busy: false, error };
            ctx.request_repaint();
        });
    }

    pub fn settings_tune(&mut self, ui: &mut egui::Ui, opened: bool) {
        let (snap, busy, error) = {
            let s = self.tune.shared.lock().unwrap();
            (s.snap.clone(), s.busy, s.error.clone())
        };
        if opened && !busy {
            self.tune_run(None);
        }
        let Some(snap) = snap else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Ölçülüyor…");
            });
            return;
        };
        let mut change: Option<Box<dyn FnOnce() -> Result<(), String> + Send>> = None;
        if let Some(e) = error {
            ui.colored_label(Color32::from_rgb(196, 43, 28), e);
        }

        Self::section(ui, "Şu an belleği kullananlar");
        let gb = |b: u64| b as f64 / (1u64 << 30) as f64;
        ui.horizontal(|ui| {
            ui.label(format!("{:.1} GB bellekten {:.1} GB boş", gb(snap.memory.0), gb(snap.memory.1)));
            if ui.add_enabled(!busy, egui::Button::new("Yenile")).clicked() {
                self.tune_run(None);
            }
            if ui.button("Görev Yöneticisi").clicked() {
                if let Err(e) = crate::platform::win::launch("taskmgr.exe", "", None) {
                    self.error(e);
                }
            }
        });
        egui::Grid::new("tune_usage").num_columns(3).striped(true).spacing([24.0, 3.0]).show(ui, |ui| {
            for h in ["Program", "Bellek", "CPU"] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for u in snap.usage.iter().take(12) {
                ui.label(if u.count > 1 { format!("{} ({})", u.name, u.count) } else { u.name.clone() });
                ui.label(format!("{} MB", u.mem >> 20));
                ui.label(format!("%{:.1}", u.cpu));
                ui.end_row();
            }
        });
        ui.weak("Aynı adlı süreçler toplanır. Windows'un koruduğu süreçler (ör. antivirüs) listede olmayabilir.");

        Self::section(ui, "Açılışta başlayan programlar");
        let on = snap.startup.iter().filter(|i| i.enabled).count();
        ui.weak(format!("{on} açık, {} kapalı. Kapatılan program silinmez, yalnızca kendiliğinden başlamaz.", snap.startup.len() - on));
        for item in &snap.startup {
            let mut v = item.enabled;
            let label = if item.machine { format!("{}  (yönetici)", item.name) } else { item.name.clone() };
            let r = ui.add_enabled(!busy && !item.machine, egui::Checkbox::new(&mut v, label));
            let r = r.on_hover_text(&item.command).on_disabled_hover_text(format!("{}\nBütün kullanıcılar için kayıtlı; Görev Yöneticisi'nden değiştirilir.", item.command));
            if r.changed() {
                let item = item.clone();
                change = Some(Box::new(move || tune::set_startup(&item, v)));
            }
        }
        if ui.link("Mağaza uygulamalarının başlangıç ayarları").clicked() {
            if let Err(e) = crate::platform::win::open(std::path::Path::new("ms-settings:startupapps")) {
                self.error(e);
            }
        }

        Self::section(ui, "Akıcılık");
        for (a, now, text) in [
            (Anim::Windows, snap.anim.0, "Pencere küçültme/büyütme animasyonu"),
            (Anim::Controls, snap.anim.1, "Pencere içi animasyonlar (menü, liste, düğme)"),
        ] {
            let mut v = now;
            if ui.add_enabled(!busy, egui::Checkbox::new(&mut v, text)).changed() {
                change = Some(Box::new(move || tune::set_anim(a, v)));
            }
        }
        ui.weak("Kapatınca pencereler beklemeden açılır. Hemen geçerli olur.");

        if let Some(now) = snap.search {
            Self::section(ui, "Windows Search dizini");
            let mut v = now;
            if ui.add_enabled(!busy, egui::Checkbox::new(&mut v, "Windows Search hizmeti açılışta başlasın")).changed() {
                change = Some(Box::new(move || tune::set_search_service(v)));
            }
            ui.weak(
                "Kapatınca arka planda disk taraması yapmaz. Başlat menüsünde ve Dosya Gezgini'nde dosya arama yavaşlar, \
                 Outlook araması eksik kalabilir; Gezgin Ara etkilenmez. Yönetici onayı ister, yeniden başlatınca geçerli olur.",
            );
        }
        if change.is_some() {
            self.tune_run(change);
        }
    }
}
