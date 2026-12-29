//! Direct2D/DirectWrite ile küçük bir çizim yüzeyi: çubuk, önizleme ve widget pencereleri bunu paylaşır.
//! Ölçüler 96 DPI'a göredir; ölçekleme render hedefinin DPI'ıyla yapılır.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;

use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

pub type Color = D2D1_COLOR_F;

pub fn rgb(c: [u8; 3], a: f32) -> Color {
    Color { r: c[0] as f32 / 255.0, g: c[1] as f32 / 255.0, b: c[2] as f32 / 255.0, a }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn has(&self, p: (f32, f32)) -> bool {
        p.0 >= self.x && p.0 < self.x + self.w && p.1 >= self.y && p.1 < self.y + self.h
    }
    /// Aynı merkezde `w`×`h`.
    pub fn center(&self, w: f32, h: f32) -> Rect {
        Rect::new(self.x + (self.w - w) / 2.0, self.y + (self.h - h) / 2.0, w, h)
    }
    fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h }
    }
}

/// `v`'yi hedefe yumuşakça yaklaştırır; hareket sürüyorsa true.
pub fn ease(v: &mut f32, target: f32, dt: f32) -> bool {
    let d = target - *v;
    if dt.is_infinite() || d.abs() < 0.004 {
        *v = target;
        return false;
    }
    *v += d * (1.0 - (-dt * 16.0).exp());
    true
}

/// Hedefine hafifçe esneyerek oturan değer: biraz geçer, geri gelir, durur.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spring {
    pub v: f32,
    vel: f32,
}

impl Spring {
    /// Hedefi değiştirmeden dürter.
    pub fn kick(&mut self, vel: f32) {
        self.vel += vel;
    }

    /// Hareket sürüyorsa true. Animasyonlar kapalıysa (`dt` sonsuz) hedefe atlar.
    pub fn step(&mut self, target: f32, dt: f32) -> bool {
        if dt.is_infinite() || ((target - self.v).abs() < 0.004 && self.vel.abs() < 0.05) {
            *self = Self { v: target, vel: 0.0 };
            return false;
        }
        // Küçük adımlar: geç gelen karede de kararlı kalır.
        let n = (dt / 0.004).ceil().clamp(1.0, 25.0);
        let h = dt.min(0.1) / n;
        for _ in 0..n as u32 {
            self.vel += ((target - self.v) * 420.0 - self.vel * 27.0) * h;
            self.v += self.vel * h;
        }
        true
    }
}

/// Bir nokta çevresinde ölçekleme ve kaydırma.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    scale: (f32, f32),
    shift: (f32, f32),
}

