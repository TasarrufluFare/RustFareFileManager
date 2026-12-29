//! Gezgin Ara'nın komutları (ADR 0012; fikirler Flow Launcher, MIT): sistem komutları, Windows Ayarları sayfaları,
//! web araması ve kısaltma eşleşmesi ("vsc" → Visual Studio Code). Arama penceresi bunları uygulamaların yanında,
//! sol sütunda gösterir.

use crate::engine::index;

/// Komut hedeflerinin öneki; geri kalanı (`ms-settings:` ve `https:` gibi) kabukla açılır.
pub const CMD_PREFIX: &str = "gezgin:cmd:";

/// Türkçe ve ASCII yazımları aynı arama biçimine getirir.
pub fn fold(s: &str) -> String {
    s.to_lowercase().chars().filter_map(|c| match c {
        '\u{307}' => None,
        'ı' => Some('i'),
        'ç' => Some('c'),
        'ğ' => Some('g'),
        'ö' => Some('o'),
        'ş' => Some('s'),
        'ü' => Some('u'),
        _ => Some(c),
    }).collect()
}

/// (ad, ek arama sözcükleri, hedef). Sözcükler Türkçe ve İngilizce; eşleşme baştan.
const CATALOG: &[(&str, &str, &str)] = &[
    ("Sistem ortam değişkenlerini düzenle", "ortam değişkenleri ortam değişkenlerini ortam değişkenlerini düzenle environment variables edit system environment variables path kullanıcı değişkenleri", "gezgin:cmd:environment"),
    ("Komut İstemi", "cmd cmd.exe command prompt command line terminal komut satırı", "gezgin:cmd:cmd"),
    ("Windows PowerShell", "powershell powershell.exe ps terminal", "gezgin:cmd:powershell"),
    ("Windows Terminal", "terminal wt console", "gezgin:cmd:terminal"),
    ("Görev Yöneticisi", "task manager taskmgr işlemler performans", "gezgin:cmd:taskmgr"),
    ("Aygıt Yöneticisi", "device manager devmgmt sürücüler driver", "gezgin:cmd:devices"),
    ("Disk Yönetimi", "disk management diskmgmt bölümler partition", "gezgin:cmd:disks"),
    ("Hizmetler", "services services.msc servisler", "gezgin:cmd:services"),
    ("Kayıt Defteri Düzenleyicisi", "registry regedit kayıt defteri", "gezgin:cmd:registry"),
    ("Sistem Yapılandırması", "system configuration msconfig başlangıç", "gezgin:cmd:msconfig"),
    ("Gelişmiş Sistem Ayarları", "advanced system settings systempropertiesadvanced sistem özellikleri", "gezgin:cmd:advanced"),
    ("Program Ekle veya Kaldır", "appwiz.cpl programs features programlar kaldır", "gezgin:cmd:programs"),
    ("Ağ Bağlantıları", "network connections ncpa.cpl bağdaştırıcı adapter", "gezgin:cmd:network"),
    ("Disk Temizleme", "disk cleanup cleanmgr", "gezgin:cmd:cleanup"),
    ("Sistem Bilgisi", "system information msinfo32", "gezgin:cmd:systeminfo"),
    ("Gelişmiş Güvenlik Duvarı", "windows firewall wf.msc güvenlik duvarı", "gezgin:cmd:firewall"),
    ("Kilitle", "lock ekranı kilitle", "gezgin:cmd:lock"),
    ("Uyku", "sleep uyut askıya al", "gezgin:cmd:sleep"),
    ("Oturumu kapat", "sign out logoff log off çıkış yap", "gezgin:cmd:logoff"),
    ("Yeniden başlat", "restart reboot", "gezgin:cmd:restart"),
    ("Bilgisayarı kapat", "shutdown power off kapat", "gezgin:cmd:shutdown"),
    ("Geri Dönüşüm Kutusunu boşalt", "empty recycle bin çöp boşalt", "gezgin:cmd:emptybin"),
    ("Ayarlar: Bluetooth ve cihazlar", "bluetooth devices cihaz", "ms-settings:bluetooth"),
    ("Ayarlar: Ekran", "display çözünürlük resolution parlaklık brightness ölçek scale", "ms-settings:display"),
    ("Ayarlar: Gece ışığı", "night light mavi ışık", "ms-settings:nightlight"),
    ("Ayarlar: Ses", "sound hoparlör speaker mikrofon microphone", "ms-settings:sound"),
    ("Ayarlar: Bildirimler", "notifications rahatsız etmeyin do not disturb", "ms-settings:notifications"),
    ("Ayarlar: Güç ve pil", "power battery pil uyku sleep", "ms-settings:powersleep"),
    ("Ayarlar: Depolama", "storage disk alan", "ms-settings:storagesense"),
    ("Ayarlar: Wi-Fi", "wifi kablosuz wireless", "ms-settings:network-wifi"),
    ("Ayarlar: Ağ ve İnternet", "network internet ethernet", "ms-settings:network-status"),
    ("Ayarlar: VPN", "vpn", "ms-settings:network-vpn"),
    ("Ayarlar: Arka plan", "background duvar kağıdı wallpaper kişiselleştirme", "ms-settings:personalization-background"),
    ("Ayarlar: Renkler", "colors tema theme koyu dark mode", "ms-settings:personalization-colors"),
    ("Ayarlar: Görev çubuğu", "taskbar", "ms-settings:taskbar"),
    ("Ayarlar: Yüklü uygulamalar", "installed apps programs kaldır uninstall", "ms-settings:appsfeatures"),
    ("Ayarlar: Varsayılan uygulamalar", "default apps", "ms-settings:defaultapps"),
    ("Ayarlar: Başlangıç uygulamaları", "startup apps açılış", "ms-settings:startupapps"),
    ("Ayarlar: Hesap bilgileri", "account your info hesap", "ms-settings:yourinfo"),
    ("Ayarlar: Oturum açma seçenekleri", "sign-in options parola şifre password pin hello", "ms-settings:signinoptions"),
    ("Ayarlar: Tarih ve saat", "date time saat dilimi time zone", "ms-settings:dateandtime"),
    ("Ayarlar: Dil ve bölge", "language region klavye keyboard", "ms-settings:regionlanguage"),
    ("Ayarlar: Fare", "mouse imleç", "ms-settings:mousetouchpad"),
    ("Ayarlar: Yazıcılar ve tarayıcılar", "printers scanners", "ms-settings:printers"),
    ("Ayarlar: Windows Update", "update güncelleme", "ms-settings:windowsupdate"),
    ("Ayarlar: Gizlilik ve güvenlik", "privacy security izinler permissions", "ms-settings:privacy"),
    ("Ayarlar: Erişilebilirlik", "accessibility ease of access", "ms-settings:easeofaccess"),
    ("Ayarlar: Sistem hakkında", "about bilgisayar adı pc name sürüm version", "ms-settings:about"),
    ("Windows Güvenliği", "defender antivirüs virus security", "windowsdefender:"),
    ("Denetim Masası", "control panel", "control"),
];

