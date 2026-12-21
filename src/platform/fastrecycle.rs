//! Hızlı Geri Dönüşüm Kutusu: öğeyi Windows'un kutuyu tuttuğu biçimde tek bir yeniden adlandırmayla kutuya taşır.
//!
//! Uyarlama: rustyfiles `crates/rf-win/src/fastrecycle.rs` (MIT, Copyright (c) 2026 Özer Güzel); bkz. THIRD_PARTY_NOTICES.md.
//!
//! NEDEN: Windows'un motoru bir klasörü dosya dosya işler (20.000 dosya ~47 sn). NTFS sürücüde kutu bir klasördür,
//! `X:\$Recycle.Bin\<kullanıcı SID>`: kutudaki öğe, öğenin kendisinin `$R<6 karakter><uzantı>` adıyla taşınmış hâlidir;
//! yanında nereden geldiğini, ne zaman ve ne büyüklükte olduğunu söyleyen küçük bir `$I<aynı>` dosyası durur. Aynı sürücüde
//! yeniden adlandırma bütün bir klasör için tek adımdır. Öğeler sonra kutunun her öğesi gibidir: Explorer listeler, geri
//! yükler, boşaltır; Gezgin Fare'nin geri alması (`trash` crate'i) de onları bulur.
//!
//! Yalnızca sonucun Windows'unkinden farklı olamayacağı yerde kullanılır, gerisi motora bırakılır: sabit NTFS sürücü, Windows'un
//! bu kullanıcı için zaten oluşturduğu ve bu kullanıcıya (ya da sisteme) ait bir kutu klasörü, açık bir kutu, kutunun
//! en büyük boyutuna sığan öğeler. Yeniden adlandırılamayan (kullanımdaki) ve içeriği yalnızca bulutta olan öğeler de motora gider.
//!
//! `$I` biçimi (sürüm 2, Windows 10 ve sonrası): 8 bayt sürüm (2), 8 bayt boyut, 8 bayt silinme zamanı (FILETIME, UTC),
//! 4 bayt yolun UTF-16 uzunluğu (sondaki NUL dahil), ardından NUL ile biten UTF-16 yol.

use std::path::{Path, PathBuf};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{ConvertSidToStringSidW, GetNamedSecurityInfoW, SE_FILE_OBJECT};
use windows::Win32::Security::{GetTokenInformation, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetVolumeInformationW, GetVolumeNameForVolumeMountPointW, MOVE_FILE_FLAGS, MoveFileExW};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use super::win::wide;

/// Verilen yollardan yapabildiklerini kutuya taşır: (taşınanlar, motora kalanlar). Sürücü ya da kutu emin olunacak türden
/// değilse hiçbir şey yapmaz, hepsi geri döner.
pub fn recycle(paths: &[PathBuf]) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let all = || (Vec::new(), paths.to_vec());
    let Some(root) = paths.first().and_then(|p| drive_root(p)) else { return all() };
    if paths.iter().any(|p| drive_root(p).as_deref() != Some(root.as_str())) || !is_fixed(&root) || !is_ntfs(&root) {
        return all();
    }
    let Some(sid) = current_sid() else { return all() };
    let top = PathBuf::from(format!(r"{root}$Recycle.Bin"));
    let bin = top.join(&sid);
    // Windows kutuyu kendi izinleriyle ilk silmede oluşturur: o seferi motor yapar.
    if !bin.is_dir() {
        return all();
    }
    // Kutu, Windows'un bu kullanıcı için yaptığı klasör olmalı: bağlantı değil, sahibi kullanıcı ya da sistem. Yoksa başka bir
    // yerel kullanıcının önceden oluşturduğu bir klasöre öğeler taşınabilirdi.
    if is_reparse(&top) || is_reparse(&bin) || !owned_by_user_or_system(owner_sid(&bin).as_deref(), &sid) {
        return all();
    }
    let bin_lower = top.to_string_lossy().to_lowercase();
    if paths.iter().any(|p| p.to_string_lossy().to_lowercase().starts_with(&bin_lower) || p.parent().and_then(|q| q.parent()).is_none()) {
        return all();
    }
    let sizes: Vec<(u64, bool)> = paths.iter().map(|p| size_of_parallel(p)).collect();
    let Some(already) = held_in(&bin) else { return all() };
    let incoming: u64 = sizes.iter().filter(|(_, cloud)| !cloud).map(|(s, _)| s).sum();
    if !bin_accepts(bin_settings(&root), already + incoming) {
        return all();
    }

    let (mut done, mut rest) = (Vec::new(), Vec::new());
    let deleted = now_filetime();
    let mut seed = deleted ^ (std::process::id() as u64).rotate_left(32);
    for (p, &(size, cloud)) in paths.iter().zip(&sizes) {
        if cloud {
            // Kutuya taşımak önce bütün içeriği buluttan indirirdi.
            rest.push(p.clone());
            continue;
        }
        let original = p.to_string_lossy();
        let original = original.strip_prefix(r"\\?\").unwrap_or(&original).replace('/', "\\");
        match recycle_one(p, &original, size, deleted, &bin, &mut seed) {
            Some(is_dir) => {
                notify_gone(p, is_dir);
                done.push(p.clone());
            }
            None => rest.push(p.clone()),
        }
    }
    if !done.is_empty() {
        notify_bin();
    }
    (done, rest)
}

