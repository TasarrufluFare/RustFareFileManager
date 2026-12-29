# 2026-12-27-16 Tepsi: kaybolan kayıt iletileri

Agent: Claude Opus 5.6 · Branch: main · Son commit: ab395d8

## Yapılan
- OpenRGB ve ChatGPT sağ tık sorununun nedeni eski `rustfare-tray.log` ile Qt, Electron ve EarTrumpet kaynaklarından çıkarıldı; düzeltme ADR 0040'ta.
- Debug derlemesi yapıldı, testler modül modül çalıştırıldı.

## Devam eden
- Yok. Kullanıcı 16:42 paketini (`dist/GezginFare-Setup-0.2.1.exe`) kurdu; OpenRGB ve ChatGPT sağ tık menülerinin açıldığını doğruladı. Commit yok.

## Sıradaki adım
- Birikmiş değişiklikleri commit et. Tepsi sorunu yinelerse `RUSTFARE_OPEN_LOG` ile OpenRGB için `request=4`, ChatGPT için `request=2` sonrası `request=0` satırlarını ara.

## Açık sorular
- Yok.

## Dokunulan dosyalar
- `src/shell/tray.rs`, ADR 0040 ve bu not.
