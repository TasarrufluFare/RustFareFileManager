# 0055. Gezgin Ara akışı Direct3D ile çizilir

Date: 2026-12-29 · Status: Accepted · Supersedes: 0054

## Karar

Gezgin Ara sıvı animasyonu, 0048'deki Direct3D yüzeyini ve 0047'deki kesit geometrisini kullanır. Görüntü bir kez alınır. Ayrı iş parçacığı yüzeyi ekran yenilemesine bağlı olarak çizer. Açılışta yüzey ters yönde oynatılır.

## Sonuçlar

GPU hazırlığı başarısız olursa pencere normal açılır veya kapanır. Açılış sırasında pencereyi gizleyen koruma, animasyon bittiğinde veya iptal edildiğinde kaldırılır. Patlama seçeneği egui ile çizilir.
