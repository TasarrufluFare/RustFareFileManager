# 0019. Windows tuşu, kendi bildirim alanı ve Explorer'sız masaüstü
Date: 2026-12-26 · Status: Accepted · Agent: Claude Code (Opus 5.6)
Supersedes: 0017'nin "Windows tuşu" kısmı, 0018'in "gizli simgeler kutusu" kısmı

## Context
Kullanıcı Windows tuşunun Gezgin Fare Başlat'ını açmasını, ses ve gizli simge kutularının kendi arayüzümüzde olmasını ve
`explorer.exe` hiç çalışmadan tam bir masaüstü istedi. ADR 0004 sınırı sürüyor: klavye kancası, enjeksiyon, süreç öldürme yok.

## Decision
- **Windows tuşu (Explorer açıkken):** `IAppVisibilityEvents` Windows Başlat'ının açıldığını bildirir; menü, tuşun gönderdiği
  `SC_TASKLIST` iletisiyle kapatılır ve bizim panel açılır. Yalnızca odağı almak yetmiyor: menü açıkken odağı bırakmıyor.
- **Bildirim simgeleri:** kendi görünmez `Shell_TrayWnd` penceremiz `Shell_NotifyIcon` iletilerini alır, listeyi tutar ve varsa
  Explorer'a aynen iletir (`tray`). Kutu, ses kaydırıcısı ve bildirim balonu `pop`ta, panellerle aynı görünümde.
- **Explorer'sız masaüstü:** `Settings::own_desktop`, varsayılan kapalı. Explorer en az bir dakika çalıştıktan sonra kendi
  "Explorer'dan çık" iletisiyle (`WM_USER+436`) kapatılır; kabuk süreci yeniden başlar ve masaüstünü, çalışma alanını ve
  Win+E/R/D/S/Q/A/I/X kısayollarını üstlenir (`desktop`, `alone`). Simge yerleri Explorer'dan alınır.
- **Geri dönüş:** ayar kapanınca, Gezgin Fare kapanınca ya da kabuk süreci çökünce Explorer yeniden açılır. Kabuk penceresinin
  sahibi kapanınca Windows Explorer'ı kendisi açar (`AutoRestartShell`), çıkış kodu 1 ise açmaz: ana uygulama yaşarken 1 ile kapanırız
  (yenileme Explorer'ı geri getirmesin), yoksa işi Windows'a bırakırız. İkinci bir Explorer yalnızca klasör penceresi olur.
  Açılmakta olan Explorer'ın çubuğuna dokunmak onu çökertiyor: geri açınca oturması beklenir, çökerse yeniden açılır.
- Winlogon `Shell` kaydı değiştirilmez: ADR 0004'e aykırı ve bizde hata olursa oturum masaüstüsüz açılır.

## Consequences
- Explorer oturum açılışında yine başlar, yaklaşık bir dakika sonra kapanır: "hiç çalışmadan" tam karşılanmıyor.
- `WM_USER+436`, `SetShellWindow`, `SetTaskmanWindow` ve tepsi iletisinin düzeni belgelenmemiştir.
- Mağaza uygulamaları (Ayarlar, Hesap Makinesi, Fotoğraflar) Explorer olmadan açılmaz (3D Viewer ile denendi, hata iletisi de çıkmaz); ayar kısayolları Denetim Masası'na yönlenir.
- Masaüstü yalnızca birincil ekranda; başka pencerelerle dosya sürükle-bırak yok.
- Windows tuşunda Windows Başlat'ı bir an görünebilir.
