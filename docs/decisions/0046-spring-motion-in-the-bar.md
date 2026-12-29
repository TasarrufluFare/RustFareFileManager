# 0046. Çubukta yaylı simge hareketi, panellerde kenardan büyüme

Date: 2026-12-27 · Status: Accepted · Agent: Claude Opus 5.6

## Context
Kullanıcı yormayan ama hoş, daha akıcı animasyonlar istedi: üzerine gelinen simgenin büyümesi, hafif yamulma, alttan büyüme. Çizim yazılım hedefindedir (ADR 0026), bu yüzden her karede yeniden ölçeklenen resim pahalı olabilirdi.

## Decision
- Üzerine gelinen uygulama simgesi tabanı sabit kalarak %28 büyür (dikey çubukta ortadan %18), komşuları hafifçe eşlik eder. Basınca yassılır, pencere açılınca uzar, çubuktan küçültülünce yutar gibi yassılır. Hareketler `gfx::Spring` ile hafifçe taşıp durur.
- Paneller ve pencere önizlemeleri çubuğa bakan kenardan, dik yönde biraz daha kısalmış başlayarak büyür (`panel::growth`). Tıklama yerleri aynı dönüşümü izler. Tepsi ve Başlat simgeleri de üzerine gelince büyür.
- Hareket eden resim tek boyutta hazırlanıp Direct2D ile ölçeklenir (`image_moving`), durunca keskin boyutuyla çizilir.
- Sürekli ya da kendiliğinden oynayan animasyon yoktur. Windows'un animasyon tercihi kapalıysa hiçbiri çalışmaz (ADR 0035).

## Consequences
- Gizli masaüstünde debug derlemede çubuk karesi ısındıktan sonra 1–2,2 ms sürdü; kare aralığı 15 ms.
- Uygulama pencerelerinin küçülme animasyonu Windows'undur. Pencereyi çubuğa doğru yamultmak, Windows animasyonuyla üst üste binmemesi için sistem ayarını geçici kapatmayı gerektirir; yapılmadı.
