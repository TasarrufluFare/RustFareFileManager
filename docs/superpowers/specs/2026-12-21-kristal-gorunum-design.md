# Kristal görünüm — tasarım

Tarih: 2026-12-21 · Durum: onaylandı (kullanıcı: "Yes, write the design") · Örnek ekranlar:
`.superpowers/brainstorm/kovan-kristal-v2.html` (bu belgenin görsel karşılığı; ilk denemeler `kovan-yonler.html`).

## Amaç ve neden

Gezgin Fare'nin klasik Windows Gezgini görünümüne ek olarak, **kendine özgü, oyun ya da bağımsız uygulama gibi
görünen** ikinci bir arayüz. Geometrik şekiller (kesik köşeli "kristal" kartlar, altıgen petek, elmas düğümler,
halkalar) kimliği verir. Kullanıcının koşulu: **kullanım kolaylığı.** Kovan ve Yörünge denemeleri güzel bulundu ama
günlük işte (tarama, sıralama, çok öğe, klavye) zorlaştırdıkları kabul edildi. Seçilen yön: düzen klasik bir dosya
yöneticisi kadar tahmin edilebilir, görünüş geometrik.

## Hedefler

- Ayarlar → Görünüm'de **"Arayüz: Klasik / Kristal"** seçimi; yeniden başlatmadan anında geçiş. Varsayılan: Klasik.
- Kristal'de **bütün özellikler aynen erişilebilir**: sekmeler, gezinme, yol, arama (bu konum / tüm bilgisayar),
  seçim (tık, Ctrl, Shift, sürükleyerek), sürükle-bırak (içeri/dışarı), kopyala/kes/yapıştır, yeniden adlandırma,
  yeni öğe, sağ tık menüsü (Gezgin Fare'nin ve Windows'un), sıralama ve gruplama, hızlı önizleme (Space), önizleme
  bölmesi, bölünmüş görünüm (Ctrl+Shift+S) ve karşılaştırma, arşivleri klasör gibi açma, bulut durum rozetleri,
  işler ve ilerleme, bildirimler, Aç/Kaydet seçim kipi şeridi, Geri Dönüşüm Kutusu, Bu bilgisayar, Galeri, ağ.
- Bütün klavye kısayolları aynen geçerli.
- 10.000 öğelik klasör klasik görünüm kadar akıcı; boşta CPU kullanımı değişmez (ADR 0002).
- Açık ve koyu temada okunur; vurgu rengi ve Mica/Akrilik/panel saydamlığı ayarları Kristal'e de uygulanır.

## Hedef olmayanlar (bu sürümde)

- Yörünge düzeni ve dairesel (radyal) sağ tık menüsü.
- Klasör geçişlerinde yakınlaşma ya da sürekli dönen/titreyen animasyonlar (yalnızca üzerine gelme ve seçim parıltısı).
- Arama penceresinin (Gezgin Ara) yeniden tasarımı: zaten kendi görünümü var.
- Dosya motorunda (`engine`) ya da Windows tümleşmesinde (`platform`) herhangi bir değişiklik.

## Başarısızlık sayılacaklar (çalışsa bile)

- Klasik görünümde bulunan bir özelliğe Kristal'den ulaşılamaması.
- Kristal'in büyük klasörde klasikten belirgin yavaş olması ya da boşta sürekli yeniden çizim yapması.
- Yazıların renkli şekiller ya da saydam zemin üstünde okunmaz olması.
- Klasik görünümün davranışının değişmesi.

## Kısıtlar

- egui 0.32 (glow), mevcut `App` durum ve `Action` akışı; yeni crate bağımlılığı yok.
- ADR 0004 antivirüs sınırları (bu iş zaten yalnızca çizim).
- Arayüz dili Türkçe; mevcut metinler korunur.

## Yaklaşımlar

1. **Ayrı, sıfırdan Kristal arayüzü** (`gui/kristal/` kendi düzeni ve etkileşimiyle, yalnızca `Action` gönderir).
   Serbest ama seçim, sürükle-bırak, yeniden adlandırma, gruplar, sağ tık gibi ~450 satırlık etkileşim kodunu
   (`views.rs` `draw_folder`) yeniden yazmak gerekir; özellik kaçırma riski yüksek.
