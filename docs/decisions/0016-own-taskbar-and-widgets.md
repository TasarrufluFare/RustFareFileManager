# 0016. Kendi görev çubuğumuz ve masaüstü widget'ları: ayrı süreç, Windows çubuğu gizlenir
Date: 2026-12-26 · Status: Accepted · Agent: Claude Code (Opus 5.6)

## Context
Kullanıcı Windows arayüzünü adım adım yeniden kurmak istiyor; ilk adım ayarlardan açılan bir görev çubuğu ve medya
denetimi gibi masaüstü widget'ları. Explorer yerinde kalıyor: Başlat menüsü, bildirim alanı ve masaüstü ondan geliyor.

## Decision
- `src/shell/`, aynı exe'nin ayrı süreci: `rustfare.exe --shell <ana pid> <arka plan> <vurgu> <çubuk> <widget bitleri>`. Yerel Win32 +
  Direct2D/DirectWrite; egui yüklenmez. Ana uygulama takılsa da akıcı kalır. Yalnızca bir şey değişince çizer.
- `shell::configure` süreci ana örnekten yönetir: ayar değişince yeniden başlatır, çökerse yeniden açar (dakikada en çok
  3 kez, sonra Windows çubuğu kalır). Ana süreç ölünce kabuk süreci de kapanır.
- Windows görev çubuğu **gizlenir**, değiştirilmez: `ABS_AUTOHIDE` + `SW_HIDE`. Eski durumu `HKCU\Software\RustFare\Shell\WindowsBarState`
  içinde durur; değer varsa kapanışta, çökmede ve bir sonraki açılışta geri yüklenip silinir.
- Çubuk AppBar olarak yer ayırır. Pencereler `RegisterShellHookWindow` iletileriyle izlenir; önizleme DWM küçük resmi; medya
  Windows medya oturumundan (GSMTC). Kanca/enjeksiyon yok (ADR 0004).
- Üçüncü taraf bildirim simgeleri barındırılmaz (Explorer'a enjeksiyon isterdi): ok düğmesi Windows çubuğunu geçici gösterir.
- Widget penceresi z-sırasında masaüstü simgelerini taşıyan pencerenin hemen önünde tutulur; "Masaüstünü göster" o pencereyi
  en öne aldığından "en alt" yetmiyordu.
- Sabitlenenler `%LOCALAPPDATA%\RustFare\taskbar_pins.txt`; dosya yokken Windows'un sabitledikleri okunur.

## Consequences
- Explorer çalışmaya devam eder: bu adım bellek kazandırmaz, küçük bir süreç ekler (~67 MB özel bellek).
- Yok: atlama listeleri, simge rozetleri/ilerleme, birden çok ekranda çubuk, sürükleyerek sıralama.
- Koyu sağ tık menüsü belgelenmemiş `uxtheme` #135'i kullanır; yoksa menü açık renkli olur.
