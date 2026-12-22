//! Sekme kapanış efektleri (Ayarlar → Görünüm → Animasyon; bazı renk temaları kendi efektini seçer):
//! - Kılıç: çapraz parlak kesik, sekme iki parçaya ayrılıp savrulur.
//! - Pençe: üç canavar pençesi izi sekmeyi tırmalar, şeritler aşağı düşer.
//! - Yarasa: sekme kararıp küçülür, içinden kanat çırpan yarasalar yukarı dağılır, kan damlaları süzülür.
//! Yalnızca efekt sürerken yeniden çizim istenir (boşta CPU değişmez).

use std::time::{Duration, Instant};

use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Stroke};
use serde::{Deserialize, Serialize};

/// Sekme kapanış efekti.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CloseFx {
    None,
    #[default]
    Slash,
    Claw,
    Bats,
}

impl CloseFx {
    pub const ALL: [CloseFx; 4] = [CloseFx::None, CloseFx::Slash, CloseFx::Claw, CloseFx::Bats];
    pub fn label(self) -> &'static str {
        match self {
            CloseFx::None => "Yok",
            CloseFx::Slash => "Kılıç kesiği",
            CloseFx::Claw => "Canavar pençesi",
            CloseFx::Bats => "Vampir yarasaları",
        }
    }
    fn duration(self) -> Duration {
        match self {
            CloseFx::None => Duration::ZERO,
            CloseFx::Slash => TOTAL,
            CloseFx::Claw => Duration::from_millis(600),
            CloseFx::Bats => Duration::from_millis(750),
        }
    }
}

/// Kılıç kesiğinin toplam süresi.
pub const TOTAL: Duration = Duration::from_millis(460);
const SWEEP: f32 = 0.28; // toplamın bu kesri kesik çizgisinin geçişi

/// Kapatılan bir sekmenin son görüntüsü.
pub struct TabCut {
    pub rect: Rect,
    pub title: String,
    pub fill: Color32,
    pub text: Color32,
    pub blade: Color32,
    pub start: Instant,
    pub fx: CloseFx,
}

/// Kesik çizgisinin uçları: üstte sağa yakın, altta sola yakın (sağ üstten sol alta çapraz).
pub fn cut_line(r: Rect) -> (Pos2, Pos2) {
    (pos2(r.left() + r.width() * 0.62, r.top()), pos2(r.left() + r.width() * 0.38, r.bottom()))
}

/// `t` (0–1) anında iki parçanın köşeleri ve saydamlığı. Kesik geçerken parçalar yerinde durur; sonra sol üst parça
/// sola-yukarı, sağ alt parça sağa-aşağı kayar, ters yönlere döner ve solar.
pub fn halves(r: Rect, t: f32) -> ([Pos2; 4], [Pos2; 4], f32) {
    let (a, b) = cut_line(r);
    let left = [r.left_top(), a, b, r.left_bottom()];
    let right = [a, r.right_top(), r.right_bottom(), b];
    let p = ((t - SWEEP) / (1.0 - SWEEP)).clamp(0.0, 1.0);
    let ease = 1.0 - (1.0 - p).powi(3);
    let off = vec2(r.width() * 0.18, r.height() * 0.9) * ease;
    let angle = 0.35 * ease;
    let move_part = |pts: [Pos2; 4], dir: f32| -> [Pos2; 4] {
        let c = pts.iter().fold(vec2(0.0, 0.0), |s, q| s + q.to_vec2()) / 4.0;
        let (sn, cs) = (angle * dir).sin_cos();
        pts.map(|q| {
            let d = q - c.to_pos2();
            pos2(c.x + d.x * cs - d.y * sn, c.y + d.x * sn + d.y * cs) + vec2(off.x * dir, off.y * dir)
        })
    };
    // Sol üst parça yukarı-sola (dir = -1), sağ alt parça aşağı-sağa (dir = +1).
    (move_part(left, -1.0), move_part(right, 1.0), 1.0 - p)
}