2. **Kaplama (seçilen):** etkileşim ve yerleşim mantığı ortak kalır; Kristal yalnızca **çerçeveyi** (üst çubuk, sol ray,
   HUD, Giriş ekranı) kendisi çizer, klasör alanında da **öğe çizimini ve ızgara ölçülerini** değiştirir.
   `draw_folder` zaten yerleşimi `Lay::new(view, …)` ile hesaplayıp her öğeyi `paint_item(…)` ile çiziyor; bu iki
   nokta Kristal'e göre dallanır. Özellikler kendiliğinden korunur.
3. **Yalnızca renk teması** (klasik düzene kesik köşe ve renk): en ucuz, ama "normal bir dosya yöneticisine
   benzememeli" isteğini karşılamaz.

Kullanıcı Kovan/Yörünge/Kristal örneklerini gördü, kullanım kolaylığı gerekçesiyle "Kristal çalışma alanı + Kovan
giriş ekranı" birleşimini onayladı; uygulama yaklaşımı (2) benim kararım.

## Görünüm (kullanıcının onayladığı örnek ekranlara göre)

### Çerçeve
- **Üst çubuk** (tek satır, kesik köşeli): geri / ileri / yukarı; **yol zinciri** (her düzey bir elmas düğüm + ad,
  aralarında ince çizgi; son düzey dolu ve parlayan; düğüme tıklayınca o klasöre; yol metnini düzenlemek için
  zincirin boş yerine tıklama/Ctrl+L klasikteki gibi); **ızgara/liste düğmesi**; **arama kutusu** (kapsam seçimi
  klasikteki gibi).
- **Eylem şeridi** (üst çubuğun hemen altında, ince; örnek ekranlarda yoktu, bütün özelliklere erişim için gerekli —
  benim kararım): klasik komut çubuğunun (`draw_commands`) bütün içeriği Kristal biçiminde. Solda "Yeni" menüsü
  (klasör, metin, zip, Windows Yeni menüsü), kes/kopyala/yapıştır/yeniden adlandır/sil/özellikler simge düğmeleri
  (kesik köşeli kare düğmeler), sonra **Sırala**, **Görünüm**, **⋯** menüleri, sağda önizleme ve ayarlar. Menülerin
  içeriği klasik menü işlevleri yeniden kullanılarak aynen (gruplama, sütunlar, boyut, iki klasörü karşılaştır,
  geri al/yinele, ağ sürücüsü, kısayollar…). Geri Dönüşüm Kutusu'ndayken klasikteki gibi Geri yükle / Kalıcı sil /
  Boşalt / Yenile düğmeleri bu şeritte görünür.
- **Sekmeler**: üst çubuğun üstünde, kesik köşeli küçük sekmeler; özel başlık çubuğu ayarı (`custom_titlebar`)
  klasikteki gibi uygulanır (sekmeler başlıkta, pencere düğmeleri sağda).
- **Sol ray** (gezinti bölmesinin yerine): klasik gezinti bölmesinin **bütün girdileri ve davranışı** (benim
  kararım): Giriş, Galeri, bulut sağlayıcıları (OneDrive…), sabitler, Bu bilgisayar, Ağ, Linux, Geri Dönüşüm;
  açılır klasör ağacı, her satırın kendi sağ tık menüsü ve üstüne dosya bırakma aynen. Klasik `nav_row`/ağaç
  mantığı yeniden kullanılır, yalnızca satır çizimi değişir: satır başında küçük elmas (açılır ağaçta ▸/▾ yerine
  elmasın dönmesi), etkin satır dolu elmas ve vurgulu zemin. Rayın altında **Diskler**: her sürücü bir doluluk
  halkası + harf, altında "kullanılan / toplam" (diskler yalnızca rayda; Giriş ekranında ayrıca yok). Gezinti
  bölmesini gizleme ayarı rayı gizler; genişliği klasikteki gibi sürüklenerek değişir.
- **HUD** (durum çubuğunun yerine, altta kesik köşeli şerit): solda öğe sayısı / seçim sayısı ve boyutu, ortada
  süren iş (ad, yüzde, kalan süre), sağda parlayan ilerleme çubuğu. Birden çok iş varsa ilki + "+N iş". Klasik
  "İşlemler" penceresi (iptal düğmeleriyle) Kristal'de de klasikteki gibi kendiliğinden açılır (benim kararım:
  davranış değişmesin); HUD'a tıklamak onu öne getirir/açar.