/// Web araması önekleri: "g kedi" → Google. (önek, ad, adres şablonu; `{}` yerine kodlanmış arama).
const WEB: &[(&str, &str, &str)] = &[
    ("g", "Google", "https://www.google.com/search?q={}"),
    ("yt", "YouTube", "https://www.youtube.com/results?search_query={}"),
    ("w", "Vikipedi", "https://tr.wikipedia.org/w/index.php?search={}"),
    ("b", "Bing", "https://www.bing.com/search?q={}"),
];

/// Adın kelime baş harfleri: boşluk, `-`, `_`, `.` sonrası; rakam öbekleri tek baş harf sayılır.
fn initials(folded: &str) -> String {
    let mut out = String::new();
    let mut prev_sep = true;
    let mut prev_digit = false;
    for c in folded.chars() {
        let sep = matches!(c, ' ' | '-' | '_' | '.' | '(' | ')' | ':');
        if !sep && (prev_sep || (c.is_ascii_digit() && !prev_digit)) {
            out.push(c);
        }
        prev_sep = sep;
        prev_digit = c.is_ascii_digit();
    }
    out
}

/// Kısaltma eşleşmesi: arama, kelime baş harflerinin başı ("vsc" → Visual Studio Code, "gd" → Gezgin Dosya). En az 2 harf.
pub fn acronym(folded_name: &str, fq: &str) -> bool {
    fq.chars().count() >= 2 && !fq.contains(' ') && initials(folded_name).starts_with(fq)
}

