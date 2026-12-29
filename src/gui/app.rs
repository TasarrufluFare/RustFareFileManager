//! Uygulama durumu, gezinme, komutlar ve klavye kısayolları.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering as AO};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use notify::Watcher;
use serde::{Deserialize, Serialize};

use crate::engine::fsops::{self, Conflict, Entry, SearchHandle, SortKey, TransferMode};
use crate::gui::icons::IconCache;
use crate::engine::jobs::{self, Jobs, RedoKind, UndoAction};
use crate::platform::win;

// ---------------------------------------------------------------------------
// Ayarlar

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum ViewMode {
    ExtraLarge,
    Large,
    Medium,
    Small,
    List,
    Details,
    Tiles,
    Content,
}

impl ViewMode {
    pub const ALL: [ViewMode; 8] = [
        ViewMode::ExtraLarge,
        ViewMode::Large,
        ViewMode::Medium,
        ViewMode::Small,
        ViewMode::List,
        ViewMode::Details,
        ViewMode::Tiles,
        ViewMode::Content,
    ];
    pub fn label(self) -> &'static str {
        match self {
            ViewMode::ExtraLarge => "Çok büyük simgeler",
            ViewMode::Large => "Büyük simgeler",
            ViewMode::Medium => "Orta boyutlu simgeler",
            ViewMode::Small => "Küçük simgeler",
            ViewMode::List => "Liste",
            ViewMode::Details => "Ayrıntılar",
            ViewMode::Tiles => "Döşemeler",
            ViewMode::Content => "İçerik",
        }
    }
    pub fn shortcut(self) -> &'static str {
        match self {
            ViewMode::ExtraLarge => "Ctrl+Shift+1",
            ViewMode::Large => "Ctrl+Shift+2",
            ViewMode::Medium => "Ctrl+Shift+3",
            ViewMode::Small => "Ctrl+Shift+4",
            ViewMode::List => "Ctrl+Shift+5",
            ViewMode::Details => "Ctrl+Shift+6",
            ViewMode::Tiles => "Ctrl+Shift+7",
            ViewMode::Content => "Ctrl+Shift+8",
        }
    }
}

/// Başlatma süresi ölçümü için ilk zaman damgası.
pub static STARTUP: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

pub const COLS: usize = 7;
pub const COL_NAMES: [&str; COLS] =
    ["Ad", "Değiştirme tarihi", "Tür", "Boyut", "Oluşturma tarihi", "Öznitelikler", "Klasör"];

/// Arayüz biçimi (Ayarlar → Görünüm). Kristal: geometrik görünüm (ADR 0013); özellikler ortak.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiStyle {
    #[default]
    Classic,
    Kristal,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Arayüz biçimi: Klasik ya da Kristal.
    pub ui_style: UiStyle,
    pub pinned: Vec<PathBuf>,
    pub view: ViewMode,
    pub show_hidden: bool,
    pub show_protected: bool,
    pub show_ext: bool,
    pub show_preview: bool,
    pub show_nav: bool,
    pub sort_key: SortKey,
    pub sort_asc: bool,
    pub col_widths: [f32; COLS],
    pub col_visible: [bool; COLS],
    pub confirm_trash: bool,
    /// Arşivleri (ZIP, 7z, RAR, tar…) çift tıklayınca klasör gibi aç.
    pub archives_as_folders: bool,
    pub single_click: bool,
    pub tabs: Vec<PathBuf>,
    pub dark: Option<bool>,
    pub zoom: f32,

    // Görünüm ve efektler
    /// Tüm pencerenin opaklığı (0.3–1.0).
    pub window_opacity: f32,
    /// Panellerin (arka planların) opaklığı (0.0–1.0). 1'den küçükse masaüstü / arka plan efekti görünür.
    pub panel_opacity: f32,
    /// Gezinti ve önizleme bölmelerinin ana içerikten ayrı opaklığı.
    pub side_opacity: f32,
    pub backdrop: Backdrop,
    pub accent: Option<[u8; 3]>,
    pub corner_radius: u8,
    pub row_height: f32,
    pub show_status: bool,
    pub thumbnails: bool,
    pub folders_first: bool,
    pub start: StartLoc,
    pub start_path: String,
    pub hover_highlight: bool,
    /// Galeri koleksiyonu (boşsa Windows Resimler kitaplığı).
    pub gallery_folders: Vec<PathBuf>,
    pub gallery_size: f32,
    pub group_by: fsops::GroupBy,
    /// Klasör bazlı görünüm ayarları (yol → görünüm, sıralama, gruplama), Gezgin'deki gibi.
    pub folder_prefs: HashMap<String, FolderPrefs>,
    /// Ayarı olmayan klasörlerde kullanılan varsayılan görünüm.
    pub default_prefs: Option<FolderPrefs>,
    /// Windows 11 tarzı başlık çubuğu (sekmeler başlıkta, özel pencere düğmeleri).
    pub custom_titlebar: bool,
    /// Saydamlıkta yazıların okunabilir kalmasını garanti eder.
    pub readability: bool,
    /// Pencere açılırken yumuşak belirme animasyonu.
    pub open_animation: bool,
    /// Açılışta GitHub'da yeni sürüm denetle (günde en fazla bir kez).
    pub auto_update_check: bool,
    /// Son güncelleme denetimi (Unix saniyesi).
    pub last_update_check: Option<i64>,
    /// Sekme kapanış efekti (kılıç, pençe, yarasa ya da yok).
    pub tab_close_fx: crate::gui::slash::CloseFx,
    /// Tüm bilgisayar arama dizini (Everything benzeri) açık mı?
    pub index_enabled: bool,
    /// Dizine alınmayacak sürücüler (ör. "D:").
    pub index_skip_drives: Vec<String>,
    /// Dizine alınmayacak klasörler.
    pub index_excludes: Vec<PathBuf>,
    /// Hızlı erişimde son kullanılan dosyaları göster.
    pub show_recent: bool,
    /// Arama kapsamı: true = tüm bilgisayar, false = bulunulan konum (klasör ve alt klasörleri).
    /// Giriş / Bu bilgisayar gibi klasör olmayan konumlarda her zaman tüm bilgisayar.
    pub search_global: bool,
    /// Windows görev çubuğu yerine Gezgin Fare çubuğu (ADR 0016).
    pub taskbar: bool,
    pub shell_glass: crate::shell::Glass,
    /// explorer.exe kapatılsın, masaüstünü de Gezgin Fare sunsun (ADR 0019).
    pub own_desktop: bool,
    /// Masaüstü widget'ları (`shell::widgets` bitleri; 0 = kapalı).
    pub widgets: u8,
    /// Klasör ziyaret sıklığı (görev çubuğu atlama listesindeki "Sık kullanılanlar" için).
    pub folder_visits: HashMap<String, FolderVisit>,
    /// Görev çubuğu atlama listesinde sabitlenmiş ve sık kullanılan klasörleri göster.
    pub jump_list: bool,
    /// Varsayılan dosya yöneticisiyken başka uygulamaların açtığı Gezgin pencerelerini yakala.
    pub capture_explorer: bool,
    /// Dosya iletişim kutularında Ctrl+G ile Gezgin Fare'deki klasöre git.
    pub dialog_hotkey: bool,
    /// Dosya iletişim kutusu açılınca kendiliğinden Gezgin Fare'deki klasöre git.
    pub dialog_auto: bool,
    /// Arama penceresi ekranın üst ortasında açılsın (false: görev çubuğunun üstünde).
    pub search_popup_top: bool,
    /// Arama penceresinde sabitlenmiş uygulama/dosya/klasörler (uygulamalar `shell:AppsFolder\…`).
    pub search_pins: Vec<PathBuf>,
    /// Arama penceresinde hangi aramada neyin açıldığı; sık seçilen üste çıkar (en yenisi sonda).
    pub search_picks: Vec<crate::gui::search_popup::SearchPick>,
    /// Arama penceresinde vurgu renginde neon parıltı.
    pub search_neon: bool,
    /// Neon parıltının yoğunluğu (0–1).
    pub search_neon_strength: f32,
    /// Arama penceresindeki öğelerin köşe yarıçapı (piksel).
    pub search_corner_radius: u8,
    /// Arama penceresi kapanırken pikselleri saçılan patlama animasyonu (ADR 0006).
    pub search_close_burst: bool,
    /// Arama penceresi kapanırken görüntüyü büyüteç yönüne akıtır.
    pub search_liquid_flow: bool,
    /// Arama penceresi açılırken büyüteçten sıvı akışıyla genişler.
    pub search_open_flow: bool,
    /// Dosya açma pencerelerinin yerine Gezgin Fare'nin seçim kipini kullan (ADR 0041).
    pub dialog_pick: bool,
    /// Dosya seçiciyle en son gönderilen dosya ya da klasör: seçici bulunduğu klasörde açılır.
    pub last_pick: Option<PathBuf>,
    /// Pencerenin normal (büyütülmemiş) dış dikdörtgeni ve büyütülmüş olup olmadığı.
    pub window_rect: Option<[i32; 4]>,
    pub window_max: bool,
    /// Kullanıcı renkleri (yazılar, paneller, saydamlık tonu).
    pub colors: crate::gui::colors::Colors,
    /// Kullanıcının kaydettiği temalar (ADR 0045).
    pub my_themes: Vec<crate::gui::themes::Theme>,
    /// Tema seçilince yerini kaybeden, kaydedilmemiş son görünüm.
    pub last_look: Option<crate::gui::themes::Look>,
    /// Windows'un açık/koyu moduna göre `theme_light` / `theme_dark` arasında geç.
    pub theme_follow: bool,
    pub theme_light: String,
    pub theme_dark: String,
}

impl Settings {
    /// Saydamlık etkin mi (pencere, panel veya arka plan efekti)?
    pub fn transparent(&self) -> bool {
        self.panel_opacity < 0.999 || self.backdrop != Backdrop::None || self.window_opacity < 0.999
    }
    /// Okunabilirlik koruması: saydam paneller bulanık ve tema renginde bir
    /// arka plan (Akrilik) olmadan çıplak masaüstünün üzerinde gösterilmez.
    pub fn effective_backdrop(&self) -> Backdrop {
        if !crate::platform::win::supports_backdrop() {
            return Backdrop::None;
        }
        if self.readability && self.backdrop == Backdrop::None && self.panel_opacity < 0.999 {
            Backdrop::Acrylic
        } else {
            self.backdrop
        }
    }
    pub fn effective_window_opacity(&self) -> f32 {
        if self.readability {
            self.window_opacity.max(0.8)
        } else {
            self.window_opacity
        }
    }
}

/// Bir klasörün ziyaret kaydı.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct FolderVisit {
    pub path: PathBuf,
    pub count: u32,
    /// Son ziyaret (Unix saniye)
    pub last: i64,
}

impl FolderVisit {
    /// Sıklık + yakınlık puanı (Gezgin'in "Sık kullanılanlar"ına benzer): eski ziyaretler sönümlenir.
    pub fn score(&self, now: i64) -> f64 {
        let days = ((now - self.last).max(0) as f64) / 86_400.0;
        self.count as f64 / (1.0 + days / 7.0)
    }
}

/// En sık kullanılan klasörler (puana göre), `exclude` içindekiler hariç.
pub fn frequent_folders(visits: &HashMap<String, FolderVisit>, exclude: &[PathBuf], n: usize, now: i64) -> Vec<PathBuf> {
    let mut v: Vec<&FolderVisit> = visits
        .values()
        .filter(|f| f.count >= 2 && !exclude.iter().any(|x| fsops::same_path(x, &f.path)))
        .collect();
    v.sort_by(|a, b| b.score(now).partial_cmp(&a.score(now)).unwrap_or(std::cmp::Ordering::Equal).then(b.last.cmp(&a.last)));
    v.into_iter().take(n).map(|f| f.path.clone()).collect()
}

/// Bir klasöre özel görünüm ayarları.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
pub struct FolderPrefs {
    pub view: ViewMode,
    pub sort_key: SortKey,
    pub sort_asc: bool,
    pub group_by: fsops::GroupBy,
}

