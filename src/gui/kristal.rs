//! Kristal arayüzü (ADR 0013): saf hesaplar. Geometri, dosya türü → şekil/renk, palet, görünüm kipi eşlemesi.

use eframe::egui::{pos2, vec2, Color32, Pos2, Rect, Vec2};

use crate::engine::fsops::{self, Entry};
use crate::gui::app::ViewMode;

/// Kartta ve listede gösterilen dosya türü sınıfı (şekil ve renk bundan gelir).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Dir,
    Image,
    Doc,
    Text,
    Archive,
    App,
    Other,
}

const IMAGE: &[&str] = &[
    "jpg", "jpeg", "jfif", "png", "gif", "bmp", "webp", "heic", "heif", "avif", "tif", "tiff", "ico", "svg", "raw", "cr2", "cr3", "nef", "arw", "dng",
    "mp4", "mkv", "avi", "mov", "wmv", "webm", "m4v", "flv", "mpg", "mpeg",
];
const DOC: &[&str] = &["pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "rtf", "epub"];
const APP: &[&str] = &["exe", "msi", "lnk", "url", "bat", "cmd", "appx", "msix"];

pub fn kind_of(e: &Entry) -> Kind {
    if e.is_dir {
        return Kind::Dir;
    }
    let ext = e.ext.to_lowercase();
    if IMAGE.contains(&ext.as_str()) {
        Kind::Image
    } else if DOC.contains(&ext.as_str()) {
        Kind::Doc
    } else if fsops::is_archive(&e.name.to_lowercase()) {
        Kind::Archive
    } else if APP.contains(&ext.as_str()) {
        Kind::App
    } else if fsops::is_text_ext(&ext) {
        Kind::Text
    } else {
        Kind::Other
    }
}

pub fn kind_color(k: Kind) -> Color32 {
    match k {
        Kind::Dir => Color32::from_rgb(0xf5, 0xc5, 0x42),
        Kind::Image => Color32::from_rgb(0xff, 0x6f, 0xb1),
        Kind::Doc => Color32::from_rgb(0xff, 0xb3, 0x47),
        Kind::Text => Color32::from_rgb(0x7c, 0xe3, 0x8b),
        Kind::Archive => Color32::from_rgb(0xb1, 0x8c, 0xff),
        Kind::App => Color32::from_rgb(0x6f, 0xb8, 0xff),
        Kind::Other => Color32::from_rgb(0x9a, 0xa5, 0xb1),
    }
}

/// Sol üst ve sağ alt köşesi `k` kadar kesik dikdörtgen: 6 nokta, saat yönünde, sol üst kesikten başlar.
pub fn cut_corners(r: Rect, k: f32) -> Vec<Pos2> {
    let k = k.min(r.width() / 2.0).min(r.height() / 2.0);
    vec![
        pos2(r.min.x + k, r.min.y),
        pos2(r.max.x, r.min.y),
        pos2(r.max.x, r.max.y - k),
        pos2(r.max.x - k, r.max.y),
        pos2(r.min.x, r.max.y),
        pos2(r.min.x, r.min.y + k),
    ]
}

/// Düzgün `n` kenarlı çokgen; `rot_deg` ilk köşenin açısı (0 = sağ, -90 = üst).
pub fn regular(n: usize, c: Pos2, r: f32, rot_deg: f32) -> Vec<Pos2> {
    (0..n)
        .map(|k| {
            let a = (rot_deg + 360.0 / n as f32 * k as f32).to_radians();
            pos2(c.x + r * a.cos(), c.y + r * a.sin())
        })
        .collect()
}

/// Düz üstlü altıgen.
pub fn hex_flat(c: Pos2, r: f32) -> Vec<Pos2> {
    regular(6, c, r, 0.0)
}

/// Giriş peteğinde `i`. gözün merkezi: düz üstlü altıgenler zikzak dizilir, kenarlar arasında 6 nokta boşluk.
pub fn hive_center(i: usize, origin: Pos2, r: f32) -> Pos2 {
    pos2(origin.x + i as f32 * (1.5 * r + 6.0), origin.y + (i % 2) as f32 * (3f32.sqrt() * r + 6.0) / 2.0)
}

/// Kristal renkleri; vurgu ayardaki vurgu rengi.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg_inner: Color32,
    pub bg_outer: Color32,
    pub panel: Color32,
    pub edge: Color32,
    pub accent: Color32,
    pub text: Color32,
    pub text_weak: Color32,
}

