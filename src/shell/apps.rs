//! Görev çubuğundaki uygulamalar: açık pencereler, sabitlenenler ve ikisinin eşleştirilmesi.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use windows::core::{Owned, BOOL, GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, PROPERTYKEY, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{IShellItem2, SHCreateItemFromParsingName};
use windows::Win32::UI::WindowsAndMessaging::*;

use super::gfx::Image;
use crate::platform::win;

pub const APPS_FOLDER: &str = "shell:AppsFolder\\";

/// Bir uygulamanın kimliği: Windows uygulama kimliği (varsa) ve exe yolu.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ident {
    pub aumid: Option<String>,
    pub exe: Option<PathBuf>,
    /// Kısayolun kendi kimliği ve bağımsız değişkeni var (ör. web uygulaması): yalnızca kimlikle eşleşir.
    pub strict: bool,
}

impl Ident {
    pub fn matches(&self, o: &Ident) -> bool {
        match (&self.aumid, &o.aumid) {
            (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
            _ if self.strict || o.strict => false,
            _ => matches!((&self.exe, &o.exe), (Some(a), Some(b)) if a.as_os_str().eq_ignore_ascii_case(b.as_os_str())),
        }
    }

    /// Yeniden açmak ve simgesini almak için kabuk yolu.
    pub fn target(&self) -> Option<String> {
        self.exe.as_ref().map(|e| e.display().to_string()).or_else(|| self.aumid.as_ref().map(|a| format!("{APPS_FOLDER}{a}")))
    }
}

pub struct Win {
    pub hwnd: HWND,
    pub title: String,
    pub flash: bool,
}

pub struct App {
    pub id: Ident,
    /// Sabitlenmişse açılacak yol.
    pub pin: Option<String>,
    pub wins: Vec<Win>,
    pub icon: Option<Image>,
    /// Simge: None istenmedi, true yükleniyor, false bitti (yüklenemediyse yeniden denenmez).
    pub loading: Option<bool>,
    /// Çizim: yatay konum, belirme (0–1), alttaki gösterge genişliği.
    pub x: Option<f32>,
    pub grow: f32,
    pub mark: f32,
    /// En son öne gelen penceresi
    pub last: HWND,
}

impl App {
    fn new(id: Ident, pin: Option<String>) -> Self {
        Self { id, pin, wins: Vec::new(), icon: None, loading: None, x: None, grow: 0.0, mark: 0.0, last: HWND::default() }
    }

    pub fn target(&self) -> Option<String> {
        self.pin.clone().or_else(|| self.id.target())
    }

    pub fn name(&self) -> String {
        if let Some(w) = self.wins.first().filter(|_| self.pin.is_none()) {
            return w.title.clone();
        }
        let p = self.pin.as_ref().map(PathBuf::from).or_else(|| self.id.exe.clone());
        p.and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_string())).unwrap_or_default()
    }

    /// Simgesinin aranacağı yerler, sırasıyla.
    fn icon_sources(&self) -> Vec<String> {
        let uwp = self.id.aumid.as_ref().map(|a| format!("{APPS_FOLDER}{a}"));
        let exe = self.id.exe.as_ref().map(|e| e.display().to_string());
        // Mağaza uygulamalarının exe'si ortak bir kapsayıcıdır: önce kimlik.
        self.pin.clone().into_iter().chain(uwp).chain(exe).collect()
    }
}

type Pixels = (usize, usize, Vec<u8>);
/// Arka planda yüklenen simgeler
static ICONS: Mutex<Vec<(Ident, Option<Pixels>)>> = Mutex::new(Vec::new());

/// Çubuk açık renkli mi: paketli uygulamaların açık zemin için ayrı simgesi vardır.
pub static LIGHT: AtomicBool = AtomicBool::new(false);

/// Uygulamanın simgesi (önceden çarpılmış RGBA). Kabuk, paketli uygulamaların simgesini vurgu renkli bir karenin üstüne
/// koyar; o yüzden önce paketin zeminsiz simgesi denenir.
pub fn app_icon(target: &str, px: i32) -> Option<(usize, usize, Vec<u8>)> {
    unplated(target, px).or_else(|| win::shell_image(Path::new(target), px, true))
}

