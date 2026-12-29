//! Windows'u hafifletme (Ayarlar → Hafifletme, ADR 0015): açılış programları, bellek/CPU tüketenler, animasyonlar ve
//! Windows Search hizmeti. Süreç kapatılmaz; her değişiklik Windows'un kendi ayarıdır ve geri alınabilir.

use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use windows::core::{Owned, BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{ERROR_SUCCESS, FILETIME};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::{GetSystemTimeAsFileTime, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::platform::win::{from_wide, wide};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
/// Görev Yöneticisi'nin "Başlangıç" sekmesindeki aç/kapa kayıtları.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

#[derive(Clone, Debug)]
pub struct StartupItem {
    pub name: String,
    pub command: String,
    pub enabled: bool,
    /// Bütün kullanıcılar için kayıtlı: değiştirmek yönetici izni ister.
    pub machine: bool,
    approved_key: String,
}

fn values(root: HKEY, key: &str) -> Vec<(String, Vec<u8>)> {
    let k = wide(key);
    let mut out = Vec::new();
    unsafe {
        let mut h = HKEY::default();
        if RegOpenKeyExW(root, PCWSTR(k.as_ptr()), None, KEY_READ, &mut h).is_err() {
            return out;
        }
        for i in 0.. {
            let mut name = [0u16; 512];
            let mut data = vec![0u8; 8192];
            let (mut nl, mut dl) = (name.len() as u32, data.len() as u32);
            let r = RegEnumValueW(h, i, Some(PWSTR(name.as_mut_ptr())), &mut nl, None, None, Some(data.as_mut_ptr()), Some(&mut dl));
            if r != ERROR_SUCCESS {
                break;
            }
            data.truncate(dl as usize);
            out.push((String::from_utf16_lossy(&name[..nl as usize]), data));
        }
        let _ = RegCloseKey(h);
    }
    out
}

/// İlk bayt tekse kapalı; kayıt yoksa açık.
fn approved(v: Option<&Vec<u8>>) -> bool {
    v.and_then(|d| d.first()).is_none_or(|b| b & 1 == 0)
}

pub fn startup_items() -> Vec<StartupItem> {
    let mut out = Vec::new();
    let mut add = |root: HKEY, sub: &str, found: Vec<(String, String)>| {
        let approved_key = format!("{APPROVED}\\{sub}");
        let state: HashMap<String, Vec<u8>> = values(root, &approved_key).into_iter().collect();
        for (name, command) in found.into_iter().filter(|(n, _)| !n.is_empty()) {
            out.push(StartupItem { enabled: approved(state.get(&name)), name, command, machine: root == HKEY_LOCAL_MACHINE, approved_key: approved_key.clone() });
        }
    };
    let run = |root: HKEY, key: &str| -> Vec<(String, String)> {
        let text = |d: Vec<u8>| from_wide(&d.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>());
        values(root, key).into_iter().map(|(n, d)| (n, text(d))).collect()
    };
    let folder = |base: Option<PathBuf>| -> Vec<(String, String)> {
        let Some(dir) = base.map(|b| b.join(r"Microsoft\Windows\Start Menu\Programs\Startup")) else { return Vec::new() };
        let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
        files.map(|e| (e.file_name().to_string_lossy().to_string(), e.path().display().to_string())).filter(|(n, _)| !n.eq_ignore_ascii_case("desktop.ini")).collect()
    };
    add(HKEY_CURRENT_USER, "Run", run(HKEY_CURRENT_USER, RUN));
    add(HKEY_CURRENT_USER, "StartupFolder", folder(dirs::config_dir()));
    add(HKEY_LOCAL_MACHINE, "Run", run(HKEY_LOCAL_MACHINE, RUN));
    add(HKEY_LOCAL_MACHINE, "Run32", run(HKEY_LOCAL_MACHINE, RUN32));
    add(HKEY_LOCAL_MACHINE, "StartupFolder", folder(std::env::var_os("ProgramData").map(PathBuf::from)));
    // Açık/kapalı durumuna göre sıralama yok: tıklanan satır yerinden oynamamalı.
    out.sort_by_key(|i| (i.machine, i.name.to_lowercase()));
    out
}

/// Görev Yöneticisi'yle aynı kaydı yazar; programın kendi açılış kaydına dokunulmaz.
pub fn set_startup(item: &StartupItem, on: bool) -> Result<(), String> {
    if item.machine {
        return Err("Bütün kullanıcılar için kayıtlı; Görev Yöneticisi'nden değiştirin.".into());
    }
    let mut data = [0u8; 12];
    data[0] = if on { 2 } else { 3 };
    if !on {
        let t = unsafe { GetSystemTimeAsFileTime() };
        data[4..8].copy_from_slice(&t.dwLowDateTime.to_le_bytes());
        data[8..].copy_from_slice(&t.dwHighDateTime.to_le_bytes());
    }
    let (k, n) = (wide(&item.approved_key), wide(&item.name));
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()), REG_BINARY.0, Some(data.as_ptr() as *const c_void), 12) }
        .ok()
        .map_err(|e| e.message())
}