/// Ada ya da sözcüklere uyum puanı (`None`: eşleşmez). Ad içinde geçme, kısaltma ya da bir sözcüğün başı.
pub fn score(folded_name: &str, folded_words: &str, fq: &str) -> Option<u32> {
    if folded_name.contains(fq) {
        Some(index::relevance(folded_name, fq))
    } else if acronym(folded_name, fq) {
        Some(650)
    } else if fq.chars().count() >= 2 && folded_words.split(' ').any(|w| w.starts_with(fq)) {
        Some(400)
    } else if fq.contains(' ') && folded_words.contains(fq) {
        Some(350)
    } else {
        None
    }
}

/// Katalogdaki eşleşen komutlar: (puan, ad, hedef). `fold`: arama penceresinin harf katlaması.
pub fn matches(fq: &str, fold: impl Fn(&str) -> String) -> Vec<(u32, &'static str, &'static str)> {
    CATALOG.iter().filter_map(|(name, words, target)| score(&fold(name), &fold(words), fq).map(|s| (s, *name, *target))).collect()
}

/// URL için yüzde kodlama (RFC 3986 ayrılmamış karakterler dışındakiler).
pub fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Web araması öğesi: (ad, adres, önekle mi yazıldı). Önek yoksa Google ile genel arama.
pub fn web(q: &str) -> Option<(String, String, bool)> {
    let q = q.trim();
    if q.chars().count() < 2 {
        return None;
    }
    for (prefix, name, url) in WEB {
        if let Some(rest) = q.strip_prefix(prefix).and_then(|r| r.strip_prefix(' ')).map(str::trim).filter(|r| !r.is_empty()) {
            return Some((format!("{name}'da ara: {rest}"), url.replace("{}", &url_encode(rest)), true));
        }
    }
    Some((format!("Web'de ara: {q}"), WEB[0].2.replace("{}", &url_encode(q)), false))
}

/// Sistem komutunu çalıştırır. Kapatma, yeniden başlatma ve oturum kapatma önce onay ister.
pub fn run(target: &str) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Shutdown::{EWX_LOGOFF, EWX_POWEROFF, EWX_REBOOT, EWX_SHUTDOWN, ExitWindowsEx, LockWorkStation, SHTDN_REASON_FLAG_PLANNED};
    use windows::Win32::UI::WindowsAndMessaging::{IDYES, MB_ICONQUESTION, MB_TOPMOST, MB_YESNO, MessageBoxW};
    let confirm = |text: &str| {
        let (t, c) = (crate::platform::win::wide(text), crate::platform::win::wide("Gezgin Ara"));
        unsafe { MessageBoxW(None, PCWSTR(t.as_ptr()), PCWSTR(c.as_ptr()), MB_YESNO | MB_ICONQUESTION | MB_TOPMOST) == IDYES }
    };
    let id = target.strip_prefix(CMD_PREFIX).unwrap_or(target);
    // Yalnızca katalogdaki sabit araçlar ve bağımsız değişkenler çalıştırılır.
    let tool = match id {
        "environment" | "advanced" => Some(("SystemPropertiesAdvanced.exe", "")),
        "cmd" => Some(("cmd.exe", "")),
        "powershell" => Some(("WindowsPowerShell\\v1.0\\powershell.exe", "")),
        "terminal" => return crate::platform::win::launch("wt.exe", "", None),
        "taskmgr" => Some(("Taskmgr.exe", "")),
        "devices" => Some(("mmc.exe", "devmgmt.msc")),
        "disks" => Some(("mmc.exe", "diskmgmt.msc")),
        "services" => Some(("mmc.exe", "services.msc")),
        "registry" => Some(("regedit.exe", "")),
        "msconfig" => Some(("msconfig.exe", "")),
        "programs" => Some(("control.exe", "appwiz.cpl")),
        "network" => Some(("control.exe", "ncpa.cpl")),
        "cleanup" => Some(("cleanmgr.exe", "")),
        "systeminfo" => Some(("msinfo32.exe", "")),
        "firewall" => Some(("mmc.exe", "wf.msc")),
        _ => None,
    };
    if let Some((exe, args)) = tool {
        let root = std::env::var_os("SystemRoot").ok_or("Windows dizini bulunamadı.")?;
        let exe = std::path::PathBuf::from(root).join("System32").join(exe);
        return crate::platform::win::launch(&exe.to_string_lossy(), args, None);
    }
    let ok = unsafe {
        match id {
            "lock" => LockWorkStation().is_ok(),
            "sleep" => enable_shutdown_privilege() && windows::Win32::System::Power::SetSuspendState(false, false, false),
            "logoff" => !confirm("Oturum kapatılsın mı? Kaydedilmemiş işler kaybolabilir.") || ExitWindowsEx(EWX_LOGOFF, SHTDN_REASON_FLAG_PLANNED).is_ok(),
            "restart" => !confirm("Bilgisayar yeniden başlatılsın mı?") || (enable_shutdown_privilege() && ExitWindowsEx(EWX_REBOOT, SHTDN_REASON_FLAG_PLANNED).is_ok()),
            "shutdown" => !confirm("Bilgisayar kapatılsın mı?") || (enable_shutdown_privilege() && ExitWindowsEx(EWX_SHUTDOWN | EWX_POWEROFF, SHTDN_REASON_FLAG_PLANNED).is_ok()),
            // Windows kendi onayını ve ilerlemesini gösterir.
            "emptybin" => {
                let _ = windows::Win32::UI::Shell::SHEmptyRecycleBinW(None, PCWSTR::null(), 0);
                true
            }
            _ => return Err(format!("Bilinmeyen komut: {id}")),
        }
    };
    if ok { Ok(()) } else { Err("Komut çalıştırılamadı.".into()) }
}

