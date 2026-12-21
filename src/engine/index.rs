//! "Everything" benzeri tüm bilgisayar dosya adı dizini.
//!
//! Everything, NTFS ana dosya tablosunu (MFT) doğrudan okur; bu yönetici izni ister.
//! RustFare yönetici istemeden çalışır: sabit disklerdeki tüm dosya adlarını Win32
//! `FindFirstFileExW` (FindExInfoBasic + LARGE_FETCH) ile çok iş parçacığıyla bir kez
//! tarar, sıkı bir bellek dizini kurar ve diske önbelleğe alır. Sonraki açılışlarda
//! dizin önbellekten anında yüklenir, arka planda düşük öncelikle tazelenir ve
//! değişiklikler `ReadDirectoryChangesW` (notify) ile canlı izlenir.
//!
//! Sorgu sözdizimi (Everything'e benzer):
//!   kelime kelime      → tüm kelimeler adda geçmeli (büyük/küçük harf duyarsız)
//!   "tam ifade"        → boşluk içeren ifade
//!   *.pdf, rapor?.txt  → joker karakter (adın tamamıyla eşleşir)
//!   !kelime            → hariç tut
//!   ext:pdf;docx       → uzantı
//!   file: / folder:    → yalnızca dosyalar / klasörler
//!   klasör\ad          → ters eğik çizgi içeren terim tam yolda aranır

use crate::engine::fsops::{self, Entry, SearchHandle};
use notify::Watcher;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering as AO};
use std::sync::{Arc, Condvar, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant, SystemTime};

const NO_PARENT: u32 = u32::MAX;
const ATTR_DIR: u32 = 0x10;
const ATTR_REPARSE: u32 = 0x400;
/// Bir aramada arayüze aktarılan en fazla sonuç (toplam eşleşme sayısı ayrıca bildirilir).
pub const RESULT_CAP: usize = 10_000;

/// Bir dosya/klasör: 24 bayt. Ad `names` içinde; ASCII olmayan ve küçük harfe çevrilince
/// değişen adlarda (Ödev, İstanbul…) adın hemen ardından [u16 uzunluk][küçük harfli ad] gelir.
#[derive(Clone, Copy)]
struct Node {
    parent: u32,
    name_off: u32,
    size_lo: u32,
    /// Değiştirilme zamanı (Unix saniyesi; 0 = bilinmiyor)
    mtime: u32,
    name_len: u16,
    /// Windows özniteliklerinin alt 16 biti; 0x8 (birim etiketi, dosyalarda kullanılmaz) =
    /// küçük harfli kopya var bayrağı
    attrs: u16,
    size_hi: u16,
}

const F_LOWER: u16 = 0x8;

#[derive(Default)]
pub struct IndexData {
    nodes: Vec<Node>,
    names: Vec<u8>,
    roots: Vec<String>,
}

fn filetime_to_unix(ft: u64) -> u32 {
    const EPOCH_DIFF: u64 = 116_444_736_000_000_000;
    if ft <= EPOCH_DIFF {
        return 0;
    }
    ((ft - EPOCH_DIFF) / 10_000_000).min(u32::MAX as u64) as u32
}

fn ascii_lower_into(name: &str, buf: &mut String) {
    buf.clear();
    buf.extend(name.chars().map(|c| c.to_ascii_lowercase()));
}

