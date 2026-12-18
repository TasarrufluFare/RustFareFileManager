//! Gezgin Fare kurulum ve kaldırma programı.
//!
//! * Yönetici izni gerektirmez: kullanıcı için `%LOCALAPPDATA%\Programs\RustFare`
//!   klasörüne kurar (klasör değiştirilebilir).
//! * Başlat menüsü (ve isteğe bağlı masaüstü) kısayolu oluşturur.
//! * "Uygulamalar ve özellikler" listesine kaldırma kaydı ekler.
//! * İsteğe bağlı: RustFare'i varsayılan dosya yöneticisi yapar.
//!
//! Komut satırı:
//!   RustFare-Setup.exe                     → kurulum sihirbazı
//!   RustFare-Setup.exe /S | --quiet        → sessiz kurulum
//!       [--dir <klasör>] [--no-desktop] [--no-launch] [--default-fm] [--no-autostart]
//!   uninstall.exe --uninstall [--quiet] [--remove-settings]
//!   --test-root <klasör>                   → (yalnızca test) tüm sistem konumlarını
//!                                            bu klasörün altına yönlendirir

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::ffi::c_void;
use std::io::Read;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use eframe::egui::{self, Color32, RichText};
use windows::core::{Interface, BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const APP_NAME: &str = "Gezgin Fare";
/// Eski sürümlerin kısayol adı (güncellemede ve kaldırmada temizlenir).
const LEGACY_LNK: &str = "RustFare.lnk";
const VERSION: &str = env!("RUSTFARE_VERSION");
static PAYLOAD: &[u8] = include_bytes!("../payload/rustfare.zip");
static ICON_RGBA: &[u8] = include_bytes!("../../assets/icon_64.rgba");

// ---------------------------------------------------------------------------
// Ortam: sistem konumları (test kipinde hepsi test klasörüne yönlendirilir)

#[derive(Clone)]
struct Env {
    test: bool,
    default_dir: PathBuf,
    start_menu_lnk: PathBuf,
    desktop_dir: PathBuf,
    uninstall_key: String,
    settings_dir: PathBuf,
    /// Oturum açılışında başlatma anahtarı (Run)
    run_key: String,
}

impl Env {
    fn new(test_root: Option<PathBuf>) -> Self {
        match test_root {
            Some(r) => Env {
                test: true,
                default_dir: r.join("Programs").join("RustFare"),
                start_menu_lnk: r.join("StartMenu").join("Gezgin Fare.lnk"),
                desktop_dir: r.join("Desktop"),
                uninstall_key: r"Software\RustFare_SetupTest\Uninstall\RustFare".into(),
                settings_dir: r.join("AppData").join("RustFare"),
                run_key: r"Software\RustFare_SetupTest\Run".into(),
            },
            None => Env {
                test: false,
                default_dir: known_folder(&FOLDERID_LocalAppData)
                    .unwrap_or_else(|| PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()))
                    .join("Programs")
                    .join("RustFare"),
                start_menu_lnk: known_folder(&FOLDERID_Programs).unwrap_or_default().join("Gezgin Fare.lnk"),
                desktop_dir: known_folder(&FOLDERID_Desktop).unwrap_or_default(),
                uninstall_key: r"Software\Microsoft\Windows\CurrentVersion\Uninstall\RustFare".into(),
                settings_dir: known_folder(&FOLDERID_RoamingAppData).unwrap_or_default().join("RustFare"),
                run_key: r"Software\Microsoft\Windows\CurrentVersion\Run".into(),
            },
        }
    }
    fn desktop_lnk(&self) -> PathBuf {
        self.desktop_dir.join("Gezgin Fare.lnk")
    }
    /// Eski adla ("RustFare") oluşturulmuş Başlat menüsü ve masaüstü kısayollarını siler.
    /// Yalnızca bu uygulamanın exe'sini (rustfare.exe) gösteren kısayollara dokunur.
    fn remove_legacy_shortcuts(&self) {
        let start_dir = self.start_menu_lnk.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        for lnk in [start_dir.join(LEGACY_LNK), self.desktop_dir.join(LEGACY_LNK)] {
            let ours = std::fs::read(&lnk).is_ok_and(|b| {
                let ansi = b.windows(12).any(|w| w.eq_ignore_ascii_case(b"rustfare.exe"));
                let wide: Vec<u8> = "rustfare.exe".encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
                let lower: Vec<u8> = b.iter().map(|c| c.to_ascii_lowercase()).collect();
                ansi || lower.windows(wide.len()).any(|w| w == wide.as_slice())
            });
            if ours {
                let _ = std::fs::remove_file(&lnk);
            }
        }
    }
}

#[derive(Clone)]
struct Options {
    dir: PathBuf,
    desktop: bool,
    launch: bool,
    default_fm: bool,
    /// Oturum açılınca arka planda başlat (sistem tepsisi)
    autostart: bool,
}

const RUN_VALUE: &str = "GezginFare";

