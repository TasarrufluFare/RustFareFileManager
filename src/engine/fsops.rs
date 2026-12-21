//! Platformdan bağımsız dosya sistemi işlemleri: listeleme, kopyalama, taşıma,
//! silme, sıkıştırma, arama ve yardımcı biçimlendirme fonksiyonları.

use std::cmp::Ordering;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering as AO};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

pub const ATTR_READONLY: u32 = 0x1;
pub const ATTR_HIDDEN: u32 = 0x2;
pub const ATTR_SYSTEM: u32 = 0x4;
pub const ATTR_ARCHIVE: u32 = 0x20;

/// Bir klasördeki tek bir öğe.
#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub created: Option<SystemTime>,
    pub accessed: Option<SystemTime>,
    pub attrs: u32,
    pub is_link: bool,
    /// Küçük harfli uzantı (noktasız). Klasörlerde boş.
    pub ext: String,
    /// Dosya sistemi yolu olmayan sanal kabuk öğesi (Ağ'daki bilgisayar, Linux kökü...).
    /// Bu durumda `path` kabuk ayrıştırma adını tutar.
    pub virt: bool,
}

impl Entry {
    pub fn hidden(&self) -> bool {
        self.attrs & ATTR_HIDDEN != 0
    }
    pub fn system(&self) -> bool {
        self.attrs & ATTR_SYSTEM != 0
    }
    pub fn readonly(&self) -> bool {
        self.attrs & ATTR_READONLY != 0
    }
    /// Uzantı gizlenmiş görünen ad.
    pub fn display_name(&self, show_ext: bool) -> String {
        if show_ext || self.is_dir || self.ext.is_empty() {
            return self.name.clone();
        }
        match self.name.rfind('.') {
            Some(i) if i > 0 => self.name[..i].to_string(),
            _ => self.name.clone(),
        }
    }
}

fn attrs_of(md: &fs::Metadata) -> u32 {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        md.file_attributes()
    }
    #[cfg(not(windows))]
    {
        if md.permissions().readonly() {
            ATTR_READONLY
        } else {
            0
        }
    }
}

pub fn ext_of(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => name[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

pub fn entry_from_path(path: &Path) -> io::Result<Entry> {
    let lmd = fs::symlink_metadata(path)?;
    let is_link = lmd.file_type().is_symlink();
    let md = if is_link { fs::metadata(path).unwrap_or(lmd) } else { lmd };
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string_lossy().to_string());
    let is_dir = md.is_dir();
    Ok(Entry {
        ext: if is_dir { String::new() } else { ext_of(&name) },
        path: path.to_path_buf(),
        name,
        is_dir,
        size: if is_dir { 0 } else { md.len() },
        modified: md.modified().ok(),
        created: md.created().ok(),
        accessed: md.accessed().ok(),
        attrs: attrs_of(&md),
        is_link,
        virt: false,
    })
}

/// Klasör içeriğini okur. Gizli/sistem filtrelemesi burada yapılmaz.
pub fn read_dir(path: &Path) -> io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    for de in fs::read_dir(path)? {
        let Ok(de) = de else { continue };
        let name = de.file_name().to_string_lossy().into_owned();
        let p = de.path();
        // Windows'ta DirEntry::metadata, FindNextFile'ın döndürdüğü veriyi kullanır:
        // öğe başına ek bir dosya açma/sorgu gerekmez.
        let md = match de.metadata() {
            Ok(m) if !m.file_type().is_symlink() => m,
            _ => {
                match entry_from_path(&p) {
                    Ok(e) => out.push(e),
                    Err(_) => out.push(Entry {
                        ext: ext_of(&name),
                        path: p,
                        name,
                        is_dir: false,
                        size: 0,
                        modified: None,
                        created: None,
                        accessed: None,
                        attrs: 0,
                        is_link: false,
                        virt: false,
                    }),
                }
                continue;
            }
        };
        let is_dir = md.is_dir();
        out.push(Entry {
            ext: if is_dir { String::new() } else { ext_of(&name) },
            path: p,
            name,
            is_dir,
            size: if is_dir { 0 } else { md.len() },
            modified: md.modified().ok(),
            created: md.created().ok(),
            accessed: md.accessed().ok(),
            attrs: attrs_of(&md),
            is_link: false,
            virt: false,
        });
    }
    Ok(out)
}

/// Gizli/korunan öğe filtresi.
pub fn visible(e: &Entry, show_hidden: bool, show_protected: bool) -> bool {
    if e.hidden() && e.system() {
        return show_protected;
    }
    if e.hidden() || e.name.starts_with('$') && e.system() {
        return show_hidden;
    }
    true
}

// ----------------------------------------------------------------------------
// Sıralama

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SortKey {
    Name,
    Modified,
    Type,
    Size,
    Created,
}

/// Doğal sıralama anahtarı (küçük harfli karakterler).
pub fn natural_key(s: &str) -> Vec<char> {
    s.chars().flat_map(|c| c.to_lowercase()).collect()
}

/// Windows Gezgini'ndeki gibi "doğal" karşılaştırma (dosya2 < dosya10).
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    natural_cmp_keys(&natural_key(a), &natural_key(b))
}