- **Önizleme bölmesi**: sağda kesik köşeli panel; görüntüde hafif tarama çizgisi deseni; altında ayrıntılar ve
  "Aç / Paylaş / Dönüştür" gibi düğmeler (mevcut eylemler). İçerik klasik `draw_preview` ile aynı bilgi.

### Giriş ekranı (Kovan)
- **Sabitlenenler**: düz üstlü altıgenler, iki satırlık zikzak petek, en fazla 12 göz; her gözün sağ tık menüsü
  klasik sabit satırınınkiyle aynı (aç, yeni sekmede aç, sabitlemeyi kaldır…). Sonuncusu kesikli **"+ Sabitle"**
  gözü (benim kararım): üstüne bir klasör bırakılınca onu sabitler; tıklanınca "Bir klasörü buraya sürükleyin ya
  da klasöre sağ tıklayıp Sabitle'yi seçin" ipucunu gösterir (yeni klasör seçme penceresi yok). 12'den fazla sabit
  varsa fazlası peteğin altında normal Kristal ızgarasında.
- **Son açılanlar**: 3 sütunlu hizalı Kristal kartları (şekil + ad + konum/zaman/boyut).
- Klasik Giriş ekranındaki diğer bölümler (varsa) aynı sırayla, Kristal kartlarıyla.

### Klasör alanı
- **Izgara kipi**: kesik köşeli kartlar (yaklaşık 110×140 nokta, yakınlaştırma ayarıyla ölçeklenir), satır satır;
  kartta büyük **tür şekli**, altında ad (uzunsa "…") ve ikinci satır (klasörde öğe sayısı, dosyada boyut). Resim ve
  videolarda küçük resim, renkli bir daire/şekil içinde. Seçili kartın köşesinde küçük elmas işaret, odaktaki kartta
  parlayan kenar. Kartların üstünde sıralama başlıkları (AD / TARİH / TÜR / BOYUT; tıklayınca sıralar, ok yönü).
- **Liste kipi**: aynı dil, sütunlu satırlar (Ad, Değiştirme, Tür, Boyut + klasikteki görünür sütunlar); adın solunda
  küçük tür şekli; Boyut sütununun yanında dosya boyutunu logaritmik gösteren ince renkli çubuk. Sütun genişliği ve
  görünürlüğü klasik ayarlarla aynı.
- **Kip eşlemesi**: Kristal'in iki kipi mevcut `ViewMode`'a eşlenir — Ayrıntılar ve Liste → Kristal liste; diğer
  altısı → Kristal ızgara (kart boyutu: Çok büyük/Büyük → büyük kart, Orta/Döşemeler/İçerik → orta, Küçük → küçük).
  Böylece klasör başına hatırlanan görünüm ayarı iki arayüzde de anlamlı kalır.
- **Geri yazma** (benim kararım): üst çubuktaki ızgara düğmesi, mevcut kip zaten ızgara türündeyse dokunmaz, değilse
  `Large` yazar; liste düğmesi mevcut kip `List`/`Details` ise dokunmaz, değilse `Details` yazar. Kart boyutu
  Görünüm menüsünde üç seçenekle: Küçük (`Small`), Orta (`Medium`), Büyük (`Large`). Ctrl+fare tekerleği Kristal'de
  yalnızca farklı görünen adımlar arasında gezer: liste (`Details`) → küçük → orta → büyük kart.
- Gruplama, boş klasör mesajı, hata mesajı, arama sonuçları (Klasör sütunu/ikinci satır) klasikteki gibi.

### Tür şekilleri ve renkleri
| Tür | Şekil | Renk |
|---|---|---|
| Klasör | altıgen (düz üstlü) | sarı `#f5c542` |
| Görüntü / video | daire (küçük resim içinde) | pembe `#ff6fb1` |
| Belge (pdf, doc, ppt, xls…) | üçgen | turuncu `#ffb347` |
| Metin / kod | eğik kare | yeşil `#7ce38b` |
| Arşiv | elmas | mor `#b18cff` |
| Uygulama / kısayol | beşgen | mavi `#6fb8ff` |
| Diğer | kare | gri |

Türe göre sınıflandırma uzantıdan yapılır (mevcut tür adlarıyla aynı kaynak). Sanal kabuk öğeleri klasörse altıgen.

