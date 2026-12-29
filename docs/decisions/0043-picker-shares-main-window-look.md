# 0043. Dosya seçici ana pencerenin çizim kodunu kullanır

Date: 2026-12-27 · Status: Accepted · Supersedes: 0042 (yalnızca seçicinin görünümü) · Agent: Claude Opus 5.6

## Context
Kullanıcı seçicinin Gezgin Fare arayüzüne daha çok benzemesini, ama bir dosya penceresi olduğunun açıkça belli olmasını istedi. 0042'deki seçici arama penceresinin görünümünü kullanıyordu; Kristal görünümü, alan renklerini ve "uzantıları göster" ayarını izlemiyordu.

## Decision
- Düzen ana pencereninkidir: başlık, araç satırı (geri, yukarı, yenile, yol, arama), kenar çubuğu, ayrıntılar listesi. Renkler `Area` alanlarından gelir.
- Liste satırı, kenar çubuğu satırı ve simge düğmesi kopyalanmaz: `paint_item`, `nav_background`, `nav_label`, `icon_button` ortak kullanılır. `paint_item` sütun genişliklerini parametre olarak alır.
- Dosya penceresi olduğunu gösterenler: vurgu renginde "DOSYA AÇ" / "KLASÖR SEÇ" etiketi ve "… için dosya seçin" yazısı, vurgulu çerçeve, altta dosya adı, tür süzgeci, Aç ve İptal. Sekme, küçültme ve büyütme yoktur.
- Arama önceliği sürer: odak arama kutusundadır.
- Başlığa tıklamak yalnızca seçicinin sıralamasını değiştirir; seçili dosya korunur.
- Arka plan efekti yoksa alan renkleri opak çizilir.

## Consequences
- Ana pencerenin satır ya da kenar çubuğu çizimi değişirse seçici de değişir.
- "Uzantıları göster" kapalıysa listede uzantı görünmez; alttaki dosya adı kutusu tam adı gösterir.
- Seçici her zaman ayrıntılar görünümündedir; kart ve küçük resim görünümü yoktur.
