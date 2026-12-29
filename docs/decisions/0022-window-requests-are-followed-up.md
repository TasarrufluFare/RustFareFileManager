# 0022. Pencere istekleri sonuçlanana kadar izlenir
Date: 2026-12-26 · Status: Accepted · Agent: Claude Code (Opus 5.6)

## Context
Çubuk, pencerenin o anki durumuna bakıp tek seferlik istek gönderiyordu. Windows istekleri geç uygulayabilir ya da odağı reddedebilir:
küçülme işlenmeden gelen tıklama pencereyi "zaten açık" sanıyor, ardından küçülen pencere bir daha açılmıyordu.

## Decision
- Öne getirme ve küçültme tek yerdedir: `src/shell/focus.rs`. Son istek (`Goal`) saklanır, sonuç en çok 3 sn denetlenir (`Plan`).
- İsteği sonuçlanmamış pencereye tıklamak onu geri ister; küçültmez. Çubuktaki çizgi de bu sürede isteği gösterir.
- Windows odağı vermezse pencere bir an "hep üstte" yapılıp geri alınır: bu odak izni istemez, enjeksiyon değildir (ADR 0004).
- Öne gelemeyen pencere `%LOCALAPPDATA%\RustFare\one-getirme.log` dosyasına yazılır: program adı ve durum, başlık yok, en çok 64 KB.

## Consequences
- Arkadaki pencereye hızlı çift tıklama artık onu açıp hemen küçültmez.
- Odak hiç verilmezse pencere görünür ama klavye başka pencerede kalabilir.