impl IndexData {
    fn push(&mut self, parent: u32, name: &str, attrs: u32, size: u64, mtime_ft: u64) -> u32 {
        let id = self.nodes.len() as u32;
        let name = if name.len() > u16::MAX as usize { &name[..name.floor_char_boundary(u16::MAX as usize)] } else { name };
        let mut flags = (attrs & 0xFFFF) as u16 & !F_LOWER;
        let name_off = self.names.len() as u32;
        self.names.extend_from_slice(name.as_bytes());
        if !name.is_ascii() {
            let full = name.to_lowercase();
            let mut ascii = String::new();
            ascii_lower_into(name, &mut ascii);
            // Yalnızca ASCII dışı harflerde de büyük/küçük farkı varsa kopya sakla.
            if full != ascii && full.len() <= u16::MAX as usize {
                flags |= F_LOWER;
                self.names.extend_from_slice(&(full.len() as u16).to_le_bytes());
                self.names.extend_from_slice(full.as_bytes());
            }
        }
        self.nodes.push(Node {
            parent,
            name_off,
            size_lo: size as u32,
            mtime: filetime_to_unix(mtime_ft),
            name_len: name.len() as u16,
            attrs: flags,
            size_hi: (size >> 32).min(u16::MAX as u64) as u16,
        });
        id
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Ayrılmış kapasite dahil bellek kullanımı (bayt).
    #[allow(dead_code)]
    pub fn mem_bytes(&self) -> usize {
        self.nodes.capacity() * std::mem::size_of::<Node>() + self.names.capacity()
    }

    /// Tarama bitince büyüme payını bırak.
    fn shrink(&mut self) {
        self.nodes.shrink_to_fit();
        self.names.shrink_to_fit();
    }

    fn name(&self, i: u32) -> &str {
        let n = &self.nodes[i as usize];
        let o = n.name_off as usize;
        self.names.get(o..o + n.name_len as usize).and_then(|b| std::str::from_utf8(b).ok()).unwrap_or("")
    }

    /// Küçük harfli ad: saklanmış kopya ya da (ASCII farkı için) `buf` içine çevrilmiş hali.
    fn lower_into<'a>(&'a self, i: u32, buf: &'a mut String) -> &'a str {
        let n = &self.nodes[i as usize];
        if n.attrs & F_LOWER != 0 {
            let o = n.name_off as usize + n.name_len as usize;
            if let Some(l) = self.names.get(o..o + 2) {
                let len = u16::from_le_bytes([l[0], l[1]]) as usize;
                if let Some(s) = self.names.get(o + 2..o + 2 + len).and_then(|b| std::str::from_utf8(b).ok()) {
                    return s;
                }
            }
        }
        ascii_lower_into(self.name(i), buf);
        buf
    }

    fn build_path(&self, i: u32, lower: bool) -> String {
        let mut chain = Vec::with_capacity(16);
        let mut cur = i;
        while cur != NO_PARENT && chain.len() < 512 {
            chain.push(cur);
            cur = self.nodes[cur as usize].parent;
        }
        let mut s = String::with_capacity(128);
        for (k, id) in chain.iter().rev().enumerate() {
            if k > 0 && !s.ends_with('\\') {
                s.push('\\');
            }
            if lower && self.nodes[*id as usize].attrs & F_LOWER == 0 {
                // Kopyasız ASCII küçük harf
                s.extend(self.name(*id).chars().map(|c| c.to_ascii_lowercase()));
            } else if lower {
                let mut buf = String::new();
                s.push_str(self.lower_into(*id, &mut buf));
            } else {
                s.push_str(self.name(*id));
            }
        }
        if chain.len() == 1 && s.ends_with(':') {
            s.push('\\');
        }
        s
    }

    pub fn path(&self, i: u32) -> String {
        self.build_path(i, false)
    }

    fn entry(&self, i: u32) -> Entry {
        let n = self.nodes[i as usize];
        let name = self.name(i).to_string();
        let attrs = (n.attrs & !F_LOWER) as u32;
        let is_dir = attrs & ATTR_DIR != 0;
        let size = ((n.size_hi as u64) << 32) | n.size_lo as u64;
        Entry {
            path: PathBuf::from(self.path(i)),
            ext: if is_dir { String::new() } else { fsops::ext_of(&name) },
            name,
            is_dir,
            size: if is_dir { 0 } else { size },
            modified: (n.mtime != 0).then(|| SystemTime::UNIX_EPOCH + Duration::from_secs(n.mtime as u64)),
            created: None,
            accessed: None,
            attrs,
            is_link: attrs & ATTR_REPARSE != 0,
            virt: false,
        }
    }
}

// ---------------------------------------------------------------------------
// Tarama

struct RawEntry {
    name: String,
    attrs: u32,
    size: u64,
    mtime: u64,
}

fn list_dir(dir: &Path) -> Vec<RawEntry> {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::*;
    let mut s = dir.as_os_str().to_string_lossy().to_string();
    if !s.ends_with('\\') {
        s.push('\\');
    }
    s.push('*');
    if s.len() >= 240 && !s.starts_with("\\\\") {
        s = format!("\\\\?\\{s}");
    }
    let w = crate::platform::win::wide(&s);
    let mut out = Vec::new();
    unsafe {
        let mut fd = WIN32_FIND_DATAW::default();
        let Ok(h) = FindFirstFileExW(
            PCWSTR(w.as_ptr()),
            FindExInfoBasic,
            &mut fd as *mut _ as *mut std::ffi::c_void,
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_LARGE_FETCH,
        ) else {
            return out;
        };
        loop {
            let len = fd.cFileName.iter().position(|c| *c == 0).unwrap_or(fd.cFileName.len());
            let nm = &fd.cFileName[..len];
            let dot = nm == [b'.' as u16] || nm == [b'.' as u16, b'.' as u16];
            if !dot {
                out.push(RawEntry {
                    name: String::from_utf16_lossy(nm),
                    attrs: fd.dwFileAttributes,
                    size: ((fd.nFileSizeHigh as u64) << 32) | fd.nFileSizeLow as u64,
                    mtime: ((fd.ftLastWriteTime.dwHighDateTime as u64) << 32) | fd.ftLastWriteTime.dwLowDateTime as u64,
                });
            }
            if FindNextFileW(h, &mut fd).is_err() {
                break;
            }
        }
        let _ = FindClose(h);
    }
    out
}

fn set_low_priority(background: bool) {
    use windows::Win32::System::Threading::*;
    unsafe {
        let p = if background { THREAD_MODE_BACKGROUND_BEGIN } else { THREAD_PRIORITY_BELOW_NORMAL };
        let _ = SetThreadPriority(GetCurrentThread(), p);
    }
}

fn root_name(root: &Path) -> String {
    let s = root.to_string_lossy().replace('/', "\\");
    let t = s.trim_end_matches('\\');
    if t.is_empty() { s } else { t.to_string() }
}

/// Kökleri tarar ve `sink` içine ekler. İptal edilirse false döner.
fn scan_into(
    roots: &[PathBuf],
    excludes: &HashSet<String>,
    sink: &Mutex<IndexData>,
    cancel: &AtomicBool,
    progress: &AtomicU64,
    background: bool,
    tick: &(dyn Fn() + Sync),
) -> bool {
    let queue: Mutex<Vec<(PathBuf, u32, bool)>> = Mutex::new(Vec::new());
    let cv = Condvar::new();
    let pending = AtomicUsize::new(0);
    {
        let mut d = sink.lock().unwrap();
        let mut q = queue.lock().unwrap();
        for r in roots {
            if !r.is_dir() {
                continue;
            }
            let id = d.push(NO_PARENT, &root_name(r), ATTR_DIR, 0, 0);
            d.roots.push(root_name(r));
            q.push((r.clone(), id, true));
            pending.fetch_add(1, AO::SeqCst);
        }
    }
    // Arka plan (tazeleme) taramaları en çok 2 iş parçacığı; ilk tarama çekirdeklerin yarısı (2–4).
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let threads = if background { 2 } else { (cores / 2).clamp(2, 4) };
    let last_tick = Mutex::new(Instant::now());
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| {
                set_low_priority(background);
                loop {
                    let item = {
                        let mut q = queue.lock().unwrap();
                        loop {
                            if cancel.load(AO::Relaxed) {
                                break None;
                            }
                            if let Some(x) = q.pop() {
                                break Some(x);
                            }
                            if pending.load(AO::SeqCst) == 0 {
                                break None;
                            }
                            q = cv.wait_timeout(q, Duration::from_millis(30)).unwrap().0;
                        }
                    };
                    let Some((dir, id, is_root)) = item else {
                        cv.notify_all();
                        break;
                    };
                    let entries = list_dir(&dir);
                    let n = entries.len() as u64;
                    let mut subdirs = Vec::new();
                    {
                        let mut d = sink.lock().unwrap();
                        for e in &entries {
                            let cid = d.push(id, &e.name, e.attrs, e.size, e.mtime);
                            // Windows bileşen deposu: yüz binlerce iç dosya, aramada işe yaramaz.
                            let winsxs = e.name.eq_ignore_ascii_case("WinSxS") && dir.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Windows"));
                            if e.attrs & ATTR_DIR != 0 && e.attrs & ATTR_REPARSE == 0 && !winsxs {
                                if is_root {
                                    let l = e.name.to_lowercase();
                                    if l == "$recycle.bin" || l == "system volume information" {
                                        continue;
                                    }
                                }
                                subdirs.push((dir.join(&e.name), cid, false));
                            }
                        }
                    }
                    if !excludes.is_empty() {
                        subdirs.retain(|(p, _, _)| !excludes.contains(&p.to_string_lossy().to_lowercase()));
                    }
                    let before = progress.fetch_add(n, AO::Relaxed);
                    if !subdirs.is_empty() {
                        pending.fetch_add(subdirs.len(), AO::SeqCst);
                        queue.lock().unwrap().extend(subdirs);
                        cv.notify_all();
                    }
                    if pending.fetch_sub(1, AO::SeqCst) == 1 {
                        cv.notify_all();
                    }
                    if (before + n) / 25_000 != before / 25_000 {
                        let mut lt = last_tick.lock().unwrap();
                        if lt.elapsed() > Duration::from_millis(400) {
                            *lt = Instant::now();
                            drop(lt);
                            tick();
                        }
                    }
                }
            });
        }
    });
    !cancel.load(AO::Relaxed)
}