fn unplated(target: &str, px: i32) -> Option<(usize, usize, Vec<u8>)> {
    // Paketli uygulama kimliği: `Paket_yayıncı!Uygulama`
    target.strip_prefix(APPS_FOLDER)?.contains('!').then_some(())?;
    const INSTALL_PATH: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 15 };
    const SMALL_LOGO: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x86D40B4D_9069_443C_819A_2A54090DCCEC), pid: 2 };
    let w = win::wide(target);
    let text = |k: &PROPERTYKEY| unsafe {
        let it: IShellItem2 = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None).ok()?;
        let p = it.GetString(k).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    };
    let logo = Path::new(&text(&INSTALL_PATH)?).join(text(&SMALL_LOGO)?);
    let stem = logo.file_stem()?.to_string_lossy().to_string();
    let forms = if LIGHT.load(Ordering::Relaxed) { ["lightunplated", "unplated"] } else { ["unplated", "lightunplated"] };
    let file = forms.iter().flat_map(|f| [px, 256, 48, 32].map(|s| logo.with_file_name(format!("{stem}.targetsize-{s}_altform-{f}.png")))).find_map(|p| std::fs::read(p).ok())?;
    let (w, h, mut b) = super::sys::decode(&file, px as u32, px as u32).ok()?;
    b.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
    Some((w as usize, h as usize, b))
}

#[derive(Default)]
pub struct Apps {
    pub list: Vec<App>,
    ids: HashMap<isize, Ident>,
}

impl Apps {
    pub fn load(px: i32) -> Self {
        let mut s = Self::default();
        for p in read_pins() {
            if let Some(id) = pin_ident(&p) {
                s.list.push(App::new(id, Some(p)));
            }
        }
        s.refresh(px, None);
        s
    }

    /// Açık pencereleri yeniden okur; düğmelerin sırası korunur. Yeni simgeler arka planda yüklenir (disk meşgulken çubuk
    /// tıklamaları bekletmesin); gelince `notify` yeniden yeniler. `None`: hemen yüklenir.
    pub fn refresh(&mut self, px: i32, notify: Option<HWND>) {
        for (id, icon) in ICONS.lock().unwrap().drain(..) {
            if let Some(a) = self.list.iter_mut().find(|a| a.loading == Some(true) && a.id == id) {
                (a.icon, a.loading) = (icon.map(Image::from_rgba), Some(false));
            }
        }
        let open = windows();
        self.ids.retain(|h, _| open.iter().any(|w| w.0 .0 as isize == *h));
        for a in &mut self.list {
            a.wins.retain_mut(|w| match open.iter().find(|o| o.0 == w.hwnd) {
                Some(o) => {
                    w.title.clone_from(&o.1);
                    true
                }
                None => false,
            });
        }
        for (hwnd, title) in open {
            if self.list.iter().any(|a| a.wins.iter().any(|w| w.hwnd == hwnd)) {
                continue;
            }
            let id = self.ids.entry(hwnd.0 as isize).or_insert_with(|| window_ident(hwnd)).clone();
            let i = self.list.iter().position(|a| a.id.matches(&id)).unwrap_or_else(|| {
                self.list.push(App::new(id, None));
                self.list.len() - 1
            });
            self.list[i].wins.push(Win { hwnd, title, flash: false });
        }
        self.list.retain(|a| a.pin.is_some() || !a.wins.is_empty());
        let find = |v: &[String]| v.iter().find_map(|p| app_icon(p, px));
        let mut jobs = Vec::new();
        for a in self.list.iter_mut().filter(|a| a.loading.is_none()) {
            a.loading = Some(notify.is_some());
            if notify.is_some() {
                jobs.push((a.id.clone(), a.icon_sources()));
            } else {
                a.icon = find(&a.icon_sources()).map(Image::from_rgba);
            }
        }
        let Some(h) = notify.filter(|_| !jobs.is_empty()).map(|h| h.0 as isize) else { return };
        std::thread::spawn(move || {
            win::com_init_sta();
            for (id, from) in jobs {
                let icon = from.iter().find_map(|p| app_icon(p, px));
                ICONS.lock().unwrap().push((id, icon));
                let _ = unsafe { PostMessageW(Some(HWND(h as *mut _)), WM_TIMER, WPARAM(super::T_REFRESH), LPARAM(0)) };
            }
        });
    }

