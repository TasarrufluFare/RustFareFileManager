# 0051. Gezgin Ara köşeleri ve sıvı kapanış

Date: 2026-12-29 · Status: Accepted · Builds on: 0050

## Karar

Çerçevesiz arama penceresinin dış bölgesi DPI ölçeğine göre yuvarlatılır. Böylece çizimin dışındaki köşe pikselleri pencere alanında kalmaz.

Arama ayarlarında kapanış için yok, patlama ve sıvı akışı seçilir. Akış, pencerenin örneklenmiş görüntüsünü büyüteç yönüne doğru büker. Windows animasyonları kapalıysa efekt oynatılmaz.

## Sonuçlar

Akış yalnızca arama penceresinin kapanışında çalışır. Kabuk sürecinin Direct3D animasyonu değişmez.