/// Windows'un bu öğeyi kutuya kesinlikle koymayacağı durumun nedeni (o zaman sormadan kalıcı silerdi): sürücünün kutusu
/// yok (ağ, çıkarılabilir), kutu kapalı ya da öğe kutunun ayarlı en büyük boyutundan büyük. Yalnızca emin olunanlar;
/// diskte boyut ölçer, arayüz iş parçacığında çağrılmaz. Fikir: rustyfiles `bin_refuses` (MIT).
pub fn bin_refuses(p: &Path) -> Option<&'static str> {
    let Some(root) = drive_root(p) else { return Some("ağ konumunda Geri Dönüşüm Kutusu yok") };
    if !is_fixed(&root) {
        return Some("bu sürücüde Geri Dönüşüm Kutusu yok");
    }
    let s = bin_settings(&root);
    if s.disabled {
        return Some("bu sürücüde Geri Dönüşüm Kutusu kapalı");
    }
    match s.max_bytes {
        Some(max) if size_of_parallel(p).0 > max => Some("Geri Dönüşüm Kutusu'na sığmıyor"),
        _ => None,
    }
}

/// `$I` dosyasının içeriği.
fn info_bytes(size: u64, deleted: u64, original: &str) -> Vec<u8> {
    let path: Vec<u16> = original.encode_utf16().chain(std::iter::once(0)).collect();
    let mut b = Vec::with_capacity(28 + path.len() * 2);
    b.extend_from_slice(&2u64.to_le_bytes());
    b.extend_from_slice(&size.to_le_bytes());
    b.extend_from_slice(&deleted.to_le_bytes());
    b.extend_from_slice(&(path.len() as u32).to_le_bytes());
    for u in path {
        b.extend_from_slice(&u.to_le_bytes());
    }
    b
}

/// Kutudaki adlar: `$R`/`$I` + altı karakter + öğenin uzantısı (Windows'un verdiği gibi).
fn bin_names(item: &Path, six: &str) -> (String, String) {
    let ext = item.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (format!("$R{six}{ext}"), format!("$I{six}{ext}"))
}

/// Kutunun alfabesinden (A-Z, 0-9) altı karakter.
fn six_of(mut n: u64) -> String {
    const A: &[u8; 36] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    (0..6)
        .map(|_| {
            let c = A[(n % 36) as usize] as char;
            n /= 36;
            c
        })
        .collect()
}

/// İçerik yalnızca bulutta mı (OFFLINE, RECALL_ON_OPEN, RECALL_ON_DATA_ACCESS)?
fn online_only(attrs: u32) -> bool {
    attrs & (0x1000 | 0x40000 | 0x400000) != 0
}

fn attrs_of(m: &std::fs::Metadata) -> u32 {
    use std::os::windows::fs::MetadataExt;
    m.file_attributes()
}

/// Bir dosyanın ya da klasör ağacının bayt toplamı (bağlantılar izlenmez) ve içinde yalnızca bulutta olan bir şey var mı.
fn size_of(p: &Path) -> (u64, bool) {
    let Ok(m) = std::fs::symlink_metadata(p) else { return (0, false) };
    let cloud = online_only(attrs_of(&m));
    if !m.is_dir() || cloud {
        return (m.len(), cloud);
    }
    let (mut total, mut cloud) = (0, false);
    let mut stack = vec![p.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let Ok(m) = e.metadata() else { continue };
            let entry_cloud = online_only(attrs_of(&m));
            cloud |= entry_cloud;
            if m.is_dir() && !m.file_type().is_symlink() && !entry_cloud {
                stack.push(e.path());
            } else {
                total += m.len();
            }
        }
    }
    (total, cloud)
}