impl View {
    pub fn around(at: (f32, f32), scale: (f32, f32), by: (f32, f32)) -> Self {
        Self { scale, shift: (at.0 * (1.0 - scale.0) + by.0, at.1 * (1.0 - scale.1) + by.1) }
    }
    pub fn apply(&self, r: Rect) -> Rect {
        Rect::new(r.x * self.scale.0 + self.shift.0, r.y * self.scale.1 + self.shift.1, r.w * self.scale.0, r.h * self.scale.1)
    }
    /// Ekrandaki noktanın çizimdeki karşılığı.
    pub fn invert(&self, p: (f32, f32)) -> (f32, f32) {
        ((p.0 - self.shift.0) / self.scale.0, (p.1 - self.shift.1) / self.scale.1)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Face {
    Text,
    Bold,
    Icon,
    Para,
}

/// Önceden çarpılmış BGRA pikseller; ekran kartındaki kopyası ilk çizimde oluşturulur.
pub struct Image {
    bgra: Arc<(u32, u32, Vec<u8>)>,
    /// Son çizilen boyutları, en yenisi sonda: ((render hedefi, genişlik, yükseklik), bitmap)
    bmp: RefCell<Vec<((u32, u32, u32), ID2D1Bitmap)>>,
}

impl Image {
    pub fn from_bgra(w: u32, h: u32, bgra: Vec<u8>) -> Self {
        Self::from_shared_bgra(Arc::new((w, h, bgra)))
    }

    pub fn from_shared_bgra(bgra: Arc<(u32, u32, Vec<u8>)>) -> Self {
        Self { bgra, bmp: RefCell::default() }
    }
    /// `win::shell_image` çıktısından (önceden çarpılmış).
    pub fn from_rgba((w, h, mut px): (usize, usize, Vec<u8>)) -> Self {
        px.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
        Self::from_bgra(w as u32, h as u32, px)
    }
    /// `win::hicon_to_rgba` çıktısından: programların simgelerinde renkler alfayla çarpılmamıştır.
    pub fn from_icon((w, h, mut px): (usize, usize, Vec<u8>)) -> Self {
        for p in px.chunks_exact_mut(4) {
            let a = p[3] as u32;
            p[..3].iter_mut().for_each(|c| *c = ((*c as u32 * a + 127) / 255) as u8);
        }
        Self::from_rgba((w, h, px))
    }
}

#[derive(Clone)]
pub struct Gfx {
    d2d: ID2D1Factory,
    dw: IDWriteFactory,
}

impl Gfx {
    pub fn new() -> Result<Self> {
        unsafe { Ok(Self { d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?, dw: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? }) }
    }
}

pub struct Canvas {
    gfx: Gfx,
    hwnd: HWND,
    rt: ID2D1HwndRenderTarget,
    brush: ID2D1SolidColorBrush,
    formats: RefCell<HashMap<(u32, Face), IDWriteTextFormat>>,
    /// Her render hedefi için ayrı; eski hedefin bitmap'leri böyle ayırt edilir.
    epoch: u32,
}

thread_local!(static EPOCH: Cell<u32> = const { Cell::new(0) });

impl Canvas {
    pub fn new(gfx: &Gfx, hwnd: HWND) -> Result<Self> {
        unsafe {
            // Pencerenin çizilmeyen yerleri saydam kalsın.
            let _ = DwmExtendFrameIntoClientArea(hwnd, &MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 });
            let dpi = GetDpiForWindow(hwnd) as f32;
            let rt = gfx.d2d.CreateHwndRenderTarget(
                &D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                    pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                    dpiX: dpi,
                    dpiY: dpi,
                    ..Default::default()
                },
                &D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd, pixelSize: client(hwnd), presentOptions: D2D1_PRESENT_OPTIONS_NONE },
            )?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = rt.CreateSolidColorBrush(&Color::default(), None)?;
            let epoch = EPOCH.with(|e| {
                e.set(e.get() + 1);
                e.get()
            });
            Ok(Self { gfx: gfx.clone(), hwnd, rt, brush, formats: Default::default(), epoch })
        }
    }

    /// Bir kare çizer (ekran yenilemesini bekler). Ekran kartı sıfırlandıysa hedefi yeniden kurar ve false döner.
    pub fn frame(&mut self, clear: Color, draw: impl FnOnce(&Canvas)) -> bool {
        let ok = unsafe {
            let size = client(self.hwnd);
            let dpi = GetDpiForWindow(self.hwnd) as f32;
            if dpi > 0.0 && (self.scale() * 96.0 - dpi).abs() >= 0.5 {
                self.rt.SetDpi(dpi, dpi);
            }
            if self.rt.GetPixelSize() != size {
                let _ = self.rt.Resize(&size);
            }
            self.rt.BeginDraw();
            self.rt.Clear(Some(&Color { r: clear.r * clear.a, g: clear.g * clear.a, b: clear.b * clear.a, a: clear.a }));
            draw(self);
            self.rt.EndDraw(None, None).is_ok()
        };
        if !ok {
            if let Ok(c) = Canvas::new(&self.gfx, self.hwnd) {
                *self = c;
            }
        }
        ok
    }

    /// Yüzeyin boyutu (96 DPI).
    pub fn size(&self) -> (f32, f32) {
        let s = client(self.hwnd);
        let dpi = unsafe { GetDpiForWindow(self.hwnd) };
        let k = if dpi > 0 { 96.0 / dpi as f32 } else { 1.0 };
        (s.width as f32 * k, s.height as f32 * k)
    }

    pub fn rect(&self, r: Rect, radius: f32, c: Color) {
        unsafe {
            self.brush.SetColor(&c);
            self.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius }, &self.brush);
        }
    }

    /// The fill and outline are composited separately so the outline cannot tint the entire surface.
    pub fn glass(&self, r: Rect, st: &super::Style, opacity: u8) {
        if r.w <= 1.0 || r.h <= 1.0 {
            return;
        }
        let radius = f32::from(st.glass.radius.min(32)).min(r.w.min(r.h) / 2.0);
        self.rect(r, radius, rgb(st.bg, f32::from(opacity.min(100)) / 100.0));
        let border = st.glass.border.min(100);
        if border != 0 {
            let r = Rect::new(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0);
            let radius = (radius - 0.5).max(0.0);
            unsafe {
                self.brush.SetColor(&rgb(st.text, f32::from(border) / 100.0));
                self.rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius }, &self.brush, 1.0, None);
            }
        }
    }

    /// Resmi `r`ye çizer. Küçültme önceden, alan ortalamasıyla tam piksel boyutuna yapılır ve piksele oturtulur: ekran
    /// kartının doğrusal süzgeci yarıdan küçük boyutlarda piksel atlar, simgeler tırtıklı görünür.
    pub fn image(&self, img: &Image, r: Rect, radius: f32, opacity: f32) {
        let k = self.scale();
        let px = |v: f32, max: u32| ((v * k).round().max(1.0) as u32).min(max);
        let (iw, ih, _) = &*img.bgra;
        let (w, h) = (px(r.w, *iw), px(r.h, *ih));
        let r = Rect { x: (r.x * k).round() / k, y: (r.y * k).round() / k, ..r };
        let r = if w < *iw { Rect { w: w as f32 / k, h: h as f32 / k, ..r } } else { r };
        let Some(bmp) = self.bitmap(img, w, h) else { return };
        let bmp = &bmp;
        unsafe {
            if radius <= 0.0 {
                self.rt.DrawBitmap(bmp, Some(&r.d2d()), opacity, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                return;
            }
            let mut bp = D2D1_BRUSH_PROPERTIES { opacity, ..Default::default() };
            bp.transform.M11 = r.w / w as f32;
            bp.transform.M22 = r.h / h as f32;
            bp.transform.M31 = r.x;
            bp.transform.M32 = r.y;
            let mode = D2D1_BITMAP_BRUSH_PROPERTIES { interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, ..Default::default() };
            if let Ok(b) = self.rt.CreateBitmapBrush(bmp, Some(&mode), Some(&bp)) {
                self.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius }, &b);
            }
        }
    }

    /// Boyutu sürekli değişen resim: `full` boyutunda bir kez hazırlanır, her karede ekran kartı ölçekler. Piksele
    /// oturtulmaz, yoksa hareket titrer. Durunca `image` ile çizilmeli.
    pub fn image_moving(&self, img: &Image, r: Rect, full: f32, opacity: f32) {
        let (iw, ih, _) = &*img.bgra;
        let px = ((full * self.scale()).round().max(1.0) as u32).min(*iw).min(*ih);
        let Some(bmp) = self.bitmap(img, px, px) else { return };
        unsafe { self.rt.DrawBitmap(&bmp, Some(&r.d2d()), opacity, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None) };
    }

    /// Resmin `w`×`h` piksellik kopyası; duran ve hareketli boyutlar birlikte saklanır.
    fn bitmap(&self, img: &Image, w: u32, h: u32) -> Option<ID2D1Bitmap> {
        let mut kept = img.bmp.borrow_mut();
        let key = (self.epoch, w, h);
        if let Some((_, b)) = kept.iter().find(|(k, _)| *k == key) {
            return Some(b.clone());
        }
        let p = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        let (iw, ih, bytes) = &*img.bgra;
        let small = shrink(bytes, *iw as usize, *ih as usize, w as usize, h as usize);
        let b = unsafe { self.rt.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(small.as_ptr() as *const _), w * 4, &p) }.ok()?;
        kept.retain(|(k, _)| k.0 == self.epoch);
        if kept.len() >= 3 {
            kept.remove(0);
        }
        kept.push((key, b.clone()));
        Some(b)
    }

    fn scale(&self) -> f32 {
        let (mut x, mut y) = (96.0, 96.0);
        unsafe { self.rt.GetDpi(&mut x, &mut y) };
        x / 96.0
    }

    /// `draw` süresince çizim ölçeklenir ve kayar. İç içe kullanılmaz.
    pub fn viewed(&self, v: View, draw: impl FnOnce()) {
        let mut m = D2D1_BRUSH_PROPERTIES::default().transform;
        (m.M11, m.M22, m.M31, m.M32) = (v.scale.0, v.scale.1, v.shift.0, v.shift.1);
        unsafe { self.rt.SetTransform(&m) };
        draw();
        (m.M11, m.M22, m.M31, m.M32) = (1.0, 1.0, 0.0, 0.0);
        unsafe { self.rt.SetTransform(&m) };
    }

    /// `draw` süresince yalnızca `r`nin içi çizilir.
    pub fn clipped(&self, r: Rect, draw: impl FnOnce()) {
        unsafe { self.rt.PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_ALIASED) };
        draw();
        unsafe { self.rt.PopAxisAlignedClip() };
    }

    /// Üstten başlayan, `r`ye sığdığı kadar satıra bölünen metin.
    pub fn para(&self, s: &str, r: Rect, size: f32, c: Color) {
        self.put(s, r, size, Face::Para, Align::Left, c);
    }

    /// `para` gibi, yatayda ortalı (masaüstü simge adları).
    pub fn label(&self, s: &str, r: Rect, size: f32, c: Color) {
        self.put(s, r, size, Face::Para, Align::Center, c);
    }

    /// Dikeyde ortalı tek satır; sığmazsa "…" ile kısalır.
    pub fn text(&self, s: &str, r: Rect, size: f32, bold: bool, align: Align, c: Color) {
        self.put(s, r, size, if bold { Face::Bold } else { Face::Text }, align, c);
    }

    /// Segoe MDL2 Assets simgesi (Windows 10 ve 11'de var), ortalı.
    pub fn glyph(&self, code: char, r: Rect, size: f32, c: Color) {
        self.put(code.encode_utf8(&mut [0; 4]), r, size, Face::Icon, Align::Center, c);
    }

    fn put(&self, s: &str, r: Rect, size: f32, face: Face, align: Align, c: Color) {
        let mut formats = self.formats.borrow_mut();
        let f = match formats.entry((size.to_bits(), face)) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => match self.format(size, face) {
                Ok(f) => e.insert(f),
                Err(_) => return,
            },
        };
        let t: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let _ = f.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            self.brush.SetColor(&c);
            self.rt.DrawText(&t, &*f, &r.d2d(), &self.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
        }
    }

    fn format(&self, size: f32, face: Face) -> Result<IDWriteTextFormat> {
        let family: PCWSTR = if face == Face::Icon { w!("Segoe MDL2 Assets") } else { w!("Segoe UI") };
        let weight = if face == Face::Bold { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
        unsafe {
            let f = self.gfx.dw.CreateTextFormat(family, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("tr-TR"))?;
            if face != Face::Para {
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            }
            let dots = self.gfx.dw.CreateEllipsisTrimmingSign(&f)?;
            f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots)?;
            Ok(f)
        }
    }
}

