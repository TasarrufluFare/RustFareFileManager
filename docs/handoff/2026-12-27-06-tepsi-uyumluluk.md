# 2026-12-27-06 Explorer uyumlu Gezgin Fare tepsisi

Agent: Codex · Branch: main · Son commit: ab395d8

## Yapılan
- Windows görev çubuğunu açmadan Gezgin Fare tepsi paneli kullanılıyor. Vekil pencere Explorer görev bandı özelliğini yansıtıyor, AppBar paylaşımlı belleğini hedef süreç için hazırlıyor ve tıklanan simgenin konumunu döndürüyor.
- Sağ tık uygulama menüsüne odağı devrederken tepsi panelinin normal odak kaybı kapanışı atlanıyor.
- Karar ADR 0033’te.

## Devam eden
- OpenRGB ve ChatGPT ile çarpı, sağ tık ve panelin açık kalması canlı oturumda henüz doğrulanmadı.

## Sıradaki adım
- Kurulumdan sonra Explorer açıkken iki uygulamada çarpıyla küçülme ve Gezgin Fare tepsisinden sağ tık denensin.

## Açık sorular
- Yok.

## Dokunulan dosyalar
- `src/shell/{mod,pop,tray}.rs`, ADR 0033 ve bu devir notu.
