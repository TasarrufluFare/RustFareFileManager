# 2026-12-27-09 Dock yerleşimi ve animasyon

Agent: Codex · Branch: main · Son commit: ab395d8

## Yapılan

- Smooth v0.6.0’ın gruplu yerleşim, uygulama taşması ve hareket tercihi fikirleri Gezgin Fare’nin mevcut Direct2D kodunda uygulandı.
- Dikey dock’ta Başlat ve Gezgin Ara üstte, sistem düğmeleri altta. Taşan uygulamalara sayfa düğmesiyle veya uygulama alanında fare tekerleğiyle erişiliyor. Dikey saat, ses ve masaüstü göstergeleri hizalandı.
- Başlat, bildirim ve küçük paneller dock tarafına göre kayıyor. Tıklama, ses kaydırıcısı ve tepsi menüsü konumları çizilen koordinatları kullanıyor. Windows’ta animasyonlar kapatıldığında geçişler atlanıyor. Hareket kareleri zamanlayıcıyla isteniyor.
- `cargo build` geçti. `cargo test shell::` sonucu 29 geçti ve 1 atlandı. Tam test paketi 110 geçti, 8 atlandı ve 4 bilinen başarısızlıkla bitti. Bir dizin hız testi süre sınırını aştı, üç kayıt defteri testinde erişim engellendi.

## Devam eden

- Yeni düzenin gerçek kullanıcı oturumunda görsel doğrulaması ve işlemci/bellek ölçümü yapılmadı. Önceki tepsi kayıt sorununun durumu 07 numaralı notta.

## Sıradaki adım

- Görsel doğrulamada kısa dikey dock’ta sayfalama, dört kenarda panel açılışı ve Windows animasyon tercihini dene.

## Açık sorular

- Yok.

## Dokunulan dosyalar

- `src/shell/bar.rs`, `src/shell/gfx.rs`, `src/shell/mod.rs`, `src/shell/panel.rs` ve `src/shell/pop.rs`. ADR 0035 ve bu devir notu.