/// Başlangıç kaydı bu kurulum klasöründeki exe'yi gösteriyorsa siler.
fn remove_autostart_if_ours(env: &Env, dir: &Path) {
    if reg_get_sz(HKEY_CURRENT_USER, &env.run_key, Some(RUN_VALUE)).is_some_and(|c| c.to_lowercase().contains(&dir.to_string_lossy().to_lowercase())) {
        let wk = wide(&env.run_key);
        let wn = wide(RUN_VALUE);
        unsafe {
            let mut h = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(wk.as_ptr()), None, KEY_WRITE, &mut h).is_ok() {
                let _ = RegDeleteValueW(h, PCWSTR(wn.as_ptr()));
                let _ = RegCloseKey(h);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Win32 yardımcıları

fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}

fn known_folder(id: &windows::core::GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s.map(PathBuf::from)
    }
}

fn reg_set_sz(key: &str, name: &str, value: &str) -> Result<(), String> {
    reg_set(key, name, REG_SZ, &value.encode_utf16().chain(Some(0)).flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>())
}

fn reg_set_dword(key: &str, name: &str, value: u32) -> Result<(), String> {
    reg_set(key, name, REG_DWORD, &value.to_le_bytes())
}

fn reg_set(key: &str, name: &str, ty: REG_VALUE_TYPE, data: &[u8]) -> Result<(), String> {
    let wk = wide(key);
    let wn = wide(name);
    let mut h = HKEY::default();
    unsafe {
        let r = RegCreateKeyExW(HKEY_CURRENT_USER, PCWSTR(wk.as_ptr()), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut h, None);
        if r.is_err() {
            return Err(format!("Kayıt defteri anahtarı oluşturulamadı: {key}"));
        }
        let r = RegSetValueExW(h, PCWSTR(wn.as_ptr()), None, ty, Some(data));
        let _ = RegCloseKey(h);
        if r.is_err() {
            return Err(format!("Kayıt defteri değeri yazılamadı: {name}"));
        }
    }
    Ok(())
}

fn reg_get_sz(root: HKEY, key: &str, name: Option<&str>) -> Option<String> {
    let wk = wide(key);
    let wn = name.map(wide);
    let mut buf = vec![0u16; 2048];
    let mut len = (buf.len() * 2) as u32;
    unsafe {
        let r = RegGetValueW(
            root,
            PCWSTR(wk.as_ptr()),
            wn.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr())),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut c_void),
            Some(&mut len),
        );
        if r.is_err() {
            return None;
        }
    }
    let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..n]))
}

fn reg_delete_tree(key: &str) {
    let wk = wide(key);
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(wk.as_ptr()));
    }
}

fn create_shortcut(target: &Path, lnk: &Path, description: &str) -> Result<(), String> {
    if let Some(p) = lnk.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.message().to_string())?;
        let wt = wide(target.as_os_str());
        link.SetPath(PCWSTR(wt.as_ptr())).map_err(|e| e.message().to_string())?;
        if let Some(d) = target.parent() {
            let wd = wide(d.as_os_str());
            let _ = link.SetWorkingDirectory(PCWSTR(wd.as_ptr()));
        }
        let wdesc = wide(description);
        let _ = link.SetDescription(PCWSTR(wdesc.as_ptr()));
        let _ = link.SetIconLocation(PCWSTR(wt.as_ptr()), 0);
        let pf: IPersistFile = link.cast().map_err(|e| e.message().to_string())?;
        let wl = wide(lnk.as_os_str());
        pf.Save(PCWSTR(wl.as_ptr()), true).map_err(|e| format!("Kısayol kaydedilemedi: {}", e.message()))
    }
}

fn path_inside(p: &Path, dir: &Path) -> bool {
    let a = p.to_string_lossy().to_lowercase().replace('/', "\\");
    let b = dir.to_string_lossy().to_lowercase().replace('/', "\\");
    let b = b.trim_end_matches('\\');
    a == b || a.starts_with(&format!("{b}\\"))
}

fn process_path(pid: u32) -> Option<PathBuf> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        r.ok()?;
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
    }
}

