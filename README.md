# Gezgin Fare

Windows için Rust ile yazılmış dosya gezgini (proje adı: RustFare; exe `rustfare.exe`, ayar ve kurulum klasörleri uyumluluk için `RustFare` adını korur).

Windows 11 için Rust (egui + Windows Shell API) ile yazılmış dosya gezgini.

## Kurulum dosyası (başka bilgisayarlara kurmak için)

Hazır kurulum dosyası: [GitHub'daki son sürüm](https://github.com/TasarrufluFare/RustFareFileManager/releases/latest) (`GezginFare-Setup-<sürüm>.exe`; Gezgin Fare 0.2.0'dan itibaren Ayarlar → Sürüm'den kendini günceller) (imzasız; Windows SmartScreen ilk çalıştırmada uyarı gösterebilir). Kendiniz üretmek için:

```powershell
powershell -ExecutionPolicy Bypass -File .\build_setup.ps1
```

Çıktı: `dist\GezginFare-Setup-<sürüm>.exe` (tek dosya, ~9 MB). Bu dosyayı diğer bilgisayara kopyalayıp çalıştırmanız yeterli:

- Yönetici izni gerekmez; kullanıcı için `%LOCALAPPDATA%\Programs\RustFare` klasörüne kurar (klasör değiştirilebilir).
- Başlat menüsü ve isteğe bağlı masaüstü kısayolu oluşturur; "Ayarlar > Uygulamalar > Yüklü uygulamalar" listesine eklenir ve oradan kaldırılabilir.
- İsteğe bağlı olarak Gezgin Fare'yi varsayılan dosya yöneticisi yapar; kaldırılınca Windows Dosya Gezgini yeniden varsayılan olur.
- Yeni sürüm aynı şekilde üzerine kurulur; ayarlar korunur. Açık Gezgin Fare pencereleri kurulumda kapatılır.
- Visual C++ çalışma zamanı exe'ye gömülüdür; ek paket gerekmez. Ekran kartı sürücüsü (OpenGL 2+) gerekir.
- Exe dijital olarak imzalı olmadığından Windows SmartScreen ilk çalıştırmada uyarabilir: "Ek bilgi > Yine de çalıştır".

Sessiz (otomatik) kurulum ve kaldırma:

```powershell
.\GezginFare-Setup-0.1.0.exe /S [--dir "D:\Uygulamalar\RustFare"] [--no-desktop] [--no-launch] [--default-fm] [--no-autostart]
"$env:LOCALAPPDATA\Programs\RustFare\uninstall.exe" --uninstall --quiet [--remove-settings]
```

Simgeyi değiştirmek için `assets\make_icon.ps1` dosyasını düzenleyip çalıştırın.

## Çalıştırma

```powershell
cargo run --release
```

İsteğe bağlı olarak bir klasör veya dosya yolu verilebilir (dosya verilirse klasörü açılır ve dosya seçilir):

```powershell
.\target\release\rustfare.exe "C:\Klasör"
```

## Özellikler

- **Kristal arayüzü:** Ayarlar → Görünüm → Arayüz'den seçilen geometrik görünüm (kesik köşeli kartlar, altıgen Giriş, disk halkaları); bütün özellikler ve kısayollar aynı.

- **Gezinme:** sekmeler, geri/ileri/yukarı, düzenlenebilir adres çubuğu + alt klasör açılır menülü kırıntı yolu, `%ORTAM%` değişkenleri, UNC yolları, yeni pencere
- **Gezinti bölmesi:** Giriş, Galeri, OneDrive ve diğer bulut klasörleri (Dropbox, Google Drive… Windows'a kayıtlı olanlar), Hızlı erişim (sabitle/kaldır), Bu bilgisayar (kullanıcı klasörleri ve sürücüler, genişletilebilir klasör ağacı), Ağ (ağdaki bilgisayarlar ve cihazlar), Linux (WSL dağıtımları), Geri Dönüşüm Kutusu. Öğeler Windows Gezgini'nin kendi gezinti bölmesi listesinden okunur; adres çubuğuna `ağ`, `linux`, `galeri` veya `\\BİLGİSAYAR` yazılabilir
- **Görünümler:** çok büyük / büyük / orta / küçük simgeler, liste, ayrıntılar (sıralanabilir, boyutlandırılabilir ve gizlenebilir sütunlar), döşemeler, içerik; Windows küçük resimleri ve simgeleri, Ctrl+fare tekerleğiyle boyut
- **Seçim:** tıklama, Ctrl/Shift ile çoklu seçim, lastik bant (fareyle kutu) seçimi, klavyeyle gezinme, yazarak atlama, tümünü seç / ters çevir
- **Dosya işlemleri:** yeni klasör/dosya/zip, yerinde yeniden adlandırma, toplu yeniden adlandırma, kes/kopyala/yapıştır (Windows Gezgini ile ortak pano), sürükle-bırak (uygulama içinde, dışarıdan içeri ve Gezgin Fare'den diğer uygulamalara: Gezgin, masaüstü, e-posta, tarayıcı…), çakışma iletişim kutusu (değiştir/atla/ikisini de sakla), Geri Dönüşüm Kutusu'na veya kalıcı silme, geri al/yinele, kısayol oluşturma ve yapıştırma, ZIP'e sıkıştırma ve ayıklama; ilerleme çubuğu ve iptal ile arka planda çalışır
- **Windows entegrasyonu:** varsayılan uygulamayla açma, Birlikte aç, Yönetici olarak çalıştır, Windows Özellikler penceresi (tekli/çoklu), yerel Windows sağ tık menüsü ("Daha fazla seçenek göster": Gönder, Paylaş, üçüncü taraf uygulamalar, sürücü biçimlendirme/çıkarma…), Windows "Yeni" menüsü, ağ sürücüsü bağlama/kesme, Terminal/PowerShell'de açma
- **Arama:** alt klasörlerde anlık arama (joker karakter `*`, `?` desteği), sonuçlarda konum sütunu ve "Dosya konumunu aç"
- **Tüm bilgisayarda arama (Everything benzeri):** sabit disklerdeki tüm dosya/klasör adları bir kez taranıp yerel bir dizine (`%LOCALAPPDATA%\RustFare\index.bin`) kaydedilir. Sonraki açılışlarda dizin anında yüklenir, arka planda tazelenir ve değişiklikler canlı izlenir. Yönetici izni gerekmez. Arama kutusunun yanındaki **[Bu konum | Tüm bilgisayar]** seçicisiyle tek tıkla kapsam değişir; kutuda yazı varsa arama yeni kapsamda hemen yinelenir ve seçim hatırlanır. Ctrl+Shift+F her yerden tüm bilgisayar aramasına geçer. Giriş ve Bu bilgisayar'da arama her zaman tüm bilgisayarda yapılır. Sözdizimi: `kelime kelime`, `"tam ifade"`, `*.pdf`, `ext:pdf;docx`, `file:`, `folder:`, `!hariç`, `klasör\ad`. Sürücü seçimi, hariç tutulan klasörler ve yeniden oluşturma için Ayarlar > Arama bölümünü kullanın. 1 milyon adda bir sorgu birkaç ms ile 300 ms arasında sürer.
- **Dosyaları Gezgin gibi açma:** bir görsel, müzik veya video açıldığında Fotoğraflar / Medya Oynatıcı aynı klasördeki diğer dosyalara ok tuşlarıyla geçebilir (sıra, uygulamadaki sıralamayla aynıdır). Birden çok seçili dosya tek pencerede açılır ve odaktaki öğe gösterilir. Bunun için "Aç" komutu, Dosya Gezgini'nin yaptığı gibi görünmez bir Gezgin klasör görünümü üzerinden çalıştırılır.
- **Arka planda çalışma (Ayarlar > Başlangıç ve sistem; kurulumda varsayılan açık):** oturum açılınca `rustfare.exe --background` ile penceresiz başlar ve sistem tepsisinde simgesi olur (sol tık: aç; sağ tık: Aç / Yeni pencere / Çıkış). Pencere kapatılınca tepside çalışmaya devam eder; klasörler anında açılır, Gezgin pencereleri yakalanır, Ctrl+G her zaman çalışır. Kayıt yalnızca kullanıcının `HKCU\…\Run\GezginFare` değeridir; kaldırmada silinir.
- **Diğer uygulamalarla tümleşme (Ayarlar > Başlangıç ve sistem):**
  - *Gezgin pencerelerini yakalama:* Gezgin Fare varsayılan dosya yöneticisiyken ve açıkken, başka uygulamaların doğrudan açtığı Dosya Gezgini pencereleri ("Klasörde göster" gibi) gizlenip kapatılır; aynı klasör seçili dosyayla birlikte Gezgin Fare'de açılır. Denetim Masası gibi dosya sistemi olmayan konumlar Gezgin'de kalır.
  - *Aç/Kaydet pencerelerinde hızlı geçiş:* herhangi bir programın dosya iletişim kutusunda **Ctrl+G** pencereyi Gezgin Fare'deki etkin klasöre götürür (dosya adı korunur); isteğe bağlı olarak pencere açılınca kendiliğinden geçer. Yalnızca Windows olay kancaları kullanılır.
  - *Dosya seçici (isteğe bağlı):* bir program dosya ya da klasör seçtirmek istediğinde Windows penceresi yerine ana pencereyle aynı arayüzde (klasör görünümleri, gruplama, kenar çubuğu, arama) bir dosya penceresi açılır; son dosyanın alındığı klasörden devam eder (tür süzgeci ve çoklu seçim dahil). Kaydetme pencereleri, yönetici olarak çalışan programlar ve kendi penceresini çizen programlar Windows'taki gibi kalır; kod enjeksiyonu yoktur.
- **Görev çubuğu atlama listesi:** Gezgin Fare görev çubuğuna sabitliyse simgesine sağ tıklayınca Dosya Gezgini'ndeki gibi **Sabitlenmiş** (Hızlı erişim) ve **Sık kullanılanlar** klasörleri ile "Yeni pencere" görevi çıkar. Sık kullanılanlar, açtığınız klasörlerin sıklık ve yakınlık puanına göre belirlenir. Listeden kaldırılan öğe Gezgin Fare'den de kaldırılır. Ayarlar > Başlangıç ve sistem > Görev çubuğu bölümünden açılıp kapatılabilir.
- **Son kullanılanlar (Hızlı erişim):** Konum sütunu; sağ tık menüsünde "Dosya konumunu aç", "Listeden kaldır" (Del, Ctrl ile çoklu seçim) ve "Tüm son kullanılanları temizle" (onaylı) seçenekleri var. Ayrıca listeyi gizleme seçeneği bulunuyor. Bu işlemler yalnızca Windows'un "Son kullanılanlar" kısayollarını siler; dosyaların kendisine dokunmaz.
- **Önizleme/ayrıntılar bölmesi:** küçük resim, metin içeriği, tarihler, boyut, klasör boyutu hesaplama, Gizli/Salt okunur öznitelikleri
- **OneDrive / bulut eşitleme durumu:** bulut klasörlerinde Gezgin'deki gibi "Durum" sütunu ve simge rozetleri (yalnızca çevrimiçi, bu cihazda, her zaman bu cihazda, eşitleniyor, karşıya yükleme/indirme bekleniyor, hata, uyarı, eşitleme dışı); önizleme bölmesinde durum satırı; sağ tıkta "Bu cihazda her zaman tut" ve "Alan boşalt". Durum, Windows'un `System.StorageProviderState` özelliğinden ve yer tutucu dosya özniteliklerinden okunur; eşitleme sürerken birkaç saniyede bir yenilenir
- **Galeri:** Windows 11 Gezgini'ndeki gibi Resimler kitaplığındaki (veya seçtiğiniz klasörlerdeki) fotoğraf ve videolar, ay ay gruplanmış ve iki yana yaslı küçük resim satırlarında; koleksiyon seçimi, klasör ekleme/kaldırma, boyut kaydırıcısı (Ctrl+tekerlek), sağda yıllara atlayan zaman çizelgesi; seçim, sürükle-bırak, kopyalama, silme ve önizleme bölmesi diğer görünümlerdeki gibi çalışır
- **Geri Dönüşüm Kutusu:** listeleme, geri yükleme, kalıcı silme, boşaltma
- **Varsayılan dosya yöneticisi (Ayarlar > Başlangıç ve sistem):** etkinleştirilince klasör/sürücü açmak, Win+E ve görev çubuğundaki Dosya Gezgini simgesi Gezgin Fare'yi açar. Yalnızca geçerli kullanıcının kayıtlarını (`HKCU\Software\Classes`) değiştirir, yönetici izni gerekmez; kapatınca yalnızca Gezgin Fare'yin eklediği anahtarlar silinir. Etkinleştirmeden önce `rustfare.exe`'yi kalıcı bir klasöre kopyalayın
- **Windows 11 tarzı başlık çubuğu:** sekmeler başlık çubuğunda; simge durumuna küçült / büyüt / kapat düğmeleri arayüzle bütünleşik (kapat üzerine gelince kırmızı, büyüt düğmesinde Windows 11 yaslama düzenleri menüsü). Boş alandan sürükleme, çift tıklayarak büyütme, kenarlardan yeniden boyutlandırma, gölge ve Aero Snap korunur. Ayarlardan standart başlık çubuğuna dönülebilir
- **Okunabilirlik koruması (varsayılan açık):** saydamlıkta yazılar arka plan ne olursa olsun okunur kalır: saydam panellerin arkasına otomatik olarak tema renginde bulanık Akrilik katman konur, pencere opaklığı en az %80 tutulur ve yazılar tam siyah/beyaz çizilir
- **Renkler (Ayarlar > Renkler):** klasör adları, dosya adları ve ikincil yazılar (tarih/tür/boyut) için yazı renkleri; başlık çubuğu, adres/komut çubuğu, gezinti bölmesi, dosya alanı, önizleme bölmesi, durum çubuğu ve menüler/Ayarlar/iletişim kutuları için panel renkleri (düğmeler, açılır menüler, kaydırıcılar, onay kutuları ve giriş kutuları bulundukları panelin rengine göre otomatik türetilir; Ayarlar penceresi de renk ve saydamlık ayarlarına uyar); saydam panellere karışan ton rengi ve yoğunluğu; 18 hazır renk teması (Gece mavisi, Orman, Terminal, Yakut, Lagün, Sakura, Retro 98, Yüksek kontrast…). Yazı rengi seçilmeyen panellerde yazılar panel rengine göre otomatik siyah/beyaz olur; seçilen yazı rengi dosya alanıyla düşük kontrastlıysa uyarı ve tek tıkla düzeltme sunulur
- **Hafifletme (Ayarlar > Hafifletme):** belleği ve işlemciyi en çok kullanan programlar, açılışta başlayan programları aç/kapa (Görev Yöneticisi ile aynı kayıt), pencere animasyonları ve Windows Search hizmeti. Hiçbir program kapatılmaz; her değişiklik aynı yerden geri alınır
- **Görev çubuğu ve masaüstü widget'ları (Ayarlar > Başlangıç ve sistem):** Windows görev çubuğunun yerine geçen akıcı çubuk; kendi Başlat paneli (arama, sabitlenenler, güç) ve bildirim paneli (takvim, ses, bildirimler), isteğe bağlı yüzen görünüm, gizli bildirim simgeleri kutusu, ses kaydırıcısı, Windows tuşuyla açılan Başlat, ağ durumu, canlı pencere önizlemesi, medya denetimi, tekerlekle ses. Masaüstünde saat, medya ve sistem durumu kartları. Windows çubuğu yalnızca gizlenir, kapatınca geri gelir. Deneysel "Explorer'sız masaüstü" seçeneği explorer.exe'yi kapatıp masaüstünü de Gezgin Fare'ye verir (bazı Mağaza uygulamaları bu sırada açılmayabilir)
- **Fare yan düğmeleri:** 4. düğme geri, 5. düğme ileri (Gezgin gibi)
- **Açılış animasyonu:** pencere açılırken yaklaşık 0,2 sn yumuşakça belirir (Ayarlar > Görünüm > Animasyon'dan kapatılabilir)
- **Klasör bazlı görünüm:** Grupla, Sırala ve Görünüm ayarları her klasör için ayrı hatırlanır (Sırala menüsünden sıfırlanabilir)
- **Tek pencere:** Gezgin Fare açıkken bir klasör açılırsa mevcut pencerede yeni sekme olur; yalnızca ilk açılış tam başlatma süresini öder (Ctrl+N ayrı pencere açar)
- **Temalarım (Ayarlar > Renkler):** görünümü (renkler, saydamlık, köşeler, arayüz biçimi) adıyla kaydetme, paylaşım kodu ya da dosyayla paylaşma; Windows'un açık/koyu moduna göre seçilen iki tema arasında kendiliğinden geçiş
- **Ayarlar paneli (Ctrl+,):** tema, vurgu rengi, arayüz ölçeği, satır yüksekliği, köşe yuvarlaklığı, varsayılan görünüm; pencere opaklığı, panel ve yan bölme saydamlığı, Windows 11 Mica / Akrilik / Mica Alt arka plan efektleri ve hazır ayarlar; dosya davranışları; başlangıç konumu
- **Diğer:** canlı klasör izleme (dışarıdaki değişiklikler anında görünür), gizli/korunan dosyaları ve uzantıları göster/gizle, açık/koyu tema, ayarların ve açık sekmelerin kalıcılığı, tüm Windows Gezgini klavye kısayolları (F1 ile listelenir)

## Testler

Testler **yalnızca** `testfiles/` içinde, özgün test dosyalarının kopyalarının bulunduğu geçici
`_rf_test_*` alt klasörlerinde çalışır ve iş bitince bu klasörleri siler.

```powershell
cargo test
```

Pano ve Geri Dönüşüm Kutusu testleri sistem durumunu etkilediği için varsayılan olarak atlanır:

```powershell
cargo test -- --ignored
```

## Hız

Windows 11 Dosya Gezgini ile karşılaştırma için [docs/BENCHMARK.md](docs/BENCHMARK.md) dosyasına bakın.

## Lisans

[PolyForm Noncommercial 1.0.0](LICENSE): ticari olmayan her amaçla kullanabilir, değiştirebilir ve paylaşabilirsiniz;
dağıtırken lisansı ve atıf satırını ("Required Notice") korumanız gerekir. **Ticari kullanım yasaktır.**
Üçüncü taraf parçaları kendi lisanslarıyla gelir: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
