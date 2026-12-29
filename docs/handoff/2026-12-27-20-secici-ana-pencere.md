# 2026-12-27-20 Dosya seçici ana pencerenin kendisi oldu

Agent: Claude Opus 5.6 · Branch: main · Son commit: ab395d8

## Yapılan
- Seçicinin ayrı listesi kaldırıldı; ana pencerenin sekmesi ve çizim kodu kullanılıyor (ADR 0044). İndirilenler artık kendi görünümüyle, klasörleriyle açılıyor.
- `app.rs`: `poll_tab` ve `wheel_view` ayrıldı, `handle_arrows` tuş listesi alıyor, dosya sistemi olayları seçicinin sekmesine de iletiliyor.
- Görünmez masaüstünde Kristal, Klasik, klasör seçme ve Giriş görüntülendi; oklar, Enter, Backspace, Esc, Ctrl+A ve arama klavye olaylarıyla denendi. Geçici test, `winit` bağımlılığı ve örnek klasör kaldırıldı.
- Test: 123 geçti / 1 başarısız (bilinen hız testi) / 8 atlandı.

## Devam eden
- Gerçek programla denenmedi: yeni arayüz, fareyle seçim, menüler ve iletişim kutuları.
- Commit yok.

## Sıradaki adım
- `dist/GezginFare-Setup-0.2.1.exe` paketini kurup Claude → Add files ile İndirilenler'de dene.

## Açık sorular
- Kaydetme pencereleri de istenir mi?

## Dokunulan dosyalar
- `src/gui/picker.rs`, `src/gui/app.rs`, `src/gui/ui.rs`, `src/gui/views.rs`, ADR 0044, `AGENTS.md`, `CONTEXT.md`, `README.md`, bu not.