/// [`size_of`], alt klasörler birkaç iş parçacığına paylaştırılarak.
fn size_of_parallel(p: &Path) -> (u64, bool) {
    let Ok(m) = std::fs::symlink_metadata(p) else { return (0, false) };
    let cloud = online_only(attrs_of(&m));
    if !m.is_dir() || cloud {
        return (m.len(), cloud);
    }
    let Ok(rd) = std::fs::read_dir(p) else { return (0, false) };
    let (mut total, mut cloud, mut dirs) = (0, false, Vec::new());
    for e in rd.flatten() {
        let Ok(m) = e.metadata() else { continue };
        let entry_cloud = online_only(attrs_of(&m));
        cloud |= entry_cloud;
        if m.is_dir() && !m.file_type().is_symlink() && !entry_cloud {
            dirs.push(e.path());
        } else {
            total += m.len();
        }
    }
    let add = |(b, c): (u64, bool), (db, dc): (u64, bool)| (b + db, c || dc);
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).min(8).min(dirs.len());
    let (bytes, inner) = if threads <= 1 {
        dirs.iter().map(|d| size_of(d)).fold((0, false), add)
    } else {
        std::thread::scope(|s| {
            let handles: Vec<_> = dirs.chunks(dirs.len().div_ceil(threads)).map(|g| s.spawn(move || g.iter().map(|d| size_of(d)).fold((0, false), add))).collect();
            handles.into_iter().map(|h| h.join().unwrap_or((0, false))).fold((0, false), add)
        })
    };
    (total + bytes, cloud || inner)
}

/// Düz sürücü harfli yolun `X:\` kökü; paylaşım ve aygıt yolları için `None`.
fn drive_root(p: &Path) -> Option<String> {
    let s = p.to_string_lossy();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    let b = s.as_bytes();
    (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')).then(|| format!("{}:\\", (b[0] as char).to_ascii_uppercase()))
}

fn is_fixed(root: &str) -> bool {
    let w = wide(root);
    unsafe { GetDriveTypeW(PCWSTR(w.as_ptr())) == 3 } // DRIVE_FIXED
}

fn is_ntfs(root: &str) -> bool {
    let w = wide(root);
    let mut fs = [0u16; 32];
    unsafe { GetVolumeInformationW(PCWSTR(w.as_ptr()), None, None, None, None, Some(&mut fs)) }.is_ok()
        && String::from_utf16_lossy(&fs[..fs.iter().position(|&c| c == 0).unwrap_or(0)]).eq_ignore_ascii_case("NTFS")
}

/// Kutu klasöründeki öğelerin toplamı, `$I` kayıtlarından (8. bayttaki boyut). Klasör okunamazsa `None`.
fn held_in(bin: &Path) -> Option<u64> {
    use std::io::Read;
    let mut total = 0u64;
    for e in std::fs::read_dir(bin).ok()?.flatten() {
        if !e.file_name().to_string_lossy().starts_with("$I") {
            continue;
        }
        let mut head = [0u8; 16];
        if std::fs::File::open(e.path()).and_then(|mut f| f.read_exact(&mut head)).is_ok() {
            total += u64::from_le_bytes(head[8..16].try_into().unwrap());
        }
    }
    Some(total)
}

#[derive(Debug, Clone, Copy, Default)]
struct BinSettings {
    /// Kutu kapalı ("dosyaları hemen kaldır") ya da ilke kutuyu yasaklıyor.
    disabled: bool,
    /// Sürücü için ayarlı en büyük boyut.
    max_bytes: Option<u64>,
    /// Sürücünün boyutu (0 = bilinmiyor).
    drive_bytes: u64,
}

/// Kutu bu kadarını alır mı? Ayarlı bir üst sınır yoksa Windows'un varsayılanı sürücünün yaklaşık onda biridir.
fn bin_accepts(s: BinSettings, size: u64) -> bool {
    !s.disabled
        && match (s.max_bytes, s.drive_bytes) {
            (Some(max), _) => size <= max,
            (None, 0) => true,
            (None, drive) => size <= drive / 10,
        }
}

fn reg_u32(base: HKEY, key: &str, name: &str) -> Option<u32> {
    let (k, n) = (wide(key), wide(name));
    let mut v = 0u32;
    let mut len = 4u32;
    unsafe { RegGetValueW(base, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()), RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as *mut _), Some(&mut len)) }.ok().ok()?;
    Some(v)
}