/// Önceden hesaplanmış anahtarlarla bellek ayırmadan doğal karşılaştırma.
pub fn natural_cmp_keys(a: &[char], b: &[char]) -> Ordering {
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let (si, sj) = (i, j);
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            // Baştaki sıfırları atla, sonra uzunluk ve basamak basamak karşılaştır.
            let mut x = si;
            while x + 1 < i && a[x] == '0' {
                x += 1;
            }
            let mut y = sj;
            while y + 1 < j && b[y] == '0' {
                y += 1;
            }
            let o = (i - x).cmp(&(j - y)).then_with(|| a[x..i].cmp(&b[y..j]));
            if o != Ordering::Equal {
                return o;
            }
        } else {
            let o = a[i].cmp(&b[j]);
            if o != Ordering::Equal {
                return o;
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn sort_entries(v: &mut Vec<Entry>, key: SortKey, ascending: bool, type_name: &dyn Fn(&Entry) -> String) {
    sort_entries_ext(v, key, ascending, true, type_name)
}

pub fn sort_entries_ext(v: &mut Vec<Entry>, key: SortKey, ascending: bool, folders_first: bool, type_name: &dyn Fn(&Entry) -> String) {
    // Karşılaştırma anahtarlarını öğe başına bir kez hesapla (n log n bellek ayırma yerine n).
    let names: Vec<Vec<char>> = v.iter().map(|e| natural_key(&e.name)).collect();
    let types: Vec<Vec<char>> = if key == SortKey::Type { v.iter().map(|e| natural_key(&type_name(e))).collect() } else { Vec::new() };
    let mut idx: Vec<usize> = (0..v.len()).collect();
    idx.sort_by(|&x, &y| {
        let (a, b) = (&v[x], &v[y]);
        // Klasörler artan sıralamada önce, azalan sıralamada sonra gelir.
        let dirs = b.is_dir.cmp(&a.is_dir);
        if folders_first && dirs != Ordering::Equal {
            return if ascending { dirs } else { dirs.reverse() };
        }
        let o = match key {
            SortKey::Name => natural_cmp_keys(&names[x], &names[y]),
            SortKey::Modified => a.modified.cmp(&b.modified),
            SortKey::Created => a.created.cmp(&b.created),
            SortKey::Size => a.size.cmp(&b.size),
            SortKey::Type => natural_cmp_keys(&types[x], &types[y]),
        }
        .then_with(|| natural_cmp_keys(&names[x], &names[y]));
        if ascending {
            o
        } else {
            o.reverse()
        }
    });
    let mut tmp: Vec<Option<Entry>> = std::mem::take(v).into_iter().map(Some).collect();
    *v = idx.into_iter().map(|i| tmp[i].take().unwrap()).collect();
}

// ----------------------------------------------------------------------------
// Gruplama (Gezgin'deki "Grupla")

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum GroupBy {
    #[default]
    None,
    Name,
    Modified,
    Created,
    Type,
    Size,
}

impl GroupBy {
    pub const ALL: [GroupBy; 6] = [GroupBy::None, GroupBy::Name, GroupBy::Modified, GroupBy::Created, GroupBy::Type, GroupBy::Size];
    pub fn label(self) -> &'static str {
        match self {
            GroupBy::None => "(Yok)",
            GroupBy::Name => "Ad",
            GroupBy::Modified => "Değiştirme tarihi",
            GroupBy::Created => "Oluşturma tarihi",
            GroupBy::Type => "Tür",
            GroupBy::Size => "Boyut",
        }
    }
}

/// Tarih kategorisi: Bugün, Dün, Bu hafta başlarında, Geçen hafta, Bu ay başlarında,
/// Geçen ay, Bu yıl başlarında, Çok uzun zaman önce.
pub fn date_category(t: Option<SystemTime>, today: chrono::NaiveDate) -> (usize, &'static str) {
    use chrono::Datelike;
    let Some(t) = t else { return (8, "Belirtilmemiş") };
    let d = chrono::DateTime::<chrono::Local>::from(t).date_naive();
    let days = (today - d).num_days();
    if days <= 0 {
        return (0, "Bugün");
    }
    if days == 1 {
        return (1, "Dün");
    }
    let w = today.weekday().num_days_from_monday() as i64; // hafta Pazartesi başlar
    if days <= w {
        return (2, "Bu hafta başlarında");
    }
    if days <= w + 7 {
        return (3, "Geçen hafta");
    }
    if d.year() == today.year() && d.month() == today.month() {
        return (4, "Bu ay başlarında");
    }
    let (ly, lm) = if today.month() == 1 { (today.year() - 1, 12) } else { (today.year(), today.month() - 1) };
    if d.year() == ly && d.month() == lm {
        return (5, "Geçen ay");
    }
    if d.year() == today.year() {
        return (6, "Bu yıl başlarında");
    }
    (7, "Çok uzun zaman önce")
}

/// Bir öğenin grubu: (sıra, başlık). Aynı sıra + başlık aynı grubu oluşturur.
pub fn group_of(e: &Entry, by: GroupBy, today: chrono::NaiveDate, type_name: &dyn Fn(&Entry) -> String) -> (usize, String) {
    match by {
        GroupBy::None => (0, String::new()),
        GroupBy::Name => {
            let c = e.name.chars().next().unwrap_or(' ');
            if c.is_ascii_digit() {
                (0, "0 – 9".into())
            } else if c.is_alphabetic() {
                let u: String = c.to_uppercase().collect();
                (1 + u.chars().next().map(|x| x as usize).unwrap_or(0), u)
            } else {
                (usize::MAX, "Diğer".into())
            }
        }
        GroupBy::Modified => {
            let (r, l) = date_category(e.modified, today);
            (r, l.into())
        }
        GroupBy::Created => {
            let (r, l) = date_category(e.created, today);
            (r, l.into())
        }
        GroupBy::Type => (0, if e.is_dir { "Dosya klasörü".into() } else { type_name(e) }),
        GroupBy::Size => {
            if e.is_dir {
                return (0, "Klasörler".into());
            }
            const KB: u64 = 1024;
            const MB: u64 = 1024 * KB;
            const GB: u64 = 1024 * MB;
            match e.size {
                0 => (1, "Boş (0 bayt)".into()),
                s if s <= 16 * KB => (2, "Çok küçük (0 – 16 KB)".into()),
                s if s <= MB => (3, "Küçük (16 KB – 1 MB)".into()),
                s if s <= 128 * MB => (4, "Orta (1 – 128 MB)".into()),
                s if s <= GB => (5, "Büyük (128 MB – 1 GB)".into()),
                s if s <= 4 * GB => (6, "Çok büyük (1 – 4 GB)".into()),
                _ => (7, "Devasa (4 GB üzeri)".into()),
            }
        }
    }
}

// ----------------------------------------------------------------------------
// Ad doğrulama ve benzersiz ad üretimi

const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
    "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

pub fn validate_name(name: &str) -> Result<(), String> {
    let t = name.trim();
    if t.is_empty() {
        return Err("Ad boş olamaz.".into());
    }
    if let Some(c) = name.chars().find(|c| r#"\/:*?"<>|"#.contains(*c) || (*c as u32) < 32) {
        return Err(format!("Dosya adı şu karakterleri içeremez: \\ / : * ? \" < > |  (bulunan: '{c}')"));
    }
    if name == "." || name == ".." {
        return Err("Bu ad kullanılamaz.".into());
    }
    let stem = t.split('.').next().unwrap_or("").to_uppercase();
    if RESERVED.contains(&stem.as_str()) {
        return Err(format!("'{t}' Windows tarafından ayrılmış bir addır."));
    }
    if name.len() > 255 {
        return Err("Ad çok uzun (en fazla 255 karakter).".into());
    }
    Ok(())
}

/// Windows ad karşılaştırması büyük/küçük harf duyarsızdır.
fn exists_ci(p: &Path) -> bool {
    p.exists() || fs::symlink_metadata(p).is_ok()
}

fn split_name(name: &str, is_dir: bool) -> (String, String) {
    if is_dir {
        return (name.to_string(), String::new());
    }
    match name.rfind('.') {
        Some(i) if i > 0 => (name[..i].to_string(), name[i..].to_string()),
        _ => (name.to_string(), String::new()),
    }
}

/// `ad (2).uzantı`, `ad (3).uzantı` ... biçiminde boş bir ad bulur.
pub fn unique_path(dir: &Path, name: &str, is_dir: bool) -> PathBuf {
    let first = dir.join(name);
    if !exists_ci(&first) {
        return first;
    }
    let (stem, ext) = split_name(name, is_dir);
    for n in 2.. {
        let p = dir.join(format!("{stem} ({n}){ext}"));
        if !exists_ci(&p) {
            return p;
        }
    }
    unreachable!()
}

/// Aynı klasöre yapıştırırken: `ad - Kopya.uzantı`, `ad - Kopya (2).uzantı`.
pub fn copy_path(dir: &Path, name: &str, is_dir: bool) -> PathBuf {
    let (stem, ext) = split_name(name, is_dir);
    let base = format!("{stem} - Kopya{ext}");
    unique_path(dir, &base, is_dir)
}

// ----------------------------------------------------------------------------
// İlerleme ve iptal

#[derive(Default)]
pub struct Progress {
    pub total_bytes: AtomicU64,
    pub done_bytes: AtomicU64,
    pub total_items: AtomicU64,
    pub done_items: AtomicU64,
    pub cancel: AtomicBool,
    pub current: Mutex<String>,
}

impl Progress {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
    pub fn cancelled(&self) -> bool {
        self.cancel.load(AO::Relaxed)
    }
    pub fn set_current(&self, s: impl Into<String>) {
        if let Ok(mut c) = self.current.lock() {
            *c = s.into();
        }
    }
    pub fn fraction(&self) -> f32 {
        let tb = self.total_bytes.load(AO::Relaxed);
        if tb > 0 {
            return (self.done_bytes.load(AO::Relaxed) as f64 / tb as f64).min(1.0) as f32;
        }
        let ti = self.total_items.load(AO::Relaxed);
        if ti > 0 {
            return (self.done_items.load(AO::Relaxed) as f64 / ti as f64).min(1.0) as f32;
        }
        0.0
    }
}

fn cancelled_err() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "İşlem iptal edildi")
}

