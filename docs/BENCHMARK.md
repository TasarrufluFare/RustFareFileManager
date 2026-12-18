# RustFare ve Windows 11 Dosya Gezgini: hız karşılaştırması

Ölçüm tarihi: 13.12.2026. Windows 11, yerel SSD (C:), sürüm derlemesi (`--release`).
Tüm ölçümler `testfiles\_bench` altında üretilen yapay veriyle yapıldı; sonra bu veri silindi.

## 1. Kullanıcının gördüğü süre (uçtan uca)

Uygulamayı başlatıp 10.000 dosyalık bir klasörü açma. 5 tekrar, medyan:

| | RustFare | Windows Gezgini |
|---|---:|---:|
| Klasör içeriği ekranda | **120 ms** | 910 ms |

- RustFare her seferinde **soğuk başlatıldı**: yeni süreç, OpenGL başlatma ve klasörün okunması dahil.
- Gezgin zaten çalışan `explorer.exe` içinde yeni bir pencere açtı; yani avantajlı başladı.
- Gezgin için "içerik ekranda" anı, ilk dosya UI Automation ağacında göründüğünde ölçüldü. Bu sorgu
  yaklaşık 20 ms gecikme ekler, dolayısıyla Gezgin'in gerçek süresi en fazla ~20–30 ms daha kısadır.

## 2. Dosya motoru (aynı işlem, arayüz olmadan)

RustFare'in kendi motoru ile Windows kabuk motoru karşılaştırıldı. Windows tarafında Gezgin'in de
kullandığı API'ler çağrıldı: kopyalama/silme için `IFileOperation`, listeleme için kabuk öğe
numaralandırması (Ad, Boyut, Değiştirme tarihi, Tür sütunlarıyla). 5 tekrar, medyan; büyük dosyada 3 tekrar.

| İşlem | RustFare | Windows kabuğu | Fark |
|---|---:|---:|---:|
| 10.000 dosyalık klasörü listeleme | **13 ms** | 176 ms | RustFare ~13× hızlı |
| 5.000 küçük dosya (8 KB, 50 klasör) kopyalama | **3,35 sn** | 14,6 sn | RustFare ~4,4× hızlı |
| 5.000 küçük dosyayı kalıcı silme | **0,64 sn** | 1,78 sn | RustFare ~2,8× hızlı |
| 512 MB tek dosya kopyalama | 328 ms | 385 ms | yaklaşık eşit (ikisi de `CopyFileEx`) |

RustFare özyinelemeli arama: 5.050 öğe içinde `*_007.txt` için 12 ms.

## 3. Bellek

| | Bellek |
|---|---|
| RustFare (10.000 öğelik klasör açık) | 73 MB özel bellek |
| Gezgin (yeni klasör penceresi açılınca) | +27 MB (pencereyi barındıran süreç toplam 122 MB) |

Gezgin pencereleri zaten çalışan bir süreç içinde açıldığından tek pencerenin bellek maliyeti
doğrudan kıyaslanamaz.

## Neden fark var?

- **Listeleme:** RustFare, dizin taramasının (`FindNextFile`) döndürdüğü boyut, tarih ve öznitelikleri
  doğrudan kullanır. Kabuk ise her öğe için ayrı bir nesne oluşturup özellik deposu sorgular.
  Sıralama anahtarları da öğe başına bir kez hesaplanır.
- **Kopyalama/silme:** `IFileOperation` her öğe için kabuk bildirimleri, çakışma ve güvenlik
  denetimleri ile geri alma kaydı yürütür. RustFare çakışmaları işlemden önce bir kez sorar, sonra
  doğrudan dosya sistemi çağrıları yapar.
- **Büyük dosya:** iki taraf da işletim sisteminin `CopyFileEx` motorunu kullandığı için hız disk
  tarafından belirlenir.

## Kendiniz ölçmek için

```powershell
cargo build --release --example bench
.\target\release\examples\bench.exe "$PWD\testfiles\_bench" 5
cargo build --release
powershell -ExecutionPolicy Bypass -File .\bench\gui_bench.ps1 -Runs 5
Remove-Item -Recurse .\testfiles\_bench
```

Ölçüm aracı güvenlik için yalnızca yolu `\testfiles\` içeren bir klasörde çalışır.
`gui_bench.ps1`, `bench.exe`'nin oluşturduğu `liste_10000` klasörünü kullanır; Gezgin'de yalnızca
bu klasörü açar ve açtığı pencereleri kapatır.