    pub fn find(&mut self, hwnd: HWND) -> Option<&mut Win> {
        self.list.iter_mut().flat_map(|a| a.wins.iter_mut()).find(|w| w.hwnd == hwnd)
    }

    pub fn toggle_pin(&mut self, i: usize) {
        let Some(a) = self.list.get_mut(i) else { return };
        a.pin = if a.pin.is_some() { None } else { a.id.target() };
        self.list.retain(|a| a.pin.is_some() || !a.wins.is_empty());
        let lines: Vec<&str> = self.list.iter().filter_map(|a| a.pin.as_deref()).collect();
        let p = pins_file();
        let _ = p.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(p, lines.join("\n"));
    }
}

pub fn pins_file() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join(r"RustFare\taskbar_pins.txt")
}

/// Kendi listemiz; ilk seferde Windows görev çubuğuna sabitlenmiş kısayollar.
pub fn read_pins() -> Vec<String> {
    if let Ok(s) = std::fs::read_to_string(pins_file()) {
        return s.lines().filter(|l| !l.trim().is_empty()).map(str::to_string).collect();
    }
    let dir = dirs::config_dir().unwrap_or_default().join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    let mut v: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"))).map(|p| p.display().to_string()).collect();
    v.sort();
    v
}

fn pin_ident(p: &str) -> Option<Ident> {
    if let Some(a) = p.strip_prefix(APPS_FOLDER) {
        return Some(Ident { aumid: Some(a.to_string()), ..Default::default() });
    }
    let path = Path::new(p);
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
        return path.exists().then(|| Ident { exe: Some(path.to_path_buf()), ..Default::default() });
    }
    let (args, aumid) = win::shortcut_args_and_app_id(path)?;
    // "Gezgin Ara": çubuğun kendi arama düğmesi var.
    if aumid.as_deref() == Some(win::SEARCH_APP_ID) {
        return None;
    }
    Some(Ident { strict: aumid.is_some() && !args.is_empty(), aumid, exe: win::resolve_shortcut(path) })
}

fn title(h: HWND) -> String {
    let mut b = [0u16; 256];
    let n = unsafe { GetWindowTextW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

fn overlap(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

/// Pencere gerçekten en üstte mi? Windows'un "önde" dediği pencere başka birinin arkasında kalmış olabilir. Onu örtmeyen,
/// hep üstte duran ya da tıklamayı geçiren (oyun içi katman gibi) pencereler sayılmaz.
pub fn on_top(h: HWND) -> bool {
    let rect = |w: HWND| {
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(w, &mut r) };
        r
    };
    let area = rect(h);
    // Kendi masaüstü pencerimiz çubukta yoktur ama önüne geçtiği pencereyi örter.
    let desk = super::DESK.load(Ordering::Relaxed);
    let covers = |w: HWND| unsafe {
        let ex = GetWindowLongPtrW(w, GWL_EXSTYLE) as u32;
        w.0 as isize == desk || (listed(w).is_some() && !IsIconic(w).as_bool() && ex & (WS_EX_TOPMOST.0 | WS_EX_TRANSPARENT.0) == 0 && overlap(&rect(w), &area))
    };
    !all().into_iter().take_while(|w| *w != h).any(covers)
}

/// Bütün üst düzey pencereler, en üstteki önce.
fn all() -> Vec<HWND> {
    unsafe extern "system" fn cb(h: HWND, lp: LPARAM) -> BOOL {
        unsafe { &mut *(lp.0 as *mut Vec<HWND>) }.push(h);
        BOOL(1)
    }
    let mut v: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(cb), LPARAM(&mut v as *mut _ as isize)) };
    v
}

/// Çubukta gösterilecek bir pencereyse başlığı (Windows'un kuralları).
fn listed(h: HWND) -> Option<String> {
    unsafe {
        if !IsWindowVisible(h).as_bool() {
            return None;
        }
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
        let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        if !ex.contains(WS_EX_APPWINDOW) && (owned || ex.contains(WS_EX_TOOLWINDOW) || ex.contains(WS_EX_NOACTIVATE)) {
            return None;
        }
        // Başka masaüstündeki ya da askıdaki mağaza uygulaması
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
        // Yanıt vermeyen pencerenin yerine Windows'un koyduğu kopya ("Ghost") ayrı uygulama değildir.
        Some(title(h)).filter(|t| cloaked == 0 && !t.is_empty() && super::class_of(h) != "Ghost")
    }
}

