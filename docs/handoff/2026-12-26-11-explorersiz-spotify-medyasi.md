# 2026-12-26-11 Explorer'sız Spotify medya bilgisi

Agent: Codex · Branch: main · Son commit: ab395d8

## Yapılan
- Explorer kapalıyken doğrudan GSMTC `RequestAsync` denemesi `0x80040154` verdi. Core Audio aynı oturumda dokuz ses oturumu buldu ve Spotify’a ait bir oturumu tanıdı. Spotify deneme anında çalmıyordu.
- Medya işçisi GSMTC açılamadığında artık kapanmıyor. Beş saniyede bir yeniden bağlanmayı deniyor. Arada Spotify için Core Audio ve pencere başlığını kullanarak iki medya görünümünü güncelliyor.
- Yedek kaynak oynatma komutları, kapak ve süre sağlamıyor. Diğer uygulamalara özgü yedek parça bilgisi eklenmedi. Karar ADR 0025’te.
- Çalışma sırasında kullanılan geçici ses oturumu örneğinin kaynak dosyası kaldırıldı. `cargo build` geçti ve `target/debug/rustfare.exe` güncellendi.
- Başlık ayrıştırma testi geçti. Genel sonuç 104 geçti, 8 atlandı. Bilinen hız testi ve erişimi reddedilen üç kayıt defteri testi başarısız oldu.

## Devam eden
- Spotify çalarken Explorer kapalı kullanıcı masaüstünde widget ve görev çubuğunun yeni derlemeyle doğrulanması bekleniyor.

## Sıradaki adım
- Önce widget’ın Spotify parça ve sanatçısını gösterdiğini doğrula, ardından sürüm paketini güncelle.

## Açık sorular
- Spotify pencere başlığı, kullanıcının çaldığı parçada beklenen sanatçı ve parça düzeninde mi?

## Dokunulan dosyalar
- `src/shell/{apps,bar,mod,sys,widgets}.rs`, ADR 0025 ve bu devir notu.