/// Alan ortalamasıyla küçültür: her hedef piksel, kapladığı kaynak piksellerin (kesirli) ortalamasıdır.
fn shrink(src: &[u8], sw: usize, sh: usize, w: usize, h: usize) -> Vec<u8> {
    if (w, h) == (sw, sh) {
        return src.to_vec();
    }
    // Bir hedef pikselin kaynakta kapladığı aralık ve ağırlıkları
    let span = |i: usize, s: usize, d: usize| {
        let (a, b) = (i as f32 * s as f32 / d as f32, (i + 1) as f32 * s as f32 / d as f32);
        (a as usize..(b.ceil() as usize).min(s)).map(move |p| (p, (b.min(p as f32 + 1.0) - a.max(p as f32)).max(0.0))).collect::<Vec<_>>()
    };
    let xs: Vec<_> = (0..w).map(|x| span(x, sw, w)).collect();
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let ys = span(y, sh, h);
        for xs in &xs {
            let (mut sum, mut total) = ([0f32; 4], 0f32);
            for (sy, wy) in &ys {
                for (sx, wx) in xs {
                    let i = (sy * sw + sx) * 4;
                    sum.iter_mut().zip(&src[i..i + 4]).for_each(|(s, p)| *s += *p as f32 * wx * wy);
                    total += wx * wy;
                }
            }
            out.extend(sum.map(|s| (s / total).round() as u8));
        }
    }
    out
}

