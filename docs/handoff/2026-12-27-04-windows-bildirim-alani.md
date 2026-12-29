# 2026-12-27-04 Windows bildirim alanının sahipliği

Agent: Codex · Branch: main · Son commit: ab395d8

## Yapılan
- Önceki sürüm Explorer çalışırken de ikinci `Shell_TrayWnd` oluşturup uygulama tepsi bildirimlerini iletiyordu. Artık Explorer açıkken kendi tepsi penceremiz başlatılmıyor. Gizli simgeler düğmesi Windows çubuğunu geçici gösteriyor.
- Explorer’sız kip kendi tepsi alıcısını kullanıyor. Explorer dönünce alıcı kapanıyor. Karar ADR 0032’de.

## Devam eden
- OpenRGB ve ChatGPT’nin kendi çarpısıyla tepsiye küçülmesi canlı oturumda henüz doğrulanmadı.

## Sıradaki adım
- Explorer açıkken OpenRGB ve ChatGPT’nin çarpıdan sonra Windows bildirim alanında kaldığını doğrula.

## Açık sorular
- Yok.

## Dokunulan dosyalar
- `src/shell/{mod,tray}.rs`, ADR 0032 ve bu devir notu.
