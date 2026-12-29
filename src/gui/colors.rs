//! Kullanıcı renk ayarları: yazı renkleri, panel renkleri, saydamlık tonu ve
//! hazır renk temaları. Renk seçilmeyen yerlerde temanın varsayılanı kullanılır.
//! Bir panelin rengi değiştirilip yazı rengi seçilmezse, yazı rengi panelin
//! parlaklığına göre otomatik olarak siyah veya beyaz seçilir (okunabilirlik).

use eframe::egui::{self, Color32};
use serde::{Deserialize, Serialize};

use crate::gui::app::{App, Settings};

pub type Rgb = [u8; 3];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Area {
    /// Başlık çubuğu ve sekme şeridi
    Title,
    /// Adres ve komut çubuğu (etkin sekme de bu renkte)
    Toolbar,
    /// Gezinti bölmesi
    Nav,
    /// Dosya alanı
    Content,
    /// Önizleme / ayrıntılar bölmesi
    Preview,
    /// Durum çubuğu
    Status,
    /// Menüler, Ayarlar penceresi, iletişim kutuları ve ipuçları
    Popup,
}

impl Area {
    pub const ALL: [Area; 7] = [Area::Title, Area::Toolbar, Area::Nav, Area::Content, Area::Preview, Area::Status, Area::Popup];
    pub fn label(self) -> &'static str {
        match self {
            Area::Title => "Başlık çubuğu ve sekmeler",
            Area::Toolbar => "Adres ve komut çubuğu",
            Area::Nav => "Gezinti bölmesi",
            Area::Content => "Dosya alanı",
            Area::Preview => "Önizleme bölmesi",
            Area::Status => "Durum çubuğu",
            Area::Popup => "Menüler, ayarlar ve iletişim kutuları",
        }
    }
    fn side(self) -> bool {
        matches!(self, Area::Nav | Area::Preview)
    }
}

/// Renk ayarları (Settings içinde saklanır). `None` = temanın varsayılanı.
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Colors {
    pub folder_text: Option<Rgb>,
    pub file_text: Option<Rgb>,
    pub secondary_text: Option<Rgb>,
    pub title: Option<Rgb>,
    pub toolbar: Option<Rgb>,
    pub nav: Option<Rgb>,
    pub content: Option<Rgb>,
    pub preview: Option<Rgb>,
    pub status: Option<Rgb>,
    /// Menüler / Ayarlar / iletişim kutuları (boşsa dosya alanı rengi kullanılır)
    pub popup: Option<Rgb>,
    /// Saydam panellere karışacak renk tonu ve yoğunluğu (0–1).
    pub tint: Option<Rgb>,
    pub tint_strength: f32,
}

impl Colors {
    pub fn area(&self, a: Area) -> Option<Rgb> {
        match a {
            Area::Title => self.title,
            Area::Toolbar => self.toolbar,
            Area::Nav => self.nav,
            Area::Content => self.content,
            Area::Preview => self.preview,
            Area::Status => self.status,
            Area::Popup => self.popup.or(self.content),
        }
    }
    /// Herhangi bir panel rengi veya ton seçilmiş mi? (Seçilmemişse egui'nin
    /// varsayılan denetim renkleri olduğu gibi kalır.)
    pub fn customized(&self) -> bool {
        [self.title, self.toolbar, self.nav, self.content, self.preview, self.status, self.popup, self.tint].iter().any(|c| c.is_some())
    }
    pub fn area_mut(&mut self, a: Area) -> &mut Option<Rgb> {
        match a {
            Area::Title => &mut self.title,
            Area::Toolbar => &mut self.toolbar,
            Area::Nav => &mut self.nav,
            Area::Content => &mut self.content,
            Area::Preview => &mut self.preview,
            Area::Status => &mut self.status,
            Area::Popup => &mut self.popup,
        }
    }
}

pub fn rgb(c: Rgb) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Temanın varsayılan panel rengi (opak).
pub fn default_area(a: Area, dark: bool) -> Color32 {
    match (a, dark) {
        (Area::Toolbar | Area::Content, false) => Color32::WHITE,
        (Area::Toolbar | Area::Content, true) => Color32::from_rgb(25, 25, 25),
        (Area::Popup, false) => Color32::WHITE,
        (Area::Popup, true) => Color32::from_rgb(44, 44, 44),
        (_, false) => Color32::from_rgb(243, 243, 243),
        (_, true) => Color32::from_rgb(32, 32, 32),
    }
}

pub fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Göreli parlaklık (WCAG).
pub fn luminance(c: Color32) -> f32 {
    let f = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
}

