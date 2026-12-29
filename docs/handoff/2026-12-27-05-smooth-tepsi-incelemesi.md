# 2026-12-27-05 Smooth bildirim alanı incelemesi

Agent: Codex · Branch: main · Son commit: ab395d8

Smooth gizli Explorer çubuğunun önünde kendi Shell_TrayWnd penceresini tutup simge kayıtlarını paralel işler. Explorer’ın TaskbandHWND özelliğini vekil penceresinde erişilebilir tutar, AppBar paylaşımlı bellek isteklerini yeniden paketler ve tıklanan simgenin gerçek konumunu bildirir. Gezgin Fare’nin eski vekilinde ilk iki uyumluluk yolu yoktu ve konum olarak ortak tepsi düğmesi kullanılıyordu. OpenRGB/ChatGPT ile neden-sonuç canlı doğrulanmadı. Uygulama kodu değişmedi.

Kaynak: https://github.com/fursonek/smooth/blob/main/crates/platform/src/tray.rs