/// Kapatma/uyku için bu sürecin `SeShutdownPrivilege` hakkını açar (her kullanıcıda var, kapalı gelir; Windows'un
/// belgelediği yol). Yalnızca kendi sürecimiz; başka bir şey değişmez.
fn enable_shutdown_privilege() -> bool {
    use windows::Win32::Foundation::{CloseHandle, HANDLE, LUID};
    use windows::Win32::Security::{AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut luid = LUID::default();
        let ok = LookupPrivilegeValueW(None, windows::core::w!("SeShutdownPrivilege"), &mut luid).is_ok() && {
            let tp = TOKEN_PRIVILEGES { PrivilegeCount: 1, Privileges: [LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED }] };
            AdjustTokenPrivileges(token, false, Some(&tp), 0, None, None).is_ok()
        };
        let _ = CloseHandle(token);
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(s: &str) -> String {
        fold(s)
    }

    #[test]
    fn acronyms_match_word_starts() {
        assert!(acronym(&f("Visual Studio Code"), "vsc"));
        assert!(acronym(&f("Visual Studio Code"), "vs"));
        assert!(acronym(&f("Visual Studio 2019"), "vs2"), "rakam öbeği tek baş harf");
        assert!(!acronym(&f("Visual Studio Code"), "v"), "tek harf kısaltma sayılmaz");
        assert!(!acronym(&f("Visual Studio Code"), "vc"));
        assert!(acronym(&f("Microsoft Edge"), "me"));
    }

    #[test]
    fn commands_found_by_name_keyword_or_acronym() {
        let names = |q: &str| matches(&f(q), f).into_iter().map(|m| m.1).collect::<Vec<_>>();
        assert!(names("kilit").contains(&"Kilitle"));
        assert!(names("lock").contains(&"Kilitle"), "İngilizce sözcük");
        assert!(names("bluetooth").contains(&"Ayarlar: Bluetooth ve cihazlar"));
        assert!(names("duvar").contains(&"Ayarlar: Arka plan"));
        assert!(names("wifi").contains(&"Ayarlar: Wi-Fi"));
        assert!(names("güncelleme").contains(&"Ayarlar: Windows Update"));
        assert!(names("ortam değişkenlerini").contains(&"Sistem ortam değişkenlerini düzenle"));
        assert!(names("environment variables").contains(&"Sistem ortam değişkenlerini düzenle"));
        assert!(names("cmd").contains(&"Komut İstemi"));
        assert!(names("taskmgr").contains(&"Görev Yöneticisi"));
        assert!(names("ortam degiskenlerini").contains(&"Sistem ortam değişkenlerini düzenle"));
        assert!(names("x").is_empty() || !names("x").contains(&"Kilitle"));
    }

    #[test]
    fn web_search_prefixes_and_encoding() {
        assert_eq!(url_encode("kedi & köpek"), "kedi+%26+k%C3%B6pek");
        let (name, url, prefixed) = web("yt lo-fi müzik").unwrap();
        assert!(prefixed && name.starts_with("YouTube"));
        assert_eq!(url, "https://www.youtube.com/results?search_query=lo-fi+m%C3%BCzik");
        let (_, url, prefixed) = web("rust dili").unwrap();
        assert!(!prefixed && url.starts_with("https://www.google.com/search?q=rust+dili"));
        assert!(web("yt").is_some_and(|w| !w.2), "önek tek başına genel arama");
        assert!(web("a").is_none());
    }
}
