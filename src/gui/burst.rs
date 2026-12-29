//! Arama penceresinin kapanış patlaması (ADR 0006): pencerenin gerçek pikselleri kapanma anında
//! ekrandan alınır (`win::sample_screen`), yumuşak kenarlı küçük kareler halinde merkezden sakince dışa
//! dağılır ve sönerek kaybolur. Odak almayan saydam bir katman pencerede çizilir (yarım saniyeden kısa;
//! bu sürede o alana tıklama gitmez); Ayarlar'dan kapatılabilir (`search_close_burst`).
//!
//! Katman bilerek "tıklamaları geçiren" (katmanlı) pencere değildir: katmanlı pencerede OpenGL yarı
//! saydamlığı çalışmaz, parçacıklar sert ve opak kalır (kullanıcı: göz yoruyor).

use std::time::Instant;

use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Vec2, ViewportBuilder, ViewportId};

use crate::gui::app::App;
use crate::platform::win;

/// Patlama süresi (saniye).
const DURATION: f32 = 0.5;

/// Parçacıkların pencere dışına dağılabileceği pay (nokta).
const MARGIN: f32 = 120.0;
/// Pencere ızgarası: her hücre bir parçacık.
pub const COLS: usize = 48;
pub const ROWS: usize = 36;
/// Hafif aşağı çekim (nokta/sn²).
const GRAVITY: f32 = 180.0;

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
    /// Katman saydamlığı ayarlanıp pencere gösterildi mi (önce gizli oluşturulur: ilk kare siyah görünmesin).
    shown: bool,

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

/// `t` saniyede parçacığın konumu, boyutu ve opaklığı (0–1). Hareket yumuşak yavaşlar (ease-out),
/// opaklık baştan itibaren azalır: ani parlama ya da sert kesilme olmaz.
fn particle_at(p0: Pos2, v: Vec2, size: f32, t: f32) -> (Pos2, f32, f32) {
    let k = (t / DURATION).clamp(0.0, 1.0);
    let ease = 1.0 - (1.0 - k) * (1.0 - k); // 0→1, sonda yavaşlar
    let pos = p0 + v * (ease * DURATION) + vec2(0.0, 0.5 * GRAVITY * t * t);
    (pos, size * (1.0 - 0.5 * k), (1.0 - k) * (1.0 - k))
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
                let [red, g, b] = colors[r * COLS + c];
                let p0 = pos2(MARGIN + (c as f32 + 0.5) * cell.x, MARGIN + (r as f32 + 0.5) * cell.y);
                let dir = (p0 - center).normalized();
                let speed = 40.0 + rng.next() * 140.0;
                let jitter = vec2(rng.next() - 0.5, rng.next() - 0.5) * 50.0;
                parts.push(Particle { p0, v: dir * speed + jitter, color: Color32::from_rgb(red, g, b), size: cell.x.max(cell.y) * 0.85 });
            }
        }
        Some(Burst { parts, started: Instant::now(), origin: rect.min - vec2(MARGIN, MARGIN), size: rect.size() + vec2(MARGIN, MARGIN) * 2.0, shown: false })
    }

    fn done(&self) -> bool {
        let duration = DURATION;
        self.started.elapsed().as_secs_f32() >= duration
    }
}

impl App {
    /// Kapanan arama penceresinin pikselleriyle patlamayı başlatır (ayar kapalıysa ya da görüntü alınamazsa hiçbir şey yapmaz).
    pub fn start_burst(&mut self, hwnd: isize, rect_points: Rect) {
        if !(self.settings.search_close_burst || self.settings.search_liquid_flow) || !win::animations_on() {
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
            .with_taskbar(false)
            .with_active(false)
            .with_visible(false)
            .with_resizable(false)
            .with_position(b.origin)
            .with_inner_size(b.size);
        ctx.show_viewport_immediate(ViewportId::from_hash_of("rf-burst"), builder, |ctx, _| {
            if !b.shown {
                let h = win::find_own_window("Gezgin Fare Animasyon");
                if h == 0 {
                    return;
                }
                win::enable_per_pixel_alpha(h);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                b.shown = true;
            }
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                let painter = ui.painter();
                for part in &b.parts {
                    let (p, s, a) = particle_at(part.p0, part.v, part.size, t);
                    painter.rect_filled(Rect::from_center_size(p, vec2(s, s)), 2.0, part.color.gamma_multiply(a));
                }
            });
        });
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn particles_fly_out_fade_and_shrink() {
        let (p, s, a) = particle_at(pos2(10.0, 10.0), vec2(100.0, 0.0), 8.0, 0.0);
        assert_eq!((p, s, a), (pos2(10.0, 10.0), 8.0, 1.0));
        let (p, s, a) = particle_at(pos2(10.0, 10.0), vec2(100.0, 0.0), 8.0, DURATION);
        assert!(p.x > 10.0 && p.y > 10.0, "dışa ve hafifçe aşağı gider");
        assert!(s < 8.0 && a == 0.0, "küçülür ve tamamen söner");
        // Sönme baştan başlar: yarıda opaklık yarının altında (ani kesilme yok).
        assert!(particle_at(pos2(0.0, 0.0), vec2(0.0, 0.0), 8.0, DURATION / 2.0).2 < 0.5);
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
