# 0054. Gezgin Ara açılış ve kapanış eğrisi

Date: 2026-12-29 · Status: Accepted · Supersedes: 0053'teki dikdörtgen genişleme

## Karar

Açılışta gerçek pencerenin bölgesi, yuvarlak dış hattı büyütece bakan noktadan genişleterek çizilir. Açılış için büyüteç konumu pencere sınırına yansıtılır. Kapanış görüntüsü aynı eğriyi ters yönde izleyerek büyütecin ekran konumuna ulaşır. Büyütece yakın kesitler daha çok daralır. Açılış 320 ms, kapanış 360 ms sürer.

## Sonuçlar

Açılış pencereyi gizlemez ve klavye odağı normal yolundan alınır. Windows bölgeyi uygulayamazsa tam pencere bölgesine dönülür. Kısmen açılan pencere kapatılırsa ekran görüntüsü alınmadan kapanır.
