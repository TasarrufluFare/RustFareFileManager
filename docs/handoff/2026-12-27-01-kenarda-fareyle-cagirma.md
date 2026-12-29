# 2026-12-27-01 Görev çubuğunu kenarda fareyle çağırma

Agent: Codex · Branch: main · Son commit: ab395d8

## Yapılan
- Gezgin Fare çubuğunu çağıran klavye kısayolu, ayar alanı ve kabuk kayıt kodu kaldırıldı. Diğer kabuk kısayollarının işleyişi korundu.
- Gizli çubuk, kendi hizasında dört birimlik kenar şeridinde fare kısa süre kalınca açılıyor. Fare açılan çubukla kenar arasındaki boşluktayken çubuk açık kalıyor. Tam ekranda çağırma kapalı.
- Karar ADR 0029’da. Sol kenar testi çağırma şeridiyle açık kalma bölgesini ayrı ayrı doğruluyor.
- Derleme ve dört yerleşim testi geçti. Genel sonuç 108 geçti, 8 atlandı. Bilinen hız testi ve kayıt defteri erişimi reddedilen üç test başarısız oldu.
- `dist/GezginFare-Setup-0.2.1.exe` yeniden üretildi. Paket ve içindeki uygulama ilgili sürüm derlemeleriyle özet üzerinden doğrulandı.

## Devam eden
- Fareyle çağırma gerçek kullanıcı masaüstünde doğrulanmadı. Kurulu sürüm değiştirilmedi.

## Sıradaki adım
- Kurulumdan sonra sol çubuk bir pencerenin arkasına çekildiğinde fareyle kenardan çağırmayı ve tam ekranda gizli kalmasını doğrula.

## Açık sorular
- Yok.

## Dokunulan dosyalar
- `src/shell/{floating,mod}.rs`, `src/gui/{app,settings_ui}.rs`, ADR 0029 ve bu devir notu.
