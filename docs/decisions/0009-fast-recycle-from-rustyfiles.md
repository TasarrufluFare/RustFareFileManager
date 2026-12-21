# 0009. Geri Dönüşüm Kutusu'na tek adımda gönderme (rustyfiles'tan uyarlama)
Date: 2026-12-21 · Status: Accepted · Agent: Claude Code (Opus 5.5)

## Context
Silme (`trash::delete`) Windows'un motoruyla dosya dosya ilerliyor: 2000 küçük dosyalık klasör ~0,5 sn, 20.000 dosya
onlarca saniye. Kullanıcı iki açık kaynak dosya gezginini (Arke: AGPL-3.0, rustyfiles: MIT) inceletti ve antivirüsü
tetiklemeyecek parçaların alınmasını istedi. Arke kodu alınmadı: AGPL, Gezgin Fare'nin tamamını AGPL yapardı.

## Decision
rustyfiles `crates/rf-win/src/fastrecycle.rs` (MIT) `src/platform/fastrecycle.rs` olarak uyarlandı; bildirim
`THIRD_PARTY_NOTICES.md` içinde. Öğe, Windows'un kutuyu tuttuğu biçimde (`$R…` öğe + `$I…` kayıt) tek yeniden adlandırmayla
kutuya taşınır. Yalnızca emin olunan durumda: sabit NTFS sürücü, Windows'un oluşturduğu ve kullanıcıya/sisteme ait bağlantı
olmayan kutu klasörü, kutu açık ve sığıyor, öğe kullanımda veya yalnızca bulutta değil. Diğer her durum eski `trash::delete`
yoluna düşer. Geri alma değişmedi: `trash` crate'i Windows'un kutu listesinden bulur.

Antivirüs açısından: yalnızca kullanıcının kendi kutu klasörüne dosya yazma/taşıma, kayıt defterini okuma ve kabuk bildirimi;
kanca, enjeksiyon, süreç sonlandırma veya yönetici izni yok (ADR 0004 sınırları içinde).

## Consequences
- Ölçüm (bu makine, 2000 dosyalık klasör): eski yol 496 ms, yeni yol ~25 ms (ilk soğuk çalıştırma ~1 sn).
- `$I` biçimi Windows'un belgelenmemiş iç biçimidir (sürüm 2); Windows değiştirirse öğeler listelenmeyebilir. Gerçek kutu
  gidiş-dönüş testi: `cargo test fastrecycle::tests::round_trip -- --ignored`.
- Testler: 44 geçer / 1 başarısız (bilinen hız testi) / 5 atlanır.
- rustyfiles'tan sıradaki adaylar: paralel kopya motoru (`fastcopy.rs`), varsayılan dosya yöneticisini güvenli geri alma,
  arşivler (`rf-archive`).
