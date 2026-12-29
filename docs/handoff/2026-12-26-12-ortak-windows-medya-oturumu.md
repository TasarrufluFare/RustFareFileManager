# 2026-12-26-12 Ortak Windows medya oturumu gereksinimi

Agent: Codex · Branch: main · Son commit: ab395d8

## Yapılan
- Kullanıcı, Explorer kapalıyken Spotify yedek yolunda parça adının göründüğünü, kapağın ve ileri/geri/oynat-duraklat işlevlerinin eksik kaldığını doğruladı.
- Kullanıcının istediği özellik Spotify’a özel bir entegrasyon değil. Firefox/YouTube ve Spotify dahil uygulamaların Windows medya paneline sağladığı kapak ve kontroller aynı şekilde kullanılmalı.
- Mevcut GSMTC yolunun parça küçük resmini doğrudan Windows’tan aldığını ve komutları aynı medya oturumuna gönderdiğini doğruladık. Core Audio parça küçük resmi yerine uygulama simgesini sağlar.
- Komut ortamındaki GSMTC denemesi Explorer kapalıyken `0x80040154`, açıkken `0x80070005` döndürdü. Explorer açıkken işlem modülleri arasında `npsm.dll` ve `NPSMDesktopProvider.dll` görüldü. Explorer kapanınca aynı verileri sunan belgelenmiş ortak bir erişim yolu bulunamadı.
- Görev çubuğunu açık tutup yalnızca Explorer’sız masaüstünü kapatmanın mevcut hibrit çalışma şekli olduğunu doğruladık. Kod ve kurulum paketi değiştirilmedi.

## Devam eden
- Explorer tamamen kapalıyken Windows medya paneliyle aynı uygulamalar arası kapak ve kontrol desteği açık.

## Sıradaki adım
- Ortak Windows medya oturumu gerektiren kullanımda mevcut ayarlardan Gezgin Fare görev çubuğunu ve medya widget’ını açık tutup Explorer’sız masaüstünü kapat.

## Açık sorular
- Yok.

## Dokunulan dosyalar
- Bu devir notu.