/// Kurulum klasöründen çalışan RustFare pencerelerini kapatır (kaydetmelerine izin
/// vererek) ve kapanmalarını bekler.
fn close_running(dir: &Path) -> Result<(), String> {
    struct Ctx {
        dir: PathBuf,
        me: u32,
        pids: Vec<u32>,
    }
    extern "system" fn cb(h: HWND, lp: LPARAM) -> BOOL {
        let ctx = unsafe { &mut *(lp.0 as *mut Ctx) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        // Gezgin Fare'nin ana penceresi (tepside gizli olabilir) özel bir özellik taşır.
        let prop = wide("RustFare.MainWindow");
        let is_main = unsafe { !GetPropW(h, PCWSTR(prop.as_ptr())).0.is_null() };
        if pid != 0 && pid != ctx.me && (is_main || unsafe { IsWindowVisible(h).as_bool() }) {
            if let Some(p) = process_path(pid) {
                if path_inside(&p, &ctx.dir) {
                    unsafe {
                        if is_main {
                            // Tepside çalışırken WM_CLOSE pencereyi yalnızca gizler: gerçek çıkış iste.
                            let m = wide("GezginFare.Exit");
                            let _ = PostMessageW(Some(h), RegisterWindowMessageW(PCWSTR(m.as_ptr())), WPARAM(0), LPARAM(0));
                        } else {
                            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
                        }
                    }
                    if !ctx.pids.contains(&pid) {
                        ctx.pids.push(pid);
                    }
                }
            }
        }
        BOOL(1)
    }
    let mut ctx = Ctx { dir: dir.to_path_buf(), me: std::process::id(), pids: Vec::new() };
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut ctx as *mut Ctx as isize));
    }
    for pid in ctx.pids {
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
                let r = WaitForSingleObject(h, 8000);
                let _ = CloseHandle(h);
                if r != WAIT_OBJECT_0 {
                    return Err("Açık Gezgin Fare penceresi kapatılamadı. Lütfen kapatıp yeniden deneyin.".into());
                }
            }
        }
    }
    Ok(())
}

fn running_instances(dir: &Path) -> usize {
    struct Ctx {
        dir: PathBuf,
        n: usize,
    }
    extern "system" fn cb(h: HWND, lp: LPARAM) -> BOOL {
        let ctx = unsafe { &mut *(lp.0 as *mut Ctx) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        if pid != std::process::id() && unsafe { IsWindowVisible(h).as_bool() } {
            if process_path(pid).is_some_and(|p| path_inside(&p, &ctx.dir)) {
                ctx.n += 1;
            }
        }
        BOOL(1)
    }
    let mut ctx = Ctx { dir: dir.to_path_buf(), n: 0 };
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut ctx as *mut Ctx as isize));
    }
    ctx.n
}

fn run_wait(exe: &Path, arg: &str) {
    if let Ok(mut c) = std::process::Command::new(exe).arg(arg).spawn() {
        let _ = c.wait();
    }
}

fn dir_size(dir: &Path) -> u64 {
    std::fs::read_dir(dir).map(|rd| rd.flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum()).unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Kurulum

/// Önceki kurulum (klasör, sürüm).
fn existing_install(env: &Env) -> Option<(PathBuf, String)> {
    let dir = reg_get_sz(HKEY_CURRENT_USER, &env.uninstall_key, Some("InstallLocation"))?;
    let ver = reg_get_sz(HKEY_CURRENT_USER, &env.uninstall_key, Some("DisplayVersion")).unwrap_or_default();
    Some((PathBuf::from(dir), ver))
}

fn install(opts: &Options, env: &Env, progress: &dyn Fn(f32, &str)) -> Result<(), String> {
    let dir = &opts.dir;
    let app = dir.join("rustfare.exe");
    progress(0.05, "Klasör hazırlanıyor…");
    std::fs::create_dir_all(dir).map_err(|e| format!("Klasör oluşturulamadı ({}): {e}", dir.display()))?;

    progress(0.15, "Açık Gezgin Fare pencereleri kapatılıyor…");
    close_running(dir)?;

    progress(0.3, "Dosyalar kopyalanıyor…");
    let mut za = zip::ZipArchive::new(std::io::Cursor::new(PAYLOAD)).map_err(|e| format!("Kurulum paketi bozuk: {e}"))?;
    for i in 0..za.len() {
        let mut f = za.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = f.enclosed_name() else { continue };
        if f.is_dir() {
            continue;
        }
        let out = dir.join(rel.file_name().unwrap_or_default());
        let tmp = out.with_extension("new");
        let mut data = Vec::new();
        f.read_to_end(&mut data).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, &data).map_err(|e| format!("{} yazılamadı: {e}", tmp.display()))?;
        // Atomik değiştirme (eski sürüm varsa üzerine)
        let mut last = None;
        for _ in 0..20 {
            match std::fs::rename(&tmp, &out) {
                Ok(()) => {
                    last = None;
                    break;
                }
                Err(e) => {
                    last = Some(e);
                    std::thread::sleep(std::time::Duration::from_millis(250));
                }
            }
        }
        if let Some(e) = last {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("{} güncellenemedi (dosya kullanımda olabilir): {e}", out.display()));
        }
    }

    progress(0.55, "Kaldırma programı hazırlanıyor…");
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let uninst = dir.join("uninstall.exe");
    if !path_inside(&me, dir) {
        std::fs::copy(&me, &uninst).map_err(|e| format!("uninstall.exe kopyalanamadı: {e}"))?;
    }
    // Kurulum dosyası internetten indirildiyse "web işareti" (Zone.Identifier) kopyayla
    // uninstall.exe'ye de geçer; kurulan dosyalarda bu işaret olmasın.
    for f in [&uninst, &app] {
        let _ = std::fs::remove_file(format!("{}:Zone.Identifier", f.display()));
    }

    progress(0.65, "Kısayollar oluşturuluyor…");
    env.remove_legacy_shortcuts();
    create_shortcut(&app, &env.start_menu_lnk, APP_NAME)?;
    if opts.desktop {
        create_shortcut(&app, &env.desktop_lnk(), APP_NAME)?;
    } else if env.desktop_lnk().exists() {
        let _ = std::fs::remove_file(env.desktop_lnk());
    }

    progress(0.8, "Uygulamalar listesine kaydediliyor…");
    let k = &env.uninstall_key;
    let d = dir.display().to_string();
    reg_set_sz(k, "DisplayName", APP_NAME)?;
    reg_set_sz(k, "DisplayVersion", VERSION)?;
    reg_set_sz(k, "Publisher", "Gezgin Fare")?;
    reg_set_sz(k, "InstallLocation", &d)?;
    reg_set_sz(k, "DisplayIcon", &format!("{}", app.display()))?;
    reg_set_sz(k, "UninstallString", &format!("\"{}\" --uninstall", uninst.display()))?;
    reg_set_sz(k, "QuietUninstallString", &format!("\"{}\" --uninstall --quiet", uninst.display()))?;
    reg_set_sz(k, "InstallDate", &chrono_like_today())?;
    reg_set_dword(k, "NoModify", 1)?;
    reg_set_dword(k, "NoRepair", 1)?;
    reg_set_dword(k, "EstimatedSize", (dir_size(dir) / 1024) as u32)?;

    if opts.autostart {
        reg_set_sz(&env.run_key, RUN_VALUE, &format!("\"{}\" --background", app.display()))?;
    } else {
        remove_autostart_if_ours(env, dir);
    }
    if opts.default_fm && !env.test {
        progress(0.9, "Varsayılan dosya yöneticisi ayarlanıyor…");
        run_wait(&app, "--set-default-file-manager");
    }
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    progress(0.95, "Uygulamanın çalıştığı denetleniyor…");
    verify_app(&app)?;
    progress(1.0, "Kurulum tamamlandı.");
    Ok(())
}

