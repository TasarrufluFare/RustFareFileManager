//! Arama penceresinin kapanış patlaması (ADR 0006): pencerenin gerçek pikselleri kapanma anında
//! ekrandan alınır (`win::sample_screen`), küçük kareler halinde merkezden dışa saçılır, düşer ve söner.
//! Tıklamaları geçiren, odak almayan saydam bir katman pencerede çizilir; Ayarlar'dan kapatılabilir
//! (`search_close_burst`).

use std::time::Instant;

use eframe::egui::{self, emath::GuiRounding, pos2, vec2, Color32, Pos2, Rect, Vec2, ViewportBuilder, ViewportId};

use crate::gui::app::App;
use crate::platform::win;

/// Animasyon süresi (saniye).
const DURATION: f32 = 0.65;
/// Parçacıkların pencere dışına saçılabileceği pay (nokta).
const MARGIN: f32 = 220.0;
/// Pencere ızgarası: her hücre bir parçacık.
pub const COLS: usize = 48;
pub const ROWS: usize = 36;
/// Aşağı çekim (nokta/sn²).
const GRAVITY: f32 = 700.0;

struct Particle {
    /// Katman içindeki başlangıç konumu (nokta).
    p0: Pos2,
    v: Vec2,
    color: Color32,
    size: f32,
}

/// Süren bir kapanış patlaması (`App::burst`).
pub struct Burst {
    parts: Vec<Particle>,
    started: Instant,
    /// Katman penceresinin sol üst köşesi ve boyutu (ekran, nokta).
    origin: Pos2,
    size: Vec2,
    /// Katman penceresine renk anahtarı uygulandı mı.
    keyed: bool,
}

/// Basit sözde rastgele sayı (xorshift): animasyon için yeterli, bağımlılık gerektirmez.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// `t` saniyede parçacığın konumu ve boyutu. Katman renk anahtarlı olduğundan yarı saydamlık yoktur:
/// parçacıklar sönmek yerine küçülerek kaybolur.
fn particle_at(p0: Pos2, v: Vec2, size: f32, t: f32) -> (Pos2, f32) {
    let k = (t / DURATION).clamp(0.0, 1.0);
    let pos = p0 + v * t + vec2(0.0, 0.5 * GRAVITY * t * t);
    (pos, size * (1.0 - k).powf(0.8))
}

impl Burst {
    /// `rect`: kapanan pencerenin ekrandaki dikdörtgeni (nokta); `colors`: `COLS`×`ROWS` ızgara renkleri.
    pub fn new(rect: Rect, colors: &[[u8; 3]]) -> Option<Self> {
        if colors.len() != COLS * ROWS {
            return None;
        }
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ seed | 1);
        let cell = vec2(rect.width() / COLS as f32, rect.height() / ROWS as f32);
        let center = pos2(MARGIN + rect.width() / 2.0, MARGIN + rect.height() / 2.0);
        let mut parts = Vec::with_capacity(colors.len());
        for r in 0..ROWS {
            for c in 0..COLS {
                // Tam siyah katmanda saydam sayılır (renk anahtarı): siyah pikseller görünür kalsın.
                let [red, g, b] = colors[r * COLS + c].map(|v| v.max(1));
                let p0 = pos2(MARGIN + (c as f32 + 0.5) * cell.x, MARGIN + (r as f32 + 0.5) * cell.y);
                let dir = (p0 - center).normalized();
                let speed = 140.0 + rng.next() * 420.0;
                let jitter = vec2(rng.next() - 0.5, rng.next() - 0.5) * 160.0;
                parts.push(Particle { p0, v: dir * speed + jitter - vec2(0.0, 120.0), color: Color32::from_rgb(red, g, b), size: cell.x.max(cell.y) * 0.9 });
            }
        }
        Some(Burst { parts, started: Instant::now(), origin: rect.min - vec2(MARGIN, MARGIN), size: rect.size() + vec2(MARGIN, MARGIN) * 2.0, keyed: false })
    }

    fn done(&self) -> bool {
        self.started.elapsed().as_secs_f32() >= DURATION
    }
}

impl App {
    /// Kapanan arama penceresinin pikselleriyle patlamayı başlatır (ayar kapalıysa ya da görüntü alınamazsa hiçbir şey yapmaz).
    pub fn start_burst(&mut self, hwnd: isize, rect_points: Rect) {
        if !self.settings.search_close_burst {
            return;
        }
        let Some(r) = win::window_rect(hwnd) else { return };
        let colors = win::sample_screen(r, COLS, ROWS);
        // Görüntü alındı: pencere hemen gizlensin, kapanırken bir kare daha görünmesin.
        win::hide_window(hwnd);
        self.burst = Burst::new(rect_points, &colors);
    }

    /// Süren patlamayı çizer (her karede çağrılır); bitince katman kapanır.
    pub fn show_burst(&mut self, ctx: &egui::Context) {
        let Some(b) = &mut self.burst else { return };
        if b.done() {
            self.burst = None;
            return;
        }
        let t = b.started.elapsed().as_secs_f32();
        let builder = ViewportBuilder::default()
            .with_title("Gezgin Fare Animasyon")
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_mouse_passthrough(true)
            .with_taskbar(false)
            .with_active(false)
            .with_resizable(false)
            .with_position(b.origin)
            .with_inner_size(b.size);
        // Kenar yumuşatma siyah (saydam) zeminle karışıp gri çerçeve yapmasın: yalnızca bu katman için kapat.
        let feathering = ctx.tessellation_options(|o| o.feathering);
        ctx.tessellation_options_mut(|o| o.feathering = false);
        ctx.show_viewport_immediate(ViewportId::from_hash_of("rf-burst"), builder, |ctx, _| {
            if !b.keyed {
                let h = win::find_own_window("Gezgin Fare Animasyon");
                if h != 0 {
                    win::set_black_color_key(h);
                    b.keyed = true;
                }
            }
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                let painter = ui.painter();
                for part in &b.parts {
                    let (p, s) = particle_at(part.p0, part.v, part.size, t);
                    if s >= 0.5 {
                        let r = Rect::from_center_size(p, vec2(s, s)).round_to_pixels(ctx.pixels_per_point());
                        painter.rect_filled(r, 0.0, part.color);
                    }
                }
            });
        });
        ctx.tessellation_options_mut(|o| o.feathering = feathering);
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn particles_fly_out_fade_and_shrink() {
        let (p, s) = particle_at(pos2(10.0, 10.0), vec2(100.0, 0.0), 8.0, 0.0);
        assert_eq!((p, s), (pos2(10.0, 10.0), 8.0));
        let (p, s) = particle_at(pos2(10.0, 10.0), vec2(100.0, 0.0), 8.0, DURATION);
        assert!(p.x > 10.0 && p.y > 10.0, "dışa ve aşağı gider");
        assert!(s == 0.0, "sonunda tamamen küçülüp kaybolur");
    }

    #[test]
    fn burst_needs_full_grid() {
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(480.0, 360.0));
        assert!(Burst::new(r, &[[0, 0, 0]; 3]).is_none());
        let b = Burst::new(r, &vec![[255, 0, 0]; COLS * ROWS]).unwrap();
        assert_eq!(b.parts.len(), COLS * ROWS);
        assert_eq!(b.size, vec2(480.0 + 2.0 * MARGIN, 360.0 + 2.0 * MARGIN));
    }
}