/// Klasör boyutunu, dosya ve klasör sayısını hesaplar.
pub fn tree_stats(path: &Path, cancel: Option<&AtomicBool>) -> (u64, u64, u64) {
    let (mut bytes, mut files, mut dirs) = (0u64, 0u64, 0u64);
    match fs::symlink_metadata(path) {
        Ok(md) if md.is_dir() => {
            for e in walkdir::WalkDir::new(path).min_depth(1).into_iter().flatten() {
                if cancel.is_some_and(|c| c.load(AO::Relaxed)) {
                    break;
                }
                if e.file_type().is_dir() {
                    dirs += 1;
                } else {
                    files += 1;
                    bytes += e.metadata().map(|m| m.len()).unwrap_or(0);
                }
            }
        }
        Ok(md) => {
            files = 1;
            bytes = md.len();
        }
        Err(_) => {}
    }
    (bytes, files, dirs)
}

// ----------------------------------------------------------------------------
// Kopyalama / taşıma

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conflict {
    /// Hedefteki dosyanın üzerine yaz (klasörleri birleştir).
    Replace,
    /// Hedefte varsa atla (klasörleri birleştir).
    Skip,
    /// Yeni bir ad ver: `ad (2).uzantı`.
    KeepBoth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferMode {
    Copy,
    Move,
}

#[derive(Default, Debug)]
pub struct TransferOutcome {
    /// (kaynak, hedef) çiftleri — üst düzey öğeler.
    pub done: Vec<(PathBuf, PathBuf)>,
    pub errors: Vec<String>,
}

/// Kaynakları `dest_dir` içine aktarmak için üst düzey hedef yolları hesaplar.
/// Dönen listede `None` hedef, öğenin atlanacağını belirtir.
pub fn plan_transfer(
    sources: &[PathBuf],
    dest_dir: &Path,
    mode: TransferMode,
    policy: Conflict,
) -> (Vec<(PathBuf, Option<PathBuf>)>, Vec<String>) {
    let mut plan = Vec::new();
    let mut errors = Vec::new();
    for src in sources {
        let Some(name) = src.file_name() else {
            errors.push(format!("{}: geçersiz kaynak", src.display()));
            continue;
        };
        let name = name.to_string_lossy().to_string();
        let is_dir = src.is_dir();
        if is_dir && is_inside(dest_dir, src) {
            errors.push(format!(
                "'{name}': Hedef klasör, kaynak klasörün bir alt klasörü (veya kendisi)."
            ));
            continue;
        }
        let same_dir = src.parent().is_some_and(|p| same_path(p, dest_dir));
        let dst = if same_dir {
            match mode {
                TransferMode::Copy => Some(copy_path(dest_dir, &name, is_dir)),
                TransferMode::Move => None, // aynı yere taşımak: işlem yok
            }
        } else {
            let d = dest_dir.join(&name);
            if exists_ci(&d) {
                match policy {
                    Conflict::KeepBoth => Some(unique_path(dest_dir, &name, is_dir)),
                    Conflict::Skip if !is_dir => None,
                    _ => Some(d),
                }
            } else {
                Some(d)
            }
        };
        plan.push((src.clone(), dst));
    }
    (plan, errors)
}

pub fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        let s = p.to_string_lossy().replace('/', "\\").to_lowercase();
        s.trim_end_matches('\\').to_string()
    };
    norm(a) == norm(b)
}

/// `child` yolu `parent` ile aynı veya onun içinde mi?
pub fn is_inside(child: &Path, parent: &Path) -> bool {
    let c = child.to_string_lossy().replace('/', "\\").to_lowercase();
    let p = parent.to_string_lossy().replace('/', "\\").to_lowercase();
    let p = p.trim_end_matches('\\');
    c == p || c.starts_with(&format!("{p}\\"))
}