/// Windows Güvenliği / antivirüs engellemesi için kullanıcıya gösterilecek yol gösterici metin.
fn blocked_help(app: &Path, why: &str) -> String {
    format!(
        "Gezgin Fare kuruldu ancak Windows uygulamanın çalışmasını engelledi ({why}).\n\n\
         Bu genellikle Windows Güvenliği'nin (Microsoft Defender) ya da bir antivirüs programının, \
         dijital imzası olmayan yeni uygulamaları engellemesinden kaynaklanır.\n\n\
         Çözmek için:\n\
         1. Windows Güvenliği > Virüs ve tehdit koruması > Koruma geçmişi bölümünü açın.\n\
         2. rustfare.exe ile ilgili kaydı seçip \"Eylemler > İzin ver\" (ya da \"Geri yükle\") deyin.\n\
         3. Kurulumu yeniden çalıştırın.\n\n\
         Başka bir antivirüs kullanıyorsanız şu dosyayı onun izin listesine ekleyin:\n{}",
        app.display()
    )
}

/// Kurulan uygulamanın gerçekten başlatılabildiğini denetler (`rustfare.exe --version`,
/// pencere açmadan hemen çıkar). Windows/antivirüs engellerse anlaşılır bir hata döner.
fn verify_app(app: &Path) -> Result<(), String> {
    // Antivirüs dosyayı yazıldıktan hemen sonra karantinaya alabilir.
    std::thread::sleep(std::time::Duration::from_millis(400));
    if !app.exists() {
        return Err(blocked_help(app, "dosya kurulumdan hemen sonra kaldırıldı"));
    }
    if let Err(e) = std::fs::File::open(app) {
        return Err(blocked_help(app, &format!("dosya okunamıyor: {e}")));
    }
    let child = std::process::Command::new(app)
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => {
            let why = match e.raw_os_error() {
                Some(5) => "erişim reddedildi".to_string(),
                Some(225) | Some(226) => "dosya virüs içeriyor olarak işaretlendi — büyük olasılıkla yanlış alarm".to_string(),
                Some(2) | Some(3) => "dosya bulunamadı".to_string(),
                Some(1260) => "bir grup ilkesi bu programı engelliyor".to_string(),
                _ => format!("başlatılamadı: {e}"),
            };
            return Err(blocked_help(app, &why));
        }
    };
    let t0 = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(st)) if st.success() => return Ok(()),
            Ok(Some(st)) => {
                return Err(format!(
                    "Gezgin Fare kuruldu ancak başlatılınca hemen kapandı (çıkış kodu {}).\n\
                     Kurulumu yeniden çalıştırmayı deneyin; sorun sürerse bu mesajı geliştiriciye iletin.",
                    st.code().map(|c| format!("{c:#x}")).unwrap_or_else(|| "?".into())
                ))
            }
            Ok(None) if t0.elapsed() < std::time::Duration::from_secs(20) => std::thread::sleep(std::time::Duration::from_millis(100)),
            // Hâlâ çalışıyorsa başlatılabiliyor demektir.
            _ => {
                let _ = child.kill();
                return Ok(());
            }
        }
    }
}