pub fn palette(dark: bool, accent: Option<[u8; 3]>) -> Palette {
    let accent = accent.map_or(Color32::from_rgb(0x22, 0xd3, 0xa6), |[r, g, b]| Color32::from_rgb(r, g, b));
    if dark {
        Palette {
            bg_inner: Color32::from_rgb(0x11, 0x23, 0x2a),
            bg_outer: Color32::from_rgb(0x05, 0x09, 0x0b),
            panel: Color32::from_rgb(0x0b, 0x17, 0x1c),
            edge: Color32::from_rgb(0x1f, 0x4b, 0x46),
            accent,
            text: Color32::from_rgb(0xe6, 0xf6, 0xf1),
            text_weak: Color32::from_rgb(0x7f, 0xb8, 0xab),
        }
    } else {
        Palette {
            bg_inner: Color32::from_rgb(0xee, 0xf4, 0xf2),
            bg_outer: Color32::from_rgb(0xdb, 0xe7, 0xe4),
            panel: Color32::WHITE,
            edge: accent.gamma_multiply(0.35),
            accent,
            text: Color32::from_rgb(0x10, 0x20, 0x1c),
            text_weak: Color32::from_rgb(0x4a, 0x6b, 0x63),
        }
    }
}

/// WCAG göreli parlaklık karşıtlığı (1–21). Paletin okunabilirlik testinde kullanılır.
#[cfg(test)]
pub fn contrast(a: Color32, b: Color32) -> f32 {
    fn lum(c: Color32) -> f32 {
        let f = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    }
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardSize {
    Small,
    Medium,
    Large,
}

/// Kristal'in iki kipi: liste ya da kartlar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KMode {
    List,
    Cards(CardSize),
}

pub fn kmode(v: ViewMode) -> KMode {
    match v {
        ViewMode::Details | ViewMode::List => KMode::List,
        ViewMode::ExtraLarge | ViewMode::Large => KMode::Cards(CardSize::Large),
        ViewMode::Medium | ViewMode::Tiles | ViewMode::Content => KMode::Cards(CardSize::Medium),
        ViewMode::Small => KMode::Cards(CardSize::Small),
    }
}

pub fn card_size(s: CardSize) -> Vec2 {
    match s {
        CardSize::Small => vec2(92.0, 116.0),
        CardSize::Medium => vec2(110.0, 140.0),
        CardSize::Large => vec2(150.0, 180.0),
    }
}

/// Izgara düğmesi: zaten kart kipindeyse aynı kip (hatırlanan boyut korunur), değilse büyük kart.
pub fn grid_button(v: ViewMode) -> ViewMode {
    if kmode(v) == KMode::List { ViewMode::Large } else { v }
}

/// Liste düğmesi: zaten listedeyse aynı kip, değilse Ayrıntılar.
pub fn list_button(v: ViewMode) -> ViewMode {
    if kmode(v) == KMode::List { v } else { ViewMode::Details }
}

/// Ctrl+tekerlek: yalnızca farklı görünen adımlar (liste → küçük → orta → büyük kart); uçlarda kalır.
pub fn wheel_step(v: ViewMode, up: bool) -> ViewMode {
    const ORDER: [ViewMode; 4] = [ViewMode::Details, ViewMode::Small, ViewMode::Medium, ViewMode::Large];
    let cur: usize = match kmode(v) {
        KMode::List => 0,
        KMode::Cards(CardSize::Small) => 1,
        KMode::Cards(CardSize::Medium) => 2,
        KMode::Cards(CardSize::Large) => 3,
    };
    ORDER[if up { (cur + 1).min(3) } else { cur.saturating_sub(1) }]
}

