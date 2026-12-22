//! Güncelleme denetimi (ADR 0014): GitHub'daki son sürümü (Releases API) okur, yeniyse kullanıcı onaylayınca kurulum
//! dosyasını indirir, SHA-256 özetini doğrular ve kurulum programını kendi penceresiyle başlatır. Kurulum programı
//! çalışan Gezgin Fare'yi kendisi nazikçe kapatır. Ağ: Windows'un WinHTTP'si (dış program yok), yalnızca HTTPS.

/// GitHub'daki depo (sahip/ad) ve son sürüm adresi.
pub const REPO: &str = "TasarrufluFare/RustFareFileManager";
/// Bu derlemenin sürümü.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// Bir sürümün güncelleme için gereken bilgileri.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub page: String,
    pub installer_name: String,
    pub installer_url: String,
    /// GitHub'ın verdiği özet (küçük harf onaltılık); yoksa `sha256_url` okunur.
    pub sha256: Option<String>,
    pub sha256_url: Option<String>,
}

/// "v0.2.0" / "0.2.0" → (0, 2, 0). Ön sürüm ekleri ("-beta") ve okunamayanlar `None`.
fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let mut it = v.split('.');
    let n = |s: Option<&str>| s.and_then(|x| x.parse::<u64>().ok());
    let (a, b) = (n(it.next())?, n(it.next())?);
    let c = match it.next() {
        None => 0,
        Some(x) => x.parse::<u64>().ok()?,
    };
    let r = (a, b, c);
    it.next().is_none().then_some(r)
}

/// `latest` sürümü `current`'tan yeni mi?
pub fn is_newer(latest: &str, current: &str) -> bool {
    matches!((parse_version(latest), parse_version(current)), (Some(a), Some(b)) if a > b)
}

/// GitHub `releases/latest` cevabından güncelleme bilgisi. Taslak/ön sürüm ya da kurulum dosyası yoksa hata.
pub fn parse_release(json: &str) -> Result<Release, String> {
    #[derive(serde::Deserialize)]
    struct Asset {
        name: String,
        browser_download_url: String,
        #[serde(default)]
        digest: Option<String>,
    }
    #[derive(serde::Deserialize)]
    struct Raw {
        tag_name: String,
        #[serde(default)]
        body: Option<String>,
        #[serde(default)]
        html_url: String,
        #[serde(default)]
        draft: bool,
        #[serde(default)]
        prerelease: bool,
        #[serde(default)]
        assets: Vec<Asset>,
    }
    let r: Raw = serde_json::from_str(json).map_err(|e| format!("Sürüm bilgisi okunamadı: {e}"))?;
    if r.draft || r.prerelease {
        return Err("Son sürüm bir taslak ya da ön sürüm.".into());
    }
    let inst = r
        .assets
        .iter()
        .find(|a| a.name.starts_with("GezginFare-Setup") && a.name.to_lowercase().ends_with(".exe"))
        .ok_or("Sürümde kurulum dosyası yok.")?;
    let sha_name = format!("{}.sha256", inst.name);
    Ok(Release {
        version: r.tag_name.trim_start_matches(['v', 'V']).to_string(),
        notes: r.body.unwrap_or_default(),
        page: r.html_url,
        installer_name: inst.name.clone(),
        installer_url: inst.browser_download_url.clone(),
        sha256: inst.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).map(str::to_lowercase),
        sha256_url: r.assets.iter().find(|a| a.name == sha_name).map(|a| a.browser_download_url.clone()),
    })
}

/// `.sha256` dosyasındaki ilk sözcük (64 onaltılık karakter), küçük harf.
pub fn digest_from_sha_file(text: &str) -> Option<String> {
    let h = text.split_whitespace().next()?;
    (h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())).then(|| h.to_lowercase())
}

/// SHA-256 (Windows BCrypt), küçük harf onaltılık.
pub fn sha256_hex(data: &[u8]) -> Result<String, String> {
    use windows::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};
    let mut out = [0u8; 32];
    let st = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out) };
    if st.is_err() {
        return Err(format!("SHA-256 hesaplanamadı ({:#x})", st.0));
    }
    Ok(out.iter().map(|b| format!("{b:02x}")).collect())
}

/// Otomatik denetim zamanı geldi mi? Günde en fazla bir kez; saat geri alındıysa yine denetle.
pub fn due(last: Option<i64>, now: i64) -> bool {
    match last {
        None => true,
        Some(l) => now < l || now - l >= 24 * 3600,
    }
}

// ---------------------------------------------------------------------------
// Ağ (WinHTTP)

/// Yalnızca bu adreslerle başlayan istekler yapılır (GitHub'ın indirme yönlendirmelerini Windows kendisi izler).
const ALLOWED: [&str; 2] = ["https://api.github.com/", "https://github.com/"];