/// Konflikt politikası uygulanmış bir plan için gerçek aktarımı yapar.
pub fn transfer(
    plan: &[(PathBuf, Option<PathBuf>)],
    mode: TransferMode,
    policy: Conflict,
    progress: &Progress,
) -> TransferOutcome {
    let mut out = TransferOutcome::default();
    // Toplam boyutu hesapla (taşımada aynı birimde yeniden adlandırma hızlıdır, yine de say).
    let mut total = 0u64;
    let mut items = 0u64;
    for (src, dst) in plan {
        if dst.is_some() {
            let (b, f, d) = tree_stats(src, Some(&progress.cancel));
            total += b;
            items += f + d + 1;
        }
    }
    progress.total_bytes.store(total, AO::Relaxed);
    progress.total_items.store(items, AO::Relaxed);

    if mode == TransferMode::Copy {
        // Bütün seçim tek iş havuzunda: bir klasördeki 5.000 seçili dosya da paralel kopyalanır.
        let pairs: Vec<(&Path, &Path)> = plan.iter().filter_map(|(s, d)| d.as_deref().map(|d| (s.as_path(), d))).collect();
        for ((src, dst), r) in pairs.iter().zip(copy_many(&pairs, policy, progress)) {
            match r {
                Ok(()) => out.done.push((src.to_path_buf(), dst.to_path_buf())),
                Err(e) => out.errors.push(format!("{}: {}", src.display(), e)),
            }
        }
        if progress.cancelled() {
            out.errors.push("İşlem kullanıcı tarafından iptal edildi.".into());
        }
        return out;
    }
    for (src, dst) in plan {
        if progress.cancelled() {
            out.errors.push("İşlem kullanıcı tarafından iptal edildi.".into());
            break;
        }
        let Some(dst) = dst else { continue };
        let res = match mode {
            TransferMode::Copy => copy_tree(src, dst, policy, progress),
            TransferMode::Move => move_tree(src, dst, policy, progress),
        };
        match res {
            Ok(()) => out.done.push((src.clone(), dst.clone())),
            Err(e) => out.errors.push(format!("{}: {}", src.display(), e)),
        }
    }
    out
}

#[cfg(windows)]
fn copy_file_progress(src: &Path, dst: &Path, progress: &Progress) -> io::Result<()> {
    use std::cell::Cell;
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use windows::core::{BOOL, PCWSTR};
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{
        CopyFileExW, COPYFILE_FLAGS, COPYPROGRESSROUTINE_PROGRESS, LPPROGRESS_ROUTINE_CALLBACK_REASON, PROGRESS_CANCEL,
        PROGRESS_CONTINUE,
    };

    struct Ctx<'a> {
        progress: &'a Progress,
        last: Cell<u64>,
    }

    unsafe extern "system" fn cb(
        _total: i64,
        transferred: i64,
        _stream_size: i64,
        _stream_done: i64,
        _stream: u32,
        _reason: LPPROGRESS_ROUTINE_CALLBACK_REASON,
        _src: HANDLE,
        _dst: HANDLE,
        data: *const c_void,
    ) -> COPYPROGRESSROUTINE_PROGRESS {
        let ctx = unsafe { &*(data as *const Ctx) };
        let t = transferred.max(0) as u64;
        let delta = t.saturating_sub(ctx.last.get());
        ctx.last.set(t);
        ctx.progress.done_bytes.fetch_add(delta, AO::Relaxed);
        if ctx.progress.cancelled() {
            PROGRESS_CANCEL
        } else {
            PROGRESS_CONTINUE
        }
    }

    progress.set_current(src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
    if dst.exists() {
        clear_readonly(dst);
    }
    let w = |p: &Path| -> Vec<u16> { p.as_os_str().encode_wide().chain(Some(0)).collect() };
    let (ws, wd) = (w(src), w(dst));
    let ctx = Ctx { progress, last: Cell::new(0) };
    // İşletim sisteminin kopyalama motoru: öznitelikleri, tarihleri ve alternatif
    // veri akışlarını korur; ağ paylaşımlarında sunucu tarafı kopyalamayı kullanır.
    let r = unsafe {
        CopyFileExW(
            PCWSTR(ws.as_ptr()),
            PCWSTR(wd.as_ptr()),
            Some(cb),
            Some(&ctx as *const Ctx as *const c_void),
            None::<*mut BOOL>,
            COPYFILE_FLAGS(0),
        )
    };
    match r {
        Ok(()) => {
            progress.done_items.fetch_add(1, AO::Relaxed);
            Ok(())
        }
        Err(_) if progress.cancelled() => Err(cancelled_err()),
        Err(e) => Err(io::Error::from_raw_os_error((e.code().0 & 0xFFFF) as i32)),
    }
}

