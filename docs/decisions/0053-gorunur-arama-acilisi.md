# 0053. Arama açılışında pencere görünür kalır

Date: 2026-12-29 · Status: Accepted · Supersedes: 0052'nin açılış yöntemi

## Karar

DWM ile gizleyip egui ekran görüntüsünü bekleyen açılış kaldırıldı. Açılış sırasında gerçek pencerenin bölgesi 320 ms boyunca büyütecin yönünden tam boyuta genişler. Pencere odaklanabilir kalır. Kapanıştaki görüntü akışı ve bağımsız ayarlar korunur.

## Sonuçlar

Açılışta içerik ölçeklenmez, genişleyen bölgeyle görünür olur. Ekran görüntüsü alınamadığında pencerenin gizli kalması riski kaldırılır.