### Renk paleti
- Koyu tema: zemin `#05090b → #11232a` (radyal), panel `#0b171c`, kenar `#1f4b46`, vurgu ayarlardaki vurgu rengi
  (ayar yoksa `#22d3a6`), yazı `#e6f6f1`, ikincil yazı `#7fb8ab`.
- Açık tema: aynı yapının açık karşılığı (zemin açık gri-yeşil, panel beyaz, kenar vurgu renginin %35'i, yazı koyu).
- Panel saydamlığı ve Mica/Akrilik ayarları klasikteki `area_fill` mantığıyla uygulanır; okunabilirlik koruması
  açıkken Kristal'de de aynı alt sınırlar geçerlidir.
- Kullanıcının bölge renkleri (`settings.colors`; Renkler sekmesi) ayarlıysa Kristal paletinin önüne geçer
  (benim kararım): Başlık → sekmeler ve üst çubuk, Araç çubuğu → eylem şeridi, Gezinti → ray, İçerik → klasör alanı,
  Önizleme → önizleme paneli, Durum → HUD. Ayarlanmamış bölgeler Kristal paletini kullanır.

## Davranış kuralları

- Ok tuşları ızgarada satır/sütun olarak, listede satır olarak; Home/End/PageUp/PageDown klasikteki `Lay` ile aynı.
- Etkileşim kodu (seçim, sürükleme kutusu, sürükle-bırak, çift tık, yeniden adlandırma kutusu, sağ tık menüleri,
  `item_menu` / `bg_menu`) ortak; Kristal yalnızca kartın dikdörtgenini ve çizimini belirler.
- Arayüz değiştirilince açık sekmeler, seçim ve kaydırma konumu korunur.
- Boşta yeniden çizim yok: parıltı durağandır; yalnızca üzerine gelme/seçim değişince çizilir.

## Kodlama kararları (benim)

- Ayar: `Settings::ui_style: UiStyle { Classic, Kristal }` (`#[serde(default)]`, varsayılan `Classic`).
- Yeni modül `src/gui/kristal.rs` (gerekirse `kristal/` altında birkaç dosya): çerçeve çizimi (üst çubuk, ray, HUD,
  sekmeler), Giriş peteği, `paint_item_kristal`, şekil/palet yardımcıları, kesik köşe ve altıgen geometri.
- `ui.rs::draw` başında `UiStyle::Kristal` ise Kristal çerçevesi çizilir (sekmeler, üst çubuk, eylem şeridi, ray, HUD); klasik `draw_tabs/draw_address/
  draw_commands/draw_status/draw_nav` yerine. Merkez alan (`draw_main`, bölünmüş görünüm, Giriş hariç konumlar)
  ortak; Giriş Kristal'de peteğe dallanır.
- `views.rs`: `Lay::new` ve `paint_item` `ui_style`'a göre dallanır (Kristal ızgara ölçüleri, Kristal öğe çizimi).
  Bu Kristal Giriş dışındaki bütün klasör/arama görünümlerini kapsar.
- Bu bilgisayar, Geri Dönüşüm, Galeri, ağ: içerikleri klasik çizimle kalır, Kristal paleti `Visuals` üzerinden
  uygulanır (ilk sürümde ayrı Kristal çizimi yok).

## Doğrulama

- Birim testleri: kesik köşe/altıgen geometri, tür → şekil eşlemesi, `ViewMode` → Kristal kip/kart boyutu eşlemesi,
  Kristal ızgarada ok tuşu hedef hesabı (`Lay`).
- Canlı: release derleme, Kristal'e geç, her özelliği bir kez dene (liste yukarıda "Hedefler"); 10.000 öğelik
  `testfiles/_rf_bench/liste_10000` klasöründe kaydırma; `bench/idle_bench.ps1` ile boşta CPU klasikle karşılaştırma.
- Klasik görünümün ekran görüntüsü değişikliklerden önce ve sonra aynı.

## Yapanın kararına bırakılanlar

- Kart ve satır ölçülerinin piksel ayrıntıları, yazı boyutları, parıltı şiddeti (örnek ekranlara yakın kalarak).
- Açık tema renklerinin tam değerleri.
- Sekmelerin kesik köşe biçimi ve sekme şeridinin yüksekliği.