// ---------------------------------------------------------------------------

/// Aynı adlı süreçlerin toplamı.
#[derive(Clone, Debug)]
pub struct Usage {
    pub name: String,
    pub count: u32,
    /// Özel bellek (bayt)
    pub mem: u64,
    /// Bütün işlemcinin yüzdesi
    pub cpu: f32,
}

/// pid → (ad, özel bellek, CPU süresi 100 ns). Korumalı süreçler okunamaz, atlanır.
fn processes() -> HashMap<u32, (String, u64, u64)> {
    let mut out = HashMap::new();
    let ft = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let snap = Owned::new(snap);
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(*snap, &mut e).is_ok();
        while more {
            if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, e.th32ProcessID) {
                let h = Owned::new(h);
                let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
                let (mut c, mut x, mut k, mut u) = Default::default();
                if GetProcessMemoryInfo(*h, &mut m as *mut _ as *mut PROCESS_MEMORY_COUNTERS, size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32).is_ok()
                    && GetProcessTimes(*h, &mut c, &mut x, &mut k, &mut u).is_ok()
                {
                    out.insert(e.th32ProcessID, (from_wide(&e.szExeFile), m.PrivateUsage as u64, ft(k) + ft(u)));
                }
            }
            more = Process32NextW(*snap, &mut e).is_ok();
        }
    }
    out
}

/// En çok bellek kullanan programlar. CPU için bir saniye arayla iki kez ölçer (arka planda çağırın).
pub fn usage() -> Vec<Usage> {
    let (a, t) = (processes(), Instant::now());
    std::thread::sleep(Duration::from_secs(1));
    let b = processes();
    let span = t.elapsed().as_secs_f64() * 1e7 * std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
    let mut by: HashMap<String, Usage> = HashMap::new();
    for (pid, (name, mem, cpu)) in b {
        let before = a.get(&pid).filter(|p| p.0 == name).map_or(cpu, |p| p.2);
        let u = by.entry(name.to_lowercase()).or_insert(Usage { name, count: 0, mem: 0, cpu: 0.0 });
        u.count += 1;
        u.mem += mem;
        u.cpu += (cpu.saturating_sub(before) as f64 / span * 100.0) as f32;
    }
    let mut v: Vec<Usage> = by.into_values().collect();
    v.sort_by_key(|u| std::cmp::Reverse(u.mem));
    v
}

/// (toplam, boş) fiziksel bellek, bayt.
pub fn memory() -> (u64, u64) {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let _ = unsafe { GlobalMemoryStatusEx(&mut m) };
    (m.ullTotalPhys, m.ullAvailPhys)
}

// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anim {
    /// Pencereyi küçültme/büyütme
    Windows,
    /// Pencere içindeki denetimler (menü, liste, düğme)
    Controls,
}

