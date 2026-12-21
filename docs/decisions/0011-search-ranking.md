# 0011. Arama sonuçlarında sıralama ve "sık seçilen üstte"
Date: 2026-12-21 · Status: Accepted · Agent: Claude Code (Opus 5.5)

## Context
Tüm bilgisayar dizini (`engine::index`) sonuçları yalnızca süzüyordu; 10.000 sonuçluk sınır dizin sırasına göre
kesildiği için en iyi eşleşme (ör. tam ad) sınırın dışında kalabiliyordu. Flow Launcher (MIT, C#) incelendi:
`StringMatcher` puanlaması ve `UserSelectedRecord` (aramada seçilen sonucu öne alma). Kod alınmadı, fikirler yeniden yazıldı.

## Decision
- `index::relevance(ad, terim)`: tam ad 1000 > uzantısız ad 900 > baştan 700 > kelime başından 500 > içinde 300,
  ad kısaldıkça +0…100. Sorgudaki ilk olumlu düz (ya da jokersiz kalan) ad terimi kullanılır; `ext:` gibi
  yalnız süzgeçli sorgularda puan yok, eski hızlı yol.
- `query_data` her iş parçacığında eşleşmeleri puanıyla toplar, `select_nth_unstable` ile en iyi `cap` tanesini
  tutar ve sonucu puana göre sıralar. Bu, ana penceredeki tüm bilgisayar aramasının sırasını da değiştirir.
- Gezgin Ara: açılan her sonuç `Settings::search_picks` içine (arama metni, hedef, sayı; en çok 300, en eskisi düşer)
  yazılır. Liste kurulurken öne alma puanı: aynı arama 4×, biri ötekinin başı ("rap"/"rapor") 2×, başka arama 1× sayı.
  Uygulamalar (öne alma, ad uyumu), dosyalar (öne alma, sonra dizin sırası) bu sırayla dizilir.
- Süzme kuralları değişmedi (alt dize, joker, `ext:` …); kısaltma ile eşleştirme ("vs19") eklenmedi.

## Consequences
- 1 milyon adlık yapay dizinde (release) çok eşleşmeli sorgu ~40 ms daha yavaş (`fatura`, 190.000 eşleşme:
  ~40–75 ms → ~80–90 ms); ölçüm gürültüsü büyük. Sorgu arka planda çalıştığı için arayüz donmaz.
- Testler: 49 geçer / 1 başarısız (bilinen hız testi) / 5 atlanır.
