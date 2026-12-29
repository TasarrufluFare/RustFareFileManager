# 2026-12-26-16 Sol dikey kenar çubuğu ve otomatik gizlenme

Agent: Codex · Branch: main · Son commit: ab395d8

## Yapılan
- Görev çubuğu etkinleştirildiğinde yeni varsayılan sol kenarda dikey ve kilitli. Daha önce serbest kipte kaydedilen ölçüler yalnızca serbest yerleşimde kullanılıyor. Sağ tık menüsü dört kenar, serbest yerleşim ve yerleşimi düzenleme/kilitleme seçeneklerini sunuyor.
- Düzenleme sırasında üst tutamakla taşınan çubuk, ekrana 24 birim yakın bırakılırsa ilgili kenara sabitleniyor. Sol/sağ yerleşimde tıklama ekseni dikey, önizleme ve paneller ekranın içine doğru.
- Kenara sabit ve kilitli çubuk öndeki pencereyle çakışırsa gizleniyor. Kendi ekran kenarı diliminde fare kısa süre beklediğinde veya Ayarlar’daki kısayol kullanıldığında geri geliyor. Varsayılan kısayol Ctrl+Alt+Boşluk. Tam ekranda fare tetiklemesi kapalı.
- Karar ADR 0028’de. Derleme geçti. Genel sonuç 108 geçti, 8 atlandı. Bilinen hız testi ve erişimi reddedilen üç kayıt defteri testi başarısız oldu.
- `dist/GezginFare-Setup-0.2.1.exe` üretildi. Paket ve içindeki uygulama ilgili sürüm derlemeleriyle özet üzerinden doğrulandı. Kurulum yapılmadı.

## Devam eden
- Kurulu kabuk çalışırken ikinci kullanıcı masaüstü kabuğu başlatılmadı. Gerçek fare, kısayol ve tam ekran geçişi henüz doğrulanmadı.

## Sıradaki adım
- Yeni paketle sol dikey çubuğu, üstüne gelen pencereyi, kenardan çağırmayı ve sağa sabitlemeyi gerçek masaüstünde deneyin.

## Açık sorular
- Yok.

## Dokunulan dosyalar
- `src/shell/{bar,floating,mod,preview,tray}.rs`, `src/gui/{app,settings_ui}.rs`, ADR 0028 ve bu devir notu.
