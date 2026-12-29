# 2026-12-27-02 Ayarlanabilir saydam kabuk

Agent: Codex · Branch: main · Son commit: ab395d8

## Yapılan
- Ayarlar’daki Saydam görünüm bölümü dock, panel ve widget opaklığını, zemin tonunu, kenarlığı ve köşe yarıçapını düzenliyor. Üç opaklık ön ayarı ve Uygula düğmesi eklendi.
- Kabuk yüzeyleri alfa ile çiziliyor. Arka plan bulanıklığı eklenmedi. Karar ADR 0030’da.
- Derleme ve kabuk ayarlarının süreç argümanları üzerinden taşınma testi geçti. Genel sonuç 108 geçti, 8 atlandı. Bilinen hız testi ve erişim reddedilen üç kayıt defteri testi başarısız oldu.
- Kurulum paketi yeniden üretildi. Paket ve içindeki uygulama sürüm derlemeleriyle SHA-256 üzerinden doğrulandı. Kurulum yapılmadı.

## Devam eden
- Görünür kullanıcı masaüstünde saydamlık ve farklı duvar kâğıtlarında okunabilirlik henüz doğrulanmadı.

## Sıradaki adım
- Kurulumdan sonra Ayarlar → Başlangıç ve sistem sekmesinde Görev çubuğu ve masaüstü bölümüne in. Saydam görünüm başlığını genişletip bir ön ayar uygula.

## Açık sorular
- Yok.

## Dokunulan dosyalar
- Kabuk çizimi, kabuk ayarları, ADR 0030 ve bu devir notu.