/// Süren kesikleri en üst katmanda çizer, bitenleri atar. Çizecek bir şey kaldıysa `true` (yeniden çizim gerekir).
pub fn draw(ctx: &egui::Context, cuts: &mut Vec<TabCut>) -> bool {
    cuts.retain(|c| c.start.elapsed() < c.fx.duration());
    if cuts.is_empty() {
        return false;
    }
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("tab-slash")));
    for c in cuts.iter() {
        let t = c.start.elapsed().as_secs_f32() / c.fx.duration().as_secs_f32();
        match c.fx {
            CloseFx::Claw => {
                draw_claw(&p, c, t);
                continue;
            }
            CloseFx::Bats => {
                draw_bats(&p, c, t);
                continue;
            }
            _ => {}
        }
        let (l, r, alpha) = halves(c.rect, t);
        for (part, clip) in [(l, Rect::from_min_max(c.rect.min, pos2(cut_line(c.rect).0.x, c.rect.max.y))), (r, c.rect)] {
            p.add(egui::Shape::convex_polygon(part.to_vec(), c.fill.gamma_multiply(alpha), Stroke::new(1.0_f32, c.blade.gamma_multiply(alpha * 0.6))));
            // Başlık sol parçada, parçayla birlikte kayar.
            if clip.width() < c.rect.width() {
                let shift = part[0] - c.rect.left_top();
                let gl = p.layout_no_wrap(c.title.clone(), egui::FontId::proportional(13.0), c.text.gamma_multiply(alpha));
                p.with_clip_rect(clip.translate(shift)).galley(pos2(c.rect.left() + 34.0, c.rect.center().y - gl.size().y / 2.0) + shift, gl, c.text);
            }
        }
        // Kesik çizgisi: geçerken uzar, sonra solarak kalır; çevresinde yumuşak bir parıltı.
        let s = (t / SWEEP).clamp(0.0, 1.0);
        let (a, b) = cut_line(c.rect.expand(6.0));
        let tip = a + (b - a) * s;
        let fade = if t < SWEEP { 1.0 } else { (1.0 - (t - SWEEP) / (1.0 - SWEEP)).max(0.0) };
        p.line_segment([a, tip], Stroke::new(7.0_f32, c.blade.gamma_multiply(0.25 * fade)));
        p.line_segment([a, tip], Stroke::new(2.0_f32, Color32::WHITE.gamma_multiply(fade)));
        if t < SWEEP {
            p.circle_filled(tip, 3.0, Color32::WHITE);
        }
    }
    true
}

// ---------------------------------------------------------------------------
// Pençe

const RAKE: f32 = 0.35; // toplamın bu kesri tırmalama

/// Pençe izlerinin üst ve alt x konumları (soldan sağa; ilk ve son sekmenin kenarı).
fn claw_bounds(r: Rect) -> ([f32; 5], [f32; 5]) {
    let top = [0.0, 0.3, 0.5, 0.7, 1.0].map(|f| r.left() + r.width() * f);
    let mut bot = top;
    for x in bot.iter_mut().take(4).skip(1) {
        *x -= r.width() * 0.12;
    }
    (top, bot)
}

/// `t` anında dört şerit (yamuk) ve saydamlıkları: tırmalama bitince sırayla aşağı düşer, hafifçe döner, solar.
pub fn claw_strips(r: Rect, t: f32) -> Vec<([Pos2; 4], f32)> {
    let (top, bot) = claw_bounds(r);
    (0..4)
        .map(|k| {
            let q = [pos2(top[k], r.top()), pos2(top[k + 1], r.top()), pos2(bot[k + 1], r.bottom()), pos2(bot[k], r.bottom())];
            let p = (((t - RAKE) / (1.0 - RAKE)) - k as f32 * 0.08).clamp(0.0, 1.0);
            let fall = 70.0 * p * p;
            let ang = (if k % 2 == 0 { -0.25 } else { 0.2 }) * p;
            let c = q.iter().fold(vec2(0.0, 0.0), |s, v| s + v.to_vec2()) / 4.0;
            let (sn, cs) = ang.sin_cos();
            let moved = q.map(|v| {
                let d = v - c.to_pos2();
                pos2(c.x + d.x * cs - d.y * sn, c.y + d.x * sn + d.y * cs + fall)
            });
            (moved, 1.0 - p)
        })
        .collect()
}

