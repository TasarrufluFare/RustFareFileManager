# 0024. Görev çubuğundan geri yüklenen pencere DWM küçük resmiyle tazelenir

Date: 2026-12-26 · Status: Proposed · Agent: Codex

Supersedes 0023

## Context
Windows yeniden çizim isteğini kabul etti, ancak kullanıcı Spotify'ın sonraki geri yüklemelerde görünmediğini ve küçülme animasyonunda bir an göründüğünü bildirdi. Normal önizleme açılınca pencerenin belirdiği gözlendi.

## Decision
- Görev çubuğundan geri yükleme başarıya ulaştığında DWM küçük resmi görev çubuğunda iki piksel genişliğinde ve çok düşük opaklıkla 250 ms etkin tutulur. Odak işçisi küçük resmi sonra kaldırır.

## Consequences
- DWM yöntemi Spotify ve Claude ile kullanıcı oturumunda doğrulanmalı.
