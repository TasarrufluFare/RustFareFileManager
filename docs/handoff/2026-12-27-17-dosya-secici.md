# 2026-12-27-17 Dosya seçici

Agent: Claude Opus 5.6 · Branch: main · Son commit: ab395d8

## Yapılan
- Dosya açma ve klasör seçme pencerelerinin yerine Gezgin Fare seçim kipi geçiyor (ADR 0041). Ayar: "Programların dosya açma penceresi yerine Gezgin Fare'yi kullan" (`dialog_pick`, varsayılan kapalı; bu kullanıcıda açık).
- `cargo build` uyarısız. Testler üç grupta koşuldu: 121 geçti, 1 başarısız (bilinen `query_speed_on_one_million_names`), 8 atlandı.
- Testler gerçek Windows pencerelerini görünmez bir masaüstünde sürüyor: tek, çoklu (farklı klasörlerden), klasör, iptal ve bekçinin pencereyi geri göstermesi.

## Devam eden
- Uçtan uca akış denenmedi: Claude ya da başka gerçek program, gizleme/öne gelme sırası, seçim şeridinin görünümü, tepsiden açılma, yönetici programlar, UWP seçicileri.
- Kurulum paketi üretildi (`dist/GezginFare-Setup-0.2.1.exe`, sürüm numarası aynı) ama henüz kurulmadı; commit yok.

## Sıradaki adım
- Paketi kurup Claude → Add files ile dene. Seçici açılmazsa pencerenin sınıfına ve `pick::shape` sonucuna bak.

## Açık sorular
- Kaydetme pencereleri de istenir mi?

## Dokunulan dosyalar
- Yeni: `src/platform/pick.rs`, `src/platform/pick_tests.rs`, `src/gui/picker.rs`, ADR 0041, bu not.
- Değişen: `src/platform/shellwatch.rs`, `src/platform/win.rs` (kullanılmayan `window_exists` silindi), `src/platform/mod.rs`, `src/gui/app.rs`, `src/gui/mod.rs`, `src/gui/settings_ui.rs`, `src/main.rs`, `AGENTS.md`, `CONTEXT.md`, `README.md`.