fn draw_claw(p: &egui::Painter, c: &TabCut, t: f32) {
    for (q, a) in claw_strips(c.rect, t) {
        p.add(egui::Shape::convex_polygon(q.to_vec(), c.fill.gamma_multiply(a), Stroke::new(1.0_f32, c.blade.gamma_multiply(a * 0.5))));
    }
    // Üç pençe izi: sırayla yukarıdan aşağı yırtılır; koyu kan kırmızısı, parlak kenarlı, sonra söner.
    let (top, bot) = claw_bounds(c.rect.expand2(vec2(0.0, 6.0)));
    let fade = if t < RAKE { 1.0 } else { (1.0 - (t - RAKE) / (1.0 - RAKE)).max(0.0) };
    for k in 1..4 {
        let s = ((t - (k - 1) as f32 * 0.07) / 0.14).clamp(0.0, 1.0);
        if s <= 0.0 {
            continue;
        }
        let (a, b) = (pos2(top[k], c.rect.top() - 6.0), pos2(bot[k], c.rect.bottom() + 6.0));
        let tip = a + (b - a) * s;
        p.line_segment([a, tip], Stroke::new(6.0_f32, Color32::from_rgb(120, 10, 10).gamma_multiply(0.7 * fade)));
        p.line_segment([a, tip], Stroke::new(1.5_f32, c.blade.gamma_multiply(fade)));
    }
}

// ---------------------------------------------------------------------------
// Yarasalar

/// Bir yarasanın konumu, boyu, kanat açıklığı (−1…1) ve saydamlığı.
pub struct Bat {
    pub pos: Pos2,
    pub size: f32,
    pub wing: f32,
    pub alpha: f32,
}

/// `t` anında yedi yarasa: sekmenin içinden aşağıya, pencerenin içine yelpaze gibi dağılır (sekmeler pencerenin en
/// üstünde; yukarı uçan yarasa hemen görünmez olurdu), kanat çırpar, solar.
pub fn bats(r: Rect, t: f32) -> Vec<Bat> {
    let n = 7;
    let ease = 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(2);
    (0..n)
        .map(|i| {
            let f = (i as f32 + 0.5) / n as f32;
            let start = pos2(r.left() + r.width() * (0.2 + 0.6 * f), r.center().y);
            let ang = (155.0 - 130.0 * f).to_radians();
            let dist = 140.0 + 40.0 * ((i * 37) % 5) as f32;
            Bat {
                pos: start + vec2(ang.cos(), ang.sin()) * dist * ease,
                size: 10.0 + (i % 3) as f32 * 3.0,
                wing: (t * 28.0 + i as f32 * 1.7).sin(),
                alpha: (1.0 - t).clamp(0.0, 1.0),
            }
        })
        .collect()
}

