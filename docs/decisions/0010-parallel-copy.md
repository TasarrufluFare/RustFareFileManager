# 0010. Paralel kopya (rustyfiles fastcopy fikirleri)
Date: 2026-12-21 · Status: Accepted · Agent: Claude Code (Opus 5.5)

## Context
Kopya motoru (`fsops::transfer`) dosyaları tek tek `CopyFileExW` ile kopyalıyordu; küçük dosyalarda zaman dosya başına
sabit maliyete gidiyor. rustyfiles `fastcopy.rs` (MIT, ~2.300 satır) aynı API ailesiyle birçok dosyayı aynı anda kopyalıyor.

## Decision
Bütün dosya taşınmadı: Gezgin Fare'nin çakışma kuralları, taşımada yeniden adlandırma ve `CopyFileExW` ilerlemesi
korundu. Alınan çekirdek (`fsops::copy_many`):
- Önce klasörler oluşturulur ve çakışma kuralı uygulanır, sonra dosyalar birkaç iş parçacığında kopyalanır;
  bütün seçim tek havuzdadır.
- Sıra: 8 MB üstü büyükten küçüğe önce; küçükler hedef klasörlerine sırayla dağıtılır (aynı klasöre yazanlar
  NTFS kilidini bekler).
- İş parçacığı sayısı: iki taraf da SSD yerel diskse 4–8 (çekirdek sayısı), ağda 2, dönen disk/USB/bilinmeyende 1.
  SSD tespiti `IOCTL_STORAGE_QUERY_PROPERTY` (`StorageDeviceSeekPenaltyProperty`), birim erişim hakkı olmadan açılır;
  yönetici izni gerekmez.
Alınmayanlar: günlükle çökme sonrası sürdürme, duraklatma/hız sınırı, toplu çakışma listesi, doğrulama, kabuk motoruna
yeniden deneme. Taşıma değişmedi (sürücüler arası klasör taşıması `copy_tree` üzerinden paraleli kullanır).

## Consequences
- Ölçüm (bu makine, NVMe; `examples/bench.rs`, medyan 3): 5.000 küçük dosya 6.165 ms → 1.709 ms; 512 MB tek dosya
  değişmedi (~300 ms).
- Hata olursa ilgili üst düzey öğe için ilk hata raporlanır; diğer dosyalar kopyalanmaya devam eder (önce ilk hatada
  duruyordu).
- Testler: 46 geçer / 1 başarısız (bilinen hız testi) / 5 atlanır.
