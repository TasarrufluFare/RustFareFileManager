# 0012. rustyfiles ve Flow Launcher'dan özellikler
Date: 2026-12-21 · Status: Accepted · Agent: Claude Code (Opus 5.5)

## Context
Kullanıcı, incelenen iki açık kaynak projeden (rustyfiles: MIT, Rust; Flow Launcher: MIT, C#) seçilen özelliklerin
eklenmesini istedi. Sınır: ADR 0004 (kanca, enjeksiyon, süreç öldürme yok) ve mümkünse yeni bağımlılık yok.

## Decision
- **Varsayılan dosya yöneticisi yedeği:** ilk etkinleştirmede önceki `Directory\shell`, `Drive\shell` ve Win+E
  başlatıcı değerleri `Software\Classes\RustFare.DefaultFmBackup` altına yazılır; kapatınca birebir geri gelir.
- **Kutu sessizce kalıcı silmesin:** kutusu olmayan sürücü (ağ, çıkarılabilir), kapalı kutu ya da kutudan büyük öğe
  silinmez; Shift+Delete önerilir (`fastrecycle::bin_refuses`).
- **Yapıştırınca dosya:** panoda dosya yoksa görüntü PNG, metin TXT olarak klasöre (WIC, `platform::imaging`).
- **Görüntü dönüştürme:** sağ tık → PNG/JPEG/BMP/TIFF/GIF (WIC; okuma Windows'un tanıdığı her biçim).
- **Arşivler:** ZIP/7z/RAR/tar/gz/bz2/xz çift tıklayınca `Loc::Shell` ile klasör gibi açılır (Windows 11 kabuğu);
  "Tümünü ayıkla" ZIP dışında Windows'un `System32\tar.exe`'siyle (libarchive). Ayar: "Arşivleri klasör gibi aç".
  rustyfiles'ın kendi RAR motoru (`rarchive`) ve ISO/UDF desteği alınmadı.
- **Hızlı önizleme:** seçili öğede Space; büyük küçük resim (1024 px) ya da metin; Esc/Space/dışına tık kapatır.
- **Bölünmüş görünüm ve karşılaştırma:** Ctrl+Shift+S ya da Görünüm → Göster (F3 zaten Ara); iki sekme yan yana, tıklanan bölme etkin.
  "İki klasörü karşılaştır" farklı/eksik öğeleri iki tarafta seçer (`fsops::compare_lists`, 2 sn zaman toleransı).
- **Gezgin Ara komutları** (Flow Launcher): sistem komutları (kilitle, uyku, oturumu kapat, yeniden başlat, kapat —
  son üçü onay ister; `SeShutdownPrivilege` yalnızca kendi sürecimizde açılır), 27 Windows Ayarları sayfası,
  web araması (`g`, `yt`, `w`, `b` önekleri; öneksiz Google en sonda), kısaltma eşleşmesi ("vsc").

## Consequences
- Yeni crate bağımlılığı yok; yeni `windows` özellikleri: Graphics_Imaging, System_Shutdown, System_Power.
- RAR açma/ayıklama gerçek bir RAR dosyasıyla denenmedi (bu makinede RAR oluşturacak araç yok).
- Uyku, kapatma ve yeniden başlatma komutları denenmedi (makineyi kapatırdı); yalnızca eşleşme testleri var.
- Testler: 56 geçer / 1 başarısız (bilinen hız testi) / 5 atlanır.
