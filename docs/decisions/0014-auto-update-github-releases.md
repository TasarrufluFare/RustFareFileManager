# 0014. Güncelleme denetimi: GitHub Releases + onaylı kurulum
Date: 2026-12-22 · Status: Accepted · Agent: Claude Code (Opus 5.5)

## Context
Kullanıcı: "Otomatik update denetleme getir, ayarlar menüsüne ekstra bi versiyon paneli ekle, … githubda yeni release
varsa yüklensin mi diye sorsun, kullanıcı yükle derse yeni sürümü kursun." Sonra: "github release kullanalım."
Önceden sürüm hep 0.1.0'dı, kurulum dosyası depoda `releases/` klasöründeydi, GitHub Release ve etiket yoktu.
Kısıt: ADR 0004 (antivirüs). İnternetten exe indirip çalıştırmak antivirüslerin "indirici" sezgisine yakındır.

## Decision
- **Yayımlama:** `release.ps1 <sürüm>`: `Cargo.toml` + kurulum crate'inde sürümü yazar, `build_setup.ps1`, SHA-256,
  commit + `v<sürüm>` etiketi + push, `gh release create` (kurulum dosyası + `.sha256`). Depodaki `releases/*.exe`
  kaldırıldı; README "son sürüm" sayfasına bağlanır.
- **Denetim (`platform::update`):** `https://api.github.com/repos/<depo>/releases/latest`, Windows WinHTTP (dış
  program yok, yalnızca HTTPS; istekler yalnızca `api.github.com` ve `github.com` ile başlar, GitHub'ın indirme
  yönlendirmesini Windows izler). Taslak/ön sürüm ve kurulum dosyası olmayan sürüm yok sayılır; sürüm sayısal karşılaştırılır.
- **Kurulum yalnızca onayla:** "Yükle" → indir → SHA-256 (Windows BCrypt) GitHub'ın varlık özetiyle ya da `.sha256`
  dosyasıyla karşılaştır → tutarsa `%LOCALAPPDATA%\RustFare\updates\` içine yaz ve kurulum programını kendi penceresiyle
  aç (sessiz kurulum yok). Kurulum programı çalışan Gezgin Fare'yi kendisi nazikçe kapatır (`close_running`).
- **Arayüz:** Ayarlar → Sürüm sekmesi (kurulu sürüm, son denetim, "Güncellemeleri denetle", "Açılışta otomatik denetle"
  — varsayılan açık, günde en fazla bir kez); açılış denetimi yeni sürüm bulursa "Güncelleme var" penceresi.
- Yeni bağımlılık: `serde_json` (GitHub cevabı). Yeni `windows` özellikleri: Networking_WinHttp, Security_Cryptography.

## Consequences
- Güncelleme denetimi 0.2.0 ile başlar; 0.1.0 kurulu olanlar bir kez elle güncellemeli.
- İmzasız bir programın exe indirip çalıştırması bazı antivirüslerde yanlış alarm riski taşır; risk yalnızca kullanıcı
  tıklamasıyla kurulum, sabit HTTPS adresi ve özet doğrulamasıyla azaltıldı, sıfırlanmadı. Kalıcı çözüm kod imzalama.
- GitHub API'nin kimliksiz sınırı (saatte 60 istek / IP) günde bir denetim için fazlasıyla yeter.
