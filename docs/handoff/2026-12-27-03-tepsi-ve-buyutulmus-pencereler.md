# 2026-12-27-03 Tepsi menüleri ve büyütülmüş pencereler

Agent: Codex · Branch: main · Son commit: ab395d8

## Yapılan
- Sürüm 4 tepsi simgelerine sağ tıklamada bağlam menüsü isteği gönderiliyor. Eski simgeler sağ tıklama iletilerini kullanıyor. Yeniden kaydedilen simgenin kimliği ve ileti sürümü güncelleniyor.
- Büyütülmüş pencere dock’ta tam ekran gibi işlenmiyor. Gerçek tam ekran için görünür çerçeveye bakılıyor. Görev çubuğunun kapatma eylemi standart pencere kapatma komutunu kullanıyor.
- Karar ADR 0031’de.

## Devam eden
- ChatGPT’nin kendi çarpısının işlemden çıkması ile pencereyi gizleyip tepsi simgesini göstermemesi ayrıştırılmadı. Düzeltilen menü ve dock davranışı kullanıcı masaüstünde doğrulanmadı.

## Sıradaki adım
- Tepsi sağ tıklaması ve ChatGPT büyütülmüşken kenar çağırmasını doğrula. Çarpı sonrası çalışmaya devam eden ChatGPT işlemi ve tepsi simgesini ayrıca kontrol et.

## Açık sorular
- Kullanıcının ChatGPT’de gördüğü durum büyütülmüş pencere mi, uygulamanın gerçek tam ekran kipi mi?

## Dokunulan dosyalar
- `src/shell/{mod,tray}.rs`, ADR 0031 ve bu devir notu.
