# 0035. Görev çubuğu uygulamaları sayfalar ve Windows hareket ayarını izler

Date: 2026-12-27 · Status: Accepted · Agent: Codex

## Context

Smooth’un gruplu yerleşimi, uygulama taşması ve hareket tercihleri Gezgin Fare’ye uyarlanacak. Gezgin Fare’nin varsayılan düzeni sol kenardaki dikey çubuk, çizim hedefi Direct2D yazılım hedefidir.

## Decision

- Dikey çubuğun başında Başlat ve Gezgin Ara, ardından uygulamalar yer alır. Ses, ağ, tepsi, saat ve masaüstü karşı uçta kalır.
- Normal çubuk boyutlarında uygulamalara en az 34 DIP ayrılır. Taşmada bir yuva sayfa düğmesine ayrılır. Düğme sonraki sayfayı açar ve sonda başa döner. Uygulama alanındaki fare tekerleği her iki yönde sayfalar.
- Açılır paneller, ekrana sığdıkları tarafta çubuktan içeri doğru kısa bir hareketle açılır. Panelin tıklama ve tepsi menüsü konumları, çizimde kullanılan kaymayı izler.
- Kabuk Windows’un istemci alanı animasyon tercihini izler. Hareket sürerken pencereler zamanlayıcıyla kare ister. Durağan veya gizli yüzeylerde hareket zamanlayıcısı durur.
- Smooth’un GPL lisanslı kabuk uygulaması yerine fikirler Gezgin Fare’nin kendi Direct2D çiziminde uygulanır.

## Consequences

- Bir sayfaya sığmayan uygulamalar simge boyutu korunarak erişilebilir. Tam ekran ve kenar tetikleme mevcut yerleşim kurallarını izler.
- Çizim maliyetinin sayfalı ve animasyonlu gerçek kullanıcı oturumunda ölçülmesi ayrı doğrulama gerektirir.
