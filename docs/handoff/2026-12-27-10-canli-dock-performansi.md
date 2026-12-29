# 2026-12-27-10 Canlı dock performansı

Agent: Codex · Branch: main · Son commit: ab395d8

## Yapılan

- Sol dock 1920×1080 canlı Windows oturumunda release ölçüm kopyasıyla açıldı. Başlat ve bildirim panelleri beşer kez ölçüldü. Kısa dock’ta sayfa düğmesiyle geçiş, tekerlekle dönüş ve boşta kare zamanlayıcısının kapandığı doğrulandı.
- Kare zamanlayıcısı hareket süresince bir kez kuruluyor ve 15 ms istiyor. Çizim aralığı medyanı 30 ms’den 15 ms’ye, 95. yüzdelik 32 ms’den 26 ms’ye indi. Özel bellek boşta 14,85’ten 15,04 MiB’ye geldi. Başlat açıkken 25,97 MiB ölçüldü.
- Smooth bu makinede çalıştırılmadı. Geliştiricisinin tek 1080p ekran için yayımladığı 25 MB boşta ve 36 MB Başlat açık değerleri rapora referans olarak eklendi.
- `cargo build --release` ve `cargo build` başarılı. Tam testte 110 geçti, 8 atlandı. Bilinen dizin hız testi ile kayıt defterine erişemeyen üç test başarısız oldu.

## Devam eden

- Canlı ölçüm test kopyasında mevcut Windows görev çubuğuna ve tepsi sahibine dokunulmadı. Aynı donanımda gerçek Smooth karşılaştırması yapılmadı. Tepsi sorununa ilişkin son ayrı doğrulama 07 numaralı notta.

## Sıradaki adım

- Aynı makine kıyası gerektiğinde iki programı aynı izole Windows ortamında, aynı ekran ve etkin özelliklerle ölç.

## Açık sorular

- Yok.

## Dokunulan dosyalar

- `src/shell/mod.rs`, `docs/BENCHMARK.md`, ADR 0036 ve bu devir notu. Ham izler ve geçici ölçüm kodu Git tarafından izlenmeyen `target/dock-live-*.log` ve `target/dock-measure-harness.rs` dosyalarında.