/// İki renk arasındaki kontrast oranı (1–21). 4.5 üstü rahat okunur.
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Arka plana göre okunaklı yazı rengi (siyah ya da beyaz).
pub fn auto_text(bg: Color32) -> Color32 {
    if contrast(bg, Color32::from_gray(10)) >= contrast(bg, Color32::from_gray(245)) {
        Color32::from_gray(10)
    } else {
        Color32::from_gray(245)
    }
}

/// Bir arka plan rengine göre tüm egui denetim renklerini (düğme, açılır menü,
/// kaydırıcı, onay kutusu, giriş kutusu, seçim, ayraç) türetir. Böylece
/// "Sırala", "Görünüm", "Ayrıntılar" gibi düğmeler ve Ayarlar penceresi de
/// seçilen renklere uyar.
pub fn style_widgets(v: &mut egui::Visuals, bg: Color32, text: Color32, accent: Color32) {
    let mix = |t: f32| lerp(bg, text, t);
    let dark = luminance(bg) < 0.2;
    v.dark_mode = dark;
    v.override_text_color = Some(text);
    let set = |w: &mut egui::style::WidgetVisuals, fill: Color32, weak: Color32, stroke: Color32| {
        w.bg_fill = fill;
        w.weak_bg_fill = weak;
        w.bg_stroke.color = stroke;
        w.fg_stroke.color = text;
    };
    set(&mut v.widgets.noninteractive, bg, bg, mix(0.14));
    set(&mut v.widgets.inactive, mix(0.10), mix(0.07), mix(0.20));
    set(&mut v.widgets.hovered, mix(0.17), mix(0.13), mix(0.32));
    set(&mut v.widgets.active, mix(0.25), mix(0.21), mix(0.40));
    v.widgets.open = v.widgets.hovered;
    v.widgets.noninteractive.fg_stroke.color = lerp(text, bg, 0.15);
    // Seçim: vurgu rengi panel rengine karıştırılır; düşük kontrastta yazı rengine dönülür.
    v.selection.bg_fill = lerp(bg, accent, 0.40);
    // Seçili düğme yazısı seçim zemininde okunur olmalı: vurgu yetersizse siyah/beyaz.
    v.selection.stroke.color = if contrast(accent, v.selection.bg_fill) >= 3.0 { accent } else { auto_text(v.selection.bg_fill) };
    v.hyperlink_color = v.selection.stroke.color;
    // Giriş kutuları (adres, arama, metin alanları) panelden biraz ayrışsın.
    v.extreme_bg_color = lerp(bg, if dark { Color32::BLACK } else { Color32::WHITE }, 0.55);
    v.text_edit_bg_color = Some(v.extreme_bg_color);
    v.faint_bg_color = mix(0.04);
    v.code_bg_color = mix(0.08);
    v.window_fill = bg;
    v.panel_fill = bg;
    v.window_stroke.color = mix(0.22);
    v.weak_text_alpha = 0.7;
    v.weak_text_color = None;
}

/// Hazır renk temaları.
pub struct Preset {
    pub name: &'static str,
    pub accent: Option<Rgb>,
    pub colors: Colors,
    /// Tema seçilince sekme kapanış efekti de buna geçer (`None`: değiştirme).
    pub fx: Option<crate::gui::slash::CloseFx>,
}

