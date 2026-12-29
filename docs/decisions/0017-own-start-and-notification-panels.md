# 0017. Kendi Başlat ve bildirim panellerimiz
Date: 2026-12-26 · Status: Accepted · Agent: Claude Code (Opus 5.6)

## Context
ADR 0016'da Başlat menüsü ve bildirim merkezi Windows'unki olarak bırakılmıştı. Kullanıcı ikisinin de Gezgin Fare'nin
kendi panelleri olmasını istedi. Ayrıca çubuktaki simgeler tırtıklıydı.

## Decision
- İki panel de kabuk sürecinde, çubukla aynı çizim katmanıyla: `start` (arama, sabitlenenler, bütün uygulamalar, klasörler, güç)
  ve `center` (takvim, Wi-Fi/Bluetooth, ses, bildirimler). Ortak kısım `panel`.
- Bildirimler `UserNotificationListener` ile okunur (`notes`). Paketsiz programa değişiklik olayı gelmediği için 5 saniyede bir yoklanır.
- Simgeler kabuktan 48 (büyük ölçekte 256) piksel istenir, küçültmeyi alan ortalamasıyla biz yaparız: kabuk 26 pikseli kaba
  küçültüyordu. 256 hep istenmez; o boyutu olmayan simgeler çerçevenin ortasında minicik geliyor.
- Başlat'ın sabitlenenleri `%LOCALAPPDATA%\RustFare\start_pins.txt`; dosya yokken görev çubuğundakiler.

## Consequences
- **Windows tuşu hâlâ Windows Başlat'ını açar.** `on_foreground` öne gelen `StartMenuExperienceHost`u bekliyor, oysa tuşa
  basınca öne `SearchApp` geliyor (ölçüldü). Üstelik Windows Başlat'ının içine tıklanınca olay geç tetiklenip bizim panel onun
  yanında açılabiliyor; bu durumda panel öne geçemediği için dışarı tıklayınca kapanmıyor. Kullanıcı şimdilik düzeltilmesini istemedi.
- Köşede beliren bildirim kutuları ve Win+A Windows'undur.
- Bildirime tıklamak uygulamayı açar, bildirimin kendi eylemini çalıştırmaz (Windows bu bilgiyi vermiyor).