/// Görev çubuğunda gösterilecek pencereler, en üstteki önce.
pub fn windows() -> Vec<(HWND, String)> {
    all().into_iter().filter_map(|h| Some((h, listed(h)?))).collect()
}

/// Pencerenin program adı (ör. "firefox.exe").
pub fn program(h: HWND) -> String {
    let name = |i: Ident| Some(i.exe?.file_name()?.to_string_lossy().to_string());
    if h.is_invalid() { "yok".into() } else { name(window_ident(h)).unwrap_or_else(|| "?".into()) }
}

fn window_ident(h: HWND) -> Ident {
    unsafe {
        let own = SHGetPropertyStoreForWindow::<IPropertyStore>(h).and_then(|s| s.GetValue(&PKEY_AppUserModel_ID)).ok().map(|v| v.to_string()).filter(|s| !s.is_empty());
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map(|p| Owned::new(p)) else {
            return Ident { aumid: own, ..Default::default() };
        };
        let exe = exe_of(*p);
        // Mağaza uygulaması exe'siyle açılamaz; yalnızca kimliği kullanılır.
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        if GetApplicationUserModelId(*p, &mut n, Some(PWSTR(b.as_mut_ptr()))).is_ok() {
            let packaged = String::from_utf16_lossy(&b[..n.saturating_sub(1) as usize]);
            return Ident { aumid: Some(own.unwrap_or(packaged)), ..Default::default() };
        }
        let host = own.is_some() && exe.as_ref().is_some_and(|e| e.ends_with("ApplicationFrameHost.exe"));
        Ident { aumid: own, exe: exe.filter(|_| !host), strict: false }
    }
}

/// Pencerenin süreci; erişilemiyorsa None.
pub fn window_exe(h: HWND) -> Option<PathBuf> {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    process_exe(pid)
}

pub(super) fn process_exe(pid: u32) -> Option<PathBuf> {
    unsafe {
        let p = Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        exe_of(*p)
    }
}

unsafe fn exe_of(p: HANDLE) -> Option<PathBuf> {
    let mut b = [0u16; 1024];
    let mut n = b.len() as u32;
    unsafe { QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n) }.ok()?;
    Some(PathBuf::from(String::from_utf16_lossy(&b[..n as usize])))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(aumid: Option<&str>, exe: &str, strict: bool) -> Ident {
        Ident { aumid: aumid.map(String::from), exe: Some(PathBuf::from(exe)), strict }
    }

    #[test]
    fn only_overlapping_windows_cover() {
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        assert!(overlap(&r(184, 108, 1736, 980), &r(-8, -8, 1928, 1040)));
        assert!(!overlap(&r(0, 0, 100, 100), &r(100, 0, 200, 100)), "yan yana");
        assert!(!overlap(&r(-32000, -32000, -31840, -31972), &r(-8, -8, 1928, 1040)));
    }

    #[test]
    fn windows_match_their_pins() {
        let firefox = id(None, r"C:\F\firefox.exe", false);
        assert!(firefox.matches(&id(None, r"c:\f\FIREFOX.exe", false)));
        assert!(firefox.matches(&id(Some("Moz"), r"C:\F\firefox.exe", false)), "kimlik tek taraftaysa exe'ye bak");
        assert!(!id(Some("A"), "x.exe", false).matches(&id(Some("B"), "x.exe", false)), "aynı exe, ayrı uygulama");
        // Edge ile açılan web uygulamasının kısayolu düz Edge penceresini üstlenmemeli
        assert!(!id(Some("Web"), "edge.exe", true).matches(&id(None, "edge.exe", false)));
    }

    #[test]
    fn target_prefers_the_exe() {
        assert_eq!(id(Some("A"), "x.exe", false).target().as_deref(), Some("x.exe"));
        assert_eq!(Ident { aumid: Some("P!App".into()), ..Default::default() }.target().as_deref(), Some(r"shell:AppsFolder\P!App"));
    }
}