/// HTTPS GET; gövdeyi döndürür. `progress(alınan, toplam)` okuma sırasında çağrılır (toplam bilinmiyorsa 0).
fn http_get(url: &str, accept: &str, progress: &dyn Fn(u64, u64)) -> Result<Vec<u8>, String> {
    use windows::core::PCWSTR;
    use windows::Win32::Networking::WinHttp::*;
    if !ALLOWED.iter().any(|a| url.starts_with(a)) {
        return Err(format!("İzin verilmeyen adres: {url}"));
    }
    let rest = &url["https://".len()..];
    let (host, path) = rest.split_once('/').map(|(h, p)| (h, format!("/{p}"))).unwrap_or((rest, "/".into()));
    let w = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (ua, host_w, path_w, verb) = (w("GezginFare-Updater"), w(host), w(&path), w("GET"));
    let headers = w(&format!("Accept: {accept}\r\nX-GitHub-Api-Version: 2022-11-28\r\n"));
    struct H(*mut core::ffi::c_void);
    impl Drop for H {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }
    unsafe {
        let ses = H(WinHttpOpen(PCWSTR(ua.as_ptr()), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0));
        if ses.0.is_null() {
            return Err("Ağ oturumu açılamadı.".into());
        }
        let _ = WinHttpSetTimeouts(ses.0, 10_000, 10_000, 15_000, 30_000);
        let con = H(WinHttpConnect(ses.0, PCWSTR(host_w.as_ptr()), INTERNET_DEFAULT_HTTPS_PORT, 0));
        if con.0.is_null() {
            return Err(format!("{host} adresine bağlanılamadı."));
        }
        let req = H(WinHttpOpenRequest(con.0, PCWSTR(verb.as_ptr()), PCWSTR(path_w.as_ptr()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE));
        if req.0.is_null() {
            return Err("İstek oluşturulamadı.".into());
        }
        WinHttpSendRequest(req.0, Some(&headers[..headers.len() - 1]), None, 0, 0, 0).map_err(|e| format!("İstek gönderilemedi: {}", e.message()))?;
        WinHttpReceiveResponse(req.0, std::ptr::null_mut()).map_err(|e| format!("Cevap alınamadı: {}", e.message()))?;
        let query_num = |flag: u32| -> Option<u64> {
            let mut v = 0u32;
            let mut len = 4u32;
            WinHttpQueryHeaders(req.0, flag | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut v as *mut u32 as *mut _), &mut len, std::ptr::null_mut()).ok()?;
            Some(v as u64)
        };
        let status = query_num(WINHTTP_QUERY_STATUS_CODE).unwrap_or(0);
        if status != 200 {
            return Err(match status {
                404 => "Henüz yayımlanmış bir sürüm yok.".into(),
                403 | 429 => "GitHub şu an çok fazla istek aldı; biraz sonra yeniden deneyin.".into(),
                _ => format!("GitHub cevabı: HTTP {status}"),
            });
        }
        let total = query_num(WINHTTP_QUERY_CONTENT_LENGTH).unwrap_or(0);
        let mut body = Vec::with_capacity(total as usize);
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let mut got = 0u32;
            WinHttpReadData(req.0, buf.as_mut_ptr() as *mut _, buf.len() as u32, &mut got).map_err(|e| format!("İndirme kesildi: {}", e.message()))?;
            if got == 0 {
                break;
            }
            body.extend_from_slice(&buf[..got as usize]);
            progress(body.len() as u64, total);
        }
        if total > 0 && body.len() as u64 != total {
            return Err("İndirme eksik kaldı.".into());
        }
        Ok(body)
    }
}

/// GitHub'daki son sürüm.
pub fn fetch_latest() -> Result<Release, String> {
    let body = http_get(&format!("https://api.github.com/repos/{REPO}/releases/latest"), "application/vnd.github+json", &|_, _| {})?;
    parse_release(&String::from_utf8_lossy(&body))
}

