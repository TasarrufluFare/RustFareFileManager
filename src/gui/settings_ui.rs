//! Ayarlar paneli: görünüm, saydamlık ve pencere efektleri, dosya davranışları, başlangıç.

use eframe::egui::{self, Color32, RichText};

use crate::gui::app::{App, Backdrop, Settings, StartLoc, UiStyle, ViewMode};

const ACCENTS: [(&str, [u8; 3]); 8] = [
    ("Windows mavisi", [0, 95, 184]),
    ("Gök mavisi", [0, 153, 188]),
    ("Mor", [136, 23, 152]),
    ("Lavanta", [107, 105, 214]),
    ("Yeşil", [16, 124, 16]),
    ("Turuncu", [202, 80, 16]),
    ("Kırmızı", [196, 43, 28]),
    ("Pembe", [227, 0, 140]),
];

impl App {
    pub fn draw_settings(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            self.settings_scrolled_for = None;
            return;
        }
        // Pencere her açıldığında ve sekme değiştiğinde içerik en üstten başlar (eski kaydırma konumu
        // "Arayüz" ve "Tema" bölümlerini gizliyordu).
        let to_top = self.settings_scrolled_for != Some(self.settings_tab);
        self.settings_scrolled_for = Some(self.settings_tab);
        let mut open = true;
        // Ayarlar penceresi de renk ve saydamlık ayarlarına uyar.
        let frame = egui::Frame::window(&ctx.style()).fill(self.settings.area_fill(crate::gui::colors::Area::Popup, self.theme_dark()));
        egui::Window::new("Ayarlar")
            .frame(frame)
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([560.0, 560.0])
            .min_width(460.0)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.screen_rect().center())
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (i, t) in ["Görünüm", "Renkler", "Saydamlık ve efektler", "Dosyalar ve klasörler", "Arama", "Başlangıç ve sistem", "Sürüm", "Hafifletme"].iter().enumerate() {
                        if ui.selectable_label(self.settings_tab == i as u8, *t).clicked() {
                            self.settings_tab = i as u8;
                        }
                    }
                });
                ui.separator();
                let mut area = egui::ScrollArea::vertical().max_height(ui.available_height() - 40.0).auto_shrink([false, true]);
                if to_top {
                    area = area.vertical_scroll_offset(0.0);
                }
                area.show(ui, |ui| {
                    match self.settings_tab {
                        0 => self.settings_appearance(ui),
                        1 => self.settings_colors(ui),
                        2 => self.settings_effects(ui),
                        3 => self.settings_files(ui),
                        4 => self.settings_search(ui),
                        5 => self.settings_start(ui),
                        crate::gui::tune_ui::TAB => self.settings_tune(ui, to_top),
                        _ => self.settings_version(ui),
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Varsayılanlara dön").on_hover_text("Hızlı erişim, açık sekmeler ve Temalarım korunur").clicked() {
                        let keep_pinned = self.settings.pinned.clone();
                        let keep_tabs = self.settings.tabs.clone();
                        let col_widths = self.settings.col_widths;
                        let my_themes = std::mem::take(&mut self.settings.my_themes);
                        self.settings = Settings { pinned: keep_pinned, tabs: keep_tabs, col_widths, my_themes, ..Settings::default() };
                        ui.ctx().set_theme(egui::ThemePreference::System);
                        ui.ctx().set_zoom_factor(1.0);
                        self.rebuild_all();
                        self.sync_index();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Kapat").clicked() {
                            self.settings_open = false;
                        }
                    });
                });
            });
        if !open {
            self.settings_open = false;
        }
    }

    fn rebuild_all(&mut self) {
        for i in 0..self.tabs.len() {
            self.rebuild_items(i);
        }
        self.tree_children.clear();
    }

    pub(crate) fn section(ui: &mut egui::Ui, title: &str) {
        ui.add_space(8.0);
        ui.label(RichText::new(title).strong().size(14.5));
        ui.add_space(2.0);
    }

    fn settings_appearance(&mut self, ui: &mut egui::Ui) {
        Self::section(ui, "Arayüz");
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.settings.ui_style, UiStyle::Classic, "Klasik");
            ui.radio_value(&mut self.settings.ui_style, UiStyle::Kristal, "Kristal (geometrik)");
        });
        ui.weak("Kristal: kesik köşeli kartlar, altıgen Giriş ekranı, disk halkaları. Bütün özellikler ve kısayollar aynı.");
        Self::section(ui, "Tema");
        ui.horizontal(|ui| {
            let mut t = match self.settings.dark {
                None => 0,
                Some(false) => 1,
                Some(true) => 2,
            };
            let old = t;
            ui.radio_value(&mut t, 0, "Sistem ayarını kullan");
            ui.radio_value(&mut t, 1, "Açık");
            ui.radio_value(&mut t, 2, "Koyu");
            if t != old {
                self.settings.dark = match t {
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

        Self::section(ui, "Vurgu rengi");
        ui.horizontal_wrapped(|ui| {
            let none_sel = self.settings.accent.is_none();
            if ui.selectable_label(none_sel, "Varsayılan").clicked() {
                self.settings.accent = None;
            }
            for (name, rgb) in ACCENTS {
                let c = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                let sel = self.settings.accent == Some(rgb);
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click());
                ui.painter().rect_filled(rect.shrink(2.0), 4.0, c);
                if sel {
                    ui.painter().rect_stroke(rect, 5.0, egui::Stroke::new(2.0_f32, ui.visuals().strong_text_color()), egui::StrokeKind::Inside);
                }
                if resp.on_hover_text(name).clicked() {
                    self.settings.accent = Some(rgb);
                }
            }
            let mut rgb = self.settings.accent.unwrap_or([0, 95, 184]);
            ui.label("Özel:");
            if ui.color_edit_button_srgb(&mut rgb).changed() {
                self.settings.accent = Some(rgb);
            }
        });

        Self::section(ui, "Boyut ve yerleşim");
        egui::Grid::new("appearance_grid").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            ui.label("Arayüz ölçeği");
            let mut z = ui.ctx().zoom_factor() * 100.0;
            if ui.add(egui::Slider::new(&mut z, 60.0..=200.0).suffix(" %").step_by(5.0)).changed() {
                ui.ctx().set_zoom_factor(z / 100.0);
                self.settings.zoom = z / 100.0;
            }
            ui.end_row();

            ui.label("Satır yüksekliği");
            ui.horizontal(|ui| {
                ui.add(egui::Slider::new(&mut self.settings.row_height, 18.0..=40.0).suffix(" px"));
                for (n, v) in [("Sıkı", 20.0), ("Normal", 24.0), ("Geniş", 32.0)] {
                    if ui.small_button(n).clicked() {
                        self.settings.row_height = v;
                    }
                }
            });
            ui.end_row();

            ui.label("Köşe yuvarlaklığı");
            ui.add(egui::Slider::new(&mut self.settings.corner_radius, 0..=12));
            ui.end_row();

            ui.label("Varsayılan görünüm");
            let mut dv = self.settings.default_prefs.map(|p| p.view).unwrap_or(self.settings.view);
            let before = dv;
            egui::ComboBox::from_id_salt("default_view").selected_text(dv.label()).show_ui(ui, |ui| {
                for v in ViewMode::ALL {
                    ui.selectable_value(&mut dv, v, v.label());
                }
            });
            if dv != before {
                if let Some(p) = self.settings.default_prefs.as_mut() {
                    p.view = dv;
                }
                self.pref_key = None; // ayarı olmayan klasörlerde hemen uygulanır
            }
            ui.end_row();
        });

        Self::section(ui, "Animasyon");
        ui.checkbox(&mut self.settings.open_animation, "Açılışta yumuşak belirme animasyonu");
        ui.weak("Pencere açılırken kısa bir süre (yaklaşık 0,2 sn) saydamdan görünür hâle gelir.");
        ui.horizontal_wrapped(|ui| {
            ui.label("Sekme kapanışı:");
            for fx in crate::gui::slash::CloseFx::ALL {
                ui.radio_value(&mut self.settings.tab_close_fx, fx, fx.label());
            }
        });
        if !crate::platform::win::animations_on() {
            ui.weak("Windows'ta animasyonlar kapalı olduğu için bu efektler şu an oynatılmıyor.");
        }
        ui.weak("Kapanan sekme kesilir, tırmalanır ya da yarasalara dönüşür (0,5–0,75 sn). Bazı renk temaları kendi efektini seçer.");

        Self::section(ui, "Başlık çubuğu");
        ui.checkbox(&mut self.settings.custom_titlebar, "Windows 11 tarzı başlık çubuğu (sekmeler başlıkta)");
        ui.weak("Kapatınca Windows'un standart başlık çubuğu kullanılır.");

        Self::section(ui, "Bölmeler");
        ui.checkbox(&mut self.settings.show_nav, "Gezinti bölmesini göster");
        ui.checkbox(&mut self.settings.show_preview, "Önizleme / ayrıntılar bölmesini göster");
        ui.checkbox(&mut self.settings.show_status, "Durum çubuğunu göster");
        ui.checkbox(&mut self.settings.hover_highlight, "Fareyle üzerine gelinen öğeyi vurgula");
    }

    fn settings_effects(&mut self, ui: &mut egui::Ui) {
        Self::section(ui, "Hazır ayarlar");
        ui.horizontal_wrapped(|ui| {
            let mut preset = |ui: &mut egui::Ui, name: &str, w: f32, p: f32, s: f32, b: Backdrop| {
                if ui.button(name).clicked() {
                    self.settings.window_opacity = w;
                    self.settings.panel_opacity = p;
                    self.settings.side_opacity = s;
                    self.settings.backdrop = b;
                }
            };
            preset(ui, "Opak (varsayılan)", 1.0, 1.0, 1.0, Backdrop::None);
            if crate::platform::win::supports_backdrop() {
                preset(ui, "Mica", 1.0, 0.0, 1.0, Backdrop::Mica);
                preset(ui, "Akrilik cam", 1.0, 0.35, 0.6, Backdrop::Acrylic);
            }
            preset(ui, "Şeffaf paneller", 1.0, 0.75, 0.6, Backdrop::None);
            preset(ui, "Yarı saydam pencere", 0.85, 1.0, 1.0, Backdrop::None);
        });

        Self::section(ui, "Okunabilirlik");
        ui.checkbox(&mut self.settings.readability, "Okunabilirliği koru (önerilir)");
        ui.weak(
            "Yazı rengi temaya göre (açık temada siyah, koyu temada beyaz) seçilir; arkadaki masaüstü ise \
             her renkte olabilir. Bu seçenek açıkken saydam panellerin arkasına her zaman tema renginde, \
             bulanık bir katman (Akrilik) konur, panel renginin en az %55'i (dosya alanında %75'i) korunur, \
             pencere opaklığı en az %80 olur ve yazılar tam siyah/beyaz, soluk yazılar daha belirgin çizilir. \
             Böylece arka plan ne olursa olsun yazılar okunur kalır.",
        );
        if crate::platform::win::supports_backdrop() && self.settings.readability && self.settings.backdrop == Backdrop::None && self.settings.panel_opacity < 0.999 {
            ui.colored_label(ui.visuals().selection.stroke.color, "Etkin arka plan: Akrilik (okunabilirlik için otomatik)");
        }

        Self::section(ui, "Saydamlık");
        egui::Grid::new("fx_grid").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            ui.label("Pencere opaklığı");
            let mut w = self.settings.window_opacity * 100.0;
            if ui.add(egui::Slider::new(&mut w, 30.0..=100.0).suffix(" %")).changed() {
                self.settings.window_opacity = w / 100.0;
            }
            ui.end_row();
            ui.label("");
            ui.weak("Metinler dahil tüm pencere saydamlaşır.");
            ui.end_row();

            ui.label("Panel opaklığı");
            let mut p = self.settings.panel_opacity * 100.0;
            if ui.add(egui::Slider::new(&mut p, 0.0..=100.0).suffix(" %")).changed() {
                self.settings.panel_opacity = p / 100.0;
            }
            ui.end_row();
            ui.label("");
            ui.weak("Yalnızca arka planlar saydamlaşır; metin ve simgeler net kalır.");
            ui.end_row();

            ui.label("Yan bölmeler");
            let mut s = self.settings.side_opacity * 100.0;
            if ui.add(egui::Slider::new(&mut s, 0.0..=100.0).suffix(" %")).changed() {
                self.settings.side_opacity = s / 100.0;
            }
            ui.end_row();
            ui.label("");
            ui.weak("Gezinti ve önizleme bölmelerinin panel opaklığına göre ek opaklığı.");
            ui.end_row();
        });

        Self::section(ui, "Windows 11 arka plan efekti");
        if !crate::platform::win::supports_backdrop() {
            ui.weak("Bu Windows sürümü Mica/Akrilik arka plan efektlerini desteklemiyor (Windows 11 22H2 gerekir). Saydam paneller bulanıklaştırma olmadan çalışır; okunabilirlik koruması paneli daha opak tutar.");
        } else {
        ui.horizontal_wrapped(|ui| {
            for b in [Backdrop::None, Backdrop::Mica, Backdrop::Acrylic, Backdrop::MicaAlt] {
                ui.radio_value(&mut self.settings.backdrop, b, b.label());
            }
        });
        if self.settings.backdrop != Backdrop::None && self.settings.panel_opacity > 0.95 {
            ui.horizontal(|ui| {
                ui.colored_label(Color32::from_rgb(202, 80, 16), "Efektin görünmesi için panel opaklığını düşürün.");
                if ui.small_button("%40 yap").clicked() {
                    self.settings.panel_opacity = 0.4;
                }
            });
        }
        ui.weak("Mica ve Akrilik, Windows 11 (22H2 ve sonrası) gerektirir.");
        }
    }

    fn settings_files(&mut self, ui: &mut egui::Ui) {
        let before = (self.settings.show_hidden, self.settings.show_protected, self.settings.folders_first);
        Self::section(ui, "Görüntüleme");
        ui.checkbox(&mut self.settings.show_hidden, "Gizli dosya, klasör ve sürücüleri göster");
        ui.checkbox(&mut self.settings.show_protected, "Korunan işletim sistemi dosyalarını göster");
        ui.checkbox(&mut self.settings.show_ext, "Dosya adı uzantılarını göster");
        ui.checkbox(&mut self.settings.folders_first, "Sıralarken klasörleri dosyalardan önce göster");
        ui.checkbox(&mut self.settings.thumbnails, "Simge yerine küçük resim göster");
        Self::section(ui, "Davranış");
        ui.checkbox(&mut self.settings.single_click, "Öğeleri tek tıklamayla aç");
        ui.checkbox(&mut self.settings.confirm_trash, "Geri Dönüşüm Kutusu'na taşımadan önce onay iste");
        ui.checkbox(&mut self.settings.archives_as_folders, "Arşivleri (ZIP, 7z, RAR, tar) klasör gibi aç");
        if before != (self.settings.show_hidden, self.settings.show_protected, self.settings.folders_first) {
            self.rebuild_all();
        }
        Self::section(ui, "Hızlı erişim");
        if ui.button("Hızlı erişimi varsayılana döndür").clicked() {
            self.settings.pinned = Settings::default().pinned;
            for i in 0..self.tabs.len() {
                if self.tabs[i].loc == crate::gui::app::Loc::Home {
                    self.load_tab(i, true);
                }
            }
        }
    }

    fn settings_search(&mut self, ui: &mut egui::Ui) {
        Self::section(ui, "Tüm bilgisayarda arama");
        if ui.checkbox(&mut self.settings.index_enabled, "Dosya adı dizinini etkinleştir (Everything gibi anında arama)").changed() {
            self.sync_index();
        }
        ui.weak(
            "Gezgin Fare sabit disklerdeki dosya ve klasör adlarını bir kez tarar, bilgisayarınızda yerel bir \
             dizine kaydeder ve değişiklikleri canlı izler. Aramalar bu dizinde milisaniyeler içinde yapılır. \
             Dizin yalnızca bu bilgisayarda tutulur; hiçbir yere gönderilmez. Dosya içerikleri okunmaz.",
        );
        if !self.settings.index_enabled {
            return;
        }
        let st = crate::engine::index::status();
        ui.add_space(4.0);
        egui::Grid::new("idx_status").num_columns(2).spacing([16.0, 4.0]).show(ui, |ui| {
            ui.label("Durum");
            if st.scanning {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(format!("Taranıyor… {} öğe", crate::engine::fsops::group_thousands(st.count)));
                });
            } else {
                ui.label(format!("Hazır — {} öğe", crate::engine::fsops::group_thousands(st.count)));
            }
            ui.end_row();
            ui.label("Son tarama");
            let t = match st.built {
                Some(b) => format!("{} ({:.1} sn sürdü)", crate::engine::fsops::format_time(Some(b)), st.build_ms as f64 / 1000.0),
                None => "—".into(),
            };
            ui.label(t);
            ui.end_row();
            ui.label("Canlı değişiklikler");
            ui.label(format!("{} (bir sonraki taramada dizine katılır)", crate::engine::fsops::group_thousands(st.live_changes as u64)));
            ui.end_row();
        });
        if let Some(e) = &st.error {
            ui.colored_label(Color32::from_rgb(196, 43, 28), e);
        }
        if ui.add_enabled(!st.scanning, egui::Button::new("Dizini şimdi yeniden oluştur")).clicked() {
            crate::engine::index::rebuild();
        }

        Self::section(ui, "Dizine alınan sürücüler");
        let drives: Vec<_> = self.drives.lock().unwrap().iter().filter(|d| d.kind == crate::platform::win::DriveKind::Fixed).cloned().collect();
        let mut changed = false;
        if std::env::var("RUSTFARE_INDEX_ROOTS").is_ok() {
            ui.colored_label(Color32::from_rgb(202, 80, 16), "Test kipi: dizin kökleri RUSTFARE_INDEX_ROOTS ile belirlendi.");
            for r in &st.roots {
                ui.label(r.display().to_string());
            }
        } else {
            for d in drives {
                let letter = d.root.to_string_lossy().trim_end_matches('\\').to_string();
                let mut on = !self.settings.index_skip_drives.iter().any(|s| s.eq_ignore_ascii_case(&letter));
                if ui.checkbox(&mut on, format!("{}  —  {}", d.display(), d.fs)).changed() {
                    self.settings.index_skip_drives.retain(|s| !s.eq_ignore_ascii_case(&letter));
                    if !on {
                        self.settings.index_skip_drives.push(letter);
                    }
                    changed = true;
                }
            }
            ui.weak("USB ve ağ sürücüleri dizine alınmaz; onlarda klasör içi arama kullanılır.");
        }

        Self::section(ui, "Hariç tutulan klasörler");
        let mut remove = None;
        for (k, p) in self.settings.index_excludes.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button("Kaldır").clicked() {
                    remove = Some(k);
                }
                ui.label(p.display().to_string());
            });
        }
        if let Some(k) = remove {
            self.settings.index_excludes.remove(k);
            changed = true;
        }
        if self.settings.index_excludes.is_empty() {
            ui.weak("Yok. Hariç tutulan klasörlerin içi taranmaz (ör. büyük derleme veya yedek klasörleri).");
        }
        if ui.button("Klasör ekle…").clicked() {
            if let Some(p) = crate::platform::win::pick_folder("Dizinden hariç tutulacak klasörü seçin") {
                if !self.settings.index_excludes.iter().any(|x| crate::engine::fsops::same_path(x, &p)) {
                    self.settings.index_excludes.push(p);
                    changed = true;
                }
            }
        }
        if changed {
            self.sync_index();
        }

        Self::section(ui, "Arama sözdizimi");
        egui::Grid::new("idx_syntax").num_columns(2).spacing([16.0, 3.0]).striped(true).show(ui, |ui| {
            for (a, b) in [
                ("rapor 2026", "Tüm kelimeler adda geçer"),
                ("\"yıllık rapor\"", "Boşluklu tam ifade"),
                ("*.pdf   tatil-0?.jpg", "Joker karakter (adın tamamı)"),
                ("ext:pdf;docx", "Uzantıya göre"),
                ("file:   folder:", "Yalnızca dosyalar / klasörler"),
                ("!taslak", "Hariç tut"),
                ("belgeler\\ fatura", "\\ içeren terim tam yolda aranır"),
            ] {
                ui.monospace(a);
                ui.label(b);
                ui.end_row();
            }
        });
        ui.weak("Kısayol: Ctrl+Shift+F (her yerden tüm bilgisayarda ara). Giriş ve Bu bilgisayar'daki arama kutusu her zaman tüm bilgisayarda arar.");

        Self::section(ui, "Hızlı erişim — son kullanılanlar");
        ui.checkbox(&mut self.settings.show_recent, "Hızlı erişimde son kullanılan dosyaları göster");
        if ui.button("Son kullanılanları temizle…").clicked() {
            self.dialog = Some(crate::gui::app::Dialog::ConfirmClearRecent);
        }
    }

    fn settings_start(&mut self, ui: &mut egui::Ui) {
        Self::section(ui, "Gezgin Fare açıldığında");
        ui.radio_value(&mut self.settings.start, StartLoc::LastTabs, "Son açık sekmeleri geri yükle");
        ui.radio_value(&mut self.settings.start, StartLoc::Home, "Giriş");
        ui.radio_value(&mut self.settings.start, StartLoc::ThisPc, "Bu bilgisayar");
        ui.radio_value(&mut self.settings.start, StartLoc::Custom, "Belirli bir klasör:");
        ui.add_enabled_ui(self.settings.start == StartLoc::Custom, |ui| {
            ui.horizontal(|ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut self.settings.start_path).desired_width(320.0).hint_text("C:\\Klasör"));
                if r.has_focus() {
                    self.text_focus_now = true;
                }
                if let Some(d) = self.tab().dir().map(|p| p.display().to_string()) {
                    if ui.button("Geçerli klasörü kullan").clicked() {
                        self.settings.start_path = d;
                    }
                }
            });
            if !self.settings.start_path.is_empty() && !crate::gui::app::normalize_path(std::path::Path::new(&self.settings.start_path)).is_dir() {
                ui.colored_label(Color32::from_rgb(196, 43, 28), "Bu klasör bulunamadı.");
            }
        });

        Self::section(ui, "Görev çubuğu ve masaüstü");
        ui.checkbox(&mut self.settings.taskbar, "Gezgin Fare görev çubuğunu kullan");
        ui.collapsing("Saydam görünüm", |ui| {
            let id = ui.id().with("shell_glass_draft");
            let applied = self.settings.shell_glass;
            let mut draft = ui.data_mut(|data| data.get_temp::<crate::shell::Glass>(id)).unwrap_or(applied);
            ui.checkbox(&mut draft.enabled, "Saydam görünümü aç");
            ui.add_enabled_ui(draft.enabled, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Hafif").clicked() {
                        (draft.dock, draft.panel, draft.widget) = (48, 67, 60);
                    }
                    if ui.button("Dengeli").clicked() {
                        (draft.dock, draft.panel, draft.widget) = (72, 86, 80);
                    }
                    if ui.button("Yoğun").clicked() {
                        (draft.dock, draft.panel, draft.widget) = (90, 96, 94);
                    }
                });
                ui.add(egui::Slider::new(&mut draft.dock, 10..=100).text("Dock opaklığı").suffix("%"));
                ui.add(egui::Slider::new(&mut draft.panel, 20..=100).text("Panel opaklığı").suffix("%"));
                ui.add(egui::Slider::new(&mut draft.widget, 20..=100).text("Widget opaklığı").suffix("%"));
                ui.add(egui::Slider::new(&mut draft.border, 0..=100).text("Kenarlık opaklığı").suffix("%"));
                ui.add(egui::Slider::new(&mut draft.radius, 0..=32).text("Köşe yarıçapı"));
                let mut custom = draft.tint.is_some();
                if ui.checkbox(&mut custom, "Özel zemin rengi").changed() {
                    draft.tint = custom.then_some([24, 32, 46]);
                }
                if let Some(tint) = &mut draft.tint {
                    ui.color_edit_button_srgb(tint);
                }
            });
            ui.horizontal(|ui| {
                if ui.add_enabled(draft != applied, egui::Button::new("Uygula")).clicked() {
                    self.settings.shell_glass = draft;
                }
                if ui.button("Varsayılan ayarları yükle").clicked() {
                    draft = Default::default();
                }
            });
            ui.data_mut(|data| data.insert_temp(id, draft));
        });
        if self.settings.taskbar {
            ui.weak("Gizlenen çubuğu açmak için fareyi sabitlendiği ekran kenarında kısa süre bekletin.");
            ui.weak("Kenarı değiştirmek veya yerleşimi düzenlemek için çubuktaki Başlat simgesine sağ tıklayın.");
        }
        ui.add_enabled(self.settings.taskbar, egui::Checkbox::new(&mut self.settings.own_desktop, "Explorer'sız masaüstü (deneysel): explorer.exe kapatılır"))
            .on_hover_text("Ortak medya kapakları ve oynatma denetimleri için Explorer açık kalmalıdır.");
        if self.settings.taskbar && self.settings.own_desktop {
            ui.weak(
                "Masaüstünü, simgeleri ve kısayolları da Gezgin Fare sunar. Açık klasör pencereleri kapanır. Ayarlar, Hesap Makinesi ve \
                 Fotoğraflar gibi Mağaza uygulamaları explorer.exe olmadan açılmayabilir. Bu kutuyu kapatınca, Gezgin Fare kapanınca \
                 ya da bilgisayar yeniden başlayınca Explorer geri gelir.",
            );
        }
        ui.weak(
            "Windows görev çubuğu gizlenir, silinmez: burayı ya da çubuğa sağ tıklayıp \"Windows görev çubuğuna dön\"ü seçince, \
             Gezgin Fare kapanınca da geri gelir. Gizli bildirim simgeleri çubuktaki ok düğmesiyle açılır.",
        );
        ui.horizontal(|ui| {
            use crate::shell::widgets as w;
            ui.label("Masaüstü widget'ları:");
            for (bit, name) in [(w::CLOCK, "Saat"), (w::MEDIA, "Medya denetimi"), (w::SYSTEM, "Sistem durumu")] {
                let mut on = self.settings.widgets & bit != 0;
                if ui.checkbox(&mut on, name).changed() {
                    self.settings.widgets ^= bit;
                }
            }
        });

        Self::section(ui, "Arka planda çalışma");
        let exe = std::env::current_exe().ok();
        let mut bg = exe.as_deref().is_some_and(crate::platform::tray::autostart_enabled_for);
        if ui.checkbox(&mut bg, "Oturum açılınca arka planda başlat ve pencere kapatılınca sistem tepsisinde çalışmaya devam et").changed() {
            match crate::platform::tray::set_autostart(if bg { exe.as_deref() } else { None }) {
                Ok(()) => self.toast(if bg { "Gezgin Fare arka planda çalışacak" } else { "Arka planda çalışma kapatıldı" }),
                Err(e) => self.error(e),
            }
            self.tray_check = None;
        }
        ui.weak(
            "Etkinken Gezgin Fare oturum açılınca penceresiz başlar ve saat yanındaki tepside bir simgesi olur. Pencereyi \
             kapatınca uygulama tepside çalışmaya devam eder: klasörler anında açılır, başka uygulamaların açtığı Gezgin \
             pencereleri yakalanır ve Aç/Kaydet pencerelerinde Ctrl+G her zaman çalışır. Tamamen kapatmak için tepsi \
             simgesine sağ tıklayıp \"Çıkış\"ı seçin.",
        );
        if bg && exe.as_ref().is_some_and(|e| e.to_string_lossy().to_lowercase().contains("\\target")) {
            ui.colored_label(Color32::from_rgb(202, 80, 16), "Not: Uygulama derleme klasöründen çalışıyor; kalıcı kullanım için kurulum dosyasıyla kurun.");
        }

        Self::section(ui, "Diğer uygulamalarla tümleşme");
        let is_fm = self.is_default_fm();
        ui.add_enabled_ui(is_fm, |ui| {
            ui.checkbox(&mut self.settings.capture_explorer, "Başka uygulamaların açtığı Dosya Gezgini pencerelerini Gezgin Fare'de aç");
        });
        ui.weak(if is_fm {
            "Tarayıcılardaki \"Klasörde göster\", geliştirme araçlarındaki \"Dosya Gezgini'nde göster\" gibi komutlar \
             Dosya Gezgini'ni doğrudan açar. Gezgin Fare açıkken bu pencereler kapatılır ve aynı klasör, seçili \
             dosyayla birlikte Gezgin Fare'de açılır. Denetim Masası gibi özel konumlar Dosya Gezgini'nde kalır."
        } else {
            "Bu seçenek Gezgin Fare varsayılan dosya yöneticisiyken çalışır (aşağıdaki \"Varsayılan dosya yöneticisi\" bölümü)."
        });
        ui.add_space(4.0);
        ui.checkbox(&mut self.settings.dialog_hotkey, "Aç/Kaydet pencerelerinde Ctrl+G ile Gezgin Fare'deki klasöre git");
        ui.add_enabled_ui(self.settings.dialog_hotkey || self.settings.dialog_auto, |ui| {
            ui.checkbox(&mut self.settings.dialog_auto, "Aç/Kaydet penceresi açılınca kendiliğinden Gezgin Fare'deki klasöre geç");
        });
        ui.weak(
            "Herhangi bir programın dosya açma/kaydetme penceresi, Gezgin Fare'de o an açık olan klasöre götürülür \
             (dosya adınız korunur). Bu özellikler Gezgin Fare çalışırken (penceresi açık ya da tepside) etkindir.",
        );
        ui.add_space(4.0);
        ui.checkbox(&mut self.settings.dialog_pick, "Programların dosya açma penceresi yerine Gezgin Fare'yi kullan");
        ui.weak(
            "Bir program dosya ya da klasör seçtirmek istediğinde Windows penceresi yerine Gezgin Fare \
             dosya seçicisi açılır (son dosyayı aldığınız klasörde) ve seçiminiz o programa gönderilir. İstediğiniz an \"Windows penceresini kullan\" düğmesiyle \
             eskisine dönebilirsiniz. Kaydetme pencereleri, yönetici olarak çalışan programlar ve kendi dosya \
             penceresini çizen programlar Windows'taki gibi kalır.",
        );
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button("Görev çubuğu için \"Gezgin Ara\" düğmesi oluştur").clicked() {
                match crate::platform::win::create_search_shortcut() {
                    Ok(_) => self.toast("Başlat menüsüne \"Gezgin Ara\" eklendi: sağ tıklayıp \"Görev çubuğuna sabitle\"yi seçin."),
                    Err(e) => self.error(format!("Kısayol oluşturulamadı: {e}")),
                }
            }
        });
        ui.weak(
            "Windows aramasına dokunmadan, görev çubuğuna kendi büyütecinizi koyar: tıklayınca Gezgin Fare arama penceresi \
             açılır, Windows araması olduğu gibi kalır. Windows uygulamaların kendini görev çubuğuna sabitlemesine izin \
             vermediği için sabitleme işini bir kez siz yaparsınız.",
        );
        ui.add_space(4.0);
        ui.label("Gezgin Ara penceresi:");
        ui.indent("gezgin-ara", |ui| {
            ui.horizontal(|ui| {
                ui.label("Arama penceresinin yeri:");
                ui.radio_value(&mut self.settings.search_popup_top, false, "Görev çubuğunun üstü");
                ui.radio_value(&mut self.settings.search_popup_top, true, "Ekranın üst ortası");
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.settings.search_neon, "Neon parıltı (vurgu renginde)");
                ui.add_enabled(self.settings.search_neon, egui::Slider::new(&mut self.settings.search_neon_strength, 0.1..=1.0).text("yoğunluk").show_value(false));
            });
            ui.add(egui::Slider::new(&mut self.settings.search_corner_radius, 0..=24).text("Köşe yuvarlaklığı (px)"));
            ui.label("Açılma animasyonu:");
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.settings.search_open_flow, false, "Yok");
                ui.radio_value(&mut self.settings.search_open_flow, true, "Sıvı akışı");
            });
            ui.label("Kapanış animasyonu:");
            let mut mode = if self.settings.search_liquid_flow { 2 } else if self.settings.search_close_burst { 1 } else { 0 };
            ui.horizontal(|ui| {
                ui.radio_value(&mut mode, 0, "Yok");
                ui.radio_value(&mut mode, 1, "Patlama");
                ui.radio_value(&mut mode, 2, "Sıvı akışı");
            });
            self.settings.search_close_burst = mode == 1;
            self.settings.search_liquid_flow = mode == 2;
        });

        Self::section(ui, "Görev çubuğu");
        ui.checkbox(&mut self.settings.jump_list, "Görev çubuğunda sağ tıklayınca sabitlenmiş ve sık kullanılan klasörleri göster");
        ui.weak(
            "Gezgin Fare görev çubuğuna sabitliyse simgesine sağ tıkladığınızda, Dosya Gezgini'ndeki gibi Hızlı erişime \
             sabitlediğiniz klasörler ve en sık açtığınız klasörler listelenir. Listeden bir öğeyi kaldırırsanız \
             Gezgin Fare'de de kaldırılır.",
        );
        if self.settings.jump_list {
            let now = chrono::Utc::now().timestamp();
            let freq = crate::gui::app::frequent_folders(&self.settings.folder_visits, &self.settings.pinned, 12, now);
            if freq.is_empty() {
                ui.weak("Henüz sık kullanılan klasör yok (bir klasör en az iki kez açılınca listelenir).");
            } else {
                egui::CollapsingHeader::new(format!("Sık kullanılanlar ({})", freq.len())).id_salt("jump_freq").show(ui, |ui| {
                    for p in &freq {
                        ui.label(p.display().to_string());
                    }
                });
            }
            if ui.add_enabled(!self.settings.folder_visits.is_empty(), egui::Button::new("Sık kullanılan klasörleri temizle")).clicked() {
                self.settings.folder_visits.clear();
            }
            if self.jump_blocked.load(std::sync::atomic::Ordering::Relaxed) {
                ui.colored_label(
                    Color32::from_rgb(202, 80, 16),
                    "Windows klasörlerin eklenmesine izin vermedi. Ayarlar > Kişiselleştirme > Başlat > \
                     \"Önerilen dosyaları Başlat'ta, atlama listelerinde ve Dosya Gezgini'nde göster\" seçeneğini açın.",
                );
            }
        }

        Self::section(ui, "Varsayılan dosya yöneticisi");
        let base = crate::platform::win::DEFAULT_FM_BASE;
        let registered = crate::platform::win::default_file_manager_exe(base);
        let exe = std::env::current_exe().ok();
        let mut enabled = registered.is_some();
        let r = ui.checkbox(&mut enabled, "Windows Dosya Gezgini yerine Gezgin Fare'yi aç");
        ui.weak(
            "Etkinken klasörlere ve sürücülere çift tıklamak (masaüstü, Gezgin, diğer uygulamalar), \
             Win+E ve görev çubuğundaki Dosya Gezgini simgesi Gezgin Fare'yi açar. Yalnızca sizin \
             kullanıcı hesabınızın ayarlarını değiştirir; kapatınca Windows Dosya Gezgini geri gelir.",
        );
        if r.changed() {
            if enabled {
                match &exe {
                    Some(exe) => match crate::platform::win::set_default_file_manager(base, exe) {
                        Ok(()) => self.toast("Gezgin Fare artık varsayılan dosya yöneticisi"),
                        Err(e) => self.error(e),
                    },
                    None => self.error("Uygulama yolu bulunamadı."),
                }
            } else {
                crate::platform::win::unset_default_file_manager(base);
                self.toast("Windows Dosya Gezgini yeniden varsayılan");
            }
        }
        if let (Some(reg), Some(exe)) = (&registered, &exe) {
            if !crate::engine::fsops::same_path(reg, exe) {
                ui.horizontal(|ui| {
                    ui.colored_label(Color32::from_rgb(202, 80, 16), format!("Kayıtlı yol farklı: {}", reg.display()));
                    if ui.small_button("Bu kopyayı kullan").clicked() {
                        if let Err(e) = crate::platform::win::set_default_file_manager(base, exe) {
                            self.error(e);
                        }
                    }
                });
            }
        }
        if let Some(exe) = &exe {
            if exe.to_string_lossy().to_lowercase().contains("\\target\\") {
                ui.colored_label(
                    Color32::from_rgb(202, 80, 16),
                    "Not: Uygulama derleme klasöründen çalışıyor. Etkinleştirmeden önce rustfare.exe'yi kalıcı bir \
                     klasöre (ör. %LOCALAPPDATA%\\Programs\\RustFare) kopyalayıp oradan açmanız önerilir.",
                );
            }
        }
    }

    // -----------------------------------------------------------------------
    // Renkler

    /// Etiket + renk düğmesi + "Varsayılan" düğmesi. Değişirse true.
    fn color_row(ui: &mut egui::Ui, label: &str, val: &mut Option<crate::gui::colors::Rgb>, default: Color32) -> bool {
        let mut changed = false;
        ui.label(label);
        ui.horizontal(|ui| {
            let mut c = val.unwrap_or([default.r(), default.g(), default.b()]);
            if ui.color_edit_button_srgb(&mut c).changed() {
                *val = Some(c);
                changed = true;
            }
            if val.is_some() {
                if ui.small_button("Varsayılan").clicked() {
                    *val = None;
                    changed = true;
                }
            } else {
                ui.weak("(tema varsayılanı)");
            }
        });
        ui.end_row();
        changed
    }

    fn settings_colors(&mut self, ui: &mut egui::Ui) {
        use crate::gui::colors::{contrast, default_area, rgb, Area};

        self.settings_themes(ui);
        let dark = self.theme_dark();

        Self::section(ui, "Yazı renkleri");
        let content_bg = self.settings.colors.content.map(rgb).unwrap_or_else(|| default_area(Area::Content, dark));
        let auto = self.settings.area_text(Area::Content, dark).unwrap_or(ui.visuals().text_color());
        let weak_default = auto.gamma_multiply(0.6);
        egui::Grid::new("text_colors").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            Self::color_row(ui, "Klasör adları", &mut self.settings.colors.folder_text, auto);
            Self::color_row(ui, "Dosya adları", &mut self.settings.colors.file_text, auto);
            Self::color_row(ui, "İkincil yazılar (tarih, tür, boyut)", &mut self.settings.colors.secondary_text, weak_default);
        });
        // Okunabilirlik denetimi: dosya alanı rengine karşı kontrast
        let checks = [
            ("Klasör adları", self.settings.colors.folder_text),
            ("Dosya adları", self.settings.colors.file_text),
            ("İkincil yazılar", self.settings.colors.secondary_text),
        ];
        for (name, c) in checks {
            if let Some(c) = c {
                let ratio = contrast(rgb(c), content_bg);
                let min = if name == "İkincil yazılar" { 3.0 } else { 4.5 };
                if ratio < min {
                    ui.horizontal(|ui| {
                        ui.colored_label(Color32::from_rgb(202, 80, 16), format!("{name}: dosya alanı rengiyle kontrast düşük ({ratio:.1}:1), okunması zor olabilir."));
                        if ui.small_button("Okunur yap").on_hover_text("Tonu korur, yalnızca gerektiği kadar koyultur ya da açar").clicked() {
                            let r = crate::gui::themes::readable_on(rgb(c), content_bg, min);
                            let r = Some([r.r(), r.g(), r.b()]);
                            match name {
                                "Klasör adları" => self.settings.colors.folder_text = r,
                                "Dosya adları" => self.settings.colors.file_text = r,
                                _ => self.settings.colors.secondary_text = r,
                            }
                        }
                    });
                }
            }
        }

        Self::section(ui, "Panel renkleri");
        ui.weak("Yazı rengi seçilmeyen panellerde yazılar, panel rengine göre otomatik olarak siyah ya da beyaz olur.");
        ui.add_space(4.0);
        egui::Grid::new("panel_colors").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            for a in Area::ALL {
                let def = default_area(a, dark);
                Self::color_row(ui, a.label(), self.settings.colors.area_mut(a), def);
            }
        });

        Self::section(ui, "Saydamlık tonu");
        egui::Grid::new("tint").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            Self::color_row(ui, "Ton rengi", &mut self.settings.colors.tint, ui.visuals().selection.stroke.color);
            ui.label("Ton yoğunluğu");
            let mut t = self.settings.colors.tint_strength * 100.0;
            if ui.add(egui::Slider::new(&mut t, 0.0..=100.0).suffix(" %")).changed() {
                self.settings.colors.tint_strength = t / 100.0;
            }
            ui.end_row();
        });
        ui.weak("Ton, saydam panellerin rengine karışır; yalnızca panel saydamlığı veya bir arka plan efekti açıkken görünür.");
        if !self.settings.transparent() {
            ui.horizontal(|ui| {
                ui.colored_label(ui.visuals().selection.stroke.color, "Saydamlık şu an kapalı.");
                if ui.small_button("Akrilik cam uygula").clicked() {
                    self.settings.panel_opacity = 0.35;
                    self.settings.side_opacity = 0.6;
                    self.settings.backdrop = Backdrop::Acrylic;
                }
                if ui.small_button("Saydamlık ayarları…").clicked() {
                    self.settings_tab = 2;
                }
            });
        }

        ui.add_space(8.0);
        if ui.button("Tüm renkleri sıfırla").clicked() {
            self.settings.colors = crate::gui::colors::Colors { tint_strength: 0.35, ..Default::default() };
            self.settings.accent = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::gui::app::{Settings, UiStyle};

    /// Eski ayar dosyaları (alanı olmayan) yapı düzeyindeki `#[serde(default)]` ile bu varsayılanı alır.
    #[test]
    fn default_ui_style_is_classic() {
        assert_eq!(Settings::default().ui_style, UiStyle::Classic);
    }
}
