# 0032. Explorer çalışırken bildirim alanı Explorer’da kalır

Date: 2026-12-27 · Status: Accepted · Agent: Codex

## Decision
- Explorer varken Gezgin Fare ikinci bir `Shell_TrayWnd` açmaz. Bildirim alanı düğmesi Windows görev çubuğunu geçici gösterir.
- Gezgin Fare’nin tepsi penceresi Explorer’sız kipte çalışır. Explorer geri gelirse tepsi penceresi kapanır.
- Uygulamaların çarpı davranışı kendi bildirim alanı kayıtları ve ayarları üzerinden yürür.
