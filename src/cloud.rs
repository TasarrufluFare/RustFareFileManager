//! Bulut (OneDrive vb.) eşitleme durumu önbelleği ve rozet çizimi.
//!
//! Durum, önce dosya özniteliklerinden anında tahmin edilir; ardından arka plan
//! iş parçacığında kabuğun System.StorageProviderState özelliği okunarak
//! (eşitleniyor, hata, bekliyor...) kesinleştirilir. Eşitleme sürerken durum
//! birkaç saniyede bir, diğer durumlarda daha seyrek yenilenir.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, FontId, Pos2, Stroke};

use crate::engine::fsops::{self, Entry};
use crate::platform::win::{self, CloudState};

struct Queue {
    stack: Mutex<Vec<(PathBuf, u32)>>,
    cv: Condvar,
}

pub struct CloudCache {
    map: HashMap<PathBuf, (CloudState, Instant)>,
    pending: HashSet<PathBuf>,
    queue: Arc<Queue>,
    rx: Receiver<(PathBuf, CloudState)>,
    /// Bulut eşitleme kök klasörleri (OneDrive, Dropbox...).
    pub roots: Vec<PathBuf>,
}

impl CloudCache {
    pub fn new(ctx: &egui::Context) -> Self {
        let queue = Arc::new(Queue { stack: Mutex::new(Vec::new()), cv: Condvar::new() });
        let (tx, rx) = channel();
        let q = queue.clone();
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("cloud-state".into())
            .spawn(move || {
                win::com_init_sta();
                loop {
                    let (path, attrs) = {
                        let mut st = q.stack.lock().unwrap();
                        while st.is_empty() {
                            st = q.cv.wait(st).unwrap();
                        }
                        st.pop().unwrap()
                    };
                    let s = win::cloud_state(&path, attrs);
                    if tx.send((path, s)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            })
            .ok();
        Self { map: HashMap::new(), pending: HashSet::new(), queue, rx, roots: Vec::new() }
    }

    pub fn in_cloud(&self, e: &Entry) -> bool {
        !e.virt && (win::has_cloud_attrs(e.attrs) || self.roots.iter().any(|r| fsops::is_inside(&e.path, r) && !fsops::same_path(&e.path, r)))
    }

    pub fn dir_in_cloud(&self, p: &Path) -> bool {
        self.roots.iter().any(|r| fsops::is_inside(p, r))
    }

    /// Öğenin durumu (bulutta değilse None). Gerekirse arka planda sorgular.
    pub fn state(&mut self, e: &Entry) -> Option<CloudState> {
        if !self.in_cloud(e) {
            return None;
        }
        // Yalnızca görsel test: RUSTFARE_FAKE_CLOUD ayarlıysa durumları ada göre sırayla dağıt.
        if std::env::var("RUSTFARE_FAKE_CLOUD").is_ok() {
            const ALL: [CloudState; 7] = [
                CloudState::OnlineOnly,
                CloudState::Local,
                CloudState::Pinned,
                CloudState::Syncing,
                CloudState::Error,
                CloudState::Warning,
                CloudState::Excluded,
            ];
            let h = e.name.bytes().fold(0usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize));
            return Some(ALL[h % ALL.len()]);
        }
        let now = Instant::now();
        let (state, stale) = match self.map.get(&e.path) {
            Some((s, at)) => {
                let max_age = if s.busy() { Duration::from_secs(2) } else { Duration::from_secs(30) };
                (*s, now.duration_since(*at) > max_age)
            }
            None => (win::cloud_state_from_attrs(e.attrs), true),
        };
        if stale && self.pending.insert(e.path.clone()) {
            let mut st = self.queue.stack.lock().unwrap();
            st.push((e.path.clone(), e.attrs));
            if st.len() > 400 {
                let old: Vec<_> = st.drain(..100).collect();
                for (p, _) in old {
                    self.pending.remove(&p);
                }
            }
            self.queue.cv.notify_one();
        }
        Some(state)
    }

    pub fn poll(&mut self) -> bool {
        let mut any_busy = false;
        let mut changed = false;
        while let Ok((p, s)) = self.rx.try_recv() {
            self.pending.remove(&p);
            if self.map.get(&p).map(|(old, _)| *old) != Some(s) {
                changed = true;
            }
            any_busy |= s.busy();
            self.map.insert(p, (s, Instant::now()));
        }
        if self.map.len() > 20_000 {
            self.map.clear();
        }
        changed || any_busy
    }

    pub fn invalidate(&mut self, p: &Path) {
        self.map.remove(p);
    }

    pub fn any_busy_visible(&self) -> bool {
        self.map.values().any(|(s, _)| s.busy())
    }
}

/// Durum rozetini çizer (merkez, yarıçap). Gezgin'deki simgelere benzer:
/// bulut = yalnızca çevrimiçi, yeşil çerçeveli onay = bu cihazda, dolu yeşil onay =
/// her zaman bu cihazda, mavi oklar = eşitleniyor, kırmızı = hata.
pub fn paint_badge(p: &egui::Painter, c: Pos2, r: f32, st: CloudState, dark: bool, has_icons: bool) {
    let green = if dark { Color32::from_rgb(108, 203, 95) } else { Color32::from_rgb(16, 124, 16) };
    let blue = if dark { Color32::from_rgb(96, 205, 255) } else { Color32::from_rgb(0, 103, 192) };
    let bg = if dark { Color32::from_rgb(32, 32, 32) } else { Color32::WHITE };
    let icon = |ch: char, fallback: &str, size: f32, color: Color32| {
        let (t, f) = if has_icons {
            (ch.to_string(), FontId::new(size, egui::FontFamily::Name("icons".into())))
        } else {
            (fallback.to_string(), FontId::proportional(size))
        };
        p.text(c, egui::Align2::CENTER_CENTER, t, f, color);
    };
    match st {
        CloudState::OnlineOnly => icon('\u{E753}', "☁", r * 2.0, blue),
        CloudState::Local => {
            p.circle_filled(c, r, bg);
            p.circle_stroke(c, r - 0.75, Stroke::new(1.5_f32, green));
            icon('\u{E73E}', "✓", r * 1.1, green);
        }
        CloudState::Pinned => {
            p.circle_filled(c, r, green);
            icon('\u{E73E}', "✓", r * 1.1, Color32::WHITE);
        }
        CloudState::Syncing | CloudState::PendingUpload | CloudState::PendingDownload => {
            p.circle_filled(c, r, bg);
            icon('\u{E895}', "⟳", r * 1.5, blue);
        }
        CloudState::Error => {
            p.circle_filled(c, r, Color32::from_rgb(196, 43, 28));
            icon('\u{E711}', "✕", r * 1.0, Color32::WHITE);
        }
        CloudState::Warning => icon('\u{E7BA}', "!", r * 1.8, Color32::from_rgb(234, 162, 0)),
        CloudState::Excluded => icon('\u{E733}', "⊘", r * 1.6, Color32::GRAY),
    }
}