pub fn anim(a: Anim) -> bool {
    unsafe {
        match a {
            Anim::Windows => {
                // Kayıtlı tercih: çubuk açıkken oturumdaki değeri kendi animasyonu için kapatır (ADR 0047).
                let saved = values(HKEY_CURRENT_USER, r"Control Panel\Desktop\WindowMetrics").into_iter().find(|(n, _)| n == "MinAnimate");
                saved.is_none_or(|(_, v)| v.first() != Some(&b'0'))
            }
            Anim::Controls => {
                let mut b = BOOL(0);
                let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut b as *mut _ as *mut c_void), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
                b.as_bool()
            }
        }
    }
}

/// Pencere küçültme animasyonunu yalnızca bu oturum için açar ya da kapatır; kayıtlı tercih değişmez, duyurulmaz.
pub fn session_window_anim(on: bool) {
    let mut i = ANIMATIONINFO { cbSize: size_of::<ANIMATIONINFO>() as u32, iMinAnimate: on as i32 };
    let _ = unsafe { SystemParametersInfoW(SPI_SETANIMATION, i.cbSize, Some(&mut i as *mut _ as *mut c_void), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
}

/// Bütün pencerelere duyurulur; yanıt vermeyen pencere bekletebilir (arka planda çağırın).
pub fn set_anim(a: Anim, on: bool) -> Result<(), String> {
    let flags = SPIF_UPDATEINIFILE | SPIF_SENDCHANGE;
    unsafe {
        match a {
            Anim::Windows => {
                let mut i = ANIMATIONINFO { cbSize: size_of::<ANIMATIONINFO>() as u32, iMinAnimate: on as i32 };
                SystemParametersInfoW(SPI_SETANIMATION, i.cbSize, Some(&mut i as *mut _ as *mut c_void), flags)
            }
            Anim::Controls => SystemParametersInfoW(SPI_SETCLIENTAREAANIMATION, 0, Some(on as usize as *mut c_void), flags),
        }
    }
    .map_err(|e| e.message())
}

/// Windows Search hizmeti açılışta başlıyor mu? Hizmet yoksa None.
pub fn search_service() -> Option<bool> {
    let start = values(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Services\WSearch").into_iter().find(|(n, _)| n == "Start")?.1;
    Some(start.first() != Some(&4))
}

/// Yönetici onayı ister; bir sonraki açılışta geçerli olur.
pub fn set_search_service(on: bool) -> Result<(), String> {
    let sc = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join(r"System32\sc.exe");
    crate::platform::win::launch_as_admin(&sc, if on { "config WSearch start= delayed-auto" } else { "config WSearch start= disabled" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_toggle_roundtrip_in_test_key() {
        let key = r"Software\RustFare_TuneTest\Run";
        let item = StartupItem { name: "Örnek".into(), command: String::new(), enabled: true, machine: false, approved_key: key.into() };
        let state = || approved(values(HKEY_CURRENT_USER, key).into_iter().collect::<HashMap<_, _>>().get("Örnek"));
        assert!(state(), "kayıt yoksa açık sayılır");
        set_startup(&item, false).unwrap();
        assert!(!state());
        set_startup(&item, true).unwrap();
        assert!(state());
        assert!(set_startup(&StartupItem { machine: true, ..item }, false).is_err());
        crate::platform::win::reg_delete_tree("Software", "RustFare_TuneTest");
    }

    #[test]
    fn approved_bytes_match_task_manager() {
        for (b, on) in [(0u8, true), (2, true), (6, true), (3, false), (7, false)] {
            assert_eq!(approved(Some(&vec![b, 0, 0, 0])), on);
        }
    }

    #[test]
    fn usage_sees_this_process() {
        let me = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().to_string();
        let u = usage();
        let mine = u.iter().find(|x| x.name.eq_ignore_ascii_case(&me)).expect("kendi sürecimiz listede");
        assert!(mine.mem > 0 && mine.cpu <= 100.0);
        let (total, free) = memory();
        assert!(free > 0 && free < total);
    }
}
