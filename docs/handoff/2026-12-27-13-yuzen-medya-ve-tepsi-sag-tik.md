# 2026-12-27-13 Yüzen medya paneli ve tepsi sağ tık

Agent: Codex · Branch: main · Son commit: ab395d8

## Yapılan

- Medya paneli bağımsız pencereye ayrıldı. Başlıktan taşınır, çarpı veya dock düğmesiyle kapanır. Konum yeniden açılış için kaydedilir.
- Gizli simgeler sağ tıklamasında v4 ve eski Shell bildirimleri ayrıldı. Açılır kutunun bağlam menüsüne odak devri korunuyor. Bildirim iletisi reddedilirse mevcut tepsi günlüğüne hata yazılıyor.
- Sağ tık hedefindeki Win32 pencere kuyruğunda iki kayıt biçimi test edildi. Debug ve release derlemeleri geçti. `dist/GezginFare-Setup-0.2.1.exe` yeniden oluşturuldu ve paket içeriği doğrulandı.

## Devam eden

- OpenRGB ve ChatGPT’nin gerçek menüleriyle kullanıcı oturumunda doğrulama gerekiyor.

## Sıradaki adım

- Güncel pakette hedef tepsi simgelerine sağ tıkla ve gerekirse `RUSTFARE_OPEN_LOG` altındaki callback hatasını kontrol et.

## Açık sorular

- Sorun sürerse hangi simgelerin hangi kayıt biçimini kullandığı ve callback iletisinin reddedilip reddedilmediği doğrulanmalı.

## Dokunulan dosyalar

- `src/shell/mod.rs`, `panel.rs`, `pop.rs`, `tray.rs`, ADR 0038 ve bu devir notu.