fn draw_bats(p: &egui::Painter, c: &TabCut, t: f32) {
    // Sekme kararıp ortasına doğru büzülür.
    let shrink = (t / 0.45).clamp(0.0, 1.0);
    let body = Rect::from_center_size(c.rect.center(), c.rect.size() * (1.0 - shrink));
    p.rect_filled(body, 4.0, c.fill.lerp_to_gamma(Color32::from_rgb(60, 0, 15), shrink).gamma_multiply(1.0 - shrink * 0.8));
    // Kan damlaları sekmenin altından süzülür.
    for k in 0..4 {
        let x = c.rect.left() + c.rect.width() * (0.25 + 0.17 * k as f32);
        let d = (t - 0.1 * k as f32).max(0.0);
        let y = c.rect.bottom() + 40.0 * d * d;
        p.circle_filled(pos2(x, y), 2.5 - 0.3 * k as f32, Color32::from_rgb(170, 10, 30).gamma_multiply((1.0 - t).max(0.0)));
    }
    for b in bats(c.rect, t) {
        let col = Color32::from_rgb(20, 4, 10).gamma_multiply(b.alpha);
        let rim = c.blade.gamma_multiply(b.alpha * 0.8);
        let s = b.size;
        let tip_y = -b.wing * s * 0.7;
        for dir in [-1.0, 1.0] {
            let wing = vec![
                b.pos + vec2(dir * s * 0.3, 0.0),
                b.pos + vec2(dir * s * 1.6, tip_y),
                b.pos + vec2(dir * s * 1.1, s * 0.35 + tip_y * 0.3),
                b.pos + vec2(dir * s * 0.7, s * 0.25),
            ];
            p.add(egui::Shape::convex_polygon(wing, col, Stroke::new(1.0_f32, rim)));
        }
        p.circle_filled(b.pos, s * 0.42, col);
        p.circle_stroke(b.pos, s * 0.42, Stroke::new(1.0_f32, rim));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(p: &[Pos2]) -> f32 {
        (0..p.len()).map(|i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            a.x * b.y - b.x * a.y
        }).sum::<f32>().abs() / 2.0
    }

    #[test]
    fn halves_cover_the_tab_at_start_and_part_later() {
        let r = Rect::from_min_size(pos2(100.0, 10.0), vec2(200.0, 32.0));
        let (l, rr, a) = halves(r, 0.0);
        assert!((area(&l) + area(&rr) - r.area()).abs() < 0.5, "başta iki parça sekmeyi tam kaplar");
        assert_eq!(a, 1.0);
        let (l2, r2, a2) = halves(r, 0.8);
        assert!(l2[0].x < l[0].x && l2[0].y < l[0].y, "sol parça yukarı-sola gider");
        assert!(r2[2].x > rr[2].x && r2[2].y > rr[2].y, "sağ parça aşağı-sağa gider");
        assert!(a2 < 1.0 && a2 > 0.0);
        assert_eq!(halves(r, 1.0).2, 0.0, "sonunda tamamen solar");
    }

    #[test]
    fn claw_strips_cover_the_tab_then_fall() {
        let r = Rect::from_min_size(pos2(100.0, 10.0), vec2(200.0, 32.0));
        let s0 = claw_strips(r, 0.0);
        assert_eq!(s0.len(), 4);
        let total: f32 = s0.iter().map(|(q, _)| area(q)).sum();
        assert!((total - r.area()).abs() < 0.5, "başta şeritler sekmeyi tam kaplar");
        let s1 = claw_strips(r, 0.9);
        assert!(s1.iter().zip(&s0).all(|((a, _), (b, _))| a[0].y > b[0].y), "sonra hepsi aşağı düşer");
        assert!(s1.iter().all(|(_, al)| *al < 1.0));
    }

    #[test]
    fn bats_fly_out_of_the_tab_into_the_window_and_spread() {
        let r = Rect::from_min_size(pos2(100.0, 10.0), vec2(200.0, 32.0));
        let b0 = bats(r, 0.0);
        assert!(b0.len() >= 5);
        assert!(b0.iter().all(|b| r.contains(b.pos)), "başta yarasalar sekmenin içinde");
        let b1 = bats(r, 0.9);
        // Sekmeler pencerenin en üstünde: yukarı uçan yarasa pencereden çıkıp görünmez, bu yüzden aşağı, pencereye.
        assert!(b1.iter().zip(&b0).all(|(a, b)| a.pos.y > b.pos.y + 40.0), "hepsi aşağı, pencerenin içine uçar");
        let spread = |v: &[Bat]| v.iter().map(|b| b.pos.x).fold(f32::MIN, f32::max) - v.iter().map(|b| b.pos.x).fold(f32::MAX, f32::min);
        assert!(spread(&b1) > spread(&b0), "dağılırlar");
        assert!(bats(r, 1.0).iter().all(|b| b.alpha == 0.0));
    }

    #[test]
    fn cut_line_crosses_the_tab_diagonally() {
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 30.0));
        let (a, b) = cut_line(r);
        assert!(a.y == r.top() && b.y == r.bottom() && a.x > b.x);
    }
}
