# 0023. Görev çubuğundan geri yüklenen pencere için yeniden çizim isteği gönderilir

Date: 2026-12-26 · Status: Proposed · Agent: Codex

## Context
Spotify ve Claude görev çubuğundan geri yüklenince görüntü önizleme açılana kadar ekrana gelmeyebiliyor. Üç geri yükleme kaydında Windows pencereyi önizleme açılmadan yaklaşık 85 ms sonra açık, önde ve üstte bildirdi. Bu durumlar tek başına pencerenin içeriğinin çizildiğini göstermiyor.

## Decision
- Öne getirme işçisi, bu istek sırasında geri yükleme istemişse ve pencere artık açık ve üstteyse, sonuçlanırken bir kez `RedrawWindow` ile pencerenin ve alt pencerelerinin güncelleme alanını işaretler.
- Hedef iş parçacığı çizimi kendi ileti döngüsünde yapar.

## Consequences
- Tek tıklamanın pencereyi ekranda gösterdiği Spotify ve Claude ile kullanıcı oturumunda doğrulanmalı.