fn client(hwnd: HWND) -> D2D_SIZE_U {
    let mut r = RECT::default();
    let _ = unsafe { GetClientRect(hwnd, &mut r) };
    D2D_SIZE_U { width: r.right.max(1) as u32, height: r.bottom.max(1) as u32 }
}

#[cfg(test)]
mod tests {
    use super::{shrink, Image, Rect, Spring, View};

    #[test]
    fn a_spring_overshoots_a_little_then_rests() {
        let (mut s, mut top, mut frames) = (Spring::default(), 0.0f32, 0);
        while s.step(1.0, 0.015) {
            (top, frames) = (top.max(s.v), frames + 1);
            assert!(frames < 60, "bir saniyeden kısa sürede durmalı");
        }
        assert!(top > 1.02 && top < 1.15, "{top}");
        assert_eq!(s, Spring { v: 1.0, vel: 0.0 });
        s.kick(9.0);
        assert!(s.step(1.0, 0.015));
        assert!(!s.step(1.0, f32::INFINITY) && s.v == 1.0, "animasyon kapalıyken hareket yok");
        s.kick(9.0);
        (0..40).for_each(|_| _ = s.step(1.0, 5.0));
        assert!((s.v - 1.0).abs() < 0.1, "uzun duraklamada patlamaz");
    }