pub fn folder_key(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Backdrop {
    None,
    Mica,
    Acrylic,
    MicaAlt,
}

impl Backdrop {
    pub fn dwm_value(self) -> i32 {
        match self {
            Backdrop::None => 1,
            Backdrop::Mica => 2,
            Backdrop::Acrylic => 3,
            Backdrop::MicaAlt => 4,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Backdrop::None => "Yok",
            Backdrop::Mica => "Mica",
            Backdrop::Acrylic => "Akrilik (bulanık)",
            Backdrop::MicaAlt => "Mica Alt (sekmeli)",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum StartLoc {
    LastTabs,
    Home,
    ThisPc,
    Custom,
}

impl Default for Settings {
    fn default() -> Self {
        let pinned = win::user_folders()
            .into_iter()
            .filter(|(n, _)| matches!(*n, "Masaüstü" | "İndirilenler" | "Belgeler" | "Resimler"))
            .map(|(_, p)| p)
            .collect();
        Self {
            pinned,
            view: ViewMode::Details,
            show_hidden: false,
            show_protected: false,
            show_ext: true,
            show_preview: false,
            show_nav: true,
            sort_key: SortKey::Name,
            sort_asc: true,
            col_widths: [300.0, 150.0, 150.0, 90.0, 150.0, 80.0, 320.0],
            col_visible: [true, true, true, true, false, false, true],
            confirm_trash: false,
            archives_as_folders: true,
            single_click: false,
            tabs: Vec::new(),
            dark: None,
            zoom: 1.0,
            window_opacity: 1.0,
            panel_opacity: 1.0,
            side_opacity: 1.0,
            backdrop: Backdrop::None,
            accent: None,
            corner_radius: 4,
            row_height: 24.0,
            show_status: true,
            thumbnails: true,
            folders_first: true,
            start: StartLoc::LastTabs,
            start_path: String::new(),
            hover_highlight: true,
            gallery_folders: Vec::new(),
            gallery_size: 170.0,
            group_by: fsops::GroupBy::None,
            folder_prefs: HashMap::new(),
            default_prefs: None,
            custom_titlebar: true,
            readability: true,
            open_animation: true,
            tab_close_fx: crate::gui::slash::CloseFx::Slash,
            auto_update_check: true,
            last_update_check: None,
            index_enabled: true,
            index_skip_drives: Vec::new(),
            index_excludes: Vec::new(),
            taskbar: false,
            shell_glass: Default::default(),
            own_desktop: false,
            widgets: 0,
            show_recent: true,
            search_global: false,
            folder_visits: HashMap::new(),
            jump_list: true,
            capture_explorer: true,
            dialog_hotkey: true,
            dialog_auto: false,
            search_popup_top: false,
            search_pins: Vec::new(),
            search_picks: Vec::new(),
            ui_style: UiStyle::Classic,
            search_neon: true,
            search_neon_strength: 0.6,
            search_corner_radius: 12,
            search_close_burst: true,
            search_liquid_flow: false,
            search_open_flow: true,
            dialog_pick: false,
            last_pick: None,
            window_rect: None,
            window_max: false,
            colors: crate::gui::colors::Colors { tint_strength: 0.35, ..Default::default() },
            my_themes: Vec::new(),
            last_look: None,
            theme_follow: false,
            theme_light: String::new(),
            theme_dark: String::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// Konumlar ve sekmeler

#[derive(Clone, Debug)]
pub enum Loc {
    Home,
    ThisPc,
    Recycle,
    Dir(PathBuf),
    /// Sanal kabuk klasörü: (ayrıştırma adı, başlık). Ağ, Linux, Galeri, \\BİLGİSAYAR...
    Shell(String, String),
}

impl PartialEq for Loc {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Loc::Home, Loc::Home) | (Loc::ThisPc, Loc::ThisPc) | (Loc::Recycle, Loc::Recycle) => true,
            (Loc::Dir(a), Loc::Dir(b)) => a == b,
            (Loc::Shell(a, _), Loc::Shell(b, _)) => a.eq_ignore_ascii_case(b),
            _ => false,
        }
    }
}

/// Bir öğeyi açınca gidilecek konum.
pub fn loc_for(e: &Entry) -> Loc {
    if e.virt {
        Loc::Shell(e.path.to_string_lossy().to_string(), e.name.clone())
    } else {
        Loc::Dir(e.path.clone())
    }
}

/// UNC yolunu (\\sunucu\paylaşım\...) sunucu ve paylaşım adına ayırır.
pub fn unc_parts(p: &Path) -> Option<(String, String)> {
    let s = p.to_string_lossy();
    let rest = s.strip_prefix("\\\\")?;
    if rest.starts_with("?\\") || rest.starts_with(".\\") {
        return None;
    }
    let mut it = rest.split('\\').filter(|x| !x.is_empty());
    let server = it.next()?.to_string();
    let share = it.next().unwrap_or("").to_string();
    Some((server, share))
}

pub fn is_wsl_server(server: &str) -> bool {
    server.eq_ignore_ascii_case("wsl.localhost") || server.eq_ignore_ascii_case("wsl$")
}

impl Loc {
    pub fn title(&self) -> String {
        match self {
            Loc::Home => crate::gui::ui::home_title().into(),
            Loc::ThisPc => "Bu bilgisayar".into(),
            Loc::Recycle => "Geri Dönüşüm Kutusu".into(),
            Loc::Dir(p) => match p.file_name() {
                Some(n) => n.to_string_lossy().to_string(),
                None => match unc_parts(p) {
                    Some((_, share)) if !share.is_empty() => share,
                    _ => p.to_string_lossy().trim_end_matches('\\').to_string(),
                },
            },
            Loc::Shell(_, t) => t.clone(),
        }
    }
    /// Kabuk simgesi için ayrıştırma adı.
    pub fn icon_parse(&self) -> PathBuf {
        match self {
            Loc::Dir(p) => p.clone(),
            Loc::Home => crate::gui::ui::home_parse().into(),
            Loc::ThisPc => crate::gui::ui::PC_PARSE.into(),
            Loc::Recycle => crate::gui::ui::BIN_PARSE.into(),
            Loc::Shell(p, _) => p.into(),
        }
    }
    pub fn path(&self) -> Option<&Path> {
        match self {
            Loc::Dir(p) => Some(p),
            _ => None,
        }
    }
}

pub struct RenameState {
    pub path: PathBuf,
    pub text: String,
    pub init: bool,
}

pub struct Tab {
    pub loc: Loc,
    pub back: Vec<Loc>,
    pub fwd: Vec<Loc>,
    pub raw: Vec<Entry>,
    pub items: Vec<Entry>,
    pub selected: HashSet<PathBuf>,
    pub anchor: Option<usize>,
    pub cursor: Option<usize>,
    pub rename: Option<RenameState>,
    pub address_edit: Option<String>,
    pub address_focus: bool,
    pub search_text: String,
    pub search_due: Option<Instant>,
    pub search: Option<SearchHandle>,
    pub search_seen: usize,
    /// Son genel aramanın dayandığı dizin sürümü ve zamanı (dizin değişince tazelemek için).
    pub search_gen: u64,
    pub search_at: Instant,
    pub error: Option<String>,
    pub loading: Option<Receiver<Result<Vec<Entry>, String>>>,
    pub scroll_to_cursor: bool,
    pub type_ahead: String,
    pub type_ahead_at: Instant,
    pub rubber: Option<egui::Pos2>,
    pub rubber_base: HashSet<PathBuf>,
    pub pending_select: Vec<PathBuf>,
    pub pending_rename: Option<PathBuf>,
    pub reload_due: Option<Instant>,
    /// Liste/ızgara düzeninin son kolon/satır sayısı (klavye gezinmesi için).
    pub grid_cols: usize,
    pub grid_rows_visible: usize,
    pub column_major: bool,
    /// Gruplama: (ilk öğenin dizini, başlık). Boşsa gruplama yok.
    pub groups: Vec<(usize, String)>,
    /// Dosya seçicinin sekmesi: yalnızca bunlar listelenir.
    pub only: Option<crate::gui::picker::Only>,
}

impl Tab {
    pub fn new(loc: Loc) -> Self {
        Self {
            loc,
            back: Vec::new(),
            fwd: Vec::new(),
            raw: Vec::new(),
            items: Vec::new(),
            selected: HashSet::new(),
            anchor: None,
            cursor: None,
            rename: None,
            address_edit: None,
            address_focus: false,
            search_text: String::new(),
            search_due: None,
            search: None,
            search_seen: 0,
            search_gen: 0,
            search_at: Instant::now(),
            error: None,
            loading: None,
            scroll_to_cursor: false,
            type_ahead: String::new(),
            type_ahead_at: Instant::now(),
            rubber: None,
            rubber_base: HashSet::new(),
            pending_select: Vec::new(),
            pending_rename: None,
            reload_due: None,
            grid_cols: 1,
            grid_rows_visible: 10,
            column_major: false,
            groups: Vec::new(),
            only: None,
        }
    }

    pub fn dir(&self) -> Option<&Path> {
        self.loc.path()
    }

    pub fn selected_paths(&self) -> Vec<PathBuf> {
        // Görüntülenme sırasını koru.
        self.items.iter().filter(|e| self.selected.contains(&e.path)).map(|e| e.path.clone()).collect()
    }

    pub fn selected_entries(&self) -> Vec<&Entry> {
        self.items.iter().filter(|e| self.selected.contains(&e.path)).collect()
    }

    pub fn searching(&self) -> bool {
        self.search.is_some()
    }

    pub fn select_only(&mut self, idx: usize) {
        self.selected.clear();
        if let Some(e) = self.items.get(idx) {
            self.selected.insert(e.path.clone());
        }
        self.anchor = Some(idx);
        self.cursor = Some(idx);
    }

    pub fn select_range(&mut self, to: usize, add: bool) {
        let from = self.anchor.unwrap_or(to);
        if !add {
            self.selected.clear();
        }
        let (a, b) = if from <= to { (from, to) } else { (to, from) };
        for i in a..=b.min(self.items.len().saturating_sub(1)) {
            self.selected.insert(self.items[i].path.clone());
        }
        self.cursor = Some(to);
    }

    pub fn toggle(&mut self, idx: usize) {
        if let Some(e) = self.items.get(idx) {
            if !self.selected.remove(&e.path) {
                self.selected.insert(e.path.clone());
            }
        }
        self.anchor = Some(idx);
        self.cursor = Some(idx);
    }

    pub fn index_of(&self, p: &Path) -> Option<usize> {
        self.items.iter().position(|e| fsops::same_path(&e.path, p))
    }
}

// ---------------------------------------------------------------------------
// İletişim kutuları

#[allow(dead_code)]
pub enum Dialog {
    Conflict { sources: Vec<PathBuf>, dest: PathBuf, mode: TransferMode, from_cut: bool, names: Vec<String> },
    ConfirmDelete { paths: Vec<PathBuf>, permanent: bool },
    ConfirmEmptyBin,
    ConfirmClearRecent,
    ConfirmPurge { ids: Vec<usize> },
    BatchRename { paths: Vec<PathBuf>, text: String },
    NewFile { dir: PathBuf, text: String },
    Options,
    Shortcuts,
    Errors(Vec<String>),
    Info(String),
}

// ---------------------------------------------------------------------------
// Eylemler (arayüzden toplanır, kare sonunda uygulanır)

#[derive(Clone, Debug)]
pub enum Action {
    Navigate(Loc),
    NewTab(Loc),
    NewWindow(PathBuf),
    CloseTab(usize),
    SelectTab(usize),
    Back,
    Forward,
    Up,
    Refresh,
    Open(PathBuf),
    OpenSelected,
    OpenWith(PathBuf),
    RunAsAdmin(PathBuf),
    OpenLocation(PathBuf),
    Cut,
    Copy,
    Paste,
    PasteInto(PathBuf),
    PasteShortcut,
    CopyPath,
    StartRename,
    CommitRename,
    CancelRename,
    Delete { permanent: bool },
    NewFolder,
    NewTextFile,
    NewEmptyFile,
    NewZip,
    Properties,
    PropertiesOf(Vec<PathBuf>),
    NativeMenu { background: bool },
    NativeMenuFor(Vec<PathBuf>),
    Compress,
    Extract(PathBuf),
    /// Seçili görüntüleri `imaging::TARGETS[i]` biçimine dönüştür (yanına yeni dosya).
    Convert(usize),
    CreateShortcut,
    Pin(PathBuf),
    Unpin(PathBuf),
    Terminal(PathBuf),
    PowerShell(PathBuf),
    Undo,
    Redo,
    SelectAll,
    SelectNone,
    InvertSelection,
    SetView(ViewMode),
    SortBy(SortKey),
    SortAsc(bool),
    GroupBy(fsops::GroupBy),
    Drop { paths: Vec<PathBuf>, dest: PathBuf, mode: TransferMode },
    BinRestore,
    BinPurge,
    BinEmpty,
    BinRefresh,
    SetAttr { path: PathBuf, attr: u32, on: bool },
    ShowDialog(DialogKind),
    MapDrive,
    DisconnectDrive,
    ToggleHidden,
    ToggleExt,
    TogglePreview,
    /// Bölünmüş görünümü aç/kapa (Ctrl+Shift+S).
    ToggleSplit,
    /// Bölünmüş görünümdeki iki klasörü karşılaştır: farklı öğeleri seç.
    CompareSplit,
    ToggleNav,
    FocusAddress,
    FocusSearch,
    /// Arama kapsamı: true = tüm bilgisayar, false = bulunulan konum
    SetSearchScope(bool),
    /// Tüm bilgisayarda ara (Ctrl+Shift+F)
    GlobalSearch,
    /// Son kullanılanlar listesinden kaldır (.lnk kısayollarını siler; dosyalar etkilenmez)
    RecentRemove(Vec<PathBuf>),
    /// Tüm son kullanılanları temizle (onay sorulur)
    RecentClear,
    /// Son kullanılan öğenin hedefinin bulunduğu klasörü aç
    RecentOpenLocation(PathBuf),
    CalcSize(Vec<PathBuf>),
    /// Bu klasörün görünüm ayarlarını varsayılana döndür
    ResetFolderPrefs,
    /// Bulut: true = bu cihazda her zaman tut, false = alan boşalt
    CloudPin(bool),
}

#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
pub enum DialogKind {
    Options,
    Shortcuts,
    BatchRename,
    NewFile,
}

#[derive(Clone)]
pub struct DragPaths(pub Vec<PathBuf>);

// ---------------------------------------------------------------------------

pub struct Toast {
    pub text: String,
    pub error: bool,
    pub at: Instant,
}

pub struct BinItem {
    pub item: trash::TrashItem,
    pub size: Option<u64>,
    pub is_dir: bool,
}

pub struct App {
    pub settings: Settings,
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub icons: IconCache,
    pub jobs: Jobs,
    pub undo: Vec<UndoAction>,
    pub redo: Vec<UndoAction>,
    pub dialog: Option<Dialog>,
    pub toasts: Vec<Toast>,
    pub actions: Vec<Action>,
    pub has_icon_font: bool,

    pub drives: Arc<Mutex<Vec<win::DriveInfo>>>,
    pub drives_at: Option<Instant>,
    pub user_folders: Vec<(&'static str, PathBuf)>,
    pub recent: Vec<Entry>,
    /// Son kullanılan .lnk → hedef yol (arka planda çözülür)
    pub recent_targets: Arc<Mutex<HashMap<PathBuf, PathBuf>>>,
    /// Giriş'teki son kullanılanlar listesinde seçili .lnk'ler
    pub recent_sel: HashSet<PathBuf>,
    /// Arka planda yüklenen son kullanılanlar listesi
    pub recent_pending: Arc<Mutex<Option<Vec<Entry>>>>,
    /// Görev çubuğu atlama listesi: son yazılan içerik imzası, zamanı ve kullanıcının listeden kaldırdıkları
    pub jump_sig: String,
    pub jump_at: Option<Instant>,
    pub jump_removed: Arc<Mutex<Option<Vec<PathBuf>>>>,
    /// Windows "atlama listelerinde son öğeleri göster" ayarı kapalı olduğundan klasörler eklenemedi
    pub jump_blocked: Arc<AtomicBool>,
    /// Kabuk izleyici: son uygulanan yapılandırma ve varsayılan FM denetim zamanı
    pub watch_cfg: Option<crate::platform::shellwatch::Config>,
    pub fm_check: Option<(Instant, bool)>,
    /// Yakalanan Gezgin penceresinden sonra pencereyi öne getirme denemeleri (Gezgin penceresi
    /// kapanırken etkinlik ona geri dönebilir; birkaç kez yinelenir).
    pub front_retry: Vec<Instant>,
    /// Tepsi simgesi / oturum açılışı kaydı son eşitleme zamanı
    pub tray_check: Option<Instant>,
    /// Arka planda çalışma (oturum açılışında başlat + kapatınca tepside kal) etkin mi
    pub background_mode: bool,
    /// Teşhis (RUSTFARE_PERF_LOG): saniyedeki kare sayısı ve yeniden çizim nedenleri
    pub perf: (Instant, u32, std::collections::BTreeMap<String, u32>),

    pub bin: Vec<BinItem>,
    pub bin_loading: Option<Receiver<Result<Vec<BinItem>, String>>>,
    pub bin_selected: HashSet<usize>,
    pub bin_loaded: bool,

    pub tree_open: HashSet<PathBuf>,
    pub tree_children: HashMap<PathBuf, Vec<PathBuf>>,

    pub cut_paths: HashSet<PathBuf>,
    pub text_focus: bool,
    pub text_focus_now: bool,

    pub watcher: Option<notify::RecommendedWatcher>,
    pub watched: HashSet<PathBuf>,
    pub fs_dirty: Arc<Mutex<HashSet<PathBuf>>>,

    pub preview_text: Option<(PathBuf, Option<String>)>,
    /// Hızlı önizleme (Space) açık mı.
    pub quick_look: bool,
    /// Bölünmüş görünüm: [sol, sağ] bölmelerin sekme sırası. Etkin sekme bunlardan biridir.
    pub split: Option<[usize; 2]>,
    /// Bölünmüş görünümde etkin sekmenin olduğu taraf (0 sol, 1 sağ).
    pub split_side: usize,
    /// Kristal HUD'una tıklandı: İşlemler penceresini öne getir.
    pub jobs_raise: bool,
    /// Sekmelerin son çizildiği yerler (kapatma animasyonu için) ve süren kesikler.
    pub tab_rects: Vec<egui::Rect>,
    pub tab_cuts: Vec<crate::gui::slash::TabCut>,
    /// Güncelleme denetimi durumu (ADR 0014).
    pub updater: crate::gui::updater_ui::Updater,
    /// Ayarlar penceresinin en üste kaydırıldığı sekme (açılınca/sekme değişince sıfırlanır).
    pub settings_scrolled_for: Option<u8>,
    pub size_calc: HashMap<PathBuf, Arc<Mutex<Option<(u64, u64, u64)>>>>,
    pub calc_cancel: Arc<AtomicBool>,
    pub ctx: egui::Context,
    /// Açık Gezgin Fare arama penceresi (Windows araması yerine; ADR 0004).
    pub search_popup: crate::gui::search_popup::SearchPopup,
    /// Süren kapanış patlaması.
    pub burst: Option<crate::gui::burst::Burst>,
    /// Başka programın dosya penceresi için süren seçim (ADR 0041).
    pub pick: Option<crate::gui::picker::Picker>,
    pub hwnd_set: bool,
    pub last_title: String,
    pub settings_open: bool,
    pub settings_tab: u8,
    pub tune: crate::gui::tune_ui::Tune,
    /// Uygulanan görsel ayarların imzası (değişince stil/pencere efektleri yeniden uygulanır).
    pub applied_style: String,
    pub applied_window: String,
    /// Dışarı sürüklemeden sonra egui'ye sahte "fare bırakıldı" olayı gönder.
    pub inject_release: Option<egui::Pos2>,
    pub applied_titlebar: Option<bool>,
    /// Görünüm ayarları şu an hangi klasör için uygulanmış ve son durum.
    pub pref_key: Option<String>,
    pub fade_pending: bool,
    pub theme_ui: crate::gui::themes::ThemeUi,
    pub pref_snapshot: Option<FolderPrefs>,
    pub cloud: crate::gui::cloud::CloudCache,
    pub bench_state: (bool, bool),
    /// Gezinti bölmesi ad alanı öğeleri (OneDrive, Ağ, Linux, Galeri, bulutlar).
    pub nav_items: Arc<Mutex<Vec<win::NavItem>>>,
    pub gallery: Option<crate::gui::gallery::Gallery>,
    pub gallery_filter: Option<PathBuf>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, start: Option<PathBuf>, has_icon_font: bool) -> Self {
        let ctx = cc.egui_ctx.clone();
        let settings: Settings = cc
            .storage
            .and_then(|s| eframe::get_value(s, "settings"))
            .unwrap_or_default();
        if let Some(dark) = settings.dark {
            ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
        }
        ctx.set_zoom_factor(settings.zoom.clamp(0.6, 2.5));
        apply_style(&ctx, &settings);

        let ctx2 = ctx.clone();
        win::set_waker(move || ctx2.request_repaint());

        let fs_dirty: Arc<Mutex<HashSet<PathBuf>>> = Arc::new(Mutex::new(HashSet::new()));
        let dirty2 = fs_dirty.clone();
        let ctx3 = ctx.clone();
        let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(ev) = res {
                let mut d = dirty2.lock().unwrap();
                for p in ev.paths {
                    if let Some(parent) = p.parent() {
                        d.insert(parent.to_path_buf());
                    }
                    d.insert(p);
                }
                ctx3.request_repaint_after(Duration::from_millis(250));
            }
        })
        .ok();

        let mut app = Self {
            icons: IconCache::new(&ctx),
            jobs: Jobs::new(&ctx),
            settings,
            tabs: Vec::new(),
            active: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            dialog: None,
            toasts: Vec::new(),
            actions: Vec::new(),
            has_icon_font,
            drives: Arc::new(Mutex::new(Vec::new())),
            drives_at: None,
            user_folders: win::user_folders(),
            recent: Vec::new(),
            recent_targets: Arc::new(Mutex::new(HashMap::new())),
            recent_sel: HashSet::new(),
            recent_pending: Arc::new(Mutex::new(None)),
            jump_sig: String::new(),
            jump_at: None,
            jump_removed: Arc::new(Mutex::new(None)),
            jump_blocked: Arc::new(AtomicBool::new(false)),
            watch_cfg: None,
            fm_check: None,
            front_retry: Vec::new(),
            tray_check: None,
            background_mode: false,
            perf: (Instant::now(), 0, std::collections::BTreeMap::new()),
            bin: Vec::new(),
            bin_loading: None,
            bin_selected: HashSet::new(),
            bin_loaded: false,
            tree_open: HashSet::new(),
            tree_children: HashMap::new(),
            cut_paths: HashSet::new(),
            text_focus: false,
            text_focus_now: false,
            watcher,
            watched: HashSet::new(),
            fs_dirty,
            preview_text: None,
            quick_look: false,
            split: None,
            split_side: 0,
            jobs_raise: false,
            tab_rects: Vec::new(),
            tab_cuts: Vec::new(),
            updater: Default::default(),
            settings_scrolled_for: None,
            size_calc: HashMap::new(),
            calc_cancel: Arc::new(AtomicBool::new(false)),
            ctx: ctx.clone(),
            search_popup: Default::default(),
            burst: None,
            pick: None,
            hwnd_set: false,
            last_title: String::new(),
            settings_open: false,
            settings_tab: 0,
            tune: Default::default(),
            applied_style: String::new(),
            applied_window: String::new(),
            inject_release: None,
            applied_titlebar: None,
            pref_key: None,
            fade_pending: true,
            theme_ui: Default::default(),
            pref_snapshot: None,
            cloud: crate::gui::cloud::CloudCache::new(&ctx),
            bench_state: (false, false),
            nav_items: Arc::new(Mutex::new(Vec::new())),
            gallery: None,
            gallery_filter: None,
        };

        // Başlangıç konumu: komut satırı > kayıtlı sekmeler > Giriş
        let mut select_file = None;
        let start_loc = start.and_then(|p| {
            if p.is_dir() {
                Some(Loc::Dir(p))
            } else if p.is_file() {
                select_file = Some(p.clone());
                p.parent().map(|d| Loc::Dir(d.to_path_buf()))
            } else {
                None
            }
        });
        if let Some(loc) = start_loc {
            app.tabs.push(Tab::new(loc));
        } else {
            match app.settings.start {
                StartLoc::LastTabs => {
                    let saved: Vec<PathBuf> = app.settings.tabs.iter().filter(|p| p.is_dir()).cloned().collect();
                    for p in saved {
                        app.tabs.push(Tab::new(Loc::Dir(p)));
                    }
                }
                StartLoc::Home => app.tabs.push(Tab::new(Loc::Home)),
                StartLoc::ThisPc => app.tabs.push(Tab::new(Loc::ThisPc)),
                StartLoc::Custom => {
                    let p = normalize_path(Path::new(&app.settings.start_path));
                    if p.is_dir() {
                        app.tabs.push(Tab::new(Loc::Dir(p)));
                    }
                }
            }
            if app.tabs.is_empty() {
                app.tabs.push(Tab::new(Loc::Home));
            }
        }
        // Ana pencereyi ilk kareyi beklemeden tanı: arka planda (gizli) başlarken de tek örnek
        // iletimi ve kabuk izleyici çalışsın.
        {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(h) = cc.window_handle() {
                if let RawWindowHandle::Win32(w) = h.as_raw() {
                    win::set_main_hwnd(w.hwnd.get());
                    win::mark_main_window(w.hwnd.get());
                    win::install_key_hook(w.hwnd.get());
                    app.hwnd_set = true;
                    if crate::platform::tray::STARTED_IN_BACKGROUND.load(std::sync::atomic::Ordering::SeqCst) {
                        // eframe ilk kareden sonra pencereyi gösterir, yerleşim düzeltmesi de
                        // yeniden gösterebilir: kısa bir süre görünmez tutup gizli kal.
                        crate::platform::tray::start_hidden(w.hwnd.get());
                        app.fade_pending = false;
                    }
                }
            }
        }
        app.refresh_drives(true);
        app.sync_index();
        {
            let slot = app.nav_items.clone();
            let ctx = app.ctx.clone();
            std::thread::spawn(move || {
                let v = win::nav_namespace_items();
                *slot.lock().unwrap() = v;
                ctx.request_repaint();
            });
        }
        // İlk klasör arka planda okunur: büyük veya ağ klasörleri pencerenin açılmasını geciktirmez.
        if let Some(f) = select_file {
            app.tabs[0].pending_select = vec![f];
        }
        for i in 0..app.tabs.len() {
            app.load_tab(i, false);
        }
        if app.settings.default_prefs.is_none() {
            app.settings.default_prefs =
                Some(FolderPrefs { view: app.settings.view, sort_key: app.settings.sort_key, sort_asc: app.settings.sort_asc, group_by: app.settings.group_by });
        }
        app.timing("app_ready");
        app
    }

    pub fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }
    pub fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.toasts.push(Toast { text: text.into(), error: false, at: Instant::now() });
    }
    pub fn error(&mut self, text: impl Into<String>) {
        self.toasts.push(Toast { text: text.into(), error: true, at: Instant::now() });
    }
    pub fn errors(&mut self, errs: Vec<String>) {
        if errs.len() == 1 {
            self.error(errs[0].clone());
        } else if errs.len() > 1 {
            self.dialog = Some(Dialog::Errors(errs));
        }
    }

    pub fn type_name(e: &Entry) -> String {
        if e.virt {
            return if e.is_dir { "Sistem klasörü".into() } else { "Sistem öğesi".into() };
        }
        win::type_name(&e.ext, e.is_dir)
    }

    // -----------------------------------------------------------------------
    // Yükleme

    /// Sekmenin konumunu (yeniden) yükler. `sync` true ise beklemeden okur.
    pub fn load_tab(&mut self, i: usize, sync: bool) {
        let loc = self.tabs[i].loc.clone();
        match loc {
            Loc::Dir(p) => {
                if sync {
                    let r = fsops::read_dir(&p).map_err(|e| e.to_string());
                    self.finish_load(i, r);
                } else {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let ctx = self.ctx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(fsops::read_dir(&p).map_err(|e| e.to_string()));
                        ctx.request_repaint();
                    });
                    self.tabs[i].loading = Some(rx);
                }
            }
            Loc::Home => {
                let mut raw = Vec::new();
                for p in &self.settings.pinned {
                    if let Ok(e) = fsops::entry_from_path(p) {
                        raw.push(e);
                    }
                }
                self.tabs[i].raw = raw.clone();
                self.tabs[i].items = raw;
                self.tabs[i].error = None;
                self.load_recent();
            }
            Loc::ThisPc => {
                self.refresh_drives(true);
                self.tabs[i].raw.clear();
                self.tabs[i].items.clear();
                self.tabs[i].error = None;
            }
            Loc::Recycle => {
                self.tabs[i].raw.clear();
                self.tabs[i].items.clear();
                self.tabs[i].error = None;
                self.load_bin();
            }
            Loc::Shell(..) if crate::gui::gallery::is_gallery(&loc) => {
                self.tabs[i].error = None;
                self.ensure_gallery(false);
                self.rebuild_items(i);
            }
            Loc::Shell(parse, _) => {
                // Sanal klasör: kabuk üzerinden arka planda listele (ağ taraması uzun sürebilir).
                let (tx, rx) = std::sync::mpsc::channel();
                let ctx = self.ctx.clone();
                std::thread::spawn(move || {
                    let r = win::shell_children(&parse).map(|v| {
                        v.into_iter()
                            .map(|c| {
                                let virt = c.fs.is_none();
                                let path = c.fs.clone().unwrap_or_else(|| PathBuf::from(&c.parse));
                                Entry {
                                    ext: if c.folder { String::new() } else { fsops::ext_of(&c.name) },
                                    path,
                                    name: c.name,
                                    is_dir: c.folder,
                                    size: c.size,
                                    modified: c.modified,
                                    created: None,
                                    accessed: None,
                                    attrs: if c.hidden { fsops::ATTR_HIDDEN } else { 0 },
                                    is_link: false,
                                    virt,
                                }
                            })
                            .collect()
                    });
                    let _ = tx.send(r);
                    ctx.request_repaint();
                });
                self.tabs[i].loading = Some(rx);
            }
        }
    }

    fn finish_load(&mut self, i: usize, r: Result<Vec<Entry>, String>) {
        let tab = &mut self.tabs[i];
        tab.loading = None;
        match r {
            Ok(v) => {
                tab.raw = v;
                tab.error = None;
            }
            Err(e) => {
                tab.raw.clear();
                tab.error = Some(e);
            }
        }
        self.rebuild_items(i);
        self.apply_pending(i);
    }

    /// Filtreleme ve sıralamayı uygular; seçimi korur.
    pub fn rebuild_items(&mut self, i: usize) {
        if crate::gui::gallery::is_gallery(&self.tabs[i].loc) {
            let v = self.gallery_entries();
            let tab = &mut self.tabs[i];
            tab.items = v;
            let present: HashSet<&PathBuf> = tab.items.iter().map(|e| &e.path).collect();
            tab.selected.retain(|p| present.contains(p));
            if tab.cursor.is_some_and(|c| c >= tab.items.len()) {
                tab.cursor = None;
            }
            return;
        }
        let s = &self.settings;
        let tab = &mut self.tabs[i];
        let mut items: Vec<Entry> = if let Some(h) = &tab.search {
            let r = h.results.lock().unwrap();
            tab.search_seen = if h.global && !h.done.load(std::sync::atomic::Ordering::Relaxed) { usize::MAX } else { r.len() };
            r.iter().filter(|e| fsops::visible(e, s.show_hidden, s.show_protected)).cloned().collect()
        } else if tab.loc == Loc::Home {
            tab.raw.clone()
        } else {
            tab.raw.iter().filter(|e| fsops::visible(e, s.show_hidden, s.show_protected)).cloned().collect()
        };
        if let Some(only) = &tab.only {
            items.retain(|e| only.shows(&e.name, e.is_dir));
        }
        let plain_home = tab.loc == Loc::Home && tab.search.is_none();
        if !plain_home {
            fsops::sort_entries_ext(&mut items, s.sort_key, s.sort_asc, s.folders_first, &App::type_name);
        }
        // Gruplama: öğeler önce grup sırasına göre (kararlı sıralama; grup içinde seçili sıralama korunur).
        tab.groups.clear();
        if s.group_by != fsops::GroupBy::None && !plain_home && !items.is_empty() {
            let today = chrono::Local::now().date_naive();
            let keys: Vec<(usize, String)> = items.iter().map(|e| fsops::group_of(e, s.group_by, today, &App::type_name)).collect();
            let mut idx: Vec<usize> = (0..items.len()).collect();
            let by_label = matches!(s.group_by, fsops::GroupBy::Type);
            idx.sort_by(|&a, &b| {
                keys[a].0.cmp(&keys[b].0).then_with(|| if by_label { keys[a].1.to_lowercase().cmp(&keys[b].1.to_lowercase()) } else { std::cmp::Ordering::Equal })
            });
            let mut tmp: Vec<Option<Entry>> = items.into_iter().map(Some).collect();
            items = idx.iter().map(|&i| tmp[i].take().unwrap()).collect();
            let mut last: Option<&(usize, String)> = None;
            for (pos, &i) in idx.iter().enumerate() {
                if last != Some(&keys[i]) {
                    tab.groups.push((pos, keys[i].1.clone()));
                    last = Some(&keys[i]);
                }
            }
        }
        let cursor_path = tab.cursor.and_then(|c| tab.items.get(c)).map(|e| e.path.clone());
        tab.items = items;
        let present: HashSet<&PathBuf> = tab.items.iter().map(|e| &e.path).collect();
        tab.selected.retain(|p| present.contains(p));
        tab.cursor = cursor_path.and_then(|p| tab.items.iter().position(|e| e.path == p));
        if tab.anchor.is_some_and(|a| a >= tab.items.len()) {
            tab.anchor = tab.cursor;
        }
        if let Some(r) = &tab.rename {
            if !present.contains(&r.path) {
                tab.rename = None;
            }
        }
    }

    fn apply_pending(&mut self, i: usize) {
        let tab = &mut self.tabs[i];
        if !tab.pending_select.is_empty() {
            let sel = std::mem::take(&mut tab.pending_select);
            let idxs: Vec<usize> = sel.iter().filter_map(|p| tab.index_of(p)).collect();
            if !idxs.is_empty() {
                tab.selected = idxs.iter().map(|i| tab.items[*i].path.clone()).collect();
                tab.cursor = Some(idxs[0]);
                tab.anchor = Some(idxs[0]);
                tab.scroll_to_cursor = true;
            }
        }
        if let Some(p) = tab.pending_rename.take() {
            if let Some(idx) = tab.index_of(&p) {
                let path = tab.items[idx].path.clone();
                tab.select_only(idx);
                tab.scroll_to_cursor = true;
                tab.rename = Some(RenameState { text: tab.items[idx].name.clone(), path, init: true });
            }
        }
    }

    pub fn refresh_drives(&mut self, force: bool) {
        if !force && self.drives_at.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) {
            return;
        }
        self.drives_at = Some(Instant::now());
        let d = self.drives.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let v = win::drives();
            *d.lock().unwrap() = v;
            ctx.request_repaint();
        });
    }

    /// Son kullanılanları arka planda yükler. Gezgin gibi yalnızca gerçek dosya/klasörleri
    /// gösterir: hedefi çözülemeyen uygulama/protokol kısayolları (ms-photos:, ms-settings:…)
    /// ve artık var olmayan yerel dosyalar listeye alınmaz.
    pub(crate) fn load_recent(&mut self) {
        let Some(dir) = win::recent_folder() else { return };
        let targets = self.recent_targets.clone();
        let out = self.recent_pending.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            win::com_init_sta();
            let mut all: Vec<Entry> = fsops::read_dir(&dir)
                .unwrap_or_default()
                .into_iter()
                .filter(|e| !e.is_dir && e.ext == "lnk")
                .collect();
            all.sort_by(|a, b| b.modified.cmp(&a.modified));
            let mut v = Vec::new();
            for e in all.into_iter().take(400) {
                let known = targets.lock().unwrap().get(&e.path).cloned();
                let t = known.or_else(|| {
                    let t = win::resolve_shortcut(&e.path)?;
                    targets.lock().unwrap().insert(e.path.clone(), t.clone());
                    Some(t)
                });
                if t.is_some_and(|t| win::recent_target_ok(&t)) {
                    v.push(e);
                    if v.len() >= 40 {
                        break;
                    }
                }
            }
            *out.lock().unwrap() = Some(v);
            ctx.request_repaint();
        });
    }

    /// Son kullanılanlar listesinden kaldırır: yalnızca Son kullanılanlar klasöründeki
    /// .lnk kısayollarını siler; asıl dosyalar etkilenmez.
    pub fn recent_remove(&mut self, paths: &[PathBuf]) {
        let Some(dir) = win::recent_folder() else { return };
        let mut errs = Vec::new();
        for p in paths {
            let in_recent = p.parent().is_some_and(|d| fsops::same_path(d, &dir));
            let is_lnk = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
            if !(in_recent && is_lnk) {
                continue;
            }
            if let Err(e) = std::fs::remove_file(p) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    errs.push(format!("{}: {e}", p.display()));
                }
            }
            self.recent_targets.lock().unwrap().remove(p);
            self.recent.retain(|e| &e.path != p);
        }
        if !errs.is_empty() {
            self.error(format!("Listeden kaldırılamadı: {}", errs.join("; ")));
        }
        self.load_recent();
    }

    /// Tüm son kullanılanları temizler (Son kullanılanlar klasöründeki tüm .lnk dosyaları).
    pub fn recent_clear(&mut self) {
        let Some(dir) = win::recent_folder() else { return };
        let all: Vec<PathBuf> = fsops::read_dir(&dir)
            .unwrap_or_default()
            .into_iter()
            .filter(|e| !e.is_dir && e.ext == "lnk")
            .map(|e| e.path)
            .collect();
        self.recent_remove(&all);
    }

    pub fn load_bin(&mut self) {
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let r = trash::os_limited::list().map_err(|e| e.to_string()).map(|items| {
                items
                    .into_iter()
                    .map(|item| {
                        let md = trash::os_limited::metadata(&item).ok();
                        let (size, is_dir) = match md.map(|m| m.size) {
                            Some(trash::TrashItemSize::Bytes(b)) => (Some(b), false),
                            Some(trash::TrashItemSize::Entries(_)) => (None, true),
                            None => (None, false),
                        };
                        BinItem { item, size, is_dir }
                    })
                    .collect::<Vec<_>>()
            });
            let _ = tx.send(r.map(|mut v| {
                v.sort_by(|a, b| b.item.time_deleted.cmp(&a.item.time_deleted));
                v
            }));
            ctx.request_repaint();
        });
        self.bin_loading = Some(rx);
    }

    // -----------------------------------------------------------------------
    // Gezinme

    pub fn navigate(&mut self, loc: Loc) {
        let loc = match loc {
            Loc::Dir(p) => {
                let p = normalize_path(&p);
                let s = p.to_string_lossy().to_string();
                let parse = s.strip_prefix("shell:").unwrap_or(&s).to_string();
                if parse.starts_with("::") {
                    return self.navigate(Loc::Shell(parse.clone(), parse));
                }
                if let Some((server, share)) = unc_parts(&p) {
                    if share.is_empty() {
                        let title = if is_wsl_server(&server) { "Linux".to_string() } else { server.clone() };
                        let parse = if is_wsl_server(&server) { win::LINUX_PARSE.to_string() } else { format!("\\\\{server}") };
                        return self.navigate(Loc::Shell(parse, title));
                    }
                }
                if !p.is_dir() {
                    if p.is_file() {
                        if let Err(e) = win::open(&p) {
                            self.error(e);
                        }
                    } else {
                        self.error(format!("Windows '{}' konumunu bulamıyor.", p.display()));
                    }
                    return;
                }
                Loc::Dir(p)
            }
            l => l,
        };
        if let Loc::Dir(p) = &loc {
            self.note_visit(&p.clone());
        }
        let i = self.active;
        let tab = &mut self.tabs[i];
        if tab.loc == loc {
            self.load_tab(i, false);
            return;
        }
        let prev_dir = tab.loc.clone();
        let old = std::mem::replace(&mut tab.loc, loc);
        tab.back.push(old);
        tab.fwd.clear();
        self.reset_tab_view(i, Some(prev_dir));
        self.load_tab(i, false);
    }

    fn reset_tab_view(&mut self, i: usize, came_from: Option<Loc>) {
        let tab = &mut self.tabs[i];
        if let Some(h) = tab.search.take() {
            h.stop();
        }
        tab.search_text.clear();
        tab.search_due = None;
        tab.selected.clear();
        tab.cursor = None;
        tab.anchor = None;
        tab.rename = None;
        tab.address_edit = None;
        tab.error = None;
        tab.raw.clear();
        tab.items.clear();
        // Üst klasöre çıkınca geldiğimiz klasörü seç (Gezgin davranışı).
        if let (Some(Loc::Dir(prev)), Some(cur)) = (came_from, tab.loc.path()) {
            if prev.parent().is_some_and(|p| fsops::same_path(p, cur)) {
                tab.pending_select = vec![prev];
            }
        }
    }

    pub fn go_back(&mut self) {
        let i = self.active;
        let tab = &mut self.tabs[i];
        if let Some(prev) = tab.back.pop() {
            let cur = std::mem::replace(&mut tab.loc, prev);
            tab.fwd.push(cur.clone());
            self.reset_tab_view(i, Some(cur));
            self.load_tab(i, false);
        }
    }

    pub fn go_forward(&mut self) {
        let i = self.active;
        let tab = &mut self.tabs[i];
        if let Some(next) = tab.fwd.pop() {
            let cur = std::mem::replace(&mut tab.loc, next);
            tab.back.push(cur);
            self.reset_tab_view(i, None);
            self.load_tab(i, false);
        }
    }

    pub fn go_up(&mut self) {
        match self.tab().loc.clone() {
            Loc::Dir(p) => match (p.parent(), unc_parts(&p)) {
                (Some(parent), _) => self.navigate(Loc::Dir(parent.to_path_buf())),
                (None, Some((server, _))) if is_wsl_server(&server) => {
                    self.navigate(Loc::Shell(win::LINUX_PARSE.into(), "Linux".into()))
                }
                (None, Some((server, _))) => self.navigate(Loc::Shell(format!("\\\\{server}"), server)),
                (None, None) => self.navigate(Loc::ThisPc),
            },
            Loc::Shell(p, _) if p.starts_with("\\\\") => self.navigate(Loc::Shell(win::NETWORK_PARSE.into(), "Ağ".into())),
            Loc::ThisPc | Loc::Recycle | Loc::Shell(..) => self.navigate(Loc::Home),
            Loc::Home => {}
        }
    }

    pub fn new_tab(&mut self, loc: Loc) {
        let mut t = Tab::new(loc);
        if let Loc::Dir(p) = &t.loc {
            if !p.is_dir() {
                t.loc = Loc::Home;
            }
        }
        if let Loc::Dir(p) = t.loc.clone() {
            self.note_visit(&p);
        }
        if let Some(s) = &mut self.split {
            for x in s.iter_mut().filter(|x| **x > self.active) {
                *x += 1;
            }
        }
        self.tabs.insert(self.active + 1, t);
        self.active += 1;
        self.load_tab(self.active, false);
    }

    pub fn close_tab(&mut self, i: usize) {
        if self.tabs.len() == 1 {
            self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if let Some(h) = self.tabs[i].search.take() {
            h.stop();
        }
        let fx = self.settings.tab_close_fx;
        if let Some(&rect) = self.tab_rects.get(i).filter(|_| fx != crate::gui::slash::CloseFx::None && win::animations_on()) {
            let v = self.ctx.style().visuals.clone();
            self.tab_cuts.push(crate::gui::slash::TabCut {
                rect,
                title: self.tabs[i].loc.title(),
                fill: self.settings.area_fill(crate::gui::colors::Area::Toolbar, self.theme_dark()).to_opaque(),
                text: v.text_color(),
                blade: v.selection.stroke.color,
                start: std::time::Instant::now(),
                fx,
            });
            self.ctx.request_repaint();
        }
        self.tabs.remove(i);
        if let Some(s) = &mut self.split {
            if s.contains(&i) {
                self.split = None;
            } else {
                for x in s.iter_mut().filter(|x| **x > i) {
                    *x -= 1;
                }
            }
        }
        if self.active >= self.tabs.len() || self.active > i {
            self.active = self.active.saturating_sub(1).min(self.tabs.len() - 1);
        }
    }

    // -----------------------------------------------------------------------
    // Arama

    pub fn start_search(&mut self, i: usize) {
        let tab = &mut self.tabs[i];
        if let Some(h) = tab.search.take() {
            h.stop();
        }
        tab.search_due = None;
        let q = tab.search_text.trim().to_string();
        if q.is_empty() {
            self.rebuild_items(i);
            return;
        }
        let ctx = self.ctx.clone();
        if self.settings.search_global || self.tabs[i].dir().is_none() {
            if !crate::engine::index::enabled() {
                self.error("Tüm bilgisayarda arama kapalı. Ayarlar > Arama bölümünden açabilirsiniz.");
                return;
            }
            let tab = &mut self.tabs[i];
            tab.search_gen = crate::engine::index::generation();
            tab.search_at = Instant::now();
            tab.search = Some(crate::engine::index::spawn_query(q, move || ctx.request_repaint()));
        } else {
            let tab = &mut self.tabs[i];
            let root = tab.dir().map(|p| p.to_path_buf()).unwrap();
            tab.search = Some(fsops::spawn_search(root, q, move || ctx.request_repaint()));
        }
        let tab = &mut self.tabs[i];
        tab.search_seen = usize::MAX;
        tab.selected.clear();
        tab.cursor = None;
        tab.anchor = None;
        self.rebuild_items(i);
    }

    /// Arama kapsamını değiştirir; kutuda metin varsa arama yeni kapsamda hemen yinelenir.
    pub fn set_search_scope(&mut self, global: bool) {
        if self.settings.search_global == global {
            return;
        }
        self.settings.search_global = global;
        let i = self.active;
        // Klasör olmayan konumlarda kapsam zaten "tüm bilgisayar"; yeniden aramaya gerek yok.
        if self.tabs[i].dir().is_some() && !self.tabs[i].search_text.trim().is_empty() {
            self.start_search(i);
        }
    }

    /// Dizin değiştiyse (tarama ilerledi, dosya eklendi/silindi) açık genel aramayı
    /// seçimi bozmadan sessizce yeniler.
    fn refresh_global_search(&mut self, i: usize) {
        let tab = &self.tabs[i];
        let Some(h) = &tab.search else { return };
        if !h.global || !h.done.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let g = crate::engine::index::generation();
        if g == tab.search_gen {
            return;
        }
        if tab.search_at.elapsed() < Duration::from_millis(900) {
            self.ctx.request_repaint_after(Duration::from_millis(300));
            return;
        }
        let q = tab.search_text.trim().to_string();
        let ctx = self.ctx.clone();
        let tab = &mut self.tabs[i];
        tab.search_gen = g;
        tab.search_at = Instant::now();
        let old = tab.search.replace(crate::engine::index::spawn_query(q, move || ctx.request_repaint()));
        // Eski sonuçlar yenisi gelene kadar görünür kalsın.
        if let (Some(old), Some(new)) = (old, &tab.search) {
            *new.results.lock().unwrap() = std::mem::take(&mut *old.results.lock().unwrap());
            new.total.store(old.total.load(std::sync::atomic::Ordering::Relaxed), std::sync::atomic::Ordering::Relaxed);
            tab.search_seen = usize::MAX;
        }
    }

    /// Ayarlara göre tüm bilgisayar dizinini başlatır, yeniden yapılandırır veya kapatır.
    pub fn sync_index(&mut self) {
        if !self.settings.index_enabled {
            if crate::engine::index::enabled() {
                crate::engine::index::disable();
            }
            return;
        }
        let cfg = crate::engine::index::Config {
            roots: crate::engine::index::default_roots(&self.settings.index_skip_drives),
            excludes: self.settings.index_excludes.clone(),
            cache: crate::engine::index::default_cache_path(),
        };
        // Ek pencereler ve ölçüm kipi yalnızca önbelleği yükler; tazelemeyi ana örnek yapar.
        let rescan = !std::env::args().any(|a| a == "--new-window") && std::env::var("RUSTFARE_BENCH_LOG").is_err();
        let ctx = self.ctx.clone();
        crate::engine::index::configure(cfg, Arc::new(move || ctx.request_repaint_after(Duration::from_millis(200))), rescan);
    }

    pub fn clear_search(&mut self, i: usize) {
        let tab = &mut self.tabs[i];
        if let Some(h) = tab.search.take() {
            h.stop();
        }
        tab.search_text.clear();
        tab.search_due = None;
        self.rebuild_items(i);
    }

    // -----------------------------------------------------------------------
    // Dosya işlemleri

    fn current_dir(&self) -> Option<PathBuf> {
        self.tab().dir().map(|p| p.to_path_buf())
    }

    fn push_undo(&mut self, u: UndoAction) {
        self.undo.push(u);
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Ayar açıksa arşivi Windows'un kabuğuyla klasör gibi açan konum (7z/RAR/tar Windows 11'de; ZIP her sürümde).
    fn archive_loc(&self, path: &Path) -> Option<Loc> {
        let name = path.file_name()?.to_string_lossy().to_string();
        (self.settings.archives_as_folders && fsops::is_archive(&name.to_lowercase()) && path.is_file())
            .then(|| Loc::Shell(path.to_string_lossy().to_string(), name))
    }

    pub fn open_entry(&mut self, path: &Path, new_tab: bool) {
        // Sanal kabuk öğesi mi?
        let virt = self.tab().items.iter().find(|e| e.virt && e.path == path).cloned();
        if let Some(e) = virt {
            if e.is_dir {
                let loc = loc_for(&e);
                if new_tab {
                    self.new_tab(loc);
                } else {
                    self.navigate(loc);
                }
            } else if let Err(err) = win::open(path) {
                self.error(format!("Açılamadı: {err}"));
            }
            return;
        }
        if path.is_dir() {
            if new_tab {
                self.new_tab(Loc::Dir(path.to_path_buf()));
            } else {
                self.navigate(Loc::Dir(path.to_path_buf()));
            }
        } else if let Some(loc) = self.archive_loc(path) {
            if new_tab {
                self.new_tab(loc);
            } else {
                self.navigate(loc);
            }
        } else {
            crate::platform::launch::open_files(vec![path.to_path_buf()], self.settings.sort_key, self.settings.sort_asc);
        }
    }

    pub fn start_transfer(&mut self, sources: Vec<PathBuf>, dest: PathBuf, mode: TransferMode, from_cut: bool) {
        if sources.is_empty() {
            return;
        }
        if !dest.is_dir() {
            self.error("Hedef klasör bulunamadı.");
            return;
        }
        let names: Vec<String> = sources
            .iter()
            .filter(|s| !s.parent().is_some_and(|p| fsops::same_path(p, &dest)))
            .filter_map(|s| s.file_name().map(|n| n.to_string_lossy().to_string()))
            .filter(|n| dest.join(n).exists())
            .collect();
        if !names.is_empty() {
            self.dialog = Some(Dialog::Conflict { sources, dest, mode, from_cut, names });
            return;
        }
        self.run_transfer(sources, dest, mode, Conflict::KeepBoth, from_cut);
    }

    pub fn run_transfer(&mut self, sources: Vec<PathBuf>, dest: PathBuf, mode: TransferMode, policy: Conflict, from_cut: bool) {
        let verb = if mode == TransferMode::Copy { "Kopyalanıyor" } else { "Taşınıyor" };
        let title = format!(
            "{verb}: {} öğe → {}",
            sources.len(),
            dest.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| dest.display().to_string())
        );
        // Hedef sekmede seçilecek öğeler iş bitince belirlenir.
        self.jobs.spawn(title, jobs::do_transfer(sources, dest, mode, policy, from_cut));
    }

    pub fn delete_selected(&mut self, permanent: bool) {
        if self.tab().loc == Loc::Recycle {
            if !self.bin_selected.is_empty() {
                self.dialog = Some(Dialog::ConfirmPurge { ids: self.bin_selected.iter().copied().collect() });
            }
            return;
        }
        let paths = self.tab().selected_paths();
        if paths.is_empty() {
            return;
        }
        if permanent || self.settings.confirm_trash {
            self.dialog = Some(Dialog::ConfirmDelete { paths, permanent });
        } else {
            self.run_delete(paths, false);
        }
    }

    pub fn run_delete(&mut self, paths: Vec<PathBuf>, permanent: bool) {
        let n = paths.len();
        if permanent {
            self.jobs.spawn(format!("Kalıcı olarak siliniyor: {n} öğe"), jobs::do_delete_permanently(paths));
        } else {
            self.jobs.spawn(format!("Geri Dönüşüm Kutusu'na taşınıyor: {n} öğe"), jobs::do_trash(paths));
        }
    }

    pub fn new_item(&mut self, base: &str, is_dir: bool) {
        let Some(dir) = self.current_dir() else { return };
        if self.tab().searching() {
            self.clear_search(self.active);
        }
        match fsops::create_new(&dir, base, is_dir) {
            Ok(p) => {
                self.push_undo(UndoAction::Retrash(vec![p.clone()]));
                let i = self.active;
                self.tabs[i].pending_rename = Some(p);
                self.load_tab(i, true);
            }
            Err(e) => self.error(format!("Oluşturulamadı: {e}")),
        }
    }

    pub fn new_zip(&mut self) {
        let Some(dir) = self.current_dir() else { return };
        let p = fsops::unique_path(&dir, "Yeni Sıkıştırılmış (zip) Klasör.zip", false);
        // Boş ZIP: yalnızca merkezi dizin sonu kaydı.
        let mut eocd = vec![0x50, 0x4B, 0x05, 0x06];
        eocd.extend([0u8; 18]);
        match std::fs::write(&p, eocd) {
            Ok(()) => {
                self.push_undo(UndoAction::Retrash(vec![p.clone()]));
                let i = self.active;
                self.tabs[i].pending_rename = Some(p);
                self.load_tab(i, true);
            }
            Err(e) => self.error(format!("Oluşturulamadı: {e}")),
        }
    }

    pub fn commit_rename(&mut self) {
        let i = self.active;
        let Some(r) = self.tabs[i].rename.take() else { return };
        let old_name = r.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let mut new_name = r.text.trim().to_string();
        if new_name.is_empty() || new_name == old_name {
            return;
        }
        // Uzantılar gizliyse eski uzantıyı koru.
        if !self.settings.show_ext && !r.path.is_dir() {
            if let Some(ext) = r.path.extension() {
                new_name = format!("{new_name}.{}", ext.to_string_lossy());
            }
        }
        if !self.settings.show_ext && new_name == old_name {
            return;
        }
        match fsops::rename(&r.path, &new_name) {
            Ok(to) => {
                self.push_undo(UndoAction::Rename(vec![(r.path.clone(), to.clone())]));
                self.icons.invalidate(&r.path);
                self.tabs[i].pending_select = vec![to];
                self.load_tab(i, true);
            }
            Err(e) => {
                self.error(format!("Yeniden adlandırılamadı: {e}"));
            }
        }
    }

    pub fn start_rename(&mut self) {
        let tab = self.tab_mut();
        let sel = tab.selected_paths();
        if sel.is_empty() {
            return;
        }
        if sel.len() > 1 {
            let first = sel[0].file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let stem = if sel[0].is_dir() { first.clone() } else { fsops::ext_of(&first); first.rsplit_once('.').map(|(a, _)| a.to_string()).unwrap_or(first.clone()) };
            self.dialog = Some(Dialog::BatchRename { paths: sel, text: stem });
            return;
        }
        let p = sel[0].clone();
        if let Some(idx) = tab.index_of(&p) {
            tab.cursor = Some(idx);
            tab.scroll_to_cursor = true;
        }
        let show_ext = self.settings.show_ext;
        let tab = self.tab_mut();
        let e = tab.items.iter().find(|e| e.path == p);
        let text = e.map(|e| e.display_name(show_ext)).unwrap_or_default();
        tab.rename = Some(RenameState { path: p, text, init: true });
    }

    pub fn copy_selection(&mut self, cut: bool) {
        let paths = self.tab().selected_paths();
        if paths.is_empty() {
            return;
        }
        match win::clipboard_set_files(&paths, cut) {
            Ok(()) => {
                self.cut_paths = if cut { paths.iter().cloned().collect() } else { HashSet::new() };
                let n = paths.len();
                self.toast(if cut { format!("{n} öğe kesildi") } else { format!("{n} öğe kopyalandı") });
            }
            Err(e) => self.error(format!("Pano hatası: {e}")),
        }
    }

    pub fn paste_into(&mut self, dest: PathBuf) {
        match win::clipboard_get_files() {
            Some((files, cut)) if !files.is_empty() => {
                let mode = if cut { TransferMode::Move } else { TransferMode::Copy };
                self.start_transfer(files, dest, mode, cut);
            }
            // Dosya yoksa: panodaki görüntü PNG, metin TXT olarak bu klasöre (rustyfiles'taki gibi).
            _ => {
                use crate::platform::imaging;
                let made = if imaging::clipboard_has_image() {
                    let dst = fsops::unique_path(&dest, "Yapıştırılan görüntü.png", false);
                    imaging::clipboard_image_to_png(&dst).map(|()| dst)
                } else if let Some(text) = imaging::clipboard_text() {
                    let dst = fsops::unique_path(&dest, "Yapıştırılan metin.txt", false);
                    std::fs::write(&dst, text).map(|()| dst).map_err(|e| e.to_string())
                } else {
                    self.toast("Panoda yapıştırılacak bir şey yok.");
                    return;
                };
                match made {
                    Ok(p) => {
                        self.push_undo(UndoAction::Retrash(vec![p.clone()]));
                        let i = self.active;
                        self.tabs[i].pending_rename = Some(p);
                        self.load_tab(i, true);
                    }
                    Err(e) => self.error(format!("Yapıştırılamadı: {e}")),
                }
            }
        }
    }

    pub fn paste_shortcut(&mut self) {
        let Some(dir) = self.current_dir() else { return };
        let Some((files, _)) = win::clipboard_get_files() else { return };
        let mut made = Vec::new();
        for f in files {
            let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let lnk = fsops::unique_path(&dir, &format!("{name} - Kısayol.lnk"), false);
            match win::create_shortcut(&f, &lnk) {
                Ok(()) => made.push(lnk),
                Err(e) => self.error(format!("Kısayol oluşturulamadı: {e}")),
            }
        }
        if !made.is_empty() {
            self.push_undo(UndoAction::Retrash(made.clone()));
            let i = self.active;
            self.tabs[i].pending_select = made;
            self.load_tab(i, true);
        }
    }

    pub fn create_shortcuts(&mut self) {
        let paths = self.tab().selected_paths();
        let mut made = Vec::new();
        for p in paths {
            let Some(dir) = p.parent() else { continue };
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let stem = if p.is_dir() { name.clone() } else { name.rsplit_once('.').map(|(a, _)| a.to_string()).unwrap_or(name.clone()) };
            let lnk = fsops::unique_path(dir, &format!("{stem} - Kısayol.lnk"), false);
            match win::create_shortcut(&p, &lnk) {
                Ok(()) => made.push(lnk),
                Err(e) => self.error(format!("Kısayol oluşturulamadı: {e}")),
            }
        }
        if !made.is_empty() {
            self.push_undo(UndoAction::Retrash(made.clone()));
            let i = self.active;
            self.tabs[i].pending_select = made;
            self.load_tab(i, true);
        }
    }

    pub fn do_undo(&mut self) {
        if let Some(a) = self.undo.pop() {
            let d = a.describe();
            self.jobs.spawn(format!("Geri alınıyor: {d}"), jobs::do_undo(a, RedoKind::FromUndo));
        } else {
            self.toast("Geri alınacak işlem yok.");
        }
    }

    pub fn do_redo(&mut self) {
        if let Some(a) = self.redo.pop() {
            let d = a.describe();
            self.jobs.spawn(format!("Yineleniyor: {d}"), jobs::do_undo(a, RedoKind::FromRedo));
        } else {
            self.toast("Yinelenecek işlem yok.");
        }
    }

    fn handle_job_results(&mut self) {
        let results = self.jobs.poll();
        if results.is_empty() {
            return;
        }
        for r in results {
            if let Some(u) = r.undo {
                match r.redo_kind {
                    RedoKind::Normal => self.push_undo(u),
                    RedoKind::FromUndo => self.redo.push(u),
                    RedoKind::FromRedo => self.undo.push(u),
                }
            }
            if r.clear_clipboard {
                win::clipboard_clear();
                self.cut_paths.clear();
            }
            if r.bin_changed {
                self.bin_loaded = false;
                if self.tabs.iter().any(|t| t.loc == Loc::Recycle) {
                    self.load_bin();
                }
            }
            if !r.select.is_empty() {
                let i = self.active;
                let dir = self.tabs[i].dir().map(|p| p.to_path_buf());
                if let Some(dir) = dir {
                    let sel: Vec<PathBuf> =
                        r.select.iter().filter(|p| p.parent().is_some_and(|pp| fsops::same_path(pp, &dir))).cloned().collect();
                    if !sel.is_empty() {
                        self.tabs[i].pending_select = sel;
                    }
                }
            }
            if let Some(t) = self.pick.as_mut().map(|p| p.tab_mut()) {
                let sel: Vec<PathBuf> = r.select.iter().filter(|p| p.parent().zip(t.dir()).is_some_and(|(a, b)| fsops::same_path(a, b))).cloned().collect();
                if !sel.is_empty() {
                    t.pending_select = sel;
                }
                t.reload_due = Some(Instant::now());
            }
            self.errors(r.errors);
        }
        // Tüm sekmeleri yenile.
        for i in 0..self.tabs.len() {
            if matches!(self.tabs[i].loc, Loc::Dir(_)) {
                if self.tabs[i].searching() {
                    continue;
                }
                self.load_tab(i, i == self.active);
            }
        }
        self.tree_children.clear();
    }

    pub fn toggle_pin(&mut self, p: &Path, pin: bool) {
        if pin {
            if !self.settings.pinned.iter().any(|x| fsops::same_path(x, p)) {
                self.settings.pinned.push(p.to_path_buf());
            }
        } else {
            self.settings.pinned.retain(|x| !fsops::same_path(x, p));
        }
        for i in 0..self.tabs.len() {
            if self.tabs[i].loc == Loc::Home {
                self.load_tab(i, true);
            }
        }
    }

    pub fn is_pinned(&self, p: &Path) -> bool {
        self.settings.pinned.iter().any(|x| fsops::same_path(x, p))
    }

    // -----------------------------------------------------------------------
    // Eylemleri uygula

    pub fn apply_actions(&mut self) {
        let actions = std::mem::take(&mut self.actions);
        for a in actions {
            self.apply(a);
        }
    }

    pub fn apply(&mut self, a: Action) {
        let i = self.active;
        match a {
            Action::Navigate(l) => self.navigate(l),
            Action::NewTab(l) => self.new_tab(l),
            Action::NewWindow(p) => {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).arg("--new-window").arg(p).spawn();
                }
            }
            Action::CloseTab(t) => self.close_tab(t),
            Action::SelectTab(t) => {
                if t < self.tabs.len() {
                    self.active = t;
                }
            }
            Action::Back => self.go_back(),
            Action::Forward => self.go_forward(),
            Action::Up => self.go_up(),
            Action::Refresh => {
                if crate::gui::gallery::is_gallery(&self.tabs[i].loc) {
                    self.ensure_gallery(true);
                    return;
                }
                self.icons_refresh();
                if self.tabs[i].searching() {
                    self.start_search(i);
                } else {
                    self.load_tab(i, false);
                }
            }
            Action::Open(p) => self.open_entry(&p, false),
            Action::OpenSelected => {
                let sel: Vec<Entry> = self.tab().selected_entries().into_iter().cloned().collect();
                let archives: Vec<Loc> = sel.iter().filter(|e| !e.is_dir && !e.virt).filter_map(|e| self.archive_loc(&e.path)).collect();
                let dirs: Vec<Loc> = sel.iter().filter(|e| e.is_dir).map(loc_for).chain(archives.iter().cloned()).collect();
                // Gezgin gibi: tek medya dosyası klasördeki komşularıyla, birden çok dosya
                // tek "Aç" çağrısıyla (ör. Fotoğraflar'da tek pencere, ok tuşlarıyla geçiş).
                let mut files: Vec<PathBuf> =
                    sel.iter().filter(|e| !e.is_dir && !e.virt && !archives.iter().any(|a| matches!(a, Loc::Shell(p, _) if Path::new(p) == e.path))).map(|e| e.path.clone()).collect();
                // Gezgin gibi: odaktaki (en son tıklanan) öğe ilk gösterilir.
                let focused = self.tab().cursor.and_then(|c| self.tab().items.get(c)).map(|e| e.path.clone());
                if let Some(pos) = focused.and_then(|f| files.iter().position(|p| *p == f)) {
                    let f = files.remove(pos);
                    files.insert(0, f);
                }
                crate::platform::launch::open_files(files, self.settings.sort_key, self.settings.sort_asc);
                for f in sel.iter().filter(|e| !e.is_dir && e.virt) {
                    if let Err(e) = win::open(&f.path) {
                        self.error(format!("Açılamadı: {e}"));
                    }
                }
                if let Some(first) = dirs.first() {
                    self.navigate(first.clone());
                    for d in dirs.iter().skip(1) {
                        self.new_tab(d.clone());
                    }
                }
            }
            Action::OpenWith(p) => {
                if let Err(e) = win::open_with(&p) {
                    self.error(e);
                }
            }
            Action::RunAsAdmin(p) => {
                if let Err(e) = win::run_as_admin(&p) {
                    self.error(e);
                }
            }
            Action::OpenLocation(p) => {
                if let Some(parent) = p.parent() {
                    let parent = parent.to_path_buf();
                    self.navigate(Loc::Dir(parent));
                    let i = self.active;
                    self.tabs[i].pending_select = vec![p];
                }
            }
            Action::Cut => self.copy_selection(true),
            Action::Copy => self.copy_selection(false),
            Action::Paste => {
                if let Some(d) = self.current_dir() {
                    self.paste_into(d);
                }
            }
            Action::PasteInto(d) => self.paste_into(d),
            Action::PasteShortcut => self.paste_shortcut(),
            Action::CopyPath => {
                let paths = self.tab().selected_paths();
                let text = if paths.is_empty() {
                    self.current_dir().map(|d| format!("\"{}\"", d.display())).unwrap_or_default()
                } else {
                    paths.iter().map(|p| format!("\"{}\"", p.display())).collect::<Vec<_>>().join("\r\n")
                };
                if !text.is_empty() {
                    let _ = win::clipboard_set_text(&text);
                    self.toast("Yol panoya kopyalandı");
                }
            }
            Action::StartRename => self.start_rename(),
            Action::CommitRename => self.commit_rename(),
            Action::CancelRename => self.tabs[i].rename = None,
            Action::Delete { permanent } => self.delete_selected(permanent),
            Action::NewFolder => self.new_item("Yeni klasör", true),
            Action::NewTextFile => self.new_item("Yeni Metin Belgesi.txt", false),
            Action::NewEmptyFile => {
                if let Some(dir) = self.current_dir() {
                    self.dialog = Some(Dialog::NewFile { dir, text: "Yeni dosya.txt".into() });
                }
            }
            Action::NewZip => self.new_zip(),
            Action::Properties => {
                let sel = self.tab().selected_paths();
                let target = if sel.is_empty() { self.current_dir().into_iter().collect() } else { sel };
                if let Err(e) = win::show_properties(&target) {
                    self.error(e);
                }
            }
            Action::PropertiesOf(v) => {
                if let Err(e) = win::show_properties(&v) {
                    self.error(e);
                }
            }
            Action::NativeMenu { background } => {
                let extended = win::key_down(win::VK_SHIFT);
                let folder = self.current_dir();
                let sel = self.tab().selected_paths();
                if background || sel.is_empty() {
                    if let Some(f) = folder {
                        win::show_native_menu(Vec::new(), f, extended);
                    }
                } else {
                    let f = sel[0].parent().map(|p| p.to_path_buf()).unwrap_or_default();
                    win::show_native_menu(sel, f, extended);
                }
            }
            Action::NativeMenuFor(v) => {
                if let Some(f) = v.first().and_then(|p| p.parent()).map(|p| p.to_path_buf()) {
                    win::show_native_menu(v, f, false);
                } else if let Some(f) = v.first() {
                    // Sürücü kökü: kendi kendisinin klasörü
                    win::show_native_menu(v.clone(), f.clone(), false);
                }
            }
            Action::Compress => {
                let sel = self.tab().selected_paths();
                if let Some(zip) = jobs::zip_name_for(&sel) {
                    self.jobs.spawn(format!("Sıkıştırılıyor: {}", zip.display()), jobs::do_compress(sel, zip));
                }
            }
            Action::Convert(i) => {
                let sel = self.tab().selected_paths();
                let (name, ..) = crate::platform::imaging::TARGETS[i];
                self.jobs.spawn(format!("{name} biçimine dönüştürülüyor: {} öğe", sel.len()), jobs::do_convert(sel, i));
            }
            Action::Extract(p) => {
                if let Some(dest) = jobs::extract_dest_for(&p) {
                    self.jobs.spawn(format!("Ayıklanıyor: {}", p.display()), jobs::do_extract(p, dest));
                }
            }
            Action::CreateShortcut => self.create_shortcuts(),
            Action::Pin(p) => self.toggle_pin(&p, true),
            Action::Unpin(p) => self.toggle_pin(&p, false),
            Action::Terminal(p) => {
                if let Err(e) = win::open_terminal(&p) {
                    self.error(e);
                }
            }
            Action::PowerShell(p) => {
                if let Err(e) = win::open_powershell(&p) {
                    self.error(e);
                }
            }
            Action::Undo => self.do_undo(),
            Action::Redo => self.do_redo(),
            Action::SelectAll => {
                if self.tabs[i].loc == Loc::Recycle {
                    self.bin_selected = (0..self.bin.len()).collect();
                } else {
                    let t = &mut self.tabs[i];
                    t.selected = t.items.iter().map(|e| e.path.clone()).collect();
                }
            }
            Action::SelectNone => {
                self.tabs[i].selected.clear();
                self.bin_selected.clear();
            }
            Action::InvertSelection => {
                if self.tabs[i].loc == Loc::Recycle {
                    self.bin_selected = (0..self.bin.len()).filter(|x| !self.bin_selected.contains(x)).collect();
                } else {
                    let t = &mut self.tabs[i];
                    t.selected = t.items.iter().filter(|e| !t.selected.contains(&e.path)).map(|e| e.path.clone()).collect();
                }
            }
            Action::SetView(v) => {
                self.settings.view = v;
                self.tabs[i].scroll_to_cursor = true;
            }
            Action::SortBy(k) => {
                if self.settings.sort_key == k {
                    self.settings.sort_asc = !self.settings.sort_asc;
                } else {
                    self.settings.sort_key = k;
                    self.settings.sort_asc = !matches!(k, SortKey::Modified | SortKey::Created | SortKey::Size);
                }
                for t in 0..self.tabs.len() {
                    self.rebuild_items(t);
                }
            }
            Action::GroupBy(g) => {
                self.settings.group_by = g;
                for t in 0..self.tabs.len() {
                    self.rebuild_items(t);
                }
            }
            Action::SortAsc(a) => {
                self.settings.sort_asc = a;
                for t in 0..self.tabs.len() {
                    self.rebuild_items(t);
                }
            }
            Action::Drop { paths, dest, mode } => {
                let paths: Vec<PathBuf> =
                    paths.into_iter().filter(|p| !fsops::same_path(p, &dest)).collect();
                if !paths.is_empty() {
                    self.start_transfer(paths, dest, mode, false);
                }
            }
            Action::BinRestore => {
                let items: Vec<trash::TrashItem> =
                    self.bin_selected.iter().filter_map(|x| self.bin.get(*x)).map(|b| b.item.clone()).collect();
                if items.is_empty() {
                    return;
                }
                let n = items.len();
                self.jobs.spawn(format!("Geri yükleniyor: {n} öğe"), move |_p| {
                    let mut out = jobs::JobOutput::new();
                    let paths: Vec<PathBuf> = items.iter().map(|it| it.original_path()).collect();
                    match trash::os_limited::restore_all(items) {
                        Ok(()) => out.undo = Some(UndoAction::Retrash(paths)),
                        Err(e) => out.errors.push(format!("Geri yüklenemedi: {e}")),
                    }
                    out.bin_changed = true;
                    out
                });
                self.bin_selected.clear();
            }
            Action::BinPurge => {
                if !self.bin_selected.is_empty() {
                    self.dialog = Some(Dialog::ConfirmPurge { ids: self.bin_selected.iter().copied().collect() });
                }
            }
            Action::BinEmpty => self.dialog = Some(Dialog::ConfirmEmptyBin),
            Action::BinRefresh => self.load_bin(),
            Action::SetAttr { path, attr, on } => {
                if let Ok(e) = fsops::entry_from_path(&path) {
                    let mut a = e.attrs & 0x27; // R,H,S,A
                    if on {
                        a |= attr;
                    } else {
                        a &= !attr;
                    }
                    if let Err(err) = win::set_attributes(&path, a) {
                        self.error(err);
                    }
                    self.load_tab(i, true);
                }
            }
            Action::ShowDialog(k) => {
                self.dialog = Some(match k {
                    DialogKind::Options => {
                        self.settings_open = true;
                        return;
                    }
                    DialogKind::Shortcuts => Dialog::Shortcuts,
                    DialogKind::BatchRename => {
                        let paths = self.tab().selected_paths();
                        Dialog::BatchRename { paths, text: String::new() }
                    }
                    DialogKind::NewFile => match self.current_dir() {
                        Some(dir) => Dialog::NewFile { dir, text: "Yeni dosya.txt".into() },
                        None => return,
                    },
                })
            }
            Action::MapDrive => {
                win::map_network_drive();
                self.refresh_drives(true);
            }
            Action::DisconnectDrive => {
                win::disconnect_network_drive();
                self.refresh_drives(true);
            }
            Action::ToggleHidden => {
                self.settings.show_hidden = !self.settings.show_hidden;
                for t in 0..self.tabs.len() {
                    self.rebuild_items(t);
                }
                self.tree_children.clear();
            }
            Action::ToggleExt => self.settings.show_ext = !self.settings.show_ext,
            Action::TogglePreview => self.settings.show_preview = !self.settings.show_preview,
            Action::ToggleSplit => {
                if self.split.take().is_none() {
                    let left = self.active;
                    self.new_tab(self.tabs[left].loc.clone());
                    self.split = Some([left, self.active]);
                    self.split_side = 1;
                }
            }
            Action::CompareSplit => {
                if let Some([l, r]) = self.split {
                    let (dl, dr) = fsops::compare_lists(&self.tabs[l].items, &self.tabs[r].items);
                    self.toast(format!("Farklı: solda {} öğe, sağda {} öğe (seçildi).", dl.len(), dr.len()));
                    self.tabs[l].selected = dl.into_iter().collect();
                    self.tabs[r].selected = dr.into_iter().collect();
                }
            }
            Action::ToggleNav => self.settings.show_nav = !self.settings.show_nav,
            Action::FocusAddress => {
                let t = &mut self.tabs[i];
                let text = match &t.loc {
                    Loc::Dir(p) => p.display().to_string(),
                    l => l.title(),
                };
                t.address_edit = Some(text);
                t.address_focus = true;
            }
            Action::FocusSearch => {
                self.ctx.memory_mut(|m| m.request_focus(egui::Id::new(("search", i))));
            }
            Action::GlobalSearch => {
                if !self.settings.index_enabled {
                    self.error("Tüm bilgisayarda arama kapalı. Ayarlar > Arama bölümünden açabilirsiniz.");
                } else {
                    if !matches!(self.tabs[i].loc, Loc::Dir(_) | Loc::Home | Loc::ThisPc) {
                        self.navigate(Loc::ThisPc);
                    }
                    self.set_search_scope(true);
                    let i = self.active;
                    self.ctx.memory_mut(|m| m.request_focus(egui::Id::new(("search", i))));
                }
            }
            Action::SetSearchScope(global) => {
                if global && !self.settings.index_enabled {
                    self.toast("Tüm bilgisayarda arama kapalı — Ayarlar > Arama'dan açın");
                    self.settings_open = true;
                    self.settings_tab = 4;
                } else if global && !matches!(self.tabs[i].loc, Loc::Dir(_) | Loc::Home | Loc::ThisPc) {
                    self.actions.push(Action::GlobalSearch);
                } else {
                    self.set_search_scope(global);
                    let i = self.active;
                    self.ctx.memory_mut(|m| m.request_focus(egui::Id::new(("search", i))));
                }
            }
            Action::RecentRemove(paths) => self.recent_remove(&paths),
            Action::RecentClear => {
                self.dialog = Some(Dialog::ConfirmClearRecent);
            }
            Action::RecentOpenLocation(lnk) => {
                let t = self.recent_targets.lock().unwrap().get(&lnk).cloned().or_else(|| win::resolve_shortcut(&lnk));
                match t {
                    Some(t) if t.exists() => self.actions.push(Action::OpenLocation(t)),
                    Some(t) => self.error(format!("Öğe artık yok: {}", t.display())),
                    None => self.error("Kısayolun hedefi bulunamadı."),
                }
            }
            Action::CloudPin(pin) => {
                let paths = self.tab().selected_paths();
                let mut errs = Vec::new();
                for p in &paths {
                    if let Err(e) = win::set_cloud_pin(p, pin) {
                        errs.push(format!("{}: {e}", p.display()));
                    }
                    self.cloud.invalidate(p);
                }
                if errs.is_empty() && !paths.is_empty() {
                    self.toast(if pin { "Dosyalar bu cihaza indiriliyor…" } else { "Alan boşaltılıyor…" });
                }
                self.errors(errs);
                self.tabs[i].reload_due = Some(Instant::now() + Duration::from_millis(500));
            }
            Action::ResetFolderPrefs => {
                if let Some(p) = self.tabs[i].dir() {
                    let k = folder_key(p);
                    self.settings.folder_prefs.remove(&k);
                }
                self.pref_key = None; // varsayılan yeniden uygulanır
            }
            Action::CalcSize(paths) => {
                for p in paths {
                    if self.size_calc.contains_key(&p) {
                        continue;
                    }
                    let slot = Arc::new(Mutex::new(None));
                    self.size_calc.insert(p.clone(), slot.clone());
                    let cancel = self.calc_cancel.clone();
                    let ctx = self.ctx.clone();
                    std::thread::spawn(move || {
                        let r = fsops::tree_stats(&p, Some(&cancel));
                        *slot.lock().unwrap() = Some(r);
                        ctx.request_repaint();
                    });
                }
            }
        }
    }

    fn icons_refresh(&mut self) {
        let paths: Vec<PathBuf> = self.tab().items.iter().map(|e| e.path.clone()).collect();
        for p in paths {
            self.icons.invalidate(&p);
        }
    }

    // -----------------------------------------------------------------------
    // Klavye

    fn handle_keys(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers};
        let i = self.active;

        // Pano olayları (egui Ctrl+C / Ctrl+X'i olay olarak iletir).
        // Fare yan düğmeleri: 4 = geri, 5 = ileri (Gezgin'deki gibi).
        if self.dialog.is_none() {
            let (back, fwd) = ctx.input(|inp| (inp.pointer.button_pressed(egui::PointerButton::Extra1), inp.pointer.button_pressed(egui::PointerButton::Extra2)));
            if back {
                self.actions.push(Action::Back);
            }
            if fwd {
                self.actions.push(Action::Forward);
            }
        }
        let events = ctx.input(|inp| inp.events.clone());
        let text_focus = self.text_focus;
        if !text_focus && self.dialog.is_none() {
            for ev in &events {
                match ev {
                    egui::Event::Copy => self.actions.push(Action::Copy),
                    egui::Event::Cut => self.actions.push(Action::Cut),
                    _ => {}
                }
            }
        }
        // Ctrl+V: panoda yalnızca dosya varsa egui olay üretmez; pencere alt sınıfı yakalar.
        let req = win::take_paste_request();
        if req != 0 && !text_focus && self.dialog.is_none() {
            if req == 2 {
                self.actions.push(Action::PasteShortcut);
            } else if self.tabs[i].loc != Loc::Recycle {
                self.actions.push(Action::Paste);
            }
        }

        if self.dialog.is_some() {
            return;
        }

        let mut push = |a: Action| self.actions.push(a);
        // Değiştiriciler birebir eşleşmeli (ör. Ctrl+Shift+N, Ctrl+N olarak algılanmamalı).
        let ck = |m: Modifiers, k: Key| {
            ctx.input_mut(|inp| {
                // Olayın kendi değiştiricilerine bakılır (tuşlar aynı karede bırakılmış olabilir).
                let exact = inp.events.iter().any(|e| {
                    matches!(e, egui::Event::Key { key, pressed: true, modifiers, .. }
                        if *key == k && modifiers.ctrl == m.ctrl && modifiers.shift == m.shift && modifiers.alt == m.alt)
                });
                exact && inp.consume_key(m, k)
            })
        };
        let ctrl = Modifiers::CTRL;
        let cs = Modifiers::CTRL | Modifiers::SHIFT;
        let alt = Modifiers::ALT;

        // Her zaman geçerli kısayollar
        if ck(ctrl, Key::T) {
            let loc = self.tabs[i].loc.clone();
            push(Action::NewTab(loc));
        }
        if ck(ctrl, Key::W) {
            push(Action::CloseTab(i));
        }
        if ck(ctrl, Key::N) {
            let p = self.tabs[i].dir().map(|p| p.to_path_buf()).unwrap_or_default();
            push(Action::NewWindow(p));
        }
        if ck(cs, Key::Tab) {
            let n = self.tabs.len();
            push(Action::SelectTab((i + n - 1) % n));
        } else if ck(ctrl, Key::Tab) {
            push(Action::SelectTab((i + 1) % self.tabs.len()));
        }
        if ck(alt, Key::ArrowLeft) || ck(Modifiers::NONE, Key::BrowserBack) {
            push(Action::Back);
        }
        if ck(alt, Key::ArrowRight) {
            push(Action::Forward);
        }
        if ck(alt, Key::ArrowUp) {
            push(Action::Up);
        }
        if ck(Modifiers::NONE, Key::F5) || ck(ctrl, Key::R) {
            push(Action::Refresh);
        }
        if ck(Modifiers::NONE, Key::F4) || ck(alt, Key::D) || ck(ctrl, Key::L) {
            push(Action::FocusAddress);
        }
        if ck(cs, Key::F) {
            push(Action::GlobalSearch);
        } else if ck(ctrl, Key::F) || ck(ctrl, Key::E) || ck(Modifiers::NONE, Key::F3) {
            push(Action::FocusSearch);
        }
        if ck(alt, Key::P) {
            push(Action::TogglePreview);
        }
        if ck(Modifiers::CTRL | Modifiers::SHIFT, Key::S) {
            push(Action::ToggleSplit);
        }
        if ck(Modifiers::ALT | Modifiers::SHIFT, Key::P) {
            push(Action::TogglePreview);
        }
        if ck(ctrl, Key::Comma) {
            self.settings_open = !self.settings_open;
        }
        if ck(Modifiers::NONE, Key::F1) {
            push(Action::ShowDialog(DialogKind::Shortcuts));
        }
        if ck(Modifiers::NONE, Key::F11) {
            let fs = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!fs));
        }
        // Ctrl+Shift+rakam: Shift ile rakam tuşları klavye düzenine göre farklı
        // karakter ürettiğinden fiziksel tuşa bakılır.
        let digits = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8];
        for ev in &events {
            if let egui::Event::Key { key, physical_key, pressed: true, modifiers, .. } = ev {
                if modifiers.ctrl && modifiers.shift {
                    let pk = physical_key.unwrap_or(*key);
                    if let Some(n) = digits.iter().position(|d| *d == pk) {
                        push(Action::SetView(ViewMode::ALL[n]));
                    }
                }
            }
        }
        for (n, key) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9]
            .into_iter()
            .enumerate()
        {
            if ck(ctrl, key) && n < self.tabs.len() {
                push(Action::SelectTab(if n == 8 { self.tabs.len() - 1 } else { n }));
            }
        }

        if text_focus {
            return;
        }

        // Dosya listesi kısayolları
        if self.tabs[i].rename.is_some() {
            return;
        }
        if ck(Modifiers::NONE, Key::Backspace) {
            push(Action::Back);
        }
        if ck(Modifiers::NONE, Key::F2) {
            push(Action::StartRename);
        }
        if ck(Modifiers::SHIFT, Key::Delete) {
            push(Action::Delete { permanent: true });
        } else if ck(Modifiers::NONE, Key::Delete) || ck(ctrl, Key::D) {
            push(Action::Delete { permanent: false });
        }
        if ck(cs, Key::N) {
            push(Action::NewFolder);
        }
        if ck(ctrl, Key::Z) {
            push(Action::Undo);
        }
        if ck(ctrl, Key::Y) || ck(cs, Key::Z) {
            push(Action::Redo);
        }
        if ck(ctrl, Key::A) {
            push(Action::SelectAll);
        }
        if ck(cs, Key::C) {
            push(Action::CopyPath);
        }
        if ck(alt, Key::Enter) {
            push(Action::Properties);
        } else if ck(ctrl, Key::Enter) {
            for p in self.tabs[i].selected_paths().into_iter().filter(|p| p.is_dir()) {
                push(Action::NewTab(Loc::Dir(p)));
            }
        } else if ck(Modifiers::NONE, Key::Enter) {
            push(Action::OpenSelected);
        }
        if ck(Modifiers::SHIFT, Key::F10) {
            push(Action::NativeMenu { background: false });
        }
        if ck(Modifiers::NONE, Key::Escape) {
            if self.quick_look {
                self.quick_look = false;
            } else if self.tabs[i].searching() {
                self.clear_search(i);
            } else {
                self.tabs[i].selected.clear();
            }
        }
        // Yön tuşları
        self.handle_arrows(ctx, &[Key::ArrowUp, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight, Key::Home, Key::End, Key::PageUp, Key::PageDown, Key::Space]);

        // Yazarak atlama
        let typed: String = events
            .iter()
            .filter_map(|e| if let egui::Event::Text(t) = e { Some(t.clone()) } else { None })
            .collect();
        let mods = ctx.input(|i| i.modifiers);
        if !typed.is_empty() && !mods.ctrl && !mods.alt {
            let tab = &mut self.tabs[i];
            if tab.type_ahead_at.elapsed() > Duration::from_millis(900) {
                tab.type_ahead.clear();
            }
            tab.type_ahead.push_str(&typed.to_lowercase());
            tab.type_ahead_at = Instant::now();
            let q = tab.type_ahead.clone();
            let n = tab.items.len();
            if n > 0 {
                let start = if q.chars().count() == 1 { tab.cursor.map(|c| c + 1).unwrap_or(0) } else { tab.cursor.unwrap_or(0) };
                for k in 0..n {
                    let idx = (start + k) % n;
                    if tab.items[idx].name.to_lowercase().starts_with(&q) {
                        tab.select_only(idx);
                        tab.scroll_to_cursor = true;
                        break;
                    }
                }
            }
        }
    }

    /// `keys`: listeye giden tuşlar (dosya seçicide bir bölümü arama kutusunundur).
    pub(super) fn handle_arrows(&mut self, ctx: &egui::Context, keys: &[egui::Key]) {
        use egui::Key;
        let i = self.active;
        let tab = &mut self.tabs[i];
        let n = tab.items.len();
        if n == 0 || tab.loc == Loc::Recycle {
            return;
        }
        let view = self.settings.view;
        let (cols, colmajor, page) = (tab.grid_cols.max(1), tab.column_major, tab.grid_rows_visible.max(1));
        let presses: Vec<(Key, egui::Modifiers)> = ctx.input(|inp| {
            inp.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key { key, pressed: true, modifiers, .. } if keys.contains(key) => Some((*key, *modifiers)),
                    _ => None,
                })
                .collect()
        });
        for (key, mods) in presses {
            if mods.alt {
                continue;
            }
            let cur = tab.cursor.unwrap_or(0);
            let cur_i = cur as isize;
            let grid = crate::gui::kristal::arrow_grid(self.settings.ui_style, view);
            let step: isize = match key {
                Key::ArrowUp => {
                    if grid && !colmajor { -(cols as isize) } else { -1 }
                }
                Key::ArrowDown => {
                    if grid && !colmajor { cols as isize } else { 1 }
                }
                Key::ArrowLeft => {
                    if !grid {
                        continue;
                    } else if colmajor {
                        -(page as isize)
                    } else {
                        -1
                    }
                }
                Key::ArrowRight => {
                    if !grid {
                        continue;
                    } else if colmajor {
                        page as isize
                    } else {
                        1
                    }
                }
                Key::Home => -cur_i,
                Key::End => n as isize - 1 - cur_i,
                Key::PageUp => -(page as isize) * if grid && !colmajor { cols as isize } else { 1 },
                Key::PageDown => (page as isize) * if grid && !colmajor { cols as isize } else { 1 },
                Key::Space => {
                    if mods.ctrl {
                        tab.toggle(cur);
                    } else if tab.cursor.is_some() && !tab.selected.contains(&tab.items[cur].path) {
                        tab.select_only(cur);
                    } else if tab.cursor.is_some() {
                        // Seçili öğede Space: hızlı önizleme aç/kapa (rustyfiles'taki gibi).
                        self.quick_look = !self.quick_look;
                    }
                    continue;
                }
                _ => 0,
            };
            let target = if tab.cursor.is_none() { 0 } else { (cur_i + step).clamp(0, n as isize - 1) as usize };
            if mods.shift {
                if tab.anchor.is_none() {
                    tab.anchor = Some(cur);
                }
                tab.select_range(target, mods.ctrl);
            } else if mods.ctrl {
                tab.cursor = Some(target);
            } else {
                tab.select_only(target);
            }
            tab.scroll_to_cursor = true;
        }
    }

    // -----------------------------------------------------------------------
    // Dosya sistemi izleme

    fn sync_watcher(&mut self) {
        let wanted: HashSet<PathBuf> = self.tabs.iter().chain(self.pick.iter().map(|p| p.tab())).filter_map(|t| t.dir().map(|p| p.to_path_buf())).collect();
        if wanted == self.watched {
            return;
        }
        if let Some(w) = self.watcher.as_mut() {
            for p in self.watched.difference(&wanted) {
                let _ = w.unwatch(p);
            }
            for p in wanted.difference(&self.watched) {
                let _ = w.watch(p, notify::RecursiveMode::NonRecursive);
            }
        }
        self.watched = wanted;
    }

    fn process_fs_events(&mut self) {
        let dirty: HashSet<PathBuf> = std::mem::take(&mut *self.fs_dirty.lock().unwrap());
        let now = Instant::now();
        if !dirty.is_empty() {
            for t in self.tabs.iter_mut().chain(self.pick.iter_mut().map(|p| p.tab_mut())) {
                if let Some(d) = t.loc.path() {
                    if dirty.iter().any(|p| fsops::same_path(p, d)) && t.reload_due.is_none() {
                        t.reload_due = Some(now + Duration::from_millis(200));
                    }
                }
            }
            for p in &dirty {
                self.icons.invalidate(p);
                self.cloud.invalidate(p);
                self.preview_text = None;
            }
            self.tree_children.retain(|k, _| !dirty.iter().any(|p| fsops::same_path(p, k)));
        }
        for i in 0..self.tabs.len() {
            if let Some(due) = self.tabs[i].reload_due {
                if now >= due && !self.tabs[i].searching() {
                    self.tabs[i].reload_due = None;
                    self.load_tab(i, false);
                } else if now < due {
                    self.ctx.request_repaint_after(due - now);
                }
            }
        }
    }

    /// Sekmenin arka plandan gelen klasör içeriğini ve arama sonuçlarını alır.
    pub(super) fn poll_tab(&mut self, i: usize) {
        if let Some(rx) = &self.tabs[i].loading {
            if let Ok(r) = rx.try_recv() {
                self.finish_load(i, r);
            }
        }
        // Arama sonuçları
        let tab = &mut self.tabs[i];
        if let Some(due) = tab.search_due {
            if Instant::now() >= due {
                self.start_search(i);
            } else {
                self.ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        self.refresh_global_search(i);
        let tab = &self.tabs[i];
        if let Some(h) = &tab.search {
            let n = h.results.lock().unwrap().len();
            // Genel arama sonuçları tek seferde gelir: yalnızca bittiğinde tazele
            // (yenilenen küme aynı uzunlukta olabileceği için search_seen o zamana dek MAX kalır).
            let ready = !h.global || h.done.load(std::sync::atomic::Ordering::Relaxed);
            if ready && n != tab.search_seen {
                self.rebuild_items(i);
            }
        }
    }

    fn poll_loads(&mut self) {
        if let Some(v) = self.recent_pending.lock().unwrap().take() {
            self.recent = v;
        }
        self.poll_gallery();
        for i in 0..self.tabs.len() {
            self.poll_tab(i);
        }
        if let Some(rx) = &self.bin_loading {
            if let Ok(r) = rx.try_recv() {
                self.bin_loading = None;
                self.bin_loaded = true;
                self.bin_selected.clear();
                match r {
                    Ok(v) => self.bin = v,
                    Err(e) => self.error(format!("Geri Dönüşüm Kutusu okunamadı: {e}")),
                }
            }
        }
        for e in win::take_events() {
            match e {
                win::ShellEvent::Rename(p) => {
                    let i = self.active;
                    if let Some(idx) = self.tabs[i].index_of(&p) {
                        self.tabs[i].select_only(idx);
                        self.start_rename();
                    }
                }
                win::ShellEvent::Refresh => {
                    let i = self.active;
                    self.tabs[i].reload_due = Some(Instant::now() + Duration::from_millis(400));
                    self.bin_loaded = false;
                }
                win::ShellEvent::Error(e) => self.error(e),
                win::ShellEvent::OpenFallback(paths) => {
                    for p in paths {
                        if let Err(e) = win::open(&p) {
                            self.error(format!("Açılamadı: {e}"));
                        }
                    }
                }
            }
        }
    }
}

impl App {
    /// Başlatma süresi ölçümü (--timing): her aşamanın süreç başlangıcından geçen ms değeri.
    pub fn timing(&self, what: &str) {
        let Ok(path) = std::env::var("RUSTFARE_BENCH_LOG") else { return };
        let ms = STARTUP.get().map(|t| t.elapsed().as_millis()).unwrap_or(0);
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{what} +{ms} ms");
        }
    }

    /// Klasör bazlı görünüm: sekme/klasör değişince o klasörün kayıtlı ayarları (yoksa
    /// varsayılan) uygulanır; kullanıcı görünüm/sıralama/gruplamayı değiştirince
    /// geçerli klasör için kaydedilir.
    /// Teşhis: RUSTFARE_PERF_LOG ayarlıysa her saniye kare sayısını ve yeniden çizim nedenlerini yazar.
    fn perf_log(&mut self, ctx: &egui::Context) {
        let Some(path) = std::env::var_os("RUSTFARE_PERF_LOG") else { return };
        self.perf.1 += 1;
        for c in ctx.repaint_causes() {
            *self.perf.2.entry(format!("{c}")).or_insert(0) += 1;
        }
        if self.perf.0.elapsed() >= Duration::from_secs(1) {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                let causes: Vec<String> = self.perf.2.iter().map(|(k, v)| format!("{v}× {k}")).collect();
                let _ = writeln!(f, "{} kare/sn | {}", self.perf.1, causes.join(" ; "));
            }
            self.perf = (Instant::now(), 0, std::collections::BTreeMap::new());
        }
    }

    /// Arka planda çalışma: başlangıçta gizlenme, kapatınca tepside kalma, tepsi simgesi.
    fn sync_background(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let bench = std::env::var("RUSTFARE_BENCH_LOG").is_ok();
        if self.tray_check.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
            self.tray_check = Some(Instant::now());
            let exe = std::env::current_exe().ok();
            let autostart = exe.as_deref().is_some_and(crate::platform::tray::autostart_enabled_for);
            self.background_mode = autostart || crate::platform::tray::STARTED_IN_BACKGROUND.load(std::sync::atomic::Ordering::SeqCst);
            // Ölçüm kipinde tepsiye simge ekleme (test örnekleri kullanıcının tepsisini kirletmesin).
            crate::platform::tray::set_tray(self.background_mode && (!bench || std::env::var("RUSTFARE_TRAY_TEST").is_ok()));
        }
        // Pencere kapatılınca: arka plan kipindeyse çıkma, tepside gizlen.
        if ctx.input(|i| i.viewport().close_requested())
            && self.background_mode
            && !crate::platform::tray::FORCE_EXIT.load(std::sync::atomic::Ordering::SeqCst)
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            // Gizliyken çizim döngüsü durur: ayarları şimdi kaydet.
            if let Some(st) = frame.storage_mut() {
                eframe::App::save(self, st);
                st.flush();
            }
            crate::platform::tray::hide_main();
        }
    }

    /// Görev çubuğu ve widget sürecini ayarlarla eşitler. Yalnızca ana örnek yönetir.
    fn sync_shell(&self) {
        if std::env::args().any(|a| a == "--new-window") || std::env::var("RUSTFARE_BENCH_LOG").is_ok() {
            return;
        }
        let rgb = |c: egui::Color32| [c.r(), c.g(), c.b()];
        let st = &self.settings;
        crate::shell::configure((st.taskbar || st.widgets != 0).then(|| crate::shell::Config {
            bg: rgb(st.area_base(crate::gui::colors::Area::Title, self.theme_dark())),
            accent: rgb(self.accent_color()),
            bar: st.taskbar,
            glass: st.shell_glass,
            desktop: st.taskbar && st.own_desktop,
            widgets: st.widgets,
        }));
    }

    /// Gezgin Fare varsayılan dosya yöneticisi mi (kayıt bu exe'yi mi gösteriyor)? 5 sn önbellekli.
    pub fn is_default_fm(&mut self) -> bool {
        if let Some((t, v)) = self.fm_check {
            if t.elapsed() < Duration::from_secs(5) {
                return v;
            }
        }
        let exe = std::env::current_exe().ok();
        let v = match (win::default_file_manager_exe(win::DEFAULT_FM_BASE), exe) {
            (Some(reg), Some(exe)) => fsops::same_path(&reg, &exe),
            _ => false,
        };
        self.fm_check = Some((Instant::now(), v));
        v
    }

    /// Kabuk izleyiciyi (Gezgin pencerelerini yakalama, iletişim kutusu geçişi) ayarlarla
    /// eşitler, etkin klasörü paylaşır ve yakalanan konumları açar.
    fn sync_shell_watch(&mut self) {
        // Ölçüm kipinde (benchmark) yalnızca test kökü verilmişse çalış.
        let test_root = std::env::var_os("RUSTFARE_CAPTURE_TEST_ROOT").map(PathBuf::from);
        if std::env::var("RUSTFARE_BENCH_LOG").is_ok() && test_root.is_none() {
            return;
        }
        let capture = test_root.is_some() || (self.settings.capture_explorer && self.is_default_fm());
        let cfg = crate::platform::shellwatch::Config {
            capture_explorer: capture,
            dialog_hotkey: self.settings.dialog_hotkey,
            dialog_auto: self.settings.dialog_auto,
            dialog_pick: self.settings.dialog_pick,
            test_root,
        };
        if self.watch_cfg.as_ref() != Some(&cfg) {
            let ctx = self.ctx.clone();
            crate::platform::shellwatch::configure(cfg.clone(), move || ctx.request_repaint());
            self.watch_cfg = Some(cfg);
        }
        let dir = self.tab().dir().map(|p| p.to_path_buf());
        crate::platform::shellwatch::set_current_folder(dir.as_deref());
        if !self.front_retry.is_empty() {
            let now = Instant::now();
            if self.front_retry.first().is_some_and(|t| now >= *t) {
                self.front_retry.remove(0);
                win::bring_main_to_front();
            }
            self.ctx.request_repaint_after(Duration::from_millis(100));
        }
        let caps = crate::platform::shellwatch::take_captures();
        if caps.is_empty() {
            return;
        }
        // Dosya seçici kendi penceresinde açılır; ana pencere öne gelmez.
        let raise = caps.iter().any(|c| !matches!(c, crate::platform::shellwatch::Capture::Pick(_)));
        for c in caps {
            match c {
                crate::platform::shellwatch::Capture::Folder { dir, select } => {
                    if !dir.is_dir() {
                        continue;
                    }
                    self.new_tab(Loc::Dir(dir));
                    let a = self.active;
                    self.tabs[a].pending_select = select;
                }
                crate::platform::shellwatch::Capture::ThisPc => self.new_tab(Loc::ThisPc),
                crate::platform::shellwatch::Capture::Home => self.new_tab(Loc::Home),
                crate::platform::shellwatch::Capture::Pick(req) => self.begin_pick(req),
            }
        }
        if !raise {
            return;
        }
        win::bring_main_to_front();
        let now = Instant::now();
        self.front_retry = vec![now + Duration::from_millis(250), now + Duration::from_millis(700)];
        self.ctx.request_repaint_after(Duration::from_millis(100));
    }

    /// Klasör ziyaretini kaydeder (atlama listesindeki "Sık kullanılanlar").
    pub fn note_visit(&mut self, p: &Path) {
        if unc_parts(p).is_some_and(|(s, _)| is_wsl_server(&s)) {
            return;
        }
        let now = chrono::Utc::now().timestamp();
        let key = folder_key(p);
        let v = self.settings.folder_visits.entry(key).or_insert_with(|| FolderVisit { path: p.to_path_buf(), count: 0, last: now });
        // Aynı klasöre art arda dönmek (yenileme, geri-ileri) tek ziyaret sayılır.
        if v.count == 0 || now - v.last > 30 {
            v.count = v.count.saturating_add(1);
        }
        v.last = now;
        v.path = p.to_path_buf();
        if self.settings.folder_visits.len() > 300 {
            let mut all: Vec<(String, f64)> = self.settings.folder_visits.iter().map(|(k, v)| (k.clone(), v.score(now))).collect();
            all.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
            for (k, _) in all.into_iter().skip(200) {
                self.settings.folder_visits.remove(&k);
            }
        }
    }

    /// Görev çubuğu atlama listesini (sağ tık) içerik değiştiyse arka planda günceller.
    fn sync_jump_list(&mut self) {
        // Kullanıcının atlama listesinden kaldırdıkları: sık kullanılanlardan düşür,
        // sabitlenmişse Gezgin'deki gibi Hızlı erişimden de kaldır.
        let removed = self.jump_removed.lock().unwrap().take();
        if let Some(removed) = removed {
            for r in removed {
                self.settings.folder_visits.remove(&folder_key(&r));
                if self.is_pinned(&r) {
                    self.toggle_pin(&r, false);
                }
            }
        }
        // Ölçüm/test kipinde yalnızca test kimliğiyle çalış (kullanıcının listesine dokunma).
        let bench = std::env::var("RUSTFARE_BENCH_LOG").is_ok();
        if bench && crate::platform::jumplist::test_app_id().is_none() {
            return;
        }
        // Açılıştan 3 sn sonra başla; sonra en fazla 10 sn'de bir.
        let since_start = STARTUP.get().map(|t| t.elapsed()).unwrap_or_default();
        if since_start < Duration::from_secs(3) || self.jump_at.is_some_and(|t| t.elapsed() < Duration::from_secs(10)) {
            return;
        }
        let now = chrono::Utc::now().timestamp();
        let pinned: Vec<PathBuf> = self.settings.pinned.clone();
        let frequent = frequent_folders(&self.settings.folder_visits, &pinned, 12, now);
        let enabled = self.settings.jump_list;
        let sig = format!("{enabled}|{pinned:?}|{frequent:?}");
        if sig == self.jump_sig {
            return;
        }
        self.jump_sig = sig;
        self.jump_at = Some(Instant::now());
        let out = self.jump_removed.clone();
        let blocked = self.jump_blocked.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            win::com_init_sta();
            // Var olmayan yerel klasörleri atla (ağ yolları yavaş olabilir: denetlenmez).
            let keep = |p: &PathBuf| p.to_string_lossy().starts_with("\\\\") || p.is_dir();
            let pinned: Vec<PathBuf> = pinned.into_iter().filter(keep).collect();
            let frequent: Vec<PathBuf> = frequent.into_iter().filter(keep).collect();
            if let Ok(o) = crate::platform::jumplist::update(&pinned, &frequent, enabled) {
                blocked.store(!o.categories_ok, std::sync::atomic::Ordering::Relaxed);
                if !o.removed.is_empty() {
                    *out.lock().unwrap() = Some(o.removed);
                    ctx.request_repaint();
                }
            }
        });
    }

    /// Ctrl + fare tekerleği: simge boyutu.
    pub(super) fn wheel_view(&mut self, ctx: &egui::Context) {
        let (zoom_delta, ctrl) = ctx.input(|i| (i.raw_scroll_delta.y, i.modifiers.ctrl));
        if ctrl && zoom_delta != 0.0 && ctx.is_pointer_over_area() && !crate::gui::gallery::is_gallery(&self.tabs[self.active].loc) {
            let order = [
                ViewMode::Details,
                ViewMode::List,
                ViewMode::Small,
                ViewMode::Medium,
                ViewMode::Large,
                ViewMode::ExtraLarge,
            ];
            if self.settings.ui_style == UiStyle::Kristal {
                // Kristal: yalnızca farklı görünen adımlar.
                self.settings.view = crate::gui::kristal::wheel_step(self.settings.view, zoom_delta > 0.0);
            } else {
                let cur = order.iter().position(|v| *v == self.settings.view).unwrap_or(0) as isize;
                let next = (cur + if zoom_delta > 0.0 { 1 } else { -1 }).clamp(0, order.len() as isize - 1);
                self.settings.view = order[next as usize];
            }
        }
    }

    pub(super) fn sync_folder_prefs(&mut self) {
        let (key, save) = match &self.tab().loc {
            Loc::Dir(p) => (folder_key(p), true),
            l => (format!("::{}", l.title()), false),
        };
        let s = &self.settings;
        let cur = FolderPrefs { view: s.view, sort_key: s.sort_key, sort_asc: s.sort_asc, group_by: s.group_by };
        if self.pref_key.as_deref() != Some(key.as_str()) {
            let def = s.default_prefs.unwrap_or(cur);
            let want = if save { s.folder_prefs.get(&key).copied().unwrap_or(def) } else { def };
            let reorder = (want.sort_key, want.sort_asc, want.group_by) != (cur.sort_key, cur.sort_asc, cur.group_by);
            let s = &mut self.settings;
            s.view = want.view;
            s.sort_key = want.sort_key;
            s.sort_asc = want.sort_asc;
            s.group_by = want.group_by;
            self.pref_key = Some(key);
            self.pref_snapshot = Some(want);
            if reorder {
                let a = self.active;
                self.rebuild_items(a);
            }
            return;
        }
        if self.pref_snapshot != Some(cur) {
            if save {
                self.settings.folder_prefs.insert(key, cur);
                if self.settings.folder_prefs.len() > 2000 {
                    let k = self.settings.folder_prefs.keys().next().cloned();
                    if let Some(k) = k {
                        self.settings.folder_prefs.remove(&k);
                    }
                }
            }
            self.pref_snapshot = Some(cur);
        }
    }

    /// Başka bir süreçten (klasöre çift tıklama) gelen yolları yeni sekme olarak aç.
    fn handle_open_requests(&mut self) {
        for p in win::take_open_requests() {
            if p.is_empty() {
                continue;
            }
            if p == win::SEARCH_REQUEST {
                self.toggle_search_popup();
                continue;
            }
            if let Some(anchor) = p.strip_prefix(&format!("{}:", win::SEARCH_REQUEST)) {
                self.open_search_at_dock(anchor);
                continue;
            }
            if p == crate::shell::OFF_REQUEST {
                self.settings.taskbar = false;
                continue;
            }
            let path = normalize_path(Path::new(&p));
            if path.is_dir() {
                self.new_tab(Loc::Dir(path));
            } else if let Some(parent) = path.parent().filter(|_| path.is_file()) {
                self.new_tab(Loc::Dir(parent.to_path_buf()));
                let a = self.active;
                self.tabs[a].pending_select = vec![path.clone()];
            }
        }
    }

    /// Görsel ayarlar değiştiyse stili ve pencere efektlerini yeniden uygular.
    fn apply_visual_settings(&mut self, ctx: &egui::Context) {
        let st = &self.settings;
        let dark = ctx.theme() == egui::Theme::Dark;
        let sig = format!("{:.3}|{:?}|{}|{}|{}|{}|{:?}|{:?}", st.panel_opacity, st.accent, st.corner_radius, dark, st.readability, st.transparent(), st.colors, st.ui_style);
        if sig != self.applied_style {
            apply_style(ctx, st);
            self.applied_style = sig;
        }
        if !self.hwnd_set {
            return;
        }
        let wsig = format!("{:.3}|{:?}|{}|{}", st.effective_window_opacity(), st.effective_backdrop(), dark, st.custom_titlebar);
        if wsig != self.applied_window {
            // Başlık çubuğu bayrağı önce ayarlanmalı: arka plan efekti buna göre uygulanır.
            win::set_titlebar_flag(st.custom_titlebar);
            win::set_window_opacity(st.effective_window_opacity());
            win::set_backdrop(st.effective_backdrop().dwm_value());
            win::set_dark_titlebar(dark);
            if self.applied_titlebar != Some(st.custom_titlebar) {
                if self.applied_titlebar.is_none() {
                    // İlk kare: başlık çubuğunu ayarla ve kayıtlı pencere yerleşimini uygula.
                    win::set_titlebar_flag(st.custom_titlebar);
                    let saved = st.window_rect.map(|r| (r, st.window_max));
                    win::apply_frame_and_placement(saved);
                } else {
                    win::set_custom_titlebar(st.custom_titlebar);
                }
                self.applied_titlebar = Some(st.custom_titlebar);
            }
            self.applied_window = wsig;
        }
    }

    /// Ölçüm kipi: RUSTFARE_BENCH_LOG ortam değişkeni ayarlıysa ilk karenin ve
    /// ilk sekmenin öğeleri gösterilmeye hazır olduğu anı (Unix ms) dosyaya yazar.
    fn bench_log(&mut self) {
        let Ok(path) = std::env::var("RUSTFARE_BENCH_LOG") else { return };
        let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let write = |line: String| {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
                let _ = writeln!(f, "{line}");
            }
        };
        if !self.bench_state.0 {
            self.bench_state.0 = true;
            write(format!("first_frame {}", now()));
            self.timing("first_frame");
        }
        let t = &self.tabs[0];
        if !self.bench_state.1 && t.loading.is_none() && !t.items.is_empty() {
            self.bench_state.1 = true;
            write(format!("items {} {}", now(), t.items.len()));
            if std::env::var("RUSTFARE_BENCH_EXIT").is_ok() {
                self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// Uygulama içi sürükleme pencerenin dışına çıkınca Windows sürükle-bırakına (OLE) geç.
    fn check_drag_out(&mut self, ctx: &egui::Context) {
        let Some(payload) = egui::DragAndDrop::payload::<DragPaths>(ctx) else { return };
        let (outside, last) = ctx.input(|i| {
            let screen = i.screen_rect();
            let pos = i.pointer.latest_pos();
            (pos.is_none_or(|p| !screen.shrink(2.0).contains(p)), pos)
        });
        if !outside || !win::left_button_down() {
            return;
        }
        egui::DragAndDrop::clear_payload(ctx);
        let paths = payload.0.clone();
        let res = win::drag_out(&paths);
        self.inject_release = Some(last.unwrap_or(egui::Pos2::ZERO));
        ctx.request_repaint();
        match res {
            Ok(eff) => {
                if eff & 2 != 0 {
                    self.toast(format!("{} öğe taşındı", paths.len()));
                } else if eff & 1 != 0 {
                    self.toast(format!("{} öğe kopyalandı", paths.len()));
                } else if eff & 4 != 0 {
                    self.toast("Kısayol oluşturuldu");
                }
                // Kaynak klasör değişmiş olabilir (taşıma).
                for t in self.tabs.iter_mut() {
                    t.reload_due = Some(Instant::now() + Duration::from_millis(300));
                }
            }
            Err(e) => self.error(format!("Sürükle-bırak başarısız: {e}")),
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if !self.hwnd_set {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(h) = frame.window_handle() {
                if let RawWindowHandle::Win32(w) = h.as_raw() {
                    win::set_main_hwnd(w.hwnd.get());
                    win::mark_main_window(w.hwnd.get());
                    win::install_key_hook(w.hwnd.get());
                }
            }
            self.hwnd_set = true;
        }
        self.sync_theme_pair();
        self.apply_visual_settings(ctx);
        if self.fade_pending {
            self.fade_pending = false;
            if self.settings.open_animation && win::animations_on() && std::env::var("RUSTFARE_BENCH_LOG").is_err() {
                win::fade_in(self.settings.effective_window_opacity());
            }
        }
        self.check_drag_out(ctx);
        self.bench_log();
        self.sync_folder_prefs();
        self.sync_jump_list();
        self.sync_shell_watch();
        self.sync_shell();
        self.draw_quick_look(ctx);
        self.show_search_popup(ctx);
        self.show_picker(ctx);
        self.show_burst(ctx);
        self.update_tick();
        self.draw_update_prompt(ctx);
        if crate::gui::slash::draw(ctx, &mut self.tab_cuts) {
            ctx.request_repaint();
        }
        self.sync_background(ctx, frame);
        // Dizin değişiklikleri yalnızca görünür bir tüm bilgisayar araması ya da Arama ayarları
        // açıkken arayüzü yeniden çizdirsin.
        let interest = self.tabs.iter().chain(self.pick.iter().map(|p| p.tab())).any(|t| t.search.as_ref().is_some_and(|h| h.global)) || (self.settings_open && self.settings_tab == 4);
        crate::engine::index::set_ui_interest(interest);
        self.perf_log(ctx);
        self.handle_open_requests();

        self.icons.poll(ctx);
        // Bulut kök klasörleri (OneDrive, Dropbox...) ve durum güncellemeleri
        self.cloud.roots = self
            .nav_items
            .lock()
            .unwrap()
            .iter()
            .filter(|n| matches!(n.kind, win::NavKind::OneDrive | win::NavKind::Other))
            .filter_map(|n| n.fs.clone())
            .chain(std::env::var("RUSTFARE_FAKE_CLOUD").ok().map(PathBuf::from))
            .collect();
        self.cloud.poll();
        if self.cloud.any_busy_visible() {
            ctx.request_repaint_after(Duration::from_secs(2));
        }
        self.handle_job_results();
        self.poll_loads();
        self.sync_watcher();
        self.process_fs_events();

        self.text_focus = self.text_focus_now;
        self.text_focus_now = false;
        self.handle_keys(ctx);
        self.apply_actions();

        // Ctrl + fare tekerleği: simge boyutu
        if !self.text_focus && self.dialog.is_none() {
            self.wheel_view(ctx);
        }

        self.draw(ctx);
        self.apply_actions();

        // Pencere başlığı
        let title = format!("{} - Gezgin Fare", self.tab().loc.title());
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }

        if self.jobs.busy() || self.tabs.iter().any(|t| t.loading.is_some() || t.search.as_ref().is_some_and(|h| !h.done.load(AO::Relaxed))) {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
        if self.tab().loc == Loc::ThisPc {
            self.refresh_drives(false);
            ctx.request_repaint_after(Duration::from_secs(5));
        }
        self.toasts.retain(|t| t.at.elapsed() < Duration::from_secs(if t.error { 8 } else { 3 }));
        if !self.toasts.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        if self.settings.panel_opacity < 0.999 || self.settings.effective_backdrop() != Backdrop::None {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            visuals.panel_fill.to_normalized_gamma_f32()
        }
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        // Dışarı sürükleme (OLE) modal döngüsü fare bırakma olayını yutar; egui'ye bildir.
        if let Some(pos) = self.inject_release.take() {
            raw.events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            });
            raw.events.push(egui::Event::PointerGone);
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        // Ölçüm kipinde kullanıcının ayarlarını değiştirme.
        if std::env::var("RUSTFARE_BENCH_LOG").is_ok() {
            return;
        }
        self.settings.tabs = self.tabs.iter().filter_map(|t| t.dir().map(|p| p.to_path_buf())).collect();
        self.settings.zoom = self.ctx.zoom_factor();
        if let Some((r, max)) = win::window_placement() {
            self.settings.window_rect = Some(r);
            self.settings.window_max = max;
        }
        eframe::set_value(storage, "settings", &self.settings);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        crate::shell::configure(None);
        crate::platform::tray::remove_icon();
        self.calc_cancel.store(true, AO::Relaxed);
        for t in &self.tabs {
            if let Some(h) = &t.search {
                h.stop();
            }
        }
    }
}

/// %ORTAM% değişkenlerini genişletir ve yolu düzenler.
pub fn normalize_path(p: &Path) -> PathBuf {
    let s = p.to_string_lossy().trim().trim_matches('"').to_string();
    let mut out = String::new();
    let mut rest = s.as_str();
    while let Some(a) = rest.find('%') {
        out.push_str(&rest[..a]);
        let after = &rest[a + 1..];
        if let Some(b) = after.find('%') {
            let var = &after[..b];
            match std::env::var(var) {
                Ok(v) => out.push_str(&v),
                Err(_) => {
                    out.push('%');
                    out.push_str(var);
                    out.push('%');
                }
            }
            rest = &after[b + 1..];
        } else {
            out.push_str(&rest[a..]);
            rest = "";
        }
    }
    out.push_str(rest);
    let mut out = out.replace('/', "\\");
    if out.len() == 2 && out.ends_with(':') {
        out.push('\\');
    }
    if out == "~" || out.starts_with("~\\") {
        if let Some(h) = dirs::home_dir() {
            out = out.replacen('~', &h.to_string_lossy(), 1);
        }
    }
    PathBuf::from(out)
}

/// Kullanıcı ayarlarına göre (vurgu rengi, köşe yuvarlaklığı, panel opaklığı) stil uygular.
pub fn apply_style(ctx: &egui::Context, st: &Settings) {
    let panel_alpha = (st.panel_opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    let radius = st.corner_radius;
    // Kristal'de vurgu rengi ayarlanmamışsa Kristal'in turkuazı (paletle aynı).
    let custom_accent = match (st.accent, st.ui_style) {
        (None, UiStyle::Kristal) => Some([0x22, 0xd3, 0xa6]),
        (a, _) => a,
    };
    let boost = st.readability && st.transparent();
    for (theme, dark) in [(egui::Theme::Light, false), (egui::Theme::Dark, true)] {
    ctx.style_mut_of(theme, |style| {
        // Her seferinde temanın temel görünümünden başla (ayarlar birikmesin).
        style.visuals = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        style.spacing.item_spacing = egui::vec2(6.0, 4.0);
        style.spacing.button_padding = egui::vec2(8.0, 4.0);
        style.spacing.menu_margin = egui::Margin::same(6);
        style.interaction.selectable_labels = false;
        let accent = match custom_accent {
            Some([r, g, b]) => egui::Color32::from_rgb(r, g, b),
            None if dark => egui::Color32::from_rgb(96, 205, 255),
            None => egui::Color32::from_rgb(0, 95, 184),
        };
        style.visuals.selection.bg_fill = if dark {
            egui::Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 70)
        } else {
            // Açık temada vurgunun %20'si beyazla karışık (Gezgin'deki açık mavi gibi)
            let mix = |c: u8| (c as f32 * 0.2 + 255.0 * 0.8) as u8;
            egui::Color32::from_rgb(mix(accent.r()), mix(accent.g()), mix(accent.b()))
        };
        style.visuals.selection.stroke = egui::Stroke::new(1.0_f32, accent);
        style.visuals.hyperlink_color = accent;
        style.visuals.window_corner_radius = egui::CornerRadius::same(radius.saturating_mul(2));
        style.visuals.menu_corner_radius = egui::CornerRadius::same(radius.saturating_mul(2));
        for w in [
            &mut style.visuals.widgets.noninteractive,
            &mut style.visuals.widgets.inactive,
            &mut style.visuals.widgets.hovered,
            &mut style.visuals.widgets.active,
            &mut style.visuals.widgets.open,
        ] {
            w.corner_radius = egui::CornerRadius::same(radius);
        }
        let (panel, extreme, faint) = if dark {
            (egui::Color32::from_rgb(32, 32, 32), egui::Color32::from_rgb(25, 25, 25), egui::Color32::from_rgb(40, 40, 40))
        } else {
            (egui::Color32::from_rgb(243, 243, 243), egui::Color32::WHITE, egui::Color32::from_rgb(246, 246, 246))
        };
        let with_a = |c: egui::Color32| egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), panel_alpha);
        style.visuals.panel_fill = with_a(panel);
        style.visuals.extreme_bg_color = with_a(extreme);
        style.visuals.faint_bg_color = with_a(faint);
        style.visuals.window_fill = if dark { egui::Color32::from_rgb(44, 44, 44) } else { egui::Color32::WHITE };
        // Okunabilirlik: saydamlıkta yazıları tam siyah/beyaz ve soluk yazıları daha belirgin çiz.
        let (nonint, inact, weak_alpha) = if boost {
            let c = if dark { egui::Color32::from_gray(250) } else { egui::Color32::from_gray(5) };
            (c, c, 0.82)
        } else if dark {
            (egui::Color32::from_gray(140), egui::Color32::from_gray(180), 0.6)
        } else {
            (egui::Color32::from_gray(80), egui::Color32::from_gray(60), 0.6)
        };
        style.visuals.widgets.noninteractive.fg_stroke.color = nonint;
        style.visuals.widgets.inactive.fg_stroke.color = inact;
        style.visuals.weak_text_alpha = weak_alpha;
        // Özel renkler: menüler, Ayarlar penceresi, iletişim kutuları ve ipuçları
        // "Menüler, ayarlar ve iletişim kutuları" rengine göre boyanır.
        if st.colors.customized() {
            let bg = st.area_base(crate::gui::colors::Area::Popup, dark);
            crate::gui::colors::style_widgets(&mut style.visuals, bg, crate::gui::colors::auto_text(bg), accent);
            style.visuals.override_text_color = None;
            let t = crate::gui::colors::auto_text(bg);
            for w in [
                &mut style.visuals.widgets.noninteractive,
                &mut style.visuals.widgets.inactive,
                &mut style.visuals.widgets.hovered,
                &mut style.visuals.widgets.active,
                &mut style.visuals.widgets.open,
            ] {
                w.fg_stroke.color = t;
            }
            style.visuals.widgets.noninteractive.fg_stroke.color = crate::gui::colors::lerp(t, bg, 0.15);
        }
    });
    }
}

