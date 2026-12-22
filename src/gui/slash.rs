//! Sekme kapatılırken kılıç kesiği animasyonu (Ayarlar → Görünüm → Animasyon). Önce sekmenin üstünden çapraz,
//! parlak bir kesik geçer; sonra sekme o çizgiden iki parçaya ayrılır, parçalar karşıt yönlere kayıp hafifçe döner
//! ve solar. Yalnızca animasyon sürerken yeniden çizim istenir (boşta CPU değişmez).

use std::time::{Duration, Instant};

use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Stroke};

/// Toplam süre ve kesiğin geçiş süresi.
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
    cuts.retain(|c| c.start.elapsed() < TOTAL);
    if cuts.is_empty() {
        return false;
    }
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("tab-slash")));
    for c in cuts.iter() {
        let t = c.start.elapsed().as_secs_f32() / TOTAL.as_secs_f32();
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
    fn cut_line_crosses_the_tab_diagonally() {
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 30.0));
        let (a, b) = cut_line(r);
        assert!(a.y == r.top() && b.y == r.bottom() && a.x > b.x);
    }
}