fn chrono_like_today() -> String {
    // YYYYMMDD (yerel tarih) — Windows API ile
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:04}{:02}{:02}", t.wYear, t.wMonth, t.wDay)
}

// ---------------------------------------------------------------------------
// Kaldırma

fn default_fm_points_into(dir: &Path) -> bool {
    reg_get_sz(HKEY_CURRENT_USER, r"Software\Classes\Directory\shell\openinrustfare\command", None)
        .is_some_and(|cmd| cmd.to_lowercase().contains(&dir.to_string_lossy().to_lowercase()))
}

fn uninstall(dir: &Path, env: &Env, remove_settings: bool, progress: &dyn Fn(f32, &str)) -> Result<(), String> {
    progress(0.1, "Açık Gezgin Fare pencereleri kapatılıyor…");
    close_running(dir)?;
    let app = dir.join("rustfare.exe");
    if !env.test && app.exists() && default_fm_points_into(dir) {
        progress(0.25, "Windows Dosya Gezgini yeniden varsayılan yapılıyor…");
        run_wait(&app, "--unset-default-file-manager");
    }
    progress(0.4, "Kısayollar kaldırılıyor…");
    let _ = std::fs::remove_file(&env.start_menu_lnk);
    let _ = std::fs::remove_file(env.desktop_lnk());
    env.remove_legacy_shortcuts();
    progress(0.55, "Kayıt siliniyor…");
    remove_autostart_if_ours(env, dir);
    reg_delete_tree(&env.uninstall_key);
    progress(0.7, "Dosyalar siliniyor…");
    let mut err = None;
    for _ in 0..20 {
        match std::fs::remove_dir_all(dir) {
            Ok(()) => {
                err = None;
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                err = None;
                break;
            }
            Err(e) => {
                err = Some(e);
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        }
    }
    if let Some(e) = err {
        return Err(format!("{} silinemedi: {e}", dir.display()));
    }
    if remove_settings {
        progress(0.9, "Ayarlar siliniyor…");
        let _ = std::fs::remove_dir_all(&env.settings_dir);
    }
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    progress(1.0, "Kaldırma tamamlandı.");
    Ok(())
}

/// Geçici kopyanın kendini silmesini zamanla.
fn schedule_self_delete() {
    use std::os::windows::process::CommandExt;
    if let Ok(me) = std::env::current_exe() {
        // cmd.exe tırnak kaçışını (\") anlamaz; komut satırını olduğu gibi ver.
        let cmd = format!("/c ping 127.0.0.1 -n 3 > nul & del /f /q \"{}\"", me.display());
        let _ = std::process::Command::new("cmd.exe").raw_arg(cmd).creation_flags(0x0800_0000).spawn();
    }
}

// ---------------------------------------------------------------------------
// Komut satırı

struct Args {
    quiet: bool,
    uninstall: bool,
    stage2_dir: Option<PathBuf>,
    dir: Option<PathBuf>,
    desktop: bool,
    launch: bool,
    default_fm: bool,
    autostart: bool,
    remove_settings: bool,
    test_root: Option<PathBuf>,
}

fn parse_args() -> Args {
    let mut a = Args {
        quiet: false,
        uninstall: false,
        stage2_dir: None,
        dir: None,
        desktop: true,
        launch: true,
        default_fm: false,
        autostart: true,
        remove_settings: false,
        test_root: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(s) = it.next() {
        match s.to_lowercase().as_str() {
            "/s" | "--quiet" | "/quiet" | "/silent" => a.quiet = true,
            "--uninstall" | "/uninstall" => a.uninstall = true,
            "--uninstall-stage2" => {
                a.uninstall = true;
                a.stage2_dir = it.next().map(PathBuf::from);
            }
            "--dir" | "/dir" => a.dir = it.next().map(PathBuf::from),
            "--no-desktop" => a.desktop = false,
            "--no-launch" => a.launch = false,
            "--default-fm" => a.default_fm = true,
            "--no-autostart" => a.autostart = false,
            "--remove-settings" => a.remove_settings = true,
            "--test-root" => a.test_root = it.next().map(PathBuf::from),
            _ => {}
        }
    }
    a
}

fn main() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let mut args = parse_args();
    let env = Env::new(args.test_root.clone());
    // uninstall.exe'ye doğrudan çift tıklanınca (argümansız) da kaldırma kipinde aç;
    // kurulum klasöründen çalışan kopya da her zaman kaldırıcıdır.
    if !args.uninstall {
        let me = std::env::current_exe().unwrap_or_default();
        let named = me.file_stem().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with("uninstall"));
        let in_dir = existing_install(&env).is_some_and(|(d, _)| path_inside(&me, &d));
        if named || in_dir {
            args.uninstall = true;
        }
    }

    if args.uninstall {
        // Kurulum klasöründen çalışıyorsak kendimizi geçici klasöre kopyalayıp oradan
        // devam ederiz (çalışan exe kendi klasörünü silemez).
        let me = std::env::current_exe().unwrap_or_default();
        let dir = match &args.stage2_dir {
            Some(d) => d.clone(),
            None => existing_install(&env).map(|(d, _)| d).or_else(|| me.parent().map(|p| p.to_path_buf())).unwrap_or_default(),
        };
        if args.stage2_dir.is_none() && path_inside(&me, &dir) {
            let tmp = std::env::temp_dir().join(format!("rustfare-uninstall-{}.exe", std::process::id()));
            if std::fs::copy(&me, &tmp).is_ok() {
                let mut c = std::process::Command::new(&tmp);
                c.arg("--uninstall-stage2").arg(&dir);
                if args.quiet {
                    c.arg("--quiet");
                }
                if args.remove_settings {
                    c.arg("--remove-settings");
                }
                if let Some(t) = &args.test_root {
                    c.arg("--test-root").arg(t);
                }
                let _ = c.spawn();
                return;
            }
        }
        if args.quiet {
            let r = uninstall(&dir, &env, args.remove_settings, &|_, _| {});
            if args.stage2_dir.is_some() {
                schedule_self_delete();
            }
            std::process::exit(if r.is_ok() { 0 } else { 1 });
        }
        run_gui(Mode::Uninstall { dir }, env, args.stage2_dir.is_some());
        return;
    }

    let existing = existing_install(&env);
    let opts = Options {
        dir: args.dir.clone().or_else(|| existing.as_ref().map(|(d, _)| d.clone())).unwrap_or_else(|| env.default_dir.clone()),
        desktop: args.desktop,
        launch: args.launch,
        default_fm: args.default_fm,
        autostart: args.autostart,
    };
    if args.quiet {
        let r = install(&opts, &env, &|_, _| {});
        if r.is_ok() && opts.launch && !env.test {
            let _ = std::process::Command::new(opts.dir.join("rustfare.exe")).spawn();
        }
        std::process::exit(if r.is_ok() { 0 } else { 1 });
    }
    run_gui(Mode::Install { opts, existing }, env, false);
}