#[allow(dead_code)]
fn style_visuals(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(6.0, 4.0);
        style.spacing.button_padding = egui::vec2(8.0, 4.0);
        style.spacing.menu_margin = egui::Margin::same(6);
        style.interaction.selectable_labels = false;
        let dark = style.visuals.dark_mode;
        let accent = if dark { egui::Color32::from_rgb(96, 205, 255) } else { egui::Color32::from_rgb(0, 95, 184) };
        style.visuals.selection.bg_fill = if dark {
            egui::Color32::from_rgba_unmultiplied(76, 160, 255, 70)
        } else {
            egui::Color32::from_rgb(204, 232, 255)
        };
        style.visuals.selection.stroke = egui::Stroke::new(1.0_f32, accent);
        style.visuals.hyperlink_color = accent;
        style.visuals.window_corner_radius = egui::CornerRadius::same(8);
        style.visuals.menu_corner_radius = egui::CornerRadius::same(8);
        for w in [
            &mut style.visuals.widgets.inactive,
            &mut style.visuals.widgets.hovered,
            &mut style.visuals.widgets.active,
            &mut style.visuals.widgets.open,
        ] {
            w.corner_radius = egui::CornerRadius::same(4);
        }
        if !dark {
            style.visuals.panel_fill = egui::Color32::from_rgb(249, 249, 249);
            style.visuals.window_fill = egui::Color32::WHITE;
            style.visuals.extreme_bg_color = egui::Color32::WHITE;
        }
    });
}