/// Kurulum dosyasını indirir, SHA-256 özetini doğrular ve `%LOCALAPPDATA%\RustFare\updates` içine yazar.
/// Özet bulunamazsa ya da tutmazsa dosya yazılmaz.
pub fn download_verified(r: &Release, progress: &dyn Fn(u64, u64)) -> Result<std::path::PathBuf, String> {
    let expected = match (&r.sha256, &r.sha256_url) {
        (Some(d), _) => d.clone(),
        (None, Some(u)) => digest_from_sha_file(&String::from_utf8_lossy(&http_get(u, "application/octet-stream", &|_, _| {})?)).ok_or("Özet dosyası okunamadı.")?,
        (None, None) => return Err("Sürümün SHA-256 özeti yok; güvenlik için kurulmadı.".into()),
    };
    let data = http_get(&r.installer_url, "application/octet-stream", progress)?;
    let got = sha256_hex(&data)?;
    if got != expected {
        return Err("İndirilen dosyanın özeti tutmuyor; güvenlik için kurulmadı.".into());
    }
    let name = std::path::Path::new(&r.installer_name).file_name().ok_or("Geçersiz dosya adı.")?.to_os_string();
    let dir = dirs::data_local_dir().ok_or("Yerel uygulama klasörü bulunamadı.")?.join("RustFare").join("updates");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(name);
    std::fs::write(&path, data).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Kurulum programını kendi penceresiyle başlatır; çalışan Gezgin Fare'yi kurulum programı kapatır.
pub fn launch_installer(path: &std::path::Path) -> Result<(), String> {
    super::win::open(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_numerically() {
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(is_newer("0.10.0", "0.9.9"), "sayısal, metin değil");
        assert!(is_newer("1.0.0", "0.99.0"));
        assert!(!is_newer("v0.2.0", "0.2.0"));
        assert!(!is_newer("0.1.9", "0.2.0"));
        assert!(!is_newer("abc", "0.1.0"), "okunamayan sürüm yeni sayılmaz");
        assert!(!is_newer("0.3.0-beta", "0.2.0"), "ön sürümler önerilmez");
    }

    const SAMPLE: &str = r#"{
        "tag_name": "v0.2.0", "name": "Gezgin Fare 0.2.0", "html_url": "https://github.com/TasarrufluFare/RustFareFileManager/releases/tag/v0.2.0",
        "body": "Yenilikler", "draft": false, "prerelease": false,
        "assets": [
            {"name": "GezginFare-Setup-0.2.0.exe.sha256", "size": 64, "browser_download_url": "https://github.com/x/y/releases/download/v0.2.0/GezginFare-Setup-0.2.0.exe.sha256"},
            {"name": "GezginFare-Setup-0.2.0.exe", "size": 9900000, "digest": "sha256:ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef0123456789",
             "browser_download_url": "https://github.com/x/y/releases/download/v0.2.0/GezginFare-Setup-0.2.0.exe"}
        ]
    }"#;

    #[test]
    fn release_json_picks_the_installer_and_its_digest() {
        let r = parse_release(SAMPLE).unwrap();
        assert_eq!(r.version, "0.2.0");
        assert_eq!(r.installer_name, "GezginFare-Setup-0.2.0.exe");
        assert!(r.installer_url.ends_with("/GezginFare-Setup-0.2.0.exe"));
        assert_eq!(r.sha256.as_deref(), Some("abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789"), "küçük harfe çevrilir");
        assert!(r.sha256_url.as_deref().is_some_and(|u| u.ends_with(".sha256")));
        assert!(parse_release(r#"{"tag_name":"v9","assets":[]}"#).is_err(), "kurulum dosyası olmayan sürüm reddedilir");
        assert!(parse_release(&SAMPLE.replace("\"prerelease\": false", "\"prerelease\": true")).is_err());
    }

    #[test]
    fn sha_file_first_token_is_the_digest() {
        let h = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789ABCDEF";
        assert_eq!(digest_from_sha_file(&format!("{h}  GezginFare-Setup-0.2.0.exe\r\n")).as_deref(), Some(h.to_lowercase().as_str()));
        assert_eq!(digest_from_sha_file("kısa"), None);
    }

    #[test]
    fn sha256_matches_known_vectors() {
        assert_eq!(sha256_hex(b"").unwrap(), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    /// Gerçek ağ: GitHub'a WinHTTP ile ulaşır. Elle: `cargo test update::tests::live_latest -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_latest() {
        eprintln!("{:?}", fetch_latest());
    }

    /// Gerçek ağ, uçtan uca (kurulum programını başlatmadan): son sürümü bulur, indirir, özeti doğrular, dosyayı siler.
    /// Elle: `cargo test update::tests::live_download_verifies -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_download_verifies() {
        let r = fetch_latest().expect("son sürüm");
        let path = download_verified(&r, &|_, _| {}).expect("indirme ve özet doğrulama");
        let len = std::fs::metadata(&path).unwrap().len();
        eprintln!("{} {} bayt, özet doğrulandı: {}", r.version, len, path.display());
        assert!(len > 1_000_000);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn disallowed_hosts_are_refused_before_any_request() {
        assert!(http_get("http://api.github.com/x", "*/*", &|_, _| {}).is_err(), "düz HTTP yok");
        assert!(http_get("https://example.com/x", "*/*", &|_, _| {}).unwrap_err().contains("İzin verilmeyen"));
    }

    #[test]
    fn automatic_check_at_most_once_a_day() {
        let day = 24 * 3600;
        assert!(due(None, 1_000_000));
        assert!(!due(Some(1_000_000), 1_000_000 + day - 1));
        assert!(due(Some(1_000_000), 1_000_000 + day));
        assert!(due(Some(2_000_000), 1_000_000), "saat geri alındıysa yine denetle");
    }
}