pub fn presets() -> Vec<Preset> {
    let c = |folder: Rgb, file: Rgb, sec: Rgb, title: Rgb, toolbar: Rgb, nav: Rgb, content: Rgb, tint: Rgb| Colors {
        folder_text: Some(folder),
        file_text: Some(file),
        secondary_text: Some(sec),
        title: Some(title),
        toolbar: Some(toolbar),
        nav: Some(nav),
        content: Some(content),
        preview: Some(nav),
        status: Some(title),
        popup: Some(toolbar),
        tint: Some(tint),
        tint_strength: 0.35,
    };
    vec![
        Preset { name: "Varsayılan", accent: None, colors: Colors { tint_strength: 0.35, ..Default::default() }, fx: None },
        Preset {
            name: "Gece mavisi",
            accent: Some([100, 160, 255]),
            colors: c([255, 212, 110], [228, 234, 246], [146, 158, 186], [20, 25, 42], [30, 37, 60], [24, 30, 50], [28, 34, 56], [30, 50, 110]),
            fx: None,
        },
        Preset {
            name: "Orman",
            accent: Some([86, 180, 110]),
            colors: c([236, 200, 110], [226, 238, 226], [150, 176, 154], [22, 36, 28], [30, 48, 37], [25, 41, 32], [28, 45, 35], [30, 90, 50]),
            fx: None,
        },
        Preset {
            name: "Gün batımı",
            accent: Some([214, 96, 60]),
            colors: c([180, 70, 30], [60, 40, 32], [140, 110, 96], [250, 228, 212], [255, 243, 234], [252, 236, 222], [255, 248, 242], [240, 140, 90]),
            fx: None,
        },
        Preset {
            name: "Lavanta",
            accent: Some([120, 100, 220]),
            colors: c([96, 72, 190], [44, 40, 64], [120, 114, 146], [236, 232, 250], [248, 246, 255], [241, 238, 252], [252, 251, 255], [160, 140, 240]),
            fx: None,
        },
        Preset {
            name: "Sepya",
            accent: Some([150, 110, 60]),
            colors: c([140, 90, 30], [60, 48, 36], [130, 116, 98], [236, 226, 208], [248, 242, 230], [242, 234, 218], [251, 247, 238], [200, 170, 120]),
            fx: None,
        },
        Preset {
            // Neon sarı vurgu, turkuaz ikincil yazı, mürekkep siyahı zemin; saydamlıkta çok koyu kızıl-mor ton
            // (parlak kırmızı ton panelleri şarap rengine boyuyordu).
            name: "Siberpunk",
            accent: Some([252, 238, 10]),
            colors: c([252, 238, 10], [232, 250, 255], [2, 215, 242], [10, 8, 16], [22, 16, 30], [16, 11, 24], [13, 10, 20], [46, 6, 30]),
            fx: Some(crate::gui::slash::CloseFx::Slash),
        },
        Preset {
            // Kurt ocağı ve gümüş kılıç havası: kömür grisi çelik zemin, altın-parşömen yazı, kan kırmızısı vurgu.
            name: "Canavar Avcısı",
            accent: Some([178, 34, 34]),
            colors: c([224, 188, 112], [232, 226, 212], [168, 158, 138], [14, 14, 16], [30, 28, 28], [24, 23, 24], [20, 19, 20], [70, 14, 10]),
            fx: Some(crate::gui::slash::CloseFx::Claw),
        },
        Preset {
            // Gece yarısı şatosu: mor-siyah zemin, kan kızılı klasörler, soluk pembe-gri yazılar.
            name: "Kızıl Vampir",
            accent: Some([200, 24, 56]),
            colors: c([238, 84, 104], [242, 230, 236], [190, 156, 174], [10, 4, 10], [28, 12, 24], [22, 10, 20], [16, 7, 15], [52, 0, 22]),
            fx: Some(crate::gui::slash::CloseFx::Bats),
        },
        Preset {
            // Siyah ekranda yeşil fosfor.
            name: "Terminal",
            accent: Some([60, 220, 120]),
            colors: c([90, 240, 140], [196, 236, 206], [112, 164, 126], [4, 8, 5], [14, 24, 17], [9, 16, 11], [7, 12, 8], [8, 48, 22]),
            fx: None,
        },
        Preset {
            // Koyu grafit üzerinde kehribar.
            name: "Kehribar",
            accent: Some([240, 170, 60]),
            colors: c([248, 190, 90], [232, 228, 220], [160, 152, 138], [14, 14, 16], [32, 31, 33], [23, 23, 25], [19, 19, 21], [64, 42, 10]),
            fx: None,
        },
        Preset {
            // Koyu lal zemin, parlak yakut vurgu.
            name: "Yakut",
            accent: Some([236, 60, 92]),
            colors: c([255, 142, 160], [252, 236, 240], [198, 146, 158], [36, 8, 17], [62, 18, 32], [50, 13, 25], [43, 11, 21], [96, 14, 38]),
            fx: None,
        },
        Preset {
            // Derin deniz yeşili, parlak turkuaz.
            name: "Lagün",
            accent: Some([40, 208, 190]),
            colors: c([92, 226, 208], [224, 246, 244], [134, 178, 180], [5, 28, 33], [14, 52, 59], [9, 40, 46], [8, 35, 41], [6, 84, 92]),
            fx: None,
        },
        Preset {
            // Windows 7 camını andıran mavi.
            name: "Aero",
            accent: Some([120, 200, 250]),
            colors: c([255, 224, 130], [242, 248, 255], [180, 202, 226], [30, 52, 80], [54, 84, 120], [42, 68, 100], [36, 60, 90], [60, 120, 180]),
            fx: None,
        },
        Preset {
            // Uçuk pembe kâğıt, ahududu vurgu.
            name: "Sakura",
            accent: Some([204, 44, 112]),
            colors: c([184, 34, 98], [64, 28, 46], [134, 86, 106], [248, 214, 228], [255, 242, 247], [252, 230, 239], [255, 248, 251], [244, 150, 190]),
            fx: None,
        },
        Preset {
            // Sıcak fildişi ve altın.
            name: "Fildişi",
            accent: Some([160, 118, 36]),
            colors: c([138, 98, 22], [36, 32, 26], [116, 108, 92], [232, 223, 202], [250, 247, 239], [242, 236, 222], [254, 252, 246], [220, 190, 120]),
            fx: None,
        },
        Preset {
            // Düğme grisi, lacivert başlık, beyaz dosya alanı.
            name: "Retro 98",
            accent: Some([0, 0, 128]),
            colors: c([0, 0, 128], [0, 0, 0], [84, 84, 84], [0, 0, 128], [196, 196, 196], [208, 208, 206], [255, 255, 255], [128, 128, 160]),
            fx: None,
        },
        Preset {
            name: "Yüksek kontrast",
            accent: Some([255, 230, 0]),
            colors: c([255, 230, 0], [255, 255, 255], [200, 200, 200], [0, 0, 0], [0, 0, 0], [0, 0, 0], [0, 0, 0], [0, 0, 0]),
            fx: None,
        },
    ]
}