/// Uzun adı karakter sayısıyla kısaltır ("…" dahil `max_chars`).
pub fn fit_name(name: &str, max_chars: usize) -> String {
    if name.chars().count() <= max_chars {
        name.to_string()
    } else {
        let mut s: String = name.chars().take(max_chars.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::fsops::Entry;
    use crate::gui::app::ViewMode;
    use eframe::egui::{pos2, vec2, Color32, Rect};

    fn entry(name: &str, dir: bool) -> Entry {
        let mut e = crate::engine::fsops::entry_from_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        e.name = name.into();
        e.ext = crate::engine::fsops::ext_of(name);
        e.is_dir = dir;
        e
    }

    #[test]
    fn kinds_by_extension() {
        assert_eq!(kind_of(&entry("a.JPG", false)), Kind::Image);
        assert_eq!(kind_of(&entry("b.pdf", false)), Kind::Doc);
        assert_eq!(kind_of(&entry("c.rs", false)), Kind::Text);
        assert_eq!(kind_of(&entry("d.7z", false)), Kind::Archive);
        assert_eq!(kind_of(&entry("e.tar.gz", false)), Kind::Archive);
        assert_eq!(kind_of(&entry("f.exe", false)), Kind::App);
        assert_eq!(kind_of(&entry("g.xyz", false)), Kind::Other);
        assert_eq!(kind_of(&entry("klasör", true)), Kind::Dir);
    }

    #[test]
    fn cut_corners_has_six_points_inside_rect() {
        let r = Rect::from_min_size(pos2(10.0, 20.0), vec2(100.0, 50.0));
        let p = cut_corners(r, 8.0);
        assert_eq!(p.len(), 6);
        assert!(p.iter().all(|q| r.expand(0.01).contains(*q)));
        assert_eq!(p[0], pos2(18.0, 20.0));
    }

    #[test]
    fn hex_flat_has_flat_top() {
        let p = hex_flat(pos2(0.0, 0.0), 10.0);
        assert_eq!(p.len(), 6);
        let mut ys: Vec<f32> = p.iter().map(|q| q.y).collect();
        ys.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert!((ys[0] - ys[1]).abs() < 0.01, "en üst iki köşe aynı yükseklikte: {ys:?}");
    }

    #[test]
    fn palettes_are_readable() {
        for dark in [true, false] {
            let p = palette(dark, None);
            assert!(contrast(p.text, p.panel) >= 4.5, "dark={dark}");
            assert!(contrast(p.text_weak, p.panel) >= 3.0, "dark={dark}");
        }
        assert_eq!(palette(true, Some([1, 2, 3])).accent, Color32::from_rgb(1, 2, 3));
    }

    #[test]
    fn view_mapping_round_trips() {
        assert_eq!(kmode(ViewMode::Tiles), KMode::Cards(CardSize::Medium));
        assert_eq!(kmode(ViewMode::List), KMode::List);
        assert_eq!(grid_button(ViewMode::Tiles), ViewMode::Tiles);
        assert_eq!(grid_button(ViewMode::Details), ViewMode::Large);
        assert_eq!(list_button(ViewMode::List), ViewMode::List);
        assert_eq!(list_button(ViewMode::Large), ViewMode::Details);
        assert_eq!(wheel_step(ViewMode::Details, true), ViewMode::Small);
        assert_eq!(wheel_step(ViewMode::Large, true), ViewMode::Large);
        assert_eq!(wheel_step(ViewMode::Tiles, false), ViewMode::Small);
        assert_eq!(wheel_step(ViewMode::Small, false), ViewMode::Details);
    }

    #[test]
    fn hive_cells_do_not_overlap() {
        let r = 50.0;
        let c: Vec<_> = (0..12).map(|i| hive_center(i, pos2(0.0, 0.0), r)).collect();
        for i in 0..12 {
            for j in i + 1..12 {
                assert!(c[i].distance(c[j]) >= 3f32.sqrt() * r - 0.01, "{i}-{j}: {}", c[i].distance(c[j]));
            }
        }
    }

    #[test]
    fn fit_name_is_char_safe() {
        assert_eq!(fit_name("ğğğğğğ", 4), "ğğğ…");
        assert_eq!(fit_name("kısa", 10), "kısa");
    }
}
