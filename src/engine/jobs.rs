//! Arka plan işleri (kopyala, taşı, sil, sıkıştır...) ve geri al/yinele.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Instant;

use eframe::egui;

use crate::engine::fsops::{self, Conflict, Progress, TransferMode};

/// Geri alınabilir bir işlem. Her varyant "nasıl geri alınacağını" tanımlar.
#[derive(Clone, Debug)]
pub enum UndoAction {
    /// (eski, yeni) — geri alırken yeni → eski olarak yeniden adlandırılır.
    Rename(Vec<(PathBuf, PathBuf)>),
    /// (kaynak, hedef) — geri alırken hedef → kaynak taşınır.
    Move(Vec<(PathBuf, PathBuf)>),
    /// Oluşturulan/kopyalanan öğeler — geri alırken Geri Dönüşüm Kutusu'na gönderilir.
    Retrash(Vec<PathBuf>),
    /// Geri Dönüşüm Kutusu'na gönderilen öğeler — geri alırken geri yüklenir.
    Restore(Vec<PathBuf>),
}

impl UndoAction {
    pub fn describe(&self) -> String {
        match self {
            UndoAction::Rename(v) => format!("Yeniden adlandırma ({} öğe)", v.len()),
            UndoAction::Move(v) => format!("Taşıma ({} öğe)", v.len()),
            UndoAction::Retrash(v) => format!("Oluşturma/kopyalama ({} öğe)", v.len()),
            UndoAction::Restore(v) => format!("Silme ({} öğe)", v.len()),
        }
    }
}

pub struct JobOutput {
    pub errors: Vec<String>,
    pub undo: Option<UndoAction>,
    /// İş bittiğinde seçilecek öğeler.
    pub select: Vec<PathBuf>,
    /// Geri Dönüşüm Kutusu görünümü yenilenmeli mi?
    pub bin_changed: bool,
    /// Geri al/yinele işiyse, tersine çevrilmiş eylem hangi yığına gidecek.
    pub redo_kind: RedoKind,
    /// Kes/yapıştır sonrası pano temizlensin mi?
    pub clear_clipboard: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RedoKind {
    /// Normal işlem: `undo` geri al yığınına eklenir, yinele yığını temizlenir.
    Normal,
    /// Geri alma işlemi: `undo` (tersi) yinele yığınına eklenir.
    FromUndo,
    /// Yineleme işlemi: `undo` geri al yığınına eklenir (yinele yığını korunur).
    FromRedo,
}

impl JobOutput {
    pub fn new() -> Self {
        Self {
            errors: Vec::new(),
            undo: None,
            select: Vec::new(),
            bin_changed: false,
            redo_kind: RedoKind::Normal,
            clear_clipboard: false,
        }
    }
}

pub struct Job {
    pub id: u64,
    pub title: String,
    pub progress: Arc<Progress>,
    pub started: Instant,
}

pub struct Jobs {
    pub active: Vec<Job>,
    tx: Sender<(u64, JobOutput)>,
    rx: Receiver<(u64, JobOutput)>,
    next: u64,
    ctx: egui::Context,
}

impl Jobs {
    pub fn new(ctx: &egui::Context) -> Self {
        let (tx, rx) = channel();
        Self { active: Vec::new(), tx, rx, next: 1, ctx: ctx.clone() }
    }

    pub fn spawn(&mut self, title: impl Into<String>, f: impl FnOnce(&Progress) -> JobOutput + Send + 'static) {
        let id = self.next;
        self.next += 1;
        let progress = Progress::new();
        let p2 = progress.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let out = f(&p2);
            let _ = tx.send((id, out));
            ctx.request_repaint();
        });
        self.active.push(Job { id, title: title.into(), progress, started: Instant::now() });
    }

    pub fn poll(&mut self) -> Vec<JobOutput> {
        let mut out = Vec::new();
        while let Ok((id, o)) = self.rx.try_recv() {
            self.active.retain(|j| j.id != id);
            out.push(o);
        }
        out
    }

    pub fn busy(&self) -> bool {
        !self.active.is_empty()
    }
}

// ---------------------------------------------------------------------------
// İş gövdeleri