#[cfg(not(windows))]
fn copy_file_progress(src: &Path, dst: &Path, progress: &Progress) -> io::Result<()> {
    progress.set_current(src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
    if dst.exists() {
        clear_readonly(dst);
    }
    let n = fs::copy(src, dst)?;
    progress.done_bytes.fetch_add(n, AO::Relaxed);
    progress.done_items.fetch_add(1, AO::Relaxed);
    Ok(())
}

// ----------------------------------------------------------------------------
// Paralel kopya (ADR 0010). Fikir rustyfiles `fastcopy.rs`'den (MIT, Özer Güzel; bkz. THIRD_PARTY_NOTICES.md):
// klasörler önce oluşturulur, dosyalar birkaç iş parçacığında kopyalanır; büyükler önce başlar, küçükler klasörlere
// dağıtılır (aynı klasöre yazan iş parçacıkları onun kilidini bekler); dönen diskte tek iş parçacığı.

/// Bu boyuttan büyük dosyalar önce başlar (hızı onlar belirler, küçükler aradaki boşluğu doldurur).
const BIG_FILE: u64 = 8 << 20;

struct CopyJob {
    src: PathBuf,
    dst: PathBuf,
    size: u64,
    /// Hangi üst düzey öğeye ait.
    top: usize,
}

/// `src` ağacını `dst` altına hazırlar: klasörleri oluşturur, çakışma kuralını uygular ve dosya işlerini toplar.
fn collect_copy(top: usize, src: &Path, dst: &Path, policy: Conflict, progress: &Progress, jobs: &mut Vec<CopyJob>) -> io::Result<()> {
    if progress.cancelled() {
        return Err(cancelled_err());
    }
    let md = fs::symlink_metadata(src)?;
    if md.is_dir() {
        if dst.exists() && !dst.is_dir() {
            if policy == Conflict::Skip {
                return Ok(());
            }
            remove_any(dst)?;
        }
        fs::create_dir_all(dst)?;
        progress.done_items.fetch_add(1, AO::Relaxed);
        for de in fs::read_dir(src)? {
            let de = de?;
            collect_copy(top, &de.path(), &dst.join(de.file_name()), policy, progress, jobs)?;
        }
        return Ok(());
    }
    if dst.exists() {
        if policy == Conflict::Skip {
            progress.done_bytes.fetch_add(md.len(), AO::Relaxed);
            return Ok(());
        }
        if dst.is_dir() {
            remove_any(dst)?;
        }
    }
    jobs.push(CopyJob { src: src.to_path_buf(), dst: dst.to_path_buf(), size: md.len(), top });
    Ok(())
}

/// Büyükler (büyükten küçüğe) önce, sonra küçükler hedef klasörlerine sırayla dağıtılarak.
fn order_jobs(jobs: Vec<CopyJob>) -> Vec<CopyJob> {
    let (mut big, small): (Vec<CopyJob>, Vec<CopyJob>) = jobs.into_iter().partition(|j| j.size >= BIG_FILE);
    big.sort_by_key(|j| std::cmp::Reverse(j.size));
    let mut folders: Vec<std::collections::VecDeque<CopyJob>> = Vec::new();
    let mut at: std::collections::HashMap<PathBuf, usize> = Default::default();
    for j in small {
        let parent = j.dst.parent().map(Path::to_path_buf).unwrap_or_default();
        let ix = *at.entry(parent).or_insert_with(|| {
            folders.push(Default::default());
            folders.len() - 1
        });
        folders[ix].push_back(j);
    }
    let mut out = big;
    loop {
        let before = out.len();
        out.extend(folders.iter_mut().filter_map(|q| q.pop_front()));
        if out.len() == before {
            return out;
        }
    }
}

/// Üst düzey (kaynak, hedef) çiftlerini kopyalar; her çift için sonucu (ilk hata) döndürür.
fn copy_many(pairs: &[(&Path, &Path)], policy: Conflict, progress: &Progress) -> Vec<io::Result<()>> {
    let mut results: Vec<io::Result<()>> = pairs.iter().map(|_| Ok(())).collect();
    let mut jobs = Vec::new();
    for (top, (src, dst)) in pairs.iter().enumerate() {
        if let Err(e) = collect_copy(top, src, dst, policy, progress, &mut jobs) {
            results[top] = Err(e);
        }
    }
    jobs.retain(|j| results[j.top].is_ok());
    let threads = match pairs.first() {
        Some((s, d)) => copy_threads(s, d),
        None => 1,
    }
    .clamp(1, jobs.len().max(1));
    let jobs = order_jobs(jobs);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let failed: Mutex<Vec<(usize, io::Error)>> = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let Some(j) = jobs.get(next.fetch_add(1, AO::Relaxed)) else { return };
                if progress.cancelled() {
                    failed.lock().unwrap().push((j.top, cancelled_err()));
                    return;
                }
                if let Err(e) = copy_file_progress(&j.src, &j.dst, progress) {
                    failed.lock().unwrap().push((j.top, e));
                }
            });
        }
    });
    for (top, e) in failed.into_inner().unwrap() {
        if results[top].is_ok() {
            results[top] = Err(e);
        }
    }
    results
}

/// Kaç dosya aynı anda kopyalanır: iki taraf da dönme gecikmesi olmayan (SSD) yerel disklerse çekirdek sayısı kadar (4–8),
/// ağ paylaşımında 2, dönen disk, USB bellek ya da bilinmeyen sürücüde 1 (aynı anda iki dosya diskin kafasını gidip
/// getirir; rustyfiles issue 679, 2265).
fn copy_threads(src: &Path, dst: &Path) -> usize {
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(4, 8);
    [src, dst].iter().map(|p| disk_threads(p, cores)).min().unwrap_or(1)
}

#[cfg(windows)]
fn disk_threads(p: &Path, cores: usize) -> usize {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::GetDriveTypeW;
    let s = p.to_string_lossy();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    let b = s.as_bytes();
    if s.starts_with(r"\\") {
        return 2;
    }
    if b.len() < 2 || !b[0].is_ascii_alphabetic() || b[1] != b':' {
        return 1;
    }
    let root: Vec<u16> = format!("{}:\\", b[0] as char).encode_utf16().chain(Some(0)).collect();
    match unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } {
        3 if no_seek_penalty(b[0] as char) => cores, // DRIVE_FIXED, SSD
        4 => 2,                                      // DRIVE_REMOTE (eşlenmiş ağ sürücüsü)
        _ => 1,
    }
}

#[cfg(not(windows))]
fn disk_threads(_: &Path, _: usize) -> usize {
    1
}

/// Sürücü dönme (arama) gecikmesi olmadığını söylüyor mu (SSD)? Yönetici izni istemez: birime erişim hakkı olmadan açılır.
/// Bilinmiyorsa (ör. birden çok diske yayılmış birim) hayır.
#[cfg(windows)]
fn no_seek_penalty(letter: char) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    use windows::Win32::System::Ioctl::{
        DEVICE_SEEK_PENALTY_DESCRIPTOR, IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery, STORAGE_PROPERTY_QUERY, StorageDeviceSeekPenaltyProperty,
    };
    use windows::Win32::System::IO::DeviceIoControl;
    let name: Vec<u16> = format!(r"\\.\{letter}:").encode_utf16().chain(Some(0)).collect();
    let Ok(h) = (unsafe { CreateFileW(PCWSTR(name.as_ptr()), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) }) else {
        return false;
    };
    let q = STORAGE_PROPERTY_QUERY { PropertyId: StorageDeviceSeekPenaltyProperty, QueryType: PropertyStandardQuery, ..Default::default() };
    let mut d = DEVICE_SEEK_PENALTY_DESCRIPTOR::default();
    let mut got = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some(&q as *const _ as *const _),
            std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            Some(&mut d as *mut _ as *mut _),
            std::mem::size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() as u32,
            Some(&mut got),
            None,
        )
    }
    .is_ok();
    unsafe {
        let _ = CloseHandle(h);
    }
    ok && got as usize >= std::mem::size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() && !d.IncursSeekPenalty
}

