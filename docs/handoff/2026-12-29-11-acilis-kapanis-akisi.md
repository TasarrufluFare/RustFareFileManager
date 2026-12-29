# 2026-12-29-11 Açılış ve kapanış akışı

Agent: Codex · Branch: main · Son commit: e13f679

## Yapılan

- Gezgin Ara ilk görünme ve yeniden akma sırasını düzelttim: pencere gizli oluşturuluyor, önceki kapanış görüntüsüyle GPU açılışı oynatılıyor.
- Başlat paneli açılışı gizli konumlandırılıyor; tüm kapanma yolları simgeye doğru GPU akışı kullanıyor.
- GPU görüntüsü henüz yokken normal açılış kullanılıyor.
- Hedefli 8 test ve `cargo build` geçti. Kurulum `dist/GezginFare-Acilis-Kapanis-Onizleme-Setup.exe` olarak üretildi.

## Devam eden (yarım kalan, nerede kaldı)

- Gerçek görev çubuğunda animasyonlar görsel olarak doğrulanmadı.
- Tam testte 137 geçti, 8 atlandı, 4 başarısız: üç kayıt defteri erişim engeli ve bilinen debug hız sınırı.

## Sıradaki adım (tek, net)

- Önizleme kurulumuyla büyüteç ve Başlat düğmelerini art arda açıp kapatarak görsel doğrulama yap.

## Açık sorular (kullanıcıya)

- Yok.

## Dokunulan dosyalar

- src/gui/search_popup.rs
- src/shell/search_flow.rs
- src/shell/mod.rs
- src/shell/panel.rs
- docs/decisions/0057-acilis-onbellegi-ve-kapanis-akisi.md
