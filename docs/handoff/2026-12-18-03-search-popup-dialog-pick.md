# 2026-12-18-03 Arama penceresi ve iletişim kutusu seçim kipi
Agent: Claude Code (Opus 5.5) · Branch: perf/gpu-resources · Plan: docs/plans/2026-12-18-search-popup-dialog-pick.md

## Yapılan
- ADR 0002 (GPU hedefleri), 0003 (ölçüm: OpenGL + varsayılan GPU kalır), 0004 (arama/seçim kipi, antivirüs sınırı).
- `bench/idle_bench.ps1`; ölçümler `docs/BENCHMARK.md` §4.
- Ayarlar > Diğer uygulamalarla tümleşme: "Windows araması yerine…" (+ konum), "Aç/Kaydet … Gezgin Fare'de seç". İkisi varsayılan kapalı.
- `gui/search_popup.rs` (ikinci viewport), `shellwatch` SearchHost.exe algılama + UIA metin + seçim kipi, `win::{bring_to_front, find_own_window, work_area_at_cursor, window_exists, taskbar_search_mode, set_taskbar_search_mode}`.
- Doğrulanan: arama penceresi ana pencere açıkken ve tepsideyken açılıyor ve öne geliyor; seçim kipi gerçek bir Aç penceresine tek ve çoklu dosya gönderiyor (geçici tetikleyicilerle, sonra silindi). Boşta CPU değişmedi.

## Doğrulanmayan (kullanıcı denemeli)
- Win+S / görev çubuğu tıklamasının `SearchHost.exe` olarak yakalanması ve yazılı metnin aktarılması (tuş gönderen deneme bu ortamda kesildi).
- Başlat menüsünde yazınca yakalanma.
- Görev çubuğu "yalnızca simge" geçişi (kullanıcının görev çubuğunu değiştireceği için canlı denenmedi).
- Arama penceresinde odak kaybıyla kapanma, Enter/Ctrl+Enter.

## Sıradaki adım
- Kullanıcı ayarları açıp Win+S ile dener; sorun varsa `RUSTFARE_*` günlüğü yerine kısa bir hata ayıklama oturumu.

## Açık sorular
- `docs/log/chat.md` git'e girsin mi?