fn copy_tree(src: &Path, dst: &Path, policy: Conflict, progress: &Progress) -> io::Result<()> {
    if progress.cancelled() {
        return Err(cancelled_err());
    }
    let md = fs::symlink_metadata(src)?;
    if md.is_dir() {
        return copy_many(&[(src, dst)], policy, progress).pop().unwrap_or(Ok(()));
    } else {
        if dst.exists() {
            match policy {
                Conflict::Skip => {
                    progress.done_bytes.fetch_add(md.len(), AO::Relaxed);
                    return Ok(());
                }
                _ => {
                    if dst.is_dir() {
                        remove_any(dst)?;
                    }
                }
            }
        }
        copy_file_progress(src, dst, progress)
    }
}

fn move_tree(src: &Path, dst: &Path, policy: Conflict, progress: &Progress) -> io::Result<()> {
    if progress.cancelled() {
        return Err(cancelled_err());
    }
    // Hedef yoksa doğrudan yeniden adlandırmayı dene (aynı birimde anlık).
    if !dst.exists() || same_path(src, dst) {
        match fs::rename(src, dst) {
            Ok(()) => {
                let (b, f, d) = (0, 1, 0);
                let _ = (f, d);
                progress.done_bytes.fetch_add(b, AO::Relaxed);
                progress.done_items.fetch_add(1, AO::Relaxed);
                return Ok(());
            }
            Err(e) if !is_cross_device(&e) => {
                // Klasör birleştirme vb. için kopyala+sil yoluna düş.
                if src.is_dir() {
                    // Erişim hatası olabilir; aşağıdaki genel yola devam.
                } else {
                    return Err(e);
                }
            }
            Err(_) => {}
        }
    }
    let md = fs::symlink_metadata(src)?;
    if md.is_dir() {
        if dst.exists() && dst.is_dir() {
            // Birleştir
            for de in fs::read_dir(src)? {
                let de = de?;
                move_tree(&de.path(), &dst.join(de.file_name()), policy, progress)?;
            }
            // Kaynak klasör boşaldıysa kaldır.
            if fs::read_dir(src)?.next().is_none() {
                fs::remove_dir(src)?;
            }
            Ok(())
        } else {
            copy_tree(src, dst, policy, progress)?;
            remove_any(src)
        }
    } else {
        if dst.exists() {
            match policy {
                Conflict::Skip => return Ok(()),
                _ => remove_any(dst)?,
            }
            if fs::rename(src, dst).is_ok() {
                progress.done_bytes.fetch_add(md.len(), AO::Relaxed);
                progress.done_items.fetch_add(1, AO::Relaxed);
                return Ok(());
            }
        }
        copy_file_progress(src, dst, progress)?;
        clear_readonly(src);
        fs::remove_file(src)
    }
}

fn is_cross_device(e: &io::Error) -> bool {
    // ERROR_NOT_SAME_DEVICE = 17, Unix EXDEV = 18
    matches!(e.raw_os_error(), Some(17) | Some(18)) || e.kind() == io::ErrorKind::CrossesDevices
}

fn clear_readonly(p: &Path) {
    if let Ok(md) = fs::symlink_metadata(p) {
        let mut perm = md.permissions();
        if perm.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(false);
            let _ = fs::set_permissions(p, perm);
        }
    }
}

/// Kalıcı olarak siler (Geri Dönüşüm Kutusu'na göndermez).
pub fn remove_any(p: &Path) -> io::Result<()> {
    let md = fs::symlink_metadata(p)?;
    if md.is_dir() && !md.file_type().is_symlink() {
        match fs::remove_dir_all(p) {
            Ok(()) => Ok(()),
            Err(_) => {
                // Salt okunur dosyalar varsa temizleyip yeniden dene.
                for e in walkdir::WalkDir::new(p).into_iter().flatten() {
                    clear_readonly(e.path());
                }
                fs::remove_dir_all(p)
            }
        }
    } else if md.is_dir() {
        fs::remove_dir(p)
    } else {
        clear_readonly(p);
        fs::remove_file(p)
    }
}

pub fn delete_permanently(paths: &[PathBuf], progress: &Progress) -> Vec<String> {
    let mut errors = Vec::new();
    progress.total_items.store(paths.len() as u64, AO::Relaxed);
    for p in paths {
        if progress.cancelled() {
            errors.push("İşlem iptal edildi.".into());
            break;
        }
        progress.set_current(p.display().to_string());
        if let Err(e) = remove_any(p) {
            errors.push(format!("{}: {}", p.display(), e));
        }
        progress.done_items.fetch_add(1, AO::Relaxed);
    }
    errors
}

/// Yeni boş dosya veya klasör oluşturur.
pub fn create_new(dir: &Path, base_name: &str, is_dir: bool) -> io::Result<PathBuf> {
    let p = unique_path(dir, base_name, is_dir);
    if is_dir {
        fs::create_dir(&p)?;
    } else {
        fs::OpenOptions::new().write(true).create_new(true).open(&p)?;
    }
    Ok(p)
}

pub fn rename(from: &Path, new_name: &str) -> io::Result<PathBuf> {
    validate_name(new_name).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let parent = from.parent().ok_or_else(|| io::Error::other("Üst klasör yok"))?;
    let to = parent.join(new_name.trim_end_matches([' ', '.']));
    let only_case_change = same_path(from, &to);
    if !only_case_change && exists_ci(&to) {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("Bu konumda '{new_name}' adlı bir öğe zaten var."),
        ));
    }
    fs::rename(from, &to)?;
    Ok(to)
}

/// Explorer'ın çoklu yeniden adlandırması: "ad (1).txt", "ad (2).txt" ...
pub fn batch_rename(paths: &[PathBuf], base: &str) -> (Vec<(PathBuf, PathBuf)>, Vec<String>) {
    let mut done = Vec::new();
    let mut errors = Vec::new();
    if let Err(e) = validate_name(base) {
        errors.push(e);
        return (done, errors);
    }
    for (i, p) in paths.iter().enumerate() {
        let is_dir = p.is_dir();
        let ext = if is_dir {
            String::new()
        } else {
            p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default()
        };
        let base_stem = split_name(base, false).0;
        let base_stem = if ext.is_empty() || !base.to_lowercase().ends_with(&ext.to_lowercase()) {
            base.to_string()
        } else {
            base_stem
        };
        let name = format!("{base_stem} ({}){ext}", i + 1);
        match rename(p, &name) {
            Ok(to) => done.push((p.clone(), to)),
            Err(e) => errors.push(format!("{}: {}", p.display(), e)),
        }
    }
    (done, errors)
}

