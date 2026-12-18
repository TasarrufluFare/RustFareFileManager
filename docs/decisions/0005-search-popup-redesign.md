# 0005. Arama penceresi yeniden tasarımı
Date: 2026-12-18 · Status: Accepted · Agent: Claude Code (Opus 5.5) · Builds on: 0004

## Context
Kullanıcı denemesi: Windows araması bir an görünüp kapanıyor, Gezgin Fare penceresi açılıyor (beklenen). İstek: saydamlık
efektleri geçerli olsun; uygulama listesi, son kullanılanlar, sabitlenenler olsun; köşeler daha yuvarlak; temaya uygun
neon efekt; neon ve köşe yuvarlaklığı Ayarlar'dan düzenlenebilsin.

## Decision (sorgulama turunda kararlaştırıldı)
1. Boş durum: arama kutusu; "Sabitlenenler" (Gezgin Fare'nin sabitlenmiş klasörleri + arama penceresinde sabitlenenler);
   "Uygulamalar" (alfabetik); "Son kullanılanlar" (Windows Son kullanılanlar). Yazınca: önce eşleşen uygulamalar, sonra dosyalar.
2. Uygulamalar `shell:AppsFolder`'dan (Başlat'ın listesiyle aynı; 179 uygulama ~625 ms, arka planda bir kez okunur);
   `shell:AppsFolder\<kimlik>` ile Windows'un kendi yöntemiyle başlatılır. Simgeler arka planda yüklenip önbellekte tutulur.
3. Sağ tık: yalnızca "Sabitle / Sabitlemeyi kaldır" (`Settings::search_pins`).
4. Pencere ana pencerenin arka plan efektini (Akrilik/Mika) ve panel saydamlığını kullanır; efekt yoksa zemin opak.
5. Neon: vurgu renginde yumuşak parıltı (pencere kenarı, arama kutusu, seçili öğe); Ayarlar: aç/kapa + yoğunluk.
6. Köşeler: Windows 11 yuvarlak pencere köşesi (DWM) + içerideki öğeler için Ayarlar'dan köşe yarıçapı.

## Addendum (kullanıcı testi 2)
- Donma: liste her karede yeniden kuruluyor ve her sonuç için diske "klasör mü" soruluyordu (987 sonuçta kare başına
  ~40 ms, 10 bin sonuçta ~400 ms). Liste artık girdiler değişince kurulur (önbellek), klasör bilgisi sonuçtan alınır: ~4 µs.
- Tepside hemen kapanma: Windows araması Esc ile kapanırken odağı önceki pencereye (tepsideki görünmez ana pencere)
  veriyordu. Açılıştan sonraki 800 ms odak kaybı sayılmaz ve pencere yeniden öne getirilir; 2 sn'de odak alınamazsa kapanır.
- Windows araması görüntüsü: `EVENT_OBJECT_UNCLOAKED` ile arama açıldığı anda yakalanır (öne gelmeyi beklemeden).
  Tamamen yok etmek küresel klavye kancası ister (antivirüs sınırı nedeniyle yapılmaz).