impl Settings {
    /// Bir alanın dolgu rengi: özel renk veya tema varsayılanı, saydamlık açıkken
    /// ton rengiyle karıştırılmış ve panel opaklığı uygulanmış (önceden çarpılmış alfa).
    /// Alanın opak taban rengi: özel renk ya da tema varsayılanı; saydamlık açıkken tonla karışık.
    pub fn area_base(&self, a: Area, dark: bool) -> Color32 {
        let mut base = self.colors.area(a).map(rgb).unwrap_or_else(|| match self.ui_style {
            // Kristal: kullanıcının bölge rengi yoksa Kristal paleti (spec "Renk paleti").
            crate::gui::app::UiStyle::Kristal => {
                let p = crate::gui::kristal::palette(dark, self.accent);
                match a {
                    Area::Title | Area::Toolbar | Area::Status => p.bg_outer,
                    Area::Nav => lerp(p.bg_outer, p.panel, 0.5),
                    Area::Content => p.bg_inner,
                    Area::Preview | Area::Popup => p.panel,
                }
            }
            crate::gui::app::UiStyle::Classic => default_area(a, dark),
        });
        if self.transparent() {
            if let Some(t) = self.colors.tint {
                base = lerp(base, rgb(t), self.colors.tint_strength);
            }
        }
        base
    }

    pub fn area_fill(&self, a: Area, dark: bool) -> Color32 {
        let base = self.area_base(a, dark);
        let mut alpha = self.panel_opacity.clamp(0.0, 1.0);
        if a.side() {
            alpha *= self.side_opacity.clamp(0.0, 1.0);
        }
        // Okunabilirlik koruması: seçilen yazı renklerinin arkadaki her içerikte okunur
        // kalması için panel renginin en az bu kadarı korunur (dosya alanında daha fazla).
        if self.readability && self.transparent() {
            // Windows 10'da bulanık arka plan yok: arkadaki içerik net görünür, bu yüzden taban yüksek.
            let blur = crate::platform::win::supports_backdrop();
            alpha = alpha.max(match (a == Area::Content, blur) {
                (true, true) => 0.75,
                (false, true) => 0.55,
                (true, false) => 0.92,
                (false, false) => 0.88,
            });
        }
        Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), (alpha * 255.0).round() as u8)
    }

    /// Alanın yazı rengi geçersiz kılması: panel rengi özelse ve yazı rengi
    /// seçilmemişse otomatik kontrast rengi.
    pub fn area_text(&self, a: Area, dark: bool) -> Option<Color32> {
        if !self.colors.customized() {
            return None;
        }
        Some(auto_text(self.area_base(a, dark)))
    }

    /// Dosya alanındaki ad rengi (klasör / dosya).
    pub fn name_color(&self, is_dir: bool, fallback: Color32) -> Color32 {
        let c = if is_dir { self.colors.folder_text } else { self.colors.file_text };
        c.map(rgb).unwrap_or(fallback)
    }

    pub fn secondary_color(&self, fallback: Color32) -> Color32 {
        self.colors.secondary_text.map(rgb).unwrap_or(fallback)
    }
}