// ----------------------------------------------------------------------------
// ZIP

pub fn compress_zip(paths: &[PathBuf], zip_path: &Path, progress: &Progress) -> io::Result<()> {
    let mut total = 0;
    for p in paths {
        total += tree_stats(p, Some(&progress.cancel)).0;
    }
    progress.total_bytes.store(total, AO::Relaxed);
    let file = fs::File::create(zip_path)?;
    let mut zw = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .large_file(total > u32::MAX as u64);
    let res = (|| -> io::Result<()> {
        for p in paths {
            let base = p.parent().unwrap_or(Path::new(""));
            for e in walkdir::WalkDir::new(p).into_iter() {
                let e = e.map_err(io::Error::other)?;
                if progress.cancelled() {
                    return Err(cancelled_err());
                }
                let rel = e.path().strip_prefix(base).map_err(io::Error::other)?;
                let name = rel.to_string_lossy().replace('\\', "/");
                if e.file_type().is_dir() {
                    zw.add_directory(format!("{name}/"), opts).map_err(io::Error::other)?;
                } else {
                    progress.set_current(name.clone());
                    zw.start_file(name, opts).map_err(io::Error::other)?;
                    let mut f = fs::File::open(e.path())?;
                    let mut buf = vec![0u8; 256 * 1024];
                    loop {
                        let n = f.read(&mut buf)?;
                        if n == 0 {
                            break;
                        }
                        zw.write_all(&buf[..n])?;
                        progress.done_bytes.fetch_add(n as u64, AO::Relaxed);
                    }
                }
            }
        }
        zw.finish().map_err(io::Error::other)?;
        Ok(())
    })();
    if res.is_err() {
        let _ = fs::remove_file(zip_path);
    }
    res
}

/// İki klasör listesini karşılaştırır: her taraftan, öbür tarafta adı olmayan ya da (dosyalarda) boyutu veya
/// değiştirme zamanı farklı olan öğeler. Zamanlar 2 saniye toleransla (FAT/USB diskleri 2 sn çözünürlüklü).
pub fn compare_lists(a: &[Entry], b: &[Entry]) -> (Vec<PathBuf>, Vec<PathBuf>) {
    use std::collections::HashMap;
    fn map(v: &[Entry]) -> HashMap<String, &Entry> {
        v.iter().map(|e| (e.name.to_lowercase(), e)).collect()
    }
    let (ma, mb) = (map(a), map(b));
    let close = |x: Option<SystemTime>, y: Option<SystemTime>| match (x, y) {
        (Some(x), Some(y)) => x.duration_since(y).or_else(|_| y.duration_since(x)).is_ok_and(|d| d.as_secs() <= 2),
        (x, y) => x == y,
    };
    let diff = |v: &[Entry], other: &HashMap<String, &Entry>| {
        v.iter()
            .filter(|e| match other.get(&e.name.to_lowercase()) {
                None => true,
                Some(o) => o.is_dir != e.is_dir || (!e.is_dir && (o.size != e.size || !close(o.modified, e.modified))),
            })
            .map(|e| e.path.clone())
            .collect()
    };
    (diff(a, &mb), diff(b, &ma))
}

/// Arşiv mi (Windows 11'in kabuğu klasör gibi açar; Windows'un `tar.exe`'si ayıklar)? `name` küçük harfli ad.
pub fn is_archive(name: &str) -> bool {
    const EXTS: [&str; 13] = [".zip", ".7z", ".rar", ".tar", ".tgz", ".tar.gz", ".gz", ".tbz2", ".tar.bz2", ".bz2", ".txz", ".tar.xz", ".xz"];
    EXTS.iter().any(|e| name.ends_with(e)) && !name.ends_with(".svgz")
}

/// Arşivin uzantısız adı: "a.tar.gz" → "a".
pub fn archive_stem(name: &str) -> &str {
    for e in [".tar.gz", ".tar.bz2", ".tar.xz"] {
        if name.len() > e.len() && name.to_lowercase().ends_with(e) {
            return &name[..name.len() - e.len()];
        }
    }
    name.rsplit_once('.').map_or(name, |(s, _)| s)
}

/// ZIP dışındaki arşivleri Windows'un kendi `tar.exe`'siyle (libarchive: 7z, RAR, tar, gz, bz2, xz) `dest` içine açar.
/// Yeni bağımlılık yok; araç Windows 10 1803'ten beri sistemde. `dest` boş, yeni bir klasör olmalı.
#[cfg(windows)]
pub fn extract_with_tar(archive: &Path, dest: &Path) -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    fs::create_dir_all(dest)?;
    let tar = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows")).join("System32").join("tar.exe");
    let out = std::process::Command::new(tar)
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(dest)
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output()?;
    if out.status.success() {
        Ok(())
    } else {
        let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(io::Error::other(if msg.is_empty() { format!("tar.exe çıkış kodu {:?}", out.status.code()) } else { msg }))
    }
}

pub fn extract_zip(zip_path: &Path, dest: &Path, progress: &Progress) -> io::Result<()> {
    let file = fs::File::open(zip_path)?;
    let mut za = zip::ZipArchive::new(file).map_err(io::Error::other)?;
    let total: u64 = (0..za.len())
        .filter_map(|i| za.by_index_raw(i).ok().map(|f| f.size()))
        .sum();
    progress.total_bytes.store(total, AO::Relaxed);
    fs::create_dir_all(dest)?;
    for i in 0..za.len() {
        if progress.cancelled() {
            return Err(cancelled_err());
        }
        let mut f = za.by_index(i).map_err(io::Error::other)?;
        // Zip-slip koruması: arşiv dışına yazmayı engelle.
        let Some(rel) = f.enclosed_name() else { continue };
        let out = dest.join(rel);
        if f.is_dir() {
            fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        progress.set_current(f.name().to_string());
        let mut w = fs::File::create(&out)?;
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            w.write_all(&buf[..n])?;
            progress.done_bytes.fetch_add(n as u64, AO::Relaxed);
        }
    }
    Ok(())
}