// ---------------------------------------------------------------------------
// Arayüz

enum Mode {
    Install { opts: Options, existing: Option<(PathBuf, String)> },
    Uninstall { dir: PathBuf },
}

#[derive(PartialEq)]
enum Page {
    Start,
    Working,
    Done,
    Failed(String),
}

struct SetupApp {
    mode: Mode,
    env: Env,
    page: Page,
    progress: Arc<Mutex<(f32, String)>>,
    result: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
    dir_text: String,
    remove_settings: bool,
    self_delete: bool,
    icon: Option<egui::TextureHandle>,
}

fn run_gui(mode: Mode, env: Env, self_delete: bool) {
    let title = match mode {
        Mode::Install { .. } => "Gezgin Fare Kurulumu",
        Mode::Uninstall { .. } => "Gezgin Fare'yi Kaldır",
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size([560.0, 430.0])
            .with_resizable(false)
            .with_maximize_button(false)
            .with_icon(Arc::new(egui::IconData { rgba: ICON_RGBA.to_vec(), width: 64, height: 64 })),
        persist_window: false,
        ..Default::default()
    };
    let dir_text = match &mode {
        Mode::Install { opts, .. } => opts.dir.display().to_string(),
        Mode::Uninstall { dir } => dir.display().to_string(),
    };
    let _ = eframe::run_native(
        "Gezgin Fare Kurulum",
        options,
        Box::new(move |cc| {
            load_fonts(&cc.egui_ctx);
            cc.egui_ctx.set_theme(egui::ThemePreference::System);
            cc.egui_ctx.all_styles_mut(|s| {
                s.spacing.item_spacing = egui::vec2(8.0, 6.0);
                s.spacing.button_padding = egui::vec2(14.0, 6.0);
            });
            Ok(Box::new(SetupApp {
                mode,
                env,
                page: Page::Start,
                progress: Arc::new(Mutex::new((0.0, String::new()))),
                result: None,
                dir_text,
                remove_settings: false,
                self_delete,
                icon: None,
            }))
        }),
    );
}

