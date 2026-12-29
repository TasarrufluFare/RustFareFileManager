# 2026-12-27-19 Dosya seçici Gezgin Fare görünümünde

Agent: Claude Opus 5.6 · Branch: main · Son commit: ab395d8

## Yapılan
- Seçici ana pencerenin düzenine ve çizim koduna geçirildi (ADR 0043).
- Sütun başlığından sıralama ve yenile düğmesi eklendi.
- Kristal (kullanıcının ayarlarının kopyası) ve Klasik açık görünüm, görünmez masaüstünde alınan ekran görüntüleriyle denetlendi. Bunun için yazılan geçici test ve `winit` bağımlılığı kaldırıldı.
- Test: 123 geçti / 1 başarısız (bilinen hız testi) / 8 atlandı.

## Devam eden
- Gerçek programla denenmedi: titremenin bitmesi, odağın arama kutusuna gelmesi, tepsiden açılma, yönetici programlar, UWP seçicileri.
- Commit yok.

## Sıradaki adım
- `dist/GezginFare-Setup-0.2.1.exe` paketini kurup Claude → Add files ile dene.

## Açık sorular
- Kaydetme pencereleri de istenir mi?

## Dokunulan dosyalar
- `src/gui/picker.rs`, `src/gui/ui.rs`, `src/gui/views.rs`, `src/gui/search_popup.rs`, `src/gui/settings_ui.rs`, ADR 0043, `AGENTS.md`, `CONTEXT.md`, `README.md`, bu not.
