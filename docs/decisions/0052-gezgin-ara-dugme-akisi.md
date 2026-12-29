# 0052. Gezgin Ara akışı büyüteçten başlar

Date: 2026-12-29 · Status: Accepted · Supersedes: 0051

## Karar

Akışın hedefi görev çubuğundaki Gezgin Ara düğmesinin ekran konumudur. Windows görev çubuğunda konum UI Automation ile okunur. Düğme bulunamazsa görev çubuğundaki fare konumu, o da yoksa çalışma alanının alt ortası kullanılır. Gezgin Fare çubuğu tıklama konumunu doğrudan iletir.

Açılma ve kapanma seçenekleri bağımsızdır. Açılışta egui görüntüsü alınırken gerçek pencere DWM ile gizlenir. Görüntü büyüteçten pencereye doğru genişler. Kapanışta ters yönde daralır. Görüntü alınamazsa pencere normal açılır.

## Sonuçlar

Windows animasyon tercihi korunur. Akış görüntüsü örneklenmiş üçgenlerden çizilir. UI Automation yanıt vermezse arayüz en fazla 300 ms bekler.