/// Sürücünün kutu ayarları (yalnızca okunur).
fn bin_settings(root: &str) -> BinSettings {
    let mut out = BinSettings::default();
    let w = wide(root);
    let mut total = 0u64;
    unsafe {
        let _ = GetDiskFreeSpaceExW(PCWSTR(w.as_ptr()), None, Some(&mut total), None);
    }
    out.drive_bytes = total;
    const POLICY: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
    if [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().any(|b| reg_u32(b, POLICY, "NoRecycleFiles").is_some_and(|v| v != 0)) {
        out.disabled = true;
        return out;
    }
    let mut name = [0u16; 64];
    if unsafe { GetVolumeNameForVolumeMountPointW(PCWSTR(w.as_ptr()), &mut name) }.is_ok() {
        let n = String::from_utf16_lossy(&name[..name.iter().position(|&c| c == 0).unwrap_or(name.len())]);
        if let Some(guid) = n.split_once('{').and_then(|(_, r)| r.split_once('}')).map(|(g, _)| g) {
            let key = format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{{{guid}}}");
            out.disabled = reg_u32(HKEY_CURRENT_USER, &key, "NukeOnDelete").is_some_and(|v| v != 0);
            out.max_bytes = reg_u32(HKEY_CURRENT_USER, &key, "MaxCapacity").map(|mb| mb as u64 * 1024 * 1024);
        }
    }
    out
}

fn now_filetime() -> u64 {
    let f = unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() };
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

/// Bağlantı ya da junction (yeniden ayrıştırma noktası) mı? Okunamazsa evet sayılır.
fn is_reparse(p: &Path) -> bool {
    std::fs::symlink_metadata(p).map_or(true, |m| attrs_of(&m) & 0x400 != 0)
}

/// Kutu klasörünün sahibi kullanıcı, sistem ya da Yöneticiler grubu mu (Windows'un koyduğu)? Bilinmeyen sahip reddedilir.
fn owned_by_user_or_system(owner: Option<&str>, user: &str) -> bool {
    matches!(owner, Some(o) if o.eq_ignore_ascii_case(user) || o == "S-1-5-18" || o == "S-1-5-32-544")
}

fn sid_string(sid: PSID) -> Option<String> {
    unsafe {
        let mut text = windows::core::PWSTR::null();
        ConvertSidToStringSidW(sid, &mut text).ok()?;
        let s = text.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(text.0.cast())));
        s
    }
}

/// Bu sürecin kullanıcısının SID'i.
fn current_sid() -> Option<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        let mut need = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut need);
        let mut buf = vec![0u64; (need as usize).div_ceil(8).max(1)];
        let ok = need > 0 && need <= 4096 && GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr().cast()), need, &mut need).is_ok();
        let _ = CloseHandle(token);
        if !ok {
            return None;
        }
        sid_string((*(buf.as_ptr() as *const TOKEN_USER)).User.Sid)
    }
}

/// Bir dosya ya da klasörün sahibinin SID'i.
fn owner_sid(path: &Path) -> Option<String> {
    let name = wide(path);
    let mut owner = PSID::default();
    let mut sd = PSECURITY_DESCRIPTOR::default();
    unsafe {
        if GetNamedSecurityInfoW(PCWSTR(name.as_ptr()), SE_FILE_OBJECT, OWNER_SECURITY_INFORMATION, Some(&mut owner), None, None, None, &mut sd).0 != 0 {
            return None;
        }
        let out = if owner.0.is_null() { None } else { sid_string(owner) };
        let _ = LocalFree(Some(HLOCAL(sd.0)));
        out
    }
}

