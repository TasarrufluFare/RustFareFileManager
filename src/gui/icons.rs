//! Arka planda Windows kabuğundan simge ve küçük resim yükleyen önbellek.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};

use eframe::egui;

use crate::engine::fsops::Entry;

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub enum IconKey {
    /// Uzantıya göre genel simge.
    Ext { ext: String, dir: bool },
    /// Dosyanın kendi simgesi (exe, lnk, özel klasör...).
    PathIcon { path: PathBuf, size: u32 },
    /// Küçük resim (resim, video, belge önizlemesi).
    Thumb { path: PathBuf, size: u32 },
}

type Job = IconKey;
type Done = (IconKey, Option<egui::ColorImage>);

struct Queue {
    stack: Mutex<Vec<Job>>,
    cv: Condvar,
}

pub struct IconCache {
    textures: HashMap<IconKey, Option<egui::TextureHandle>>,
    pending: HashSet<IconKey>,
    queue: Arc<Queue>,
    rx: Receiver<Done>,
    path_count: usize,
}

fn needs_own_icon(e: &Entry) -> bool {
    e.is_dir
        || e.ext.is_empty()
        || matches!(e.ext.as_str(), "exe" | "lnk" | "ico" | "url" | "cur" | "ani" | "msc" | "appref-ms" | "scr" | "cpl")
}

impl IconCache {
    pub fn new(ctx: &egui::Context) -> Self {
        let queue = Arc::new(Queue { stack: Mutex::new(Vec::new()), cv: Condvar::new() });
        let (tx, rx) = channel::<Done>();
        for i in 0..3 {
            let q = queue.clone();
            let tx: Sender<Done> = tx.clone();
            let ctx = ctx.clone();
            std::thread::Builder::new()
                .name(format!("icons-{i}"))
                .spawn(move || {
                    crate::platform::win::com_init_sta();
                    loop {
                        let job = {
                            let mut st = q.stack.lock().unwrap();
                            while st.is_empty() {
                                st = q.cv.wait(st).unwrap();
                            }
                            st.pop().unwrap()
                        };
                        let img = load(&job);
                        if tx.send((job, img)).is_err() {
                            break;
                        }
                        ctx.request_repaint();
                    }
                })
                .ok();
        }
        Self { textures: HashMap::new(), pending: HashSet::new(), queue, rx, path_count: 0 }
    }

    /// Bir öğe için uygun anahtar.
    pub fn key_for(e: &Entry, size: f32, thumbs: bool) -> IconKey {
        // Klasörlerde küçük resim değil simge kullanılır (Windows 10'da klasör küçük resimleri
        // beyaz zeminli kare olarak geliyordu).
        if size >= 40.0 && (!thumbs || e.is_dir) {
            return IconKey::PathIcon { path: e.path.clone(), size: if size <= 64.0 { 48 } else { 256 } };
        }
        if size >= 40.0 {
            // Ekranda gösterilen boyutun ~2 katı: yüksek DPI ve PDF/belge önizlemeleri net kalsın.
            let s = if size <= 64.0 {
                128
            } else if size <= 128.0 {
                256
            } else {
                384
            };
            return IconKey::Thumb { path: e.path.clone(), size: s };
        }
        if needs_own_icon(e) {
            IconKey::PathIcon { path: e.path.clone(), size: 32 }
        } else {
            IconKey::Ext { ext: e.ext.clone(), dir: false }
        }
    }

    pub fn get(&mut self, key: &IconKey) -> Option<egui::TextureId> {
        if let Some(t) = self.textures.get(key) {
            return t.as_ref().map(|t| t.id());
        }
        if self.pending.insert(key.clone()) {
            let mut st = self.queue.stack.lock().unwrap();
            st.push(key.clone());
            // Çok uzun kuyrukta en eski istekleri bırak.
            if st.len() > 600 {
                let drop: Vec<_> = st.drain(..200).collect();
                for k in drop {
                    self.pending.remove(&k);
                }
            }
            self.queue.cv.notify_one();
        }
        None
    }

    pub fn entry_icon(&mut self, e: &Entry, size: f32, thumbs: bool) -> Option<egui::TextureId> {
        let key = Self::key_for(e, size, thumbs);
        if let Some(t) = self.get(&key) {
            return Some(t);
        }
        // Yüklenirken uzantı simgesine düş.
        if !matches!(key, IconKey::Ext { .. }) {
            let fallback = if e.is_dir {
                IconKey::Ext { ext: String::new(), dir: true }
            } else {
                IconKey::Ext { ext: e.ext.clone(), dir: false }
            };
            return self.get(&fallback);
        }
        None
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok((key, img)) = self.rx.try_recv() {
            self.pending.remove(&key);
            let tex = img.map(|img| {
                ctx.load_texture(format!("{key:?}"), img, egui::TextureOptions::LINEAR)
            });
            if !matches!(key, IconKey::Ext { .. }) {
                self.path_count += 1;
            }
            self.textures.insert(key, tex);
        }
        // Bellek sınırı: çok sayıda yol tabanlı simge biriktiyse temizle.
        if self.path_count > 1200 {
            self.textures.retain(|k, _| matches!(k, IconKey::Ext { .. }));
            self.path_count = 0;
        }
    }

    /// Bir yolun önbelleğe alınmış simge/küçük resimlerini geçersiz kılar.
    pub fn invalidate(&mut self, path: &Path) {
        self.textures.retain(|k, _| match k {
            IconKey::PathIcon { path: p, .. } | IconKey::Thumb { path: p, .. } => p != path,
            _ => true,
        });
    }
}

fn load(key: &IconKey) -> Option<egui::ColorImage> {
    let (w, h, px) = match key {
        IconKey::Ext { ext, dir } => crate::platform::win::ext_icon(ext, *dir, true)?,
        IconKey::PathIcon { path, size } => crate::platform::win::shell_image(path, *size as i32, true)
            // Hâlâ alınamadıysa boş bırakmak yerine genel klasör simgesi
            .or_else(|| if path.is_dir() || path.to_string_lossy().starts_with("::") { crate::platform::win::ext_icon("", true, true) } else { None })?,
        IconKey::Thumb { path, size } => crate::platform::win::shell_image(path, *size as i32, false)?,
    };
    Some(egui::ColorImage::from_rgba_premultiplied([w, h], &px))
}