// ---------------------------------------------------------------------------
// Önbellek dosyası

const MAGIC: &[u8; 8] = b"RFIDX003";
const NODE_BYTES: usize = 22;

fn save_cache(path: &Path, d: &IndexData, built: SystemTime, build_ms: u64) -> std::io::Result<()> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    let tmp = path.with_extension("tmp");
    {
        let f = std::fs::File::create(&tmp)?;
        let mut w = std::io::BufWriter::with_capacity(1 << 20, f);
        w.write_all(MAGIC)?;
        w.write_all(&(d.roots.len() as u32).to_le_bytes())?;
        for r in &d.roots {
            w.write_all(&(r.len() as u32).to_le_bytes())?;
            w.write_all(r.as_bytes())?;
        }
        let secs = built.duration_since(SystemTime::UNIX_EPOCH).map(|x| x.as_secs()).unwrap_or(0);
        w.write_all(&secs.to_le_bytes())?;
        w.write_all(&build_ms.to_le_bytes())?;
        w.write_all(&(d.nodes.len() as u64).to_le_bytes())?;
        let mut b = [0u8; NODE_BYTES];
        for n in &d.nodes {
            b[0..4].copy_from_slice(&n.parent.to_le_bytes());
            b[4..8].copy_from_slice(&n.name_off.to_le_bytes());
            b[8..12].copy_from_slice(&n.size_lo.to_le_bytes());
            b[12..16].copy_from_slice(&n.mtime.to_le_bytes());
            b[16..18].copy_from_slice(&n.name_len.to_le_bytes());
            b[18..20].copy_from_slice(&n.attrs.to_le_bytes());
            b[20..22].copy_from_slice(&n.size_hi.to_le_bytes());
            w.write_all(&b)?;
        }
        w.write_all(&(d.names.len() as u64).to_le_bytes())?;
        w.write_all(&d.names)?;
        w.flush()?;
    }
    std::fs::rename(&tmp, path)
}

/// Önbelleği akış halinde okur (dosyanın tamamı ayrıca belleğe alınmaz).
fn load_cache(path: &Path) -> Option<(IndexData, SystemTime, u64)> {
    let f = std::fs::File::open(path).ok()?;
    let file_len = f.metadata().ok()?.len() as usize;
    let mut r = std::io::BufReader::with_capacity(1 << 20, f);
    fn rd<const N: usize>(r: &mut impl Read) -> Option<[u8; N]> {
        let mut b = [0u8; N];
        r.read_exact(&mut b).ok()?;
        Some(b)
    }
    if &rd::<8>(&mut r)? != MAGIC {
        return None;
    }
    let mut d = IndexData::default();
    for _ in 0..u32::from_le_bytes(rd(&mut r)?).min(64) {
        let n = u32::from_le_bytes(rd(&mut r)?) as usize;
        let mut b = vec![0u8; n.min(4096)];
        r.read_exact(&mut b).ok()?;
        d.roots.push(String::from_utf8(b).ok()?);
    }
    let built = SystemTime::UNIX_EPOCH + Duration::from_secs(u64::from_le_bytes(rd(&mut r)?));
    let build_ms = u64::from_le_bytes(rd(&mut r)?);
    let count = u64::from_le_bytes(rd(&mut r)?) as usize;
    if count > file_len / NODE_BYTES + 1 {
        return None;
    }
    d.nodes.reserve_exact(count);
    for _ in 0..count {
        let b: [u8; NODE_BYTES] = rd(&mut r)?;
        d.nodes.push(Node {
            parent: u32::from_le_bytes(b[0..4].try_into().ok()?),
            name_off: u32::from_le_bytes(b[4..8].try_into().ok()?),
            size_lo: u32::from_le_bytes(b[8..12].try_into().ok()?),
            mtime: u32::from_le_bytes(b[12..16].try_into().ok()?),
            name_len: u16::from_le_bytes(b[16..18].try_into().ok()?),
            attrs: u16::from_le_bytes(b[18..20].try_into().ok()?),
            size_hi: u16::from_le_bytes(b[20..22].try_into().ok()?),
        });
    }
    let n = u64::from_le_bytes(rd(&mut r)?) as usize;
    if n > file_len {
        return None;
    }
    d.names = vec![0u8; n];
    r.read_exact(&mut d.names).ok()?;
    // Bozuk dosyaya karşı sınırları denetle (adlara erişim ayrıca denetimlidir).
    let len = d.nodes.len() as u32;
    if d.nodes.iter().any(|x| (x.parent != NO_PARENT && x.parent >= len) || x.name_off as usize + x.name_len as usize > n) {
        return None;
    }
    Some((d, built, build_ms))
}

