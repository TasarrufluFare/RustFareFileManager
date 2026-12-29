# 2026-12-26-14 Hafif görev çubuğu ve medya olayları

Agent: Codex · Branch: main · Son commit: ab395d8

## Yapılan
- Explorer’ı çalışır tutup Windows görev çubuğunu gizleyen mevcut varsayılan kip korundu. Explorer’sız masaüstü ayarında ortak medya kapağı ve denetimleri için Explorer’ın gerekli olduğu belirtildi.
- Direct2D yazılım hedefi kullanıldı. Aynı gizli masaüstünde çubuk ve medya widget’ı açıkken özel bellek önceki sürüm paketinde 68,67 MiB, yeni sürüm paketinde 16,43 MiB ölçüldü. Tek değişkenli debug denemesi 70,09’dan 17,59 MiB’ye indi.
- Sağlıklı GSMTC bağlantısında medya işçisi olay bekliyor. Abonelik veya bağlantı hatasında zamanlı okuma var. İki yüzey kapak piksellerini paylaşıyor. Medya kullanılmayan widget yapılandırması medya işçisi başlatmıyor.
- Derleme geçti, 104 test geçti, 8 atlandı. Bilinen hız testi ve erişimi reddedilen üç kayıt defteri testi başarısız oldu.
- `dist/GezginFare-Setup-0.2.1.exe` yeniden oluşturuldu. Kurulum yapılmadı.

## Devam eden
- Gizli masaüstündeki bellek ölçümü açık uygulamaları, aktif oynatmayı ve Başlat panelini kapsamıyor. Gerçek kullanıcı oturumunda Smooth ile yan yana ölçüm yapılmadı.

## Sıradaki adım
- Görünür kullanıcı masaüstünde Firefox/YouTube ve Spotify çalarken medya olaylarını, kapakları ve kontrolleri doğrula ve aynı yapılandırmayla özel belleği ölç.

## Açık sorular
- Yok.

## Dokunulan dosyalar
- `src/shell/{gfx,mod,sys,widgets}.rs`, `src/gui/settings_ui.rs`, ADR 0026, `docs/BENCHMARK.md` ve bu devir notu.
