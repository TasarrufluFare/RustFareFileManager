# 2026-12-27-18 Arama öncelikli dosya seçici

Agent: Claude Opus 5.6 · Branch: main · Son commit: ab395d8

## Yapılan
- Kullanıcı 0041'in çalıştığını doğruladı; Windows penceresinin bir an görünmesini ve tasarımı değiştirmemizi istedi (ADR 0042).
- Seçici artık ayrı, arama öncelikli bir pencere. Son dosyanın alındığı klasörde açılıyor.
- Windows penceresi ekrana gelmeden saydam yapılıyor.
- Görünüm, görünmez masaüstünde alınan ekran görüntüleriyle denetlendi (örnek temayla).

## Devam eden
- Yeni sürüm gerçek programla denenmedi: titremenin tümüyle bitmesi, odağın arama kutusuna gelmesi, tepsiden açılma, yönetici programlar, UWP seçicileri.
- Commit yok.

## Sıradaki adım
- `dist/GezginFare-Setup-0.2.1.exe` paketini kurup Claude → Add files ile dene.

## Açık sorular
- Kaydetme pencereleri de istenir mi?

## Dokunulan dosyalar
- `src/gui/picker.rs`, `src/gui/app.rs`, `src/gui/search_popup.rs`, `src/gui/settings_ui.rs`, `src/platform/pick.rs`, `src/platform/pick_tests.rs`, `src/platform/shellwatch.rs`, ADR 0042, `AGENTS.md`, `CONTEXT.md`, `README.md`, bu not.