pub fn do_transfer(
    sources: Vec<PathBuf>,
    dest: PathBuf,
    mode: TransferMode,
    policy: Conflict,
    from_cut_clipboard: bool,
) -> impl FnOnce(&Progress) -> JobOutput + Send + 'static {
    move |p| {
        let mut out = JobOutput::new();
        let (plan, mut errors) = fsops::plan_transfer(&sources, &dest, mode, policy);
        let res = fsops::transfer(&plan, mode, policy, p);
        errors.extend(res.errors);
        out.errors = errors;
        out.select = res.done.iter().map(|(_, d)| d.clone()).collect();
        if !res.done.is_empty() {
            out.undo = Some(match mode {
                TransferMode::Copy => UndoAction::Retrash(res.done.iter().map(|(_, d)| d.clone()).collect()),
                TransferMode::Move => UndoAction::Move(res.done.clone()),
            });
        }
        out.clear_clipboard = from_cut_clipboard && mode == TransferMode::Move;
        out
    }
}

pub fn do_trash(paths: Vec<PathBuf>) -> impl FnOnce(&Progress) -> JobOutput + Send + 'static {
    move |p| {
        let mut out = JobOutput::new();
        p.total_items.store(paths.len() as u64, std::sync::atomic::Ordering::Relaxed);
        // Kutunun kabul etmeyeceği öğeler (Windows onları sormadan kalıcı silerdi) hiç silinmez.
        let mut paths = paths;
        paths.retain(|path| match crate::platform::fastrecycle::bin_refuses(path) {
            Some(why) => {
                out.errors.push(format!("{}: {why}; silinmedi. Kalıcı silmek için Shift+Delete kullanın.", path.display()));
                p.done_items.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                false
            }
            None => true,
        });
        // Önce tek adımlık hızlı yol (ADR 0009); emin olunamayanlar Windows'un motoruna kalır.
        let (mut trashed, rest) = crate::platform::fastrecycle::recycle(&paths);
        p.done_items.fetch_add(trashed.len() as u64, std::sync::atomic::Ordering::Relaxed);
        for path in &rest {
            if p.cancelled() {
                break;
            }
            p.set_current(path.display().to_string());
            match trash::delete(path) {
                Ok(()) => trashed.push(path.clone()),
                Err(e) => out.errors.push(format!("{}: {}", path.display(), e)),
            }
            p.done_items.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        if !trashed.is_empty() {
            out.undo = Some(UndoAction::Restore(trashed));
        }
        out.bin_changed = true;
        out
    }
}

/// Görüntüleri `imaging::TARGETS[target]` biçimine dönüştürür; her biri kaynağın yanına yeni adla yazılır
/// (var olan dosyanın üstüne asla yazılmaz). Geri al: oluşturulanlar kutuya.
pub fn do_convert(paths: Vec<PathBuf>, target: usize) -> impl FnOnce(&Progress) -> JobOutput + Send + 'static {
    move |p| {
        use crate::platform::imaging;
        crate::platform::win::com_init_sta();
        let mut out = JobOutput::new();
        let (_, ext, fmt) = imaging::TARGETS[target];
        p.total_items.store(paths.len() as u64, std::sync::atomic::Ordering::Relaxed);
        let mut made = Vec::new();
        for src in &paths {
            if p.cancelled() {
                break;
            }
            p.set_current(src.display().to_string());
            let (Some(dir), Some(stem)) = (src.parent(), src.file_stem()) else { continue };
            let dst = fsops::unique_path(dir, &format!("{}.{ext}", stem.to_string_lossy()), false);
            match imaging::convert(src, &dst, &fmt) {
                Ok(()) => made.push(dst),
                Err(e) => out.errors.push(format!("{}: {e}", src.display())),
            }
            p.done_items.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        if !made.is_empty() {
            out.undo = Some(UndoAction::Retrash(made));
        }
        out
    }
}

pub fn do_delete_permanently(paths: Vec<PathBuf>) -> impl FnOnce(&Progress) -> JobOutput + Send + 'static {
    move |p| {
        let mut out = JobOutput::new();
        out.errors = fsops::delete_permanently(&paths, p);
        out
    }
}

pub fn do_compress(paths: Vec<PathBuf>, zip_path: PathBuf) -> impl FnOnce(&Progress) -> JobOutput + Send + 'static {
    move |p| {
        let mut out = JobOutput::new();
        match fsops::compress_zip(&paths, &zip_path, p) {
            Ok(()) => {
                out.select = vec![zip_path.clone()];
                out.undo = Some(UndoAction::Retrash(vec![zip_path]));
            }
            Err(e) => out.errors.push(format!("Sıkıştırma başarısız: {e}")),
        }
        out
    }
}