impl App {
    /// Alan özel renkliyse seçim ve üzerine gelme dolguları o renge göre hesaplanır
    /// (ör. koyu bir dosya alanında açık mavi seçim yerine koyu vurgu tonu).
    pub fn area_selection(&self, a: Area, vis: &egui::Visuals) -> (Color32, Color32) {
        if !self.settings.colors.customized() {
            return (vis.selection.bg_fill, vis.widgets.hovered.weak_bg_fill);
        }
        let bg = self.settings.area_base(a, self.theme_dark());
        let accent = self.accent_color();
        (lerp(bg, accent, 0.38), lerp(bg, auto_text(bg), 0.08))
    }

    /// Temanın koyu olup olmadığı (özel renklerden bağımsız).
    pub fn theme_dark(&self) -> bool {
        self.ctx.theme() == egui::Theme::Dark
    }

    pub fn accent_color(&self) -> Color32 {
        match self.settings.accent {
            Some(c) => rgb(c),
            None if self.theme_dark() => Color32::from_rgb(96, 205, 255),
            None => Color32::from_rgb(0, 95, 184),
        }
    }

    /// Bir panel içindeki ui'ye alanın yazı rengini uygular.
    pub fn apply_area_text(&self, ui: &mut egui::Ui, a: Area) {
        if !self.settings.colors.customized() {
            return;
        }
        let bg = self.settings.area_base(a, self.theme_dark());
        style_widgets(ui.visuals_mut(), bg, auto_text(bg), self.accent_color());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Canavar Avcısı ve Kızıl Vampir temaları okunur ve kendi kapanış efektlerini taşır.
    #[test]
    fn hunter_and_vampire_presets() {
        use crate::gui::slash::CloseFx;
        for (name, fx) in [("Canavar Avcısı", CloseFx::Claw), ("Kızıl Vampir", CloseFx::Bats), ("Siberpunk", CloseFx::Slash)] {
            let p = presets().into_iter().find(|p| p.name == name).unwrap_or_else(|| panic!("{name} yok"));
            assert_eq!(p.fx, Some(fx), "{name}");
            let c = &p.colors;
            let tint = rgb(c.tint.unwrap());
            for bg in [c.content, c.nav, c.title].map(|x| rgb(x.unwrap())) {
                for b in [bg, lerp(bg, tint, c.tint_strength)] {
                    assert!(contrast(rgb(c.folder_text.unwrap()), b) >= 4.5, "{name} klasör");
                    assert!(contrast(rgb(c.file_text.unwrap()), b) >= 4.5, "{name} dosya");
                    assert!(contrast(rgb(c.secondary_text.unwrap()), b) >= 3.0, "{name} ikincil");
                }
            }
        }
    }

    /// Bütün hazır temalarda dosya listesi okunur, saydamlık tonu karışınca da; adlar tekrar etmez.
    #[test]
    fn every_preset_is_readable() {
        let all = presets();
        for (i, p) in all.iter().enumerate() {
            assert!(all[..i].iter().all(|q| q.name != p.name), "{}", p.name);
            let c = &p.colors;
            let (Some(content), Some(tint)) = (c.content.map(rgb), c.tint.map(rgb)) else { continue };
            for (bg, name_min, second_min) in [(content, 4.5, 3.0), (lerp(content, tint, c.tint_strength), 3.0, 2.0)] {
                for (what, v, min) in [("klasör", c.folder_text, name_min), ("dosya", c.file_text, name_min), ("ikincil", c.secondary_text, second_min)] {
                    let k = contrast(rgb(v.unwrap()), bg);
                    assert!(k >= min, "{}: {what} {k:.2} < {min}", p.name);
                }
            }
        }
    }

    /// Siberpunk teması var ve yazıları zeminlerinde okunur (WCAG 4.5:1, ikincil yazı 3:1).
    #[test]
    fn siberpunk_preset_is_readable() {
        let p = presets().into_iter().find(|p| p.name == "Siberpunk").expect("Siberpunk teması");
        let c = &p.colors;
        let tint = rgb(c.tint.unwrap());
        let plain = [c.content, c.nav, c.title].map(|x| rgb(x.unwrap()));
        for bg in plain.into_iter().chain(plain.map(|b| lerp(b, tint, c.tint_strength))) {
            assert!(luminance(bg) < 0.02, "zemin mürekkep siyahına yakın kalmalı (saydamlık tonuyla da)");
            assert!(contrast(rgb(c.folder_text.unwrap()), bg) >= 4.5);
            assert!(contrast(rgb(c.file_text.unwrap()), bg) >= 4.5);
            assert!(contrast(rgb(c.secondary_text.unwrap()), bg) >= 3.0);
        }
        assert!(p.accent.is_some());
    }
}