fn load_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let fdir = Path::new(&windir).join("Fonts");
    for (name, file) in [("segoe", "segoeui.ttf"), ("segoe-bold", "segoeuib.ttf")] {
        if let Ok(b) = std::fs::read(fdir.join(file)) {
            fonts.font_data.insert(name.into(), Arc::new(egui::FontData::from_owned(b)));
        }
    }
    if fonts.font_data.contains_key("segoe") {
        fonts.families.get_mut(&egui::FontFamily::Proportional).unwrap().insert(0, "segoe".into());
    }
    let mut bold = vec![];
    if fonts.font_data.contains_key("segoe-bold") {
        bold.push("segoe-bold".to_string());
    }
    bold.extend(fonts.families[&egui::FontFamily::Proportional].iter().cloned());
    fonts.families.insert(egui::FontFamily::Name("bold".into()), bold);
    ctx.set_fonts(fonts);
}

fn pick_folder() -> Option<PathBuf> {
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let _ = dlg.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM);
        dlg.Show(None).ok()?;
        let item = dlg.GetResult().ok()?;
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s.map(PathBuf::from)
    }
}

impl SetupApp {
    fn start_work(&mut self, ctx: &egui::Context) {
        let (tx, rx) = std::sync::mpsc::channel();
        let prog = self.progress.clone();
        let env = self.env.clone();
        let ctx2 = ctx.clone();
        match &mut self.mode {
            Mode::Install { opts, .. } => {
                opts.dir = PathBuf::from(self.dir_text.trim());
                let opts = opts.clone();
                std::thread::spawn(move || {
                    unsafe {
                        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                    }
                    let p2 = prog.clone();
                    let c3 = ctx2.clone();
                    let r = install(&opts, &env, &move |f, s| {
                        *p2.lock().unwrap() = (f, s.to_string());
                        c3.request_repaint();
                    });
                    let _ = tx.send(r);
                    ctx2.request_repaint();
                });
            }
            Mode::Uninstall { dir } => {
                let dir = dir.clone();
                let rs = self.remove_settings;
                std::thread::spawn(move || {
                    let p2 = prog.clone();
                    let c3 = ctx2.clone();
                    let r = uninstall(&dir, &env, rs, &move |f, s| {
                        *p2.lock().unwrap() = (f, s.to_string());
                        c3.request_repaint();
                    });
                    let _ = tx.send(r);
                    ctx2.request_repaint();
                });
            }
        }
        self.result = Some(rx);
        self.page = Page::Working;
    }

    fn header(&mut self, ui: &mut egui::Ui, subtitle: &str) {
        let tex = self
            .icon
            .get_or_insert_with(|| {
                ui.ctx().load_texture("icon", egui::ColorImage::from_rgba_unmultiplied([64, 64], ICON_RGBA), egui::TextureOptions::LINEAR)
            })
            .clone();
        ui.horizontal(|ui| {
            ui.add(egui::Image::new((tex.id(), egui::vec2(56.0, 56.0))));
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.add_space(4.0);
                ui.label(RichText::new(APP_NAME).size(22.0).family(egui::FontFamily::Name("bold".into())));
                ui.label(RichText::new(subtitle).weak());
            });
        });
        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);
    }
}