    #[test]
    fn a_view_keeps_its_anchor_and_can_be_undone() {
        let v = View::around((10.0, 40.0), (0.5, 0.8), (0.0, 0.0));
        let r = v.apply(Rect::new(0.0, 0.0, 20.0, 40.0));
        assert_eq!((r.x, r.y + r.h, r.w), (5.0, 40.0, 10.0));
        let p = v.invert((r.x, r.y));
        assert!(p.0.abs() < 1e-3 && p.1.abs() < 1e-3);
    }

    #[test]
    fn program_icons_are_premultiplied() {
        let i = Image::from_icon((2, 1, vec![200, 100, 50, 128, 255, 255, 255, 0]));
        assert_eq!(i.bgra.2, [25, 50, 100, 128, 0, 0, 0, 0], "BGRA; saydam piksel iz bırakmaz");
    }

    #[test]
    fn shrinking_averages_every_source_pixel() {
        // 3×1 → 2×1: ortadaki piksel ikiye bölünür
        let src = [0, 0, 0, 0, 90, 90, 90, 90, 240, 240, 240, 240];
        assert_eq!(shrink(&src, 3, 1, 2, 1), [30, 30, 30, 30, 190, 190, 190, 190]);
        assert_eq!(shrink(&[200; 48 * 48 * 4], 48, 48, 28, 28), vec![200; 28 * 28 * 4], "düz renk değişmez");
    }
}