pub fn do_extract(zip_path: PathBuf, dest: PathBuf) -> impl FnOnce(&Progress) -> JobOutput + Send + 'static {
    move |p| {
        let mut out = JobOutput::new();
        let name = zip_path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let r = if name.ends_with(".zip") { fsops::extract_zip(&zip_path, &dest, p) } else { fsops::extract_with_tar(&zip_path, &dest) };
        if r.is_err() {
            let _ = fsops::remove_any(&dest);
        }
        match r {
            Ok(()) => {
                out.select = vec![dest.clone()];
                out.undo = Some(UndoAction::Retrash(vec![dest]));
            }
            Err(e) => out.errors.push(format!("Ayıklama başarısız: {e}")),
        }
        out
    }
}

/// Geri Dönüşüm Kutusu'ndan, verilen özgün yollara ait en son silinen öğeleri geri yükler.
pub fn restore_paths(paths: &[PathBuf]) -> (Vec<PathBuf>, Vec<String>) {
    let mut errors = Vec::new();
    let items = match trash::os_limited::list() {
        Ok(i) => i,
        Err(e) => return (Vec::new(), vec![format!("Geri Dönüşüm Kutusu okunamadı: {e}")]),
    };
    let mut chosen = Vec::new();
    let mut restored = Vec::new();
    for p in paths {
        let best = items
            .iter()
            .filter(|it| fsops::same_path(&it.original_path(), p))
            .max_by_key(|it| it.time_deleted);
        match best {
            Some(it) => {
                chosen.push(it.clone());
                restored.push(p.clone());
            }
            None => errors.push(format!("{}: Geri Dönüşüm Kutusu'nda bulunamadı", p.display())),
        }
    }
    if !chosen.is_empty() {
        if let Err(e) = trash::os_limited::restore_all(chosen) {
            errors.push(format!("Geri yükleme hatası: {e}"));
            restored.retain(|p| p.exists());
        }
    }
    (restored, errors)
}

/// Bir geri al/yinele eylemini uygular ve tersini döndürür.
pub fn do_undo(action: UndoAction, kind: RedoKind) -> impl FnOnce(&Progress) -> JobOutput + Send + 'static {
    move |p| {
        let mut out = JobOutput::new();
        out.redo_kind = kind;
        match action {
            UndoAction::Rename(pairs) => {
                let mut inv = Vec::new();
                for (old, new) in pairs.iter().rev() {
                    match std::fs::rename(new, old) {
                        Ok(()) => inv.push((new.clone(), old.clone())),
                        Err(e) => out.errors.push(format!("{}: {}", new.display(), e)),
                    }
                }
                out.select = inv.iter().map(|(_, o)| o.clone()).collect();
                if !inv.is_empty() {
                    out.undo = Some(UndoAction::Rename(inv));
                }
            }
            UndoAction::Move(pairs) => {
                let mut inv = Vec::new();
                for (src, dst) in pairs.iter().rev() {
                    if src.exists() {
                        out.errors.push(format!("{}: özgün konumda aynı adlı bir öğe var", src.display()));
                        continue;
                    }
                    if let Some(parent) = src.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let plan = vec![(dst.clone(), Some(src.clone()))];
                    let r = fsops::transfer(&plan, TransferMode::Move, Conflict::Replace, p);
                    out.errors.extend(r.errors);
                    if !r.done.is_empty() {
                        inv.push((dst.clone(), src.clone()));
                    }
                }
                out.select = inv.iter().map(|(_, s)| s.clone()).collect();
                if !inv.is_empty() {
                    out.undo = Some(UndoAction::Move(inv));
                }
            }
            UndoAction::Retrash(paths) => {
                let r = do_trash(paths)(p);
                out.errors.extend(r.errors);
                out.undo = r.undo;
                out.bin_changed = true;
            }
            UndoAction::Restore(paths) => {
                let (restored, errs) = restore_paths(&paths);
                out.errors.extend(errs);
                out.select = restored.clone();
                if !restored.is_empty() {
                    out.undo = Some(UndoAction::Retrash(restored));
                }
                out.bin_changed = true;
            }
        }
        out
    }
}

pub fn zip_name_for(paths: &[PathBuf]) -> Option<PathBuf> {
    let first = paths.first()?;
    let dir = first.parent()?;
    let stem = if first.is_dir() {
        first.file_name()?.to_string_lossy().to_string()
    } else {
        first.file_stem()?.to_string_lossy().to_string()
    };
    Some(fsops::unique_path(dir, &format!("{stem}.zip"), false))
}

pub fn extract_dest_for(zip: &Path) -> Option<PathBuf> {
    let dir = zip.parent()?;
    let stem = fsops::archive_stem(&zip.file_name()?.to_string_lossy()).to_string();
    Some(fsops::unique_path(dir, &stem, true))
}
