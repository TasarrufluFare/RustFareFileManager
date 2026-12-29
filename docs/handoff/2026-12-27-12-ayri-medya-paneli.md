# 2026-12-27-12 Ayrı medya paneli

Agent: Codex · Branch: main · Son commit: ab395d8

## Yapılan

- Yatay ve dikey dock’a ayrı medya düğmesi eklendi. Medya paneli oturumun kapağını, parça adını, sanatçısını, ilerlemesini ve desteklenen oynatma denetimlerini gösterir.
- Sistem sesi hoparlör panelinde, takvim ve bildirimler saat panelinde. Medya için mevcut oturum izleyicisi kullanılıyor.
- `cargo build` başarılı. Tam testte 110 geçti, 8 atlandı. Bilinen dizin hız testi ve kayıt defteri erişimine takılan üç test başarısız oldu.
- `dist/GezginFare-Setup-0.2.1.exe` yeniden oluşturuldu ve gömülü uygulama güncel release derlemesiyle eşleşti.

## Devam eden

- Spotify ve Firefox oturumlarıyla canlı medya paneli doğrulaması yapılmadı.

## Sıradaki adım

- Kurulu uygulamada müzik düğmesinden paneli açarak kapağı ve oturum denetimlerini doğrula.

## Açık sorular

- Yok.

## Dokunulan dosyalar

- `src/shell/bar.rs`, `center.rs`, `mod.rs`, `panel.rs`, `pop.rs`, ADR 0037 ve bu devir notu.