/// `\\?\` biçiminde, NUL ile biten yol (uzun yollar ve sonu nokta/boşlukla biten adlar için).
fn long_path(p: &Path) -> Vec<u16> {
    let s = p.to_string_lossy().replace('/', "\\");
    wide(if s.starts_with(r"\\?\") { s } else { format!(r"\\?\{s}") })
}

/// Tek öğe: önce `$I` yazılır, sonra öğe `$R` adına taşınır; taşıma olmazsa `$I` silinir ve `None` motora bırakır.
/// Başarıda öğenin klasör olup olmadığını döndürür.
fn recycle_one(p: &Path, original: &str, size: u64, deleted: u64, bin: &Path, seed: &mut u64) -> Option<bool> {
    let is_dir = std::fs::symlink_metadata(p).ok()?.is_dir();
    for _ in 0..20 {
        *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let (r, i) = bin_names(p, &six_of(*seed >> 16));
        let (r, i) = (bin.join(r), bin.join(i));
        if r.exists() || i.exists() {
            continue;
        }
        // create_new: başka bir öğenin kaydının üstüne asla yazılmaz.
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&i).ok()?;
        if std::io::Write::write_all(&mut f, &info_bytes(size, deleted, original)).is_err() {
            drop(f);
            let _ = std::fs::remove_file(&i);
            return None;
        }
        drop(f);
        let (from, to) = (long_path(p), long_path(&r));
        // Bayrak yok: aynı sürücüde yeniden adlandırma, hiçbir şeyin üstüne değil, asla kopya değil.
        if unsafe { MoveFileExW(PCWSTR(from.as_ptr()), PCWSTR(to.as_ptr()), MOVE_FILE_FLAGS(0)) }.is_ok() {
            return Some(is_dir);
        }
        let _ = std::fs::remove_file(&i);
        return None;
    }
    None
}

/// `SHUpdateRecycleBinIcon`: masaüstü simgesi ve "Geri Dönüşüm Kutusunu Boşalt" kutunun dolu/boş durumunu tazeler.
/// shell32.dll bunu adla dışa verir ama `windows` crate'inde yok; çalışırken aranır.
fn update_bin_icon() {
    use windows::core::{s, w};
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
    unsafe {
        let Ok(module) = GetModuleHandleW(w!("shell32.dll")).or_else(|_| LoadLibraryW(w!("shell32.dll"))) else { return };
        if let Some(f) = GetProcAddress(module, s!("SHUpdateRecycleBinIcon")) {
            let f: unsafe extern "system" fn() = std::mem::transmute(f);
            f();
        }
    }
}

/// Kutunun görünümlerine ve simgesine öğe geldiğini bildirir.
fn notify_bin() {
    update_bin_icon();
    use windows::Win32::UI::Shell::{FOLDERID_RecycleBinFolder, KF_FLAG_DEFAULT, SHCNE_UPDATEDIR, SHCNE_UPDATEITEM, SHCNF_IDLIST, SHChangeNotify, SHGetKnownFolderIDList};
    if let Ok(pidl) = unsafe { SHGetKnownFolderIDList(&FOLDERID_RecycleBinFolder, KF_FLAG_DEFAULT.0 as u32, None) } {
        unsafe {
            SHChangeNotify(SHCNE_UPDATEDIR, SHCNF_IDLIST, Some(pidl as *const _), None);
            SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_IDLIST, Some(pidl as *const _), None);
            windows::Win32::System::Com::CoTaskMemFree(Some(pidl as *const _));
        }
    }
}

