# 0036. Kare zamanlayıcısı animasyon boyunca bir kez kurulur

Date: 2026-12-27 · Status: Accepted · Agent: Codex

## Context

Canlı Windows oturumunda önceki 16 ms isteği ve her çizimde yeniden kurulan zamanlayıcıyla panel çizimleri arasında 30 ms medyan ölçüldü.

## Decision

- Hareket başladığında yüzeyin işi 15 ms zamanlayıcıya bağlanır. Başka bir olayın getirdiği çizim, kurulmuş zamanlayıcıyı yeniden başlatmaz.
- Son kare tamamlanınca veya pencere gizlenince zamanlayıcı kapatılır. Windows hareket tercihine ve geçen süreye göre çizim mevcut kuralları izler.

## Consequences

- Canlı testte medyan çizim aralığı 15 ms oldu. Boştaki özel bellek yaklaşık 15 MiB kaldı. Ölçüm kapsamı [performans notunda](../BENCHMARK.md) yer alıyor.