// ---------------------------------------------------------------------------
// Sorgu

enum Kind {
    Sub(String),
    Wild(String),
    PathSub(String),
    PathWild(String),
    Ext(Vec<String>),
    Files,
    Folders,
}

struct Term {
    neg: bool,
    kind: Kind,
}

impl Term {
    fn is_path(&self) -> bool {
        matches!(self.kind, Kind::PathSub(_) | Kind::PathWild(_))
    }
}

pub struct Query {
    terms: Vec<Term>,
    /// Sıralamada kullanılan ilk düz ad terimi (küçük harf).
    rank: Option<String>,
}

/// Bir adın arama metnine ne kadar uyduğu (büyük = daha iyi). `lname` ve `q` küçük harf.
/// Tam ad > uzantısız ad > baştan > kelime başından > içinde; kısa adlar biraz öne.
/// Fikir: Flow Launcher `StringMatcher` (MIT) puanlaması; kod bizim.
pub fn relevance(lname: &str, q: &str) -> u32 {
    if q.is_empty() {
        return 0;
    }
    let stem = match lname.rfind('.') {
        Some(i) if i > 0 => &lname[..i],
        _ => lname,
    };
    let base = if lname == q {
        1000
    } else if stem == q {
        900
    } else if lname.starts_with(q) {
        700
    } else if lname.match_indices(q).any(|(i, _)| lname[..i].ends_with([' ', '-', '_', '.', '(', '[', '+'])) {
        500
    } else if lname.contains(q) {
        300
    } else {
        100
    };
    base + 100 - (lname.len().saturating_sub(q.len())).min(100) as u32
}

