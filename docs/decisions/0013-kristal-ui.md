# 0013. Kristal arayüzü (seçilebilir geometrik görünüm)
Date: 2026-12-21 · Status: Accepted · Agent: Claude Code (Opus 5.5)

## Context
Kullanıcı "normal bir dosya yöneticisine benzemeyen, oyun ya da bağımsız uygulama gibi görünen, geometrik şekiller
içeren" bir arayüz istedi; aynı özellikler korunmalı ve kullanımı kolay olmalı. Örnek ekranlar (Kovan, Yörünge,
Kristal; `.superpowers/brainstorm/`) karşılaştırıldı; tarama/sıralama/çok öğe/klavye açısından Kovan ve Yörünge
günlük işte zorlaştırdığı için "Kristal çalışma alanı + Kovan Giriş" birleşimi seçildi. Tasarım:
`docs/superpowers/specs/2026-12-21-kristal-gorunum-design.md`, plan: `docs/superpowers/plans/2026-12-21-kristal-gorunum.md`.

## Decision
- `Settings::ui_style` (Klasik varsayılan); Ayarlar → Görünüm → Arayüz'den anında geçiş.
- **Kaplama yaklaşımı:** etkileşim ve yerleşim kodu ortak; Kristal yalnızca çizimi dallandırır — `Lay::new` (kart
  ızgarası / tek sütun liste), `paint_item` → `paint_card`, sekme şekli, yol zinciri ayracı, eylem şeridi
  düğmeleri, `nav_row` satırı, `draw_status` (HUD), `draw_home` (petek), önizleme çerçevesi, `area_base` (palet).
  Ayrı bir Kristal arayüz kodu yazılmadı: seçim, sürükle-bırak, menüler, kısayollar tek kopya.
- Saf hesaplar `gui/kristal.rs`'de ve testli: tür → şekil/renk, kesik köşe ve altıgen geometri, palet (açık/koyu,
  okunabilirlik karşıtlığı testli), `ViewMode` ↔ Kristal kip eşlemesi, Ctrl+tekerlek adımları, petek yerleşimi.
- Kullanıcının bölge renkleri ve vurgu rengi Kristal paletinin önüne geçer.
- Dosyalar gerçek simgeleri ve küçük resimleriyle gösterilir. İlk sürümdeki geometrik tür şekillerini (altıgen klasör,
  üçgen belge…) kullanıcı canlı görünce istemedi ("şekiller güzel olmadı, dosyalar önceki gibi"); kaldırıldı.
  Geometri yalnızca çerçevede: kesik köşeli kartlar ve sekmeler, elmaslı yol zinciri, altıgen Giriş gözleri, disk halkaları.

## Consequences
- Klasik görünüm değişmedi (ekran görüntüsüyle karşılaştırıldı). Boşta CPU iki arayüzde de %0 (10 sn ölçüm);
  10.000 öğelik klasörde liste ve ızgara akıcı.
- Bilinçli sınırlar: Giriş'teki "Son kullanılanlar" klasik satırlarla; Bu bilgisayar / Geri Dönüşüm / Galeri yalnızca
  Kristal renklerini alır, ayrı Kristal çizimleri yok; Yörünge ve dairesel menü yok.
- Denemede bulunup düzeltilen: Ayarlar penceresi eski kaydırma konumuyla açılıp "Arayüz" bölümünü gizliyordu;
  artık her açılışta en üstten başlar (her iki arayüzde).