impl eframe::App for SetupApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(rx) = &self.result {
            if let Ok(r) = rx.try_recv() {
                self.result = None;
                self.page = match r {
                    Ok(()) => Page::Done,
                    Err(e) => Page::Failed(e),
                };
            }
        }
        let installing = matches!(self.mode, Mode::Install { .. });
        egui::TopBottomPanel::bottom("buttons").exact_height(58.0).resizable(false).show(ctx, |ui| {
            ui.add_space(12.0);
            ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match &self.page {
                Page::Start => {
                    if ui.button("İptal").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    let label = match &self.mode {
                        Mode::Install { existing: Some(_), .. } => "Güncelle",
                        Mode::Install { .. } => "Kur",
                        Mode::Uninstall { .. } => "Kaldır",
                    };
                    let ok = !installing || !self.dir_text.trim().is_empty();
                    if ui.add_enabled(ok, egui::Button::new(RichText::new(label).strong()).fill(ui.visuals().selection.bg_fill)).clicked() {
                        self.start_work(ctx);
                    }
                }
                Page::Working => {
                    ui.add_enabled(false, egui::Button::new("Lütfen bekleyin…"));
                }
                Page::Done => {
                    if ui.button(RichText::new("Bitir").strong()).clicked() {
                        if let Mode::Install { opts, .. } = &self.mode {
                            if opts.launch && !self.env.test {
                                let _ = std::process::Command::new(opts.dir.join("rustfare.exe")).spawn();
                            }
                        }
                        if self.self_delete {
                            schedule_self_delete();
                        }
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                Page::Failed(_) => {
                    if ui.button("Kapat").clicked() {
                        if self.self_delete {
                            schedule_self_delete();
                        }
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if ui.button("Tekrar dene").clicked() {
                        self.page = Page::Start;
                    }
                }
            });
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(6.0);
            match &self.page {
                Page::Start => {
                    match &mut self.mode {
                        Mode::Install { opts, existing } => {
                            let sub = format!("Sürüm {VERSION} — kurulum");
                            let existing = existing.clone();
                            let mut o = opts.clone();
                            self.header(ui, &sub);
                            if let Some((_, v)) = &existing {
                                let msg = if v == VERSION {
                                    format!("Bu bilgisayarda Gezgin Fare {v} zaten yüklü; yeniden kurulacak (ayarlarınız korunur).")
                                } else {
                                    format!("Bu bilgisayarda Gezgin Fare {v} yüklü; {VERSION} sürümüne güncellenecek (ayarlarınız korunur).")
                                };
                                ui.colored_label(ui.visuals().selection.stroke.color, msg);
                                ui.add_space(4.0);
                            }
                            ui.label("Kurulum klasörü:");
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(&mut self.dir_text).desired_width(400.0));
                                if ui.button("Gözat…").clicked() {
                                    if let Some(p) = pick_folder() {
                                        self.dir_text = p.join("RustFare").display().to_string();
                                    }
                                }
                            });
                            ui.add_space(8.0);
                            ui.checkbox(&mut o.desktop, "Masaüstüne kısayol ekle");
                            ui.checkbox(&mut o.default_fm, "Gezgin Fare'yi varsayılan dosya yöneticisi yap");
                            ui.label(RichText::new("     Klasörler, Win+E ve görev çubuğundaki Dosya Gezgini simgesi Gezgin Fare'yi açar. Daha sonra Ayarlar'dan değiştirilebilir.").weak().small());
                            ui.checkbox(&mut o.autostart, "Oturum açılınca arka planda başlat (sistem tepsisinde)");
                            ui.label(RichText::new("     Klasörler anında açılır; pencere kapatılınca tepside çalışmaya devam eder. Ayarlar'dan değiştirilebilir.").weak().small());
                            ui.checkbox(&mut o.launch, "Kurulumdan sonra Gezgin Fare'yi başlat");
                            ui.add_space(8.0);
                            let running = running_instances(Path::new(self.dir_text.trim()));
                            if running > 0 {
                                ui.colored_label(Color32::from_rgb(202, 80, 16), "Açık Gezgin Fare pencereleri kurulum sırasında kapatılacak.");
                            }
                            ui.label(RichText::new("Yönetici izni gerekmez; yalnızca bu kullanıcı hesabı için kurulur.").weak());
                            if self.env.test {
                                ui.colored_label(Color32::from_rgb(202, 80, 16), "TEST KİPİ: sistem konumları test klasörüne yönlendirildi.");
                            }
                            if let Mode::Install { opts, .. } = &mut self.mode {
                                *opts = o;
                            }
                        }
                        Mode::Uninstall { dir } => {
                            let d = dir.clone();
                            self.header(ui, "Kaldırma");
                            ui.label(format!("Gezgin Fare bu bilgisayardan kaldırılacak:\n{}", d.display()));
                            ui.add_space(8.0);
                            ui.checkbox(&mut self.remove_settings, "Ayarlarımı da sil (hızlı erişim, renkler, pencere konumu…)");
                            ui.add_space(6.0);
                            ui.label(RichText::new("Gezgin Fare varsayılan dosya yöneticisiyse Windows Dosya Gezgini yeniden varsayılan yapılır.").weak());
                        }
                    }
                }
                Page::Working => {
                    let sub = if installing { "Kuruluyor…" } else { "Kaldırılıyor…" };
                    self.header(ui, sub);
                    let (f, s) = self.progress.lock().unwrap().clone();
                    ui.add_space(20.0);
                    ui.add(egui::ProgressBar::new(f).show_percentage().animate(true));
                    ui.add_space(6.0);
                    ui.label(s);
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                Page::Done => {
                    self.header(ui, if installing { "Kurulum tamamlandı" } else { "Kaldırma tamamlandı" });
                    ui.add_space(10.0);
                    if let Mode::Install { opts, .. } = &self.mode {
                        ui.label(RichText::new("Gezgin Fare başarıyla kuruldu.").size(16.0));
                        ui.add_space(6.0);
                        ui.label(format!("Klasör: {}", opts.dir.display()));
                        ui.label("Başlat menüsünden \"Gezgin Fare\" yazarak açabilirsiniz.");
                        ui.label("Kaldırmak için: Ayarlar > Uygulamalar > Yüklü uygulamalar > Gezgin Fare.");
                    } else {
                        ui.label(RichText::new("Gezgin Fare bu bilgisayardan kaldırıldı.").size(16.0));
                    }
                }
                Page::Failed(e) => {
                    let e = e.clone();
                    self.header(ui, "Bir sorun oluştu");
                    egui::ScrollArea::vertical().max_height(ui.available_height() - 40.0).show(ui, |ui| {
                        ui.colored_label(Color32::from_rgb(196, 43, 28), &e);
                    });
                    if e.contains("Windows Güvenliği") && ui.button("Windows Güvenliği'nde Koruma geçmişini aç").clicked() {
                        let _ = std::process::Command::new("explorer.exe").arg("windowsdefender://threathistory").spawn();
                    }
                }
            }
        });
    }
}
