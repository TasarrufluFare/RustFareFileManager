# 2026-12-26-08 Geri yüklemeden sonra pencerenin çizimi

Agent: Codex · Branch: main · Son commit: ab395d8

## Yapılan
- Kullanıcı oturumundaki tanı kaydında aynı pencere üç kez küçültülüp geri getirildi. Her tıklama kabul edildi, geri yükleme isteği kuyruğa alındı ve yaklaşık 85 ms sonra pencere açık, görünür, odakta ve üstte bildirildi. Önizleme açılması bu durumları değiştirmedi. Kullanıcı, görüntünün önizleme açılana kadar gelmediğini bildirdi.
- Geri yükleme isteyen odak işçisi, pencere açık ve üstteyse bir kez zamanuyumsuz çizim isteği gönderiyor. Geçici tanı kaydı çizim isteğinin sonucunu ve pencere sınırlarını da yazıyor. Karar ADR 0023’te.
- `cargo build` geçti. Güncel deneme sürümü `target/debug/rustfare.exe` yolunda.
- `cargo test` sonucunda 102 geçti, 8 atlandı, 5 başarısız oldu. Bilinen hız testi, erişim reddedilen üç kayıt defteri testi ve tek başına tekrar çalıştırıldığında geçen `type_names_and_icons` başarısız oldu.

## Devam eden
- Yeniden çizim denemesi Spotify ve Claude ile canlı doğrulamayı bekliyor.
- Yeni günlük aynı pencere için dört çizim isteğinin de kabul edildiğini gösteriyor. Bu dört denemede önizleme kaydı yok. Görüntünün ekranda belirdiği kullanıcı tarafından henüz doğrulanmadı.

## Sıradaki adım
- Spotify küçültüldükten sonra önizlemeye gitmeden simgeye bir kez tıkla ve yeni kayıttaki `redraw requested` satırını kullanıcı gözlemiyle karşılaştır.

## Açık sorular
- Tek tıklama artık görüntüyü geri getiriyor mu?

## Dokunulan dosyalar
- `src/shell/focus.rs`, ADR 0023 ve bu devir notu.