/// Açık klasör pencerelerine (Explorer, masaüstü) öğenin gittiğini bildirir.
fn notify_gone(p: &Path, is_dir: bool) {
    use windows::Win32::UI::Shell::{SHCNE_DELETE, SHCNE_RMDIR, SHCNF_PATHW, SHChangeNotify};
    let w = wide(p);
    unsafe { SHChangeNotify(if is_dir { SHCNE_RMDIR } else { SHCNE_DELETE }, SHCNF_PATHW, Some(w.as_ptr().cast()), None) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_record_is_windows_own_format() {
        let b = info_bytes(1234, 0x01DB_0000_0000_0001, r"C:\a\ğ.txt");
        assert_eq!(&b[0..8], &2u64.to_le_bytes());
        assert_eq!(&b[8..16], &1234u64.to_le_bytes());
        assert_eq!(&b[16..24], &0x01DB_0000_0000_0001u64.to_le_bytes());
        let n = u32::from_le_bytes(b[24..28].try_into().unwrap()) as usize;
        assert_eq!(n, r"C:\a\ğ.txt".encode_utf16().count() + 1);
        assert_eq!(b.len(), 28 + n * 2);
        let units: Vec<u16> = b[28..].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        assert_eq!(String::from_utf16(&units[..n - 1]).unwrap(), r"C:\a\ğ.txt");
        assert_eq!(units[n - 1], 0);
    }

    #[test]
    fn names_roots_owners_and_limits() {
        assert_eq!(bin_names(Path::new(r"C:\x\a.tar.gz"), "ABC123"), ("$RABC123.gz".into(), "$IABC123.gz".into()));
        assert_eq!(bin_names(Path::new(r"C:\x\folder"), "ABC123"), ("$RABC123".into(), "$IABC123".into()));
        assert!(six_of(u64::MAX).bytes().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()));
        assert_eq!(drive_root(Path::new(r"c:\a")), Some(r"C:\".into()));
        assert_eq!(drive_root(Path::new(r"\\?\D:\a")), Some(r"D:\".into()));
        assert_eq!(drive_root(Path::new(r"\\server\share\a")), None);
        let me = "S-1-5-21-1-2-3-1001";
        assert!(owned_by_user_or_system(Some(me), me));
        assert!(owned_by_user_or_system(Some("S-1-5-18"), me));
        assert!(!owned_by_user_or_system(Some("S-1-5-21-1-2-3-1002"), me), "başka kullanıcının klasörü");
        assert!(!owned_by_user_or_system(None, me), "okunamayan sahip");
        assert!(online_only(0x400000) && online_only(0x1000) && !online_only(0x20));
        let gb = 1 << 30;
        let s = BinSettings { disabled: false, max_bytes: Some(10 * gb), drive_bytes: 500 * gb };
        assert!(bin_accepts(s, 2 * gb) && !bin_accepts(s, 11 * gb));
        assert!(!bin_accepts(BinSettings { disabled: true, ..s }, 1));
        assert!(!bin_accepts(BinSettings { max_bytes: None, ..s }, 51 * gb), "varsayılan: sürücünün onda biri");
    }

    #[test]
    fn bin_refuses_only_where_windows_would_delete_for_good() {
        assert!(bin_refuses(Path::new(r"\\server\share\a.txt")).is_some(), "ağ paylaşımı");
        let here = std::env::current_dir().unwrap().join("Cargo.toml");
        assert_eq!(bin_refuses(&here), None, "projenin sabit sürücüsünde kutu var");
    }

    #[test]
    fn the_bin_and_items_are_measured_from_disk() {
        let dir = std::env::temp_dir().join(format!("rf-held-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("$IABC123.txt"), info_bytes(1000, 0, r"C:\a.txt")).unwrap();
        std::fs::write(dir.join("$IDEF456"), info_bytes(2500, 0, r"C:\b")).unwrap();
        std::fs::write(dir.join("$RABC123.txt"), [0u8; 77]).unwrap();
        assert_eq!(held_in(&dir), Some(3500));
        let tree = dir.join("tree");
        for f in 0..5 {
            let d = tree.join(format!("part {f}"));
            std::fs::create_dir_all(d.join("deeper")).unwrap();
            std::fs::write(d.join("a.bin"), vec![1u8; 100 + f]).unwrap();
            std::fs::write(d.join("deeper").join("b.bin"), vec![1u8; 10]).unwrap();
        }
        std::fs::write(tree.join("top.bin"), [1u8; 7]).unwrap();
        assert_eq!(size_of_parallel(&tree), size_of(&tree));
        assert_eq!(size_of(&tree), (7 + (100 + 101 + 102 + 103 + 104) + 5 * 10, false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Gerçek kutuya bir klasör gönderir, Windows'un listesinde bulur ve Gezgin Fare'nin geri almasıyla geri getirir.
    /// Kullanıcının kutusunu değiştirir (bir test klasörü girer, çıkar): elle çalıştırılır,
    /// `cargo test fastrecycle::tests::round_trip -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn round_trip() {
        let dir = std::env::current_dir().unwrap().join("testfiles").join(format!("_rf_fastrecycle_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("inner")).unwrap();
        for i in 0..2000 {
            std::fs::write(dir.join("inner").join(format!("f{i}.txt")), format!("file {i}")).unwrap();
        }
        let t = std::time::Instant::now();
        let (done, rest) = recycle(std::slice::from_ref(&dir));
        eprintln!("2000 dosya {:?} sürede kutuda; motora kalan: {rest:?}", t.elapsed());
        assert_eq!(done, vec![dir.clone()], "proje sürücüsü hızlı yolu almalı");
        assert!(!dir.exists());
        let (restored, errors) = crate::engine::jobs::restore_paths(std::slice::from_ref(&dir));
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(restored, vec![dir.clone()]);
        assert!(dir.join("inner").join("f1999.txt").is_file(), "Windows'un listesinden geri yüklendi");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