fn tokenize(q: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for ch in q.chars() {
        match ch {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

impl Query {
    pub fn parse(q: &str) -> Query {
        let mut terms = Vec::new();
        for tok in tokenize(q) {
            let (neg, t) = match tok.strip_prefix('!') {
                Some(r) if !r.is_empty() => (true, r.to_string()),
                _ => (false, tok),
            };
            let low = t.to_lowercase();
            let kind = if let Some(e) = low.strip_prefix("ext:") {
                Kind::Ext(e.split([';', ',']).map(|x| x.trim_start_matches('.').to_string()).filter(|x| !x.is_empty()).collect())
            } else if low == "file:" || low == "dosya:" {
                Kind::Files
            } else if low == "folder:" || low == "klasör:" {
                Kind::Folders
            } else {
                let low = low.replace('/', "\\");
                let wild = low.contains('*') || low.contains('?');
                match (low.contains('\\'), wild) {
                    (true, true) => Kind::PathWild(low),
                    (true, false) => Kind::PathSub(low),
                    (false, true) => Kind::Wild(low),
                    (false, false) => Kind::Sub(low),
                }
            };
            terms.push(Term { neg, kind });
        }
        // Ucuz terimler önce, tam yol gerektirenler en sona.
        terms.sort_by_key(|t| t.is_path());
        let rank = terms.iter().find_map(|t| match &t.kind {
            Kind::Sub(s) if !t.neg => Some(s.clone()),
            Kind::Wild(p) if !t.neg => Some(p.replace(['*', '?'], "")).filter(|s| !s.is_empty()),
            _ => None,
        });
        Query { terms, rank }
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    /// `lname`: küçük harfli ad, `path`: gerekirse küçük harfli tam yolu üretir.
    fn matches(&self, lname: &str, is_dir: bool, path: &mut dyn FnMut() -> String) -> bool {
        let mut lp: Option<String> = None;
        for t in &self.terms {
            let m = match &t.kind {
                Kind::Sub(s) => lname.contains(s.as_str()),
                Kind::Wild(p) => glob(p.as_bytes(), lname.as_bytes()),
                Kind::Ext(list) => {
                    !is_dir
                        && match lname.rfind('.') {
                            Some(i) if i > 0 => list.iter().any(|e| e == &lname[i + 1..]),
                            _ => false,
                        }
                }
                Kind::Files => !is_dir,
                Kind::Folders => is_dir,
                Kind::PathSub(s) => lp.get_or_insert_with(&mut *path).contains(s.as_str()),
                Kind::PathWild(p) => glob(p.as_bytes(), lp.get_or_insert_with(&mut *path).as_bytes()),
            };
            if m == t.neg {
                return false;
            }
        }
        true
    }
}

/// `*` ve `?` destekli, metnin tamamıyla eşleşen joker karakter (UTF-8 bayt düzeyinde).
pub fn glob(p: &[u8], s: &[u8]) -> bool {
    let (mut pi, mut si) = (0usize, 0usize);
    let (mut star, mut mark) = (usize::MAX, 0usize);
    let adv = |s: &[u8], i: usize| {
        let mut j = i + 1;
        while j < s.len() && (s[j] & 0xC0) == 0x80 {
            j += 1;
        }
        j
    };
    while si < s.len() {
        if pi < p.len() && p[pi] == b'?' {
            pi += 1;
            si = adv(s, si);
        } else if pi < p.len() && p[pi] == b'*' {
            star = pi;
            pi += 1;
            mark = si;
        } else if pi < p.len() && p[pi] == s[si] {
            pi += 1;
            si += 1;
        } else if star != usize::MAX {
            pi = star + 1;
            mark = adv(s, mark);
            si = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == b'*' {
        pi += 1;
    }
    pi == p.len()
}

pub struct QueryResult {
    pub entries: Vec<Entry>,
    pub total: usize,
}

/// En büyük `cap` öğeyi tutar (sırasız), doğrusal zamanda.
fn keep_best<T: Ord>(v: &mut Vec<T>, cap: usize) {
    if v.len() > cap {
        if cap == 0 {
            v.clear();
            return;
        }
        v.select_nth_unstable_by(cap - 1, |a, b| b.cmp(a));
        v.truncate(cap);
    }
}

fn query_data(d: &IndexData, q: &Query, cap: usize, cancel: &AtomicBool) -> (Vec<u32>, usize) {
    let n = d.nodes.len();
    if n == 0 || q.is_empty() {
        return (Vec::new(), 0);
    }
    let threads = std::thread::available_parallelism().map(|x| x.get()).unwrap_or(4).clamp(1, 16);
    let chunk = n.div_ceil(threads).max(1);
    let parts: Vec<(Vec<(u32, std::cmp::Reverse<u32>)>, usize)> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..n)
            .step_by(chunk)
            .map(|start| {
                sc.spawn(move || {
                    let end = (start + chunk).min(n);
                    // (puan, ters sıra): büyük olan daha iyi; en iyi `cap` tanesi sonda seçilir.
                    let mut hits: Vec<(u32, std::cmp::Reverse<u32>)> = Vec::new();
                    let mut count = 0usize;
                    let mut buf = String::with_capacity(64);
                    for i in start..end {
                        if i & 0xFFFF == 0 && cancel.load(AO::Relaxed) {
                            break;
                        }
                        let node = &d.nodes[i];
                        if node.parent == NO_PARENT {
                            continue;
                        }
                        let id = i as u32;
                        let is_dir = node.attrs & ATTR_DIR as u16 != 0;
                        let lname = d.lower_into(id, &mut buf);
                        if q.matches(lname, is_dir, &mut || d.build_path(id, true)) {
                            count += 1;
                            if hits.len() >= cap && q.rank.is_none() {
                                continue;
                            }
                            let score = q.rank.as_deref().map_or(0, |r| relevance(lname, r));
                            hits.push((score, std::cmp::Reverse(id)));
                        }
                    }
                    keep_best(&mut hits, cap);
                    (hits, count)
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap_or_default()).collect()
    });
    let total = parts.iter().map(|p| p.1).sum();
    // Puana göre (büyükten küçüğe), eşitlikte dizin sırasıyla.
    let mut all: Vec<(u32, std::cmp::Reverse<u32>)> = parts.into_iter().flat_map(|p| p.0).collect();
    keep_best(&mut all, cap);
    all.sort_unstable_by(|a, b| b.cmp(a));
    (all.into_iter().map(|(_, std::cmp::Reverse(id))| id).collect(), total)
}

// ---------------------------------------------------------------------------
// Canlı değişiklikler

#[derive(Default)]
struct Delta {
    added: HashMap<String, (Entry, Instant)>,
    removed: HashMap<String, Instant>,
}

impl Delta {
    fn add(&mut self, p: &Path) {
        let Ok(e) = fsops::entry_from_path(p) else { return };
        let key = key_of(p);
        self.removed.remove(&key);
        self.added.insert(key, (e, Instant::now()));
    }

    fn remove(&mut self, p: &Path) {
        let key = key_of(p);
        let prefix = format!("{key}\\");
        self.added.retain(|k, _| k != &key && !k.starts_with(&prefix));
        self.removed.insert(key, Instant::now());
    }

    fn is_removed(&self, lower_path: &str) -> bool {
        if self.removed.is_empty() {
            return false;
        }
        let mut s = lower_path;
        loop {
            if self.removed.contains_key(s) {
                return true;
            }
            match s.rfind('\\') {
                Some(i) if i > 0 => s = &s[..i],
                _ => return false,
            }
        }
    }

    fn len(&self) -> usize {
        self.added.len() + self.removed.len()
    }
}

fn key_of(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

// ---------------------------------------------------------------------------
// Genel durum

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub enabled: bool,
    pub scanning: bool,
    /// Dizindeki (veya taranmakta olan) öğe sayısı
    pub count: u64,
    pub built: Option<SystemTime>,
    pub build_ms: u64,
    pub roots: Vec<PathBuf>,
    pub live_changes: usize,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Config {
    pub roots: Vec<PathBuf>,
    pub excludes: Vec<PathBuf>,
    pub cache: PathBuf,
}

type Repaint = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct Indexer {
    cur: RwLock<Arc<IndexData>>,
    /// İlk tarama sürerken (önbellek yokken) aramalar bu yarım dizinde yapılır.
    live: Mutex<Option<Arc<Mutex<IndexData>>>>,
    delta: Mutex<Delta>,
    status: Mutex<Status>,
    cfg: Mutex<Option<Config>>,
    gen: AtomicU64,
    progress: AtomicU64,
    scanning: AtomicBool,
    cancel: Mutex<Arc<AtomicBool>>,
    watcher: Mutex<Option<notify::RecommendedWatcher>>,
    repaint: Mutex<Option<Repaint>>,
    rescan_due: Mutex<Option<Instant>>,
}

fn ix() -> &'static Indexer {
    static I: OnceLock<Indexer> = OnceLock::new();
    I.get_or_init(Indexer::default)
}

/// Arayüz dizin değişikliklerini görmek istiyor mu (ekranda bir tüm bilgisayar araması ya da
/// Arama ayarları açık)? Değilse değişiklikler arayüzü yeniden çizdirmez.
static UI_INTEREST: AtomicBool = AtomicBool::new(false);
static LAST_REPAINT: Mutex<Option<Instant>> = Mutex::new(None);

pub fn set_ui_interest(on: bool) {
    UI_INTEREST.store(on, AO::Relaxed);
}

fn bump() {
    ix().gen.fetch_add(1, AO::SeqCst);
    if !UI_INTEREST.load(AO::Relaxed) {
        return;
    }
    // En çok saniyede bir yeniden çizim iste (yoğun disk etkinliğinde CPU harcamasın).
    {
        let mut last = LAST_REPAINT.lock().unwrap();
        if last.is_some_and(|t| t.elapsed() < Duration::from_millis(1000)) {
            return;
        }
        *last = Some(Instant::now());
    }
    let r = ix().repaint.lock().unwrap().clone();
    if let Some(r) = r {
        r();
    }
}

// ---------------------------------------------------------------------------
// İzleyici olayları önce yalnızca biriktirilir (ucuz); birkaç saniyede bir ya da bir arama
// yapılınca toplu işlenir. Aynı dosyaya art arda gelen olaylar tek işleme indirgenir.

#[derive(Clone, Copy, PartialEq)]
enum Pend {
    Add,
    Remove,
    /// Boyut/tarih değişimi: yalnızca zaten izlenen yeni öğeyse tazele
    Touch,
}

static PENDING: Mutex<Option<HashMap<String, (PathBuf, Pend)>>> = Mutex::new(None);

fn pend(p: &Path, op: Pend) {
    let mut g = PENDING.lock().unwrap();
    let m = g.get_or_insert_with(HashMap::new);
    let key = key_of(p);
    // Ekle/sil, "dokunma"yı ezer; dokunma, bekleyen ekle/sil'i değiştirmez.
    match (m.get(&key).map(|x| x.1), op) {
        (Some(Pend::Add | Pend::Remove), Pend::Touch) => {}
        _ => {
            m.insert(key, (p.to_path_buf(), op));
        }
    }
    if m.len() > 300_000 {
        m.clear();
        drop(g);
        request_rescan(Duration::from_secs(5));
    }
}

/// Biriken izleyici olaylarını dizin farkına uygular.
fn flush_pending() {
    let batch = PENDING.lock().unwrap().take();
    let Some(batch) = batch.filter(|b| !b.is_empty()) else { return };
    let i = ix();
    let mut d = i.delta.lock().unwrap();
    for (key, (p, op)) in batch {
        match op {
            Pend::Add => {
                if p.exists() {
                    d.add(&p)
                } else {
                    d.remove(&p)
                }
            }
            Pend::Remove => d.remove(&p),
            Pend::Touch => {
                if d.added.contains_key(&key) {
                    d.add(&p);
                }
            }
        }
    }
    let big = d.len() > 300_000;
    drop(d);
    if big {
        request_rescan(Duration::from_secs(5));
    }
    bump();
}

/// Dizin her değiştiğinde artan sayaç (açık aramaları tazelemek için).
pub fn generation() -> u64 {
    ix().gen.load(AO::SeqCst)
}

pub fn status() -> Status {
    let mut s = ix().status.lock().unwrap().clone();
    if s.scanning && ix().cur.read().unwrap().len() == 0 {
        s.count = ix().progress.load(AO::Relaxed);
    }
    s.live_changes = ix().delta.lock().unwrap().len();
    s
}

pub fn enabled() -> bool {
    ix().cfg.lock().unwrap().is_some()
}

/// Varsayılan dizin kökleri: tüm sabit diskler (`skip` içindekiler hariç).
/// Testlerde `RUSTFARE_INDEX_ROOTS` (noktalı virgülle ayrılmış) ile geçersiz kılınır.
pub fn default_roots(skip: &[String]) -> Vec<PathBuf> {
    if let Ok(v) = std::env::var("RUSTFARE_INDEX_ROOTS") {
        return v.split(';').filter(|s| !s.trim().is_empty()).map(|s| PathBuf::from(s.trim())).collect();
    }
    crate::platform::win::drives()
        .into_iter()
        .filter(|d| d.kind == crate::platform::win::DriveKind::Fixed && !d.fs.is_empty())
        .filter(|d| !skip.iter().any(|s| s.eq_ignore_ascii_case(&root_name(&d.root))))
        .map(|d| d.root)
        .collect()
}

pub fn default_cache_path() -> PathBuf {
    if let Ok(v) = std::env::var("RUSTFARE_INDEX_FILE") {
        return PathBuf::from(v);
    }
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("RustFare").join("index.bin")
}

/// Dizini başlatır/yeniden yapılandırır. `rescan`: önbellek yüklendikten sonra
/// arka planda tazeleme taraması yapılsın mı (ek pencerelerde yapılmaz).
pub fn configure(cfg: Config, repaint: Repaint, rescan: bool) {
    let i = ix();
    *i.repaint.lock().unwrap() = Some(repaint);
    {
        let mut c = i.cfg.lock().unwrap();
        if c.as_ref() == Some(&cfg) {
            return;
        }
        *c = Some(cfg.clone());
    }
    i.cancel.lock().unwrap().store(true, AO::SeqCst);
    {
        let mut st = i.status.lock().unwrap();
        st.enabled = true;
        st.roots = cfg.roots.clone();
        st.error = None;
    }
    std::thread::spawn(move || {
        let want: Vec<String> = cfg.roots.iter().map(|r| root_name(r)).collect();
        let mut loaded = false;
        let mut age = Duration::MAX;
        if let Some((d, built, ms)) = load_cache(&cfg.cache) {
            age = built.elapsed().unwrap_or(Duration::MAX);
            if d.roots.len() == want.len() && d.roots.iter().zip(&want).all(|(a, b)| a.eq_ignore_ascii_case(b)) {
                let n = d.len() as u64;
                *i.cur.write().unwrap() = Arc::new(d);
                let mut st = i.status.lock().unwrap();
                st.count = n;
                st.built = Some(built);
                st.build_ms = ms;
                loaded = true;
            }
        }
        if !loaded {
            *i.cur.write().unwrap() = Arc::new(IndexData::default());
        }
        bump();
        start_watcher(&cfg);
        // Önbellek tazeyse yeniden tarama: çalışırken izleyici dizini güncel tutar. Yalnızca
        // dizin yoksa ya da eskiyse (uygulama uzun süre kapalı kaldıysa) baştan taranır.
        if !loaded || (rescan && age > RESCAN_AFTER) {
            // Önbellek varsa açılışla yarışmamak için biraz bekle.
            if loaded {
                std::thread::sleep(Duration::from_secs(20));
            }
            run_scan(loaded, true);
        }
        static LOOP: AtomicBool = AtomicBool::new(false);
        if !LOOP.swap(true, AO::SeqCst) {
            rescan_loop();
        }
    });
}

/// Dizini kapatır ve bellekten atar.
pub fn disable() {
    let i = ix();
    *i.cfg.lock().unwrap() = None;
    i.cancel.lock().unwrap().store(true, AO::SeqCst);
    *i.watcher.lock().unwrap() = None;
    *i.cur.write().unwrap() = Arc::new(IndexData::default());
    *i.live.lock().unwrap() = None;
    *i.delta.lock().unwrap() = Delta::default();
    *i.status.lock().unwrap() = Status::default();
    bump();
}

/// Dizini baştan oluşturur (Ayarlar > "Şimdi yeniden oluştur").
pub fn rebuild() {
    if enabled() {
        std::thread::spawn(|| run_scan(true, false));
    }
}

/// Önbellek bu süreden eskiyse açılışta baştan taranır.
const RESCAN_AFTER: Duration = Duration::from_secs(12 * 3600);
/// İki tarama arasında en az bu kadar süre geçer (izleyici taşmalarında art arda taramasın).
const MIN_RESCAN_GAP: Duration = Duration::from_secs(30 * 60);
static LAST_SCAN_END: Mutex<Option<Instant>> = Mutex::new(None);

fn rescan_loop() {
    // Biriken olayları işle; izleyici taşma bildirirse ya da çok fazla değişiklik birikirse yeniden tara.
    loop {
        std::thread::sleep(Duration::from_secs(3));
        if !enabled() {
            continue;
        }
        flush_pending();
        let due = *ix().rescan_due.lock().unwrap();
        if due.is_some_and(|t| Instant::now() >= t) {
            *ix().rescan_due.lock().unwrap() = None;
            run_scan(true, false);
        }
    }
}

fn request_rescan(after: Duration) {
    let mut d = ix().rescan_due.lock().unwrap();
    if d.is_none() {
        let mut due = Instant::now() + after;
        if let Some(last) = *LAST_SCAN_END.lock().unwrap() {
            due = due.max(last + MIN_RESCAN_GAP);
        }
        *d = Some(due);
    }
}

/// `wait`: süren (iptal edilmiş) bir taramanın bitmesini bekle (yapılandırma değişince).
fn run_scan(background: bool, wait: bool) {
    let i = ix();
    let t = Instant::now();
    while i.scanning.swap(true, AO::SeqCst) {
        if !wait || t.elapsed() > Duration::from_secs(60) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let Some(cfg) = i.cfg.lock().unwrap().clone() else {
        i.scanning.store(false, AO::SeqCst);
        return;
    };
    let cancel = Arc::new(AtomicBool::new(false));
    *i.cancel.lock().unwrap() = cancel.clone();
    i.progress.store(0, AO::SeqCst);
    i.status.lock().unwrap().scanning = true;
    bump();
    let t0 = Instant::now();
    let have = i.cur.read().unwrap().len() > 0;
    let sink = Arc::new(Mutex::new(IndexData::default()));
    if !have {
        *i.live.lock().unwrap() = Some(sink.clone());
    }
    let excludes: HashSet<String> = cfg.excludes.iter().map(|p| key_of(p)).collect();
    let ok = scan_into(&cfg.roots, &excludes, &sink, &cancel, &i.progress, background && have, &bump);
    *i.live.lock().unwrap() = None;
    if ok && enabled() {
        let mut data = std::mem::take(&mut *sink.lock().unwrap());
        data.shrink();
        let n = data.len() as u64;
        let ms = t0.elapsed().as_millis() as u64;
        let built = SystemTime::now();
        let data = Arc::new(data);
        *i.cur.write().unwrap() = data.clone();
        {
            // Tarama başladıktan sonraki değişiklikleri koru.
            let mut d = i.delta.lock().unwrap();
            d.added.retain(|_, (_, t)| *t >= t0);
            d.removed.retain(|_, t| *t >= t0);
        }
        {
            let mut st = i.status.lock().unwrap();
            st.count = n;
            st.built = Some(built);
            st.build_ms = ms;
            st.scanning = false;
        }
        i.scanning.store(false, AO::SeqCst);
        *LAST_SCAN_END.lock().unwrap() = Some(Instant::now());
        bump();
        if let Err(e) = save_cache(&cfg.cache, &data, built, ms) {
            i.status.lock().unwrap().error = Some(format!("Dizin önbelleği yazılamadı: {e}"));
        }
    } else {
        i.status.lock().unwrap().scanning = false;
        i.scanning.store(false, AO::SeqCst);
        bump();
    }
}

fn start_watcher(cfg: &Config) {
    use notify::event::{EventKind, ModifyKind, RenameMode};
    let cache_dir = cfg.cache.parent().map(key_of).unwrap_or_default();
    let w = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let Ok(ev) = res else {
            request_rescan(Duration::from_secs(30));
            return;
        };
        if ev.need_rescan() {
            request_rescan(Duration::from_secs(30));
            return;
        }
        let skip = |p: &Path| !cache_dir.is_empty() && key_of(p).starts_with(&cache_dir);
        match ev.kind {
            EventKind::Create(_) | EventKind::Modify(ModifyKind::Name(RenameMode::To)) => {
                ev.paths.iter().filter(|p| !skip(p)).for_each(|p| pend(p, Pend::Add));
            }
            EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(RenameMode::From)) => {
                ev.paths.iter().filter(|p| !skip(p)).for_each(|p| pend(p, Pend::Remove));
            }
            EventKind::Modify(ModifyKind::Name(RenameMode::Both)) if ev.paths.len() == 2 => {
                pend(&ev.paths[0], Pend::Remove);
                pend(&ev.paths[1], Pend::Add);
            }
            EventKind::Modify(ModifyKind::Name(_)) => {
                // Ekle olarak işaretle: işlenirken dosya yoksa silinmiş sayılır.
                ev.paths.iter().filter(|p| !skip(p)).for_each(|p| pend(p, Pend::Add));
            }
            EventKind::Modify(_) => {
                ev.paths.iter().filter(|p| !skip(p)).for_each(|p| pend(p, Pend::Touch));
            }
            _ => {}
        }
    });
    match w {
        Ok(mut w) => {
            for r in &cfg.roots {
                let _ = w.watch(r, notify::RecursiveMode::Recursive);
            }
            *ix().watcher.lock().unwrap() = Some(w);
        }
        Err(e) => ix().status.lock().unwrap().error = Some(format!("Değişiklik izleyici başlatılamadı: {e}")),
    }
}

/// Dizinde arar; en çok `cap` sonuç döndürür, `total` tüm eşleşme sayısıdır.
pub fn query(q: &str, cap: usize, cancel: &AtomicBool) -> QueryResult {
    flush_pending();
    let i = ix();
    let query = Query::parse(q);
    if query.is_empty() {
        return QueryResult { entries: Vec::new(), total: 0 };
    }
    let cur = i.cur.read().unwrap().clone();
    let live = i.live.lock().unwrap().clone();
    let run = |d: &IndexData| {
        let (ids, total) = query_data(d, &query, cap, cancel);
        let entries: Vec<(String, Entry)> = ids.into_iter().map(|id| (d.build_path(id, true), d.entry(id))).collect();
        (entries, total)
    };
    let (mut base, mut total) = if cur.len() == 0 {
        match live {
            Some(l) => run(&l.lock().unwrap()),
            None => (Vec::new(), 0),
        }
    } else {
        run(&cur)
    };
    let d = i.delta.lock().unwrap();
    if !d.removed.is_empty() || !d.added.is_empty() {
        let before = base.len();
        base.retain(|(lp, _)| !d.is_removed(lp) && !d.added.contains_key(lp));
        total = total.saturating_sub(before - base.len());
        for (k, (e, _)) in &d.added {
            if d.is_removed(k) {
                continue;
            }
            let lname = e.name.to_lowercase();
            if query.matches(&lname, e.is_dir, &mut || k.clone()) {
                total += 1;
                if base.len() < cap {
                    base.push((k.clone(), e.clone()));
                }
            }
        }
    }
    QueryResult { entries: base.into_iter().map(|(_, e)| e).collect(), total }
}

/// Arama sekmesinin kullandığı tanıtıcıyla arka planda sorgu.
pub fn spawn_query(q: String, on_update: impl Fn() + Send + 'static) -> SearchHandle {
    let mut h = SearchHandle::new();
    h.global = true;
    let (results, done, cancel, scanned, total) = (h.results.clone(), h.done.clone(), h.cancel.clone(), h.scanned.clone(), h.total.clone());
    std::thread::spawn(move || {
        let r = query(&q, RESULT_CAP, &cancel);
        if cancel.load(AO::Relaxed) {
            return;
        }
        scanned.store(status().count, AO::Relaxed);
        total.store(r.total as u64, AO::Relaxed);
        *results.lock().unwrap() = r.entries;
        done.store(true, AO::Relaxed);
        on_update();
    });
    h
}

#[cfg(test)]
pub(crate) mod test_api {
    use super::*;

    /// Testler için: verilen kökleri doğrudan tarayıp sorgulanabilir bir dizin döndürür.
    pub fn build(roots: &[PathBuf], excludes: &[PathBuf]) -> IndexData {
        let sink = Mutex::new(IndexData::default());
        let ex: HashSet<String> = excludes.iter().map(|p| key_of(p)).collect();
        assert!(scan_into(roots, &ex, &sink, &AtomicBool::new(false), &AtomicU64::new(0), false, &|| {}));
        let mut d = sink.into_inner().unwrap();
        d.shrink();
        d
    }

    pub fn find(d: &IndexData, q: &str) -> (Vec<String>, usize) {
        let (ids, total) = query_data(d, &Query::parse(q), usize::MAX, &AtomicBool::new(false));
        let mut v: Vec<String> = ids.into_iter().map(|i| d.path(i)).collect();
        v.sort();
        (v, total)
    }

    /// Sıralı sorgu: en çok `cap` sonuç, sıralama motorun verdiği gibi.
    pub fn find_ranked(d: &IndexData, q: &str, cap: usize) -> Vec<String> {
        let (ids, _) = query_data(d, &Query::parse(q), cap, &AtomicBool::new(false));
        ids.into_iter().map(|i| d.path(i).rsplit('\\').next().unwrap_or("").to_string()).collect()
    }

    /// Diske dokunmadan bellekte `n` öğelik yapay dizin (hız ölçümü için).
    pub fn synthetic(n: usize) -> IndexData {
        let mut d = IndexData::default();
        let root = d.push(NO_PARENT, "X:", ATTR_DIR, 0, 0);
        d.roots.push("X:".into());
        let words = ["rapor", "fatura", "Proje", "ödev", "resim", "müzik", "video", "yedek", "taslak", "Sunum"];
        let exts = ["txt", "pdf", "docx", "png", "jpg", "rs", "mp3", "zip"];
        let mut dirs = vec![root];
        for i in 0..n {
            let parent = dirs[i % dirs.len()];
            if i % 20 == 0 {
                let id = d.push(parent, &format!("{}_{i}", words[i % 10]), ATTR_DIR, 0, 0);
                dirs.push(id);
            } else {
                d.push(parent, &format!("{} {} {i}.{}", words[i % 10], words[(i / 10) % 10], exts[i % 8]), 0x20, i as u64, 0);
            }
        }
        d.shrink();
        d
    }

    pub fn roundtrip(d: &IndexData, file: &Path) -> IndexData {
        save_cache(file, d, SystemTime::now(), 1).unwrap();
        load_cache(file).unwrap().0
    }

    /// Uygulamadaki gibi: en çok RESULT_CAP sonuç için Entry üretir.
    pub fn app_query(d: &IndexData, q: &str) -> (usize, usize) {
        let (ids, total) = query_data(d, &Query::parse(q), RESULT_CAP, &AtomicBool::new(false));
        let v: Vec<Entry> = ids.into_iter().map(|i| d.entry(i)).collect();
        (v.len(), total)
    }

    /// Dizinin bellekte kapladığı bayt (ayrılmış kapasite dahil).
    pub fn mem_bytes(d: &IndexData) -> usize {
        d.mem_bytes()
    }

    pub fn roundtrip_load(file: &Path) -> Option<usize> {
        load_cache(file).map(|x| x.0.len())
    }
}

#[cfg(test)]
mod tests;