// ----------------------------------------------------------------------------
// Arama

pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().flat_map(|c| c.to_lowercase()).collect();
    let t: Vec<char> = text.chars().flat_map(|c| c.to_lowercase()).collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star, mut mark) = (None, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Arama sorgusu: joker karakter içeriyorsa desen eşleşmesi, yoksa "içerir" araması.
/// Boşlukla ayrılmış her sözcük adda bulunmalıdır.
pub fn query_matches(query: &str, name: &str) -> bool {
    let q = query.trim();
    if q.is_empty() {
        return false;
    }
    if q.contains('*') || q.contains('?') {
        return wildcard_match(q, name);
    }
    let lname = name.to_lowercase();
    q.split_whitespace().all(|w| lname.contains(&w.to_lowercase()))
}

pub struct SearchHandle {
    pub results: Arc<Mutex<Vec<Entry>>>,
    pub done: Arc<AtomicBool>,
    pub cancel: Arc<AtomicBool>,
    pub scanned: Arc<AtomicU64>,
    /// Toplam eşleşme (tüm bilgisayar aramasında gösterilenden fazla olabilir).
    pub total: Arc<AtomicU64>,
    /// Tüm bilgisayar dizininde yapılan arama mı?
    pub global: bool,
}

impl SearchHandle {
    pub fn new() -> Self {
        SearchHandle {
            results: Arc::new(Mutex::new(Vec::new())),
            done: Arc::new(AtomicBool::new(false)),
            cancel: Arc::new(AtomicBool::new(false)),
            scanned: Arc::new(AtomicU64::new(0)),
            total: Arc::new(AtomicU64::new(0)),
            global: false,
        }
    }

    pub fn stop(&self) {
        self.cancel.store(true, AO::Relaxed);
    }
}

pub fn spawn_search(root: PathBuf, query: String, on_update: impl Fn() + Send + 'static) -> SearchHandle {
    let h = SearchHandle::new();
    let (results, done, cancel, scanned) =
        (h.results.clone(), h.done.clone(), h.cancel.clone(), h.scanned.clone());
    std::thread::spawn(move || {
        let mut batch = Vec::new();
        let mut last = std::time::Instant::now();
        for e in walkdir::WalkDir::new(&root).min_depth(1).into_iter().flatten() {
            if cancel.load(AO::Relaxed) {
                break;
            }
            scanned.fetch_add(1, AO::Relaxed);
            let name = e.file_name().to_string_lossy();
            if query_matches(&query, &name) {
                if let Ok(en) = entry_from_path(e.path()) {
                    batch.push(en);
                }
            }
            if !batch.is_empty() && last.elapsed().as_millis() > 150 {
                results.lock().unwrap().append(&mut batch);
                last = std::time::Instant::now();
                on_update();
            }
        }
        results.lock().unwrap().append(&mut batch);
        done.store(true, AO::Relaxed);
        on_update();
    });
    h
}

// ----------------------------------------------------------------------------
// Biçimlendirme

/// Gezginin "Boyut" sütunundaki gibi: KB cinsinden, yukarı yuvarlanmış.
pub fn format_kb(bytes: u64) -> String {
    let kb = bytes.div_ceil(1024);
    format!("{} KB", group_thousands(kb))
}

pub fn group_thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// "1,23 MB" biçiminde (3 anlamlı basamak, virgül ondalık ayırıcı).
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["bayt", "KB", "MB", "GB", "TB", "PB"];
    if bytes < 1024 {
        return format!("{bytes} bayt");
    }
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    let s = if v >= 100.0 {
        format!("{:.0}", v.floor())
    } else if v >= 10.0 {
        format!("{:.1}", (v * 10.0).floor() / 10.0)
    } else {
        format!("{:.2}", (v * 100.0).floor() / 100.0)
    };
    format!("{} {}", s.replace('.', ","), UNITS[u])
}

pub fn format_time(t: Option<SystemTime>) -> String {
    match t {
        Some(t) => {
            let dt: chrono::DateTime<chrono::Local> = t.into();
            dt.format("%d.%m.%Y %H:%M").to_string()
        }
        None => String::new(),
    }
}

pub fn format_time_long(t: Option<SystemTime>) -> String {
    match t {
        Some(t) => {
            let dt: chrono::DateTime<chrono::Local> = t.into();
            dt.format("%d.%m.%Y %H:%M:%S").to_string()
        }
        None => "-".into(),
    }
}

pub fn attr_string(attrs: u32) -> String {
    let mut s = String::new();
    if attrs & ATTR_READONLY != 0 {
        s.push('R');
    }
    if attrs & ATTR_HIDDEN != 0 {
        s.push('H');
    }
    if attrs & ATTR_SYSTEM != 0 {
        s.push('S');
    }
    if attrs & ATTR_ARCHIVE != 0 {
        s.push('A');
    }
    s
}

/// Metin önizlemesi için bir dosyanın başını okur. İkili dosyalarda None döner.
pub fn read_text_preview(path: &Path, max: usize) -> Option<String> {
    let mut f = fs::File::open(path).ok()?;
    let mut buf = vec![0u8; max];
    let n = f.read(&mut buf).ok()?;
    buf.truncate(n);
    // UTF-16 LE BOM
    if buf.starts_with(&[0xFF, 0xFE]) {
        let u: Vec<u16> = buf[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return Some(String::from_utf16_lossy(&u));
    }
    let body = buf.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&buf);
    let zeros = body.iter().filter(|b| **b == 0).count();
    if zeros > 0 {
        return None;
    }
    Some(String::from_utf8_lossy(body).to_string())
}

pub fn is_text_ext(ext: &str) -> bool {
    matches!(
        ext,
        "txt" | "md" | "log" | "ini" | "cfg" | "conf" | "json" | "xml" | "yaml" | "yml" | "toml" | "csv"
            | "tsv" | "rs" | "py" | "js" | "ts" | "jsx" | "tsx" | "html" | "htm" | "css" | "scss" | "c"
            | "h" | "cpp" | "hpp" | "cs" | "java" | "kt" | "go" | "rb" | "php" | "sh" | "bat" | "cmd"
            | "ps1" | "sql" | "lua" | "r" | "m" | "swift" | "vb" | "gitignore" | "env" | "properties"
            | "srt" | "tex" | "bib" | "svg" | "reg" | "inf" | "nfo"
    )
}

#[cfg(test)]
pub(crate) mod tests;
