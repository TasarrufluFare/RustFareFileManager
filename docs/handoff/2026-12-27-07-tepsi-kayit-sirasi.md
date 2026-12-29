# 2026-12-27-07 Tepsi kayıt sırası ve menü tanısı

Agent: Codex · Branch: main · Son commit: ab395d8

## Yapılan
- Kullanıcı OpenRGB/ChatGPT simgelerinin ve bazı sağ tık menülerinin önceki sürümde hâlâ gelmediğini doğruladı.
- `TaskbarCreated` duyurusu vekil tepsi ilk sıraya geçene kadar erte­lendi. GUID ile gelen güncelleme pencere adresini ve kimliğini sıfırlamıyor. Başarısız görsel okuması son geçerli görseli kaldırmıyor. Kayıtlı ama görseli okunamayan simge yer tutucuyla gösteriliyor.
- Konumu sorulan kayıtlı simgeye tıklama alanı veya Gezgin Fare tepsi bağlantısı dönüyor. Sağ tıklamada odak devri, menü iletisinden önce hazırlanıyor.
- `RUSTFARE_OPEN_LOG` etkinse uygulama adı, kayıt komutu, vekil ve Explorer sonucu `[tray]` önekiyle yazılıyor.
- Canlı kayıtta OpenRGB’nin eklemesi ve çarpıdan sonraki silmesi hem vekil hem Explorer tarafından kabul edildi. OpenRGB’nin kendi `minimize_on_close` tercihi kapalı bulundu ve OpenRGB çalışmazken açıldı.
- ChatGPT için eski simge silindi, yeni ekleme görülmedi. Başlangıç duyurusu sırasında Explorer’dan silinen ve geri gelmeyen simgeler için aynı süreçte hâlâ yaşayan pencereye tek bir yeniden kayıt hatırlatması eklendi.

## Devam eden
- Yeni derleme gerçek OpenRGB ve ChatGPT ile doğrulama bekliyor.

## Sıradaki adım
- Kullanıcı denemesinde `rustfare-tray.log` içindeki `[tray]` satırlarından iki uygulamanın kayıt akışını kontrol et.

## Açık sorular
- Çarpıya basılmadan önce iki uygulama vekile kayıt gönderiyor mu?

## Dokunulan dosyalar
- `src/shell/{mod,pop,tray}.rs` ve bu devir notu.
