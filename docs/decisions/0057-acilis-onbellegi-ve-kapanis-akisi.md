# 0057. Arama ve Başlat açılış önbelleği

Date: 2026-12-29 · Status: Accepted · Supersedes: 0056 (açılış yakalama sırası)

Görünür pencereyi açılışta yakalamak, arayüzün önce tam boy görünmesine ve sonra simgeden yeniden akmasına yol açıyordu. Direct3D akışı kapanışta alınan son pencere görüntüsünü önbelleğe koyar; sonraki açılışta bu görüntüyü simgeden pencereye doğru açar. Gezgin Ara penceresinin ilk karesi görünmez oluşturulur. Başlat paneli GPU açılışında gizli konumlandırılır. Henüz kapanış görüntüsü yoksa normal pencere açılışı kullanılır. Başlat panelinin bütün kapanma yolları aynı Direct3D kapanış akışına gider.
