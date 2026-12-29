# 0026. Kabuk çizimi yazılım hedefinde, medya takibi olaylarla yürür

Date: 2026-12-26 · Status: Accepted · Agent: Codex

## Context
Kullanıcı, Explorer çalışırken Windows görev çubuğunu gizleyen ve Smooth düzeyinde az bellek kullanan bir kabuk istiyor. ADR 0016 bu çalışma biçimini zaten varsayılan olarak destekliyor. Ayrı test masaüstünde aynı çubuk ve medya widget’ı ayarlarıyla mevcut Direct2D hedefi yaklaşık 70 MiB özel bellek kullandı. Yalnızca yazılım hedefi seçilince yaklaşık 18 MiB ölçüldü.

## Decision
- Kabuk pencereleri Direct2D yazılım hedefi kullanır. Dosya yöneticisinin egui çizicisi ayrı kalır.
- GSMTC bağlandığında medya izleyicisi oturum, parça, oynatma ve zaman çizelgesi olaylarını dinler. Bağlantı veya olay aboneliği yoksa zamanlı okuma sürer.
- Kapak pikselleri görev çubuğu ve widget arasında paylaşılır. Her yüzey kendi Direct2D bitmap’ini tutar.
- Medya görünümü açılmamış ve görev çubuğu kapalıysa medya işçisi başlatılmaz.

## Consequences
- Gizli masaüstü ölçümü kabuk sürecinin boşta özel belleğini kapsar. Açık Başlat paneli, çoklu ekran, etkin oynatma ve dosya yöneticisi bu ölçüme dahil değildir.
- Yazılım hedefinin etkin çizim maliyeti gerçek kullanıcı oturumunda ayrıca ölçülmelidir.
