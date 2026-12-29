# 2026-12-26-05 Windows tuşu, ses ve simge kutuları, Explorer'sız masaüstü
Agent: Claude Code (Opus 5.6) · Branch: main · Son commit: ab395d8 (Hafifletme'den bu yana hiçbir iş commit'lenmedi)

## Yapılan
- ADR 0019'daki işler. Yeni dosyalar: `src/shell/{tray,pop,desktop,alone}.rs`.
- Explorer açıkken canlı denendi: Windows tuşuyla açma/kapama (kutu açıkken de), açılınca yazarak arama, ses kaydırıcısı,
  gizli simgeler kutusu, ipucu, OneDrive simgesine sağ tık.
- Explorer'sız masaüstü ayrı bir Windows masaüstünde (CreateDesktop) denendi, Explorer kapatılmadan: duvar kâğıdı, simgeler ve
  yerleri, seçme, sağ tık menüleri, Windows tuşu, ses kutusu, Çalıştır penceresi, çalışma alanı.
- Explorer kullanıcının izniyle gerçekten kapatılarak denendi: yaklaşık 4 sn'de kapandı; masaüstü, çubuk, çalışma alanı, 14 tepsi
  simgesi, Windows tuşu, Win+D/R/A/E/I ve bildirim balonu çalıştı. Kabuğun yenilenmesi Explorer'ı geri getirmedi; kapanınca tek
  Explorer döndü. Bulunup düzeltilenler: iki Explorer açılması, başka programın kabuk pencerelerini küçültebilmesi.
- Testler: 96 geçti / 1 başarısız (bilinen hız testi) / 8 atlandı.

- Küçültülen pencere simgesine tıklayınca bazen gelmiyordu: `active` geç yenilenince pencere yeniden küçültülüyordu; birden çok
  penceresi olan uygulamada da yalnızca önizleme açılıyordu. Artık küçük pencere hep geri gelir, hepsi küçükse son kullanılan (`App::last`).

- Aynı belirti sürdü: başlığını sürekli değiştiren pencere yenileme sayacını hep baştan kuruyor, `active` hiç güncellenmiyordu (test
  masaüstünde 0/3). Artık bekleyen yenileme ertelenmiyor, tıklama anında öndeki pencere okunuyor (`sync_active`), öne gelmezse bir kez
  daha deneniyor (3/3). Kullanıcının makinesinde nedenin bu olduğu doğrulanmadı: 15 sn'lik dinlemede hiç kabuk olayı gelmedi
  (dinleyicinin çalıştığı ayrıca sınanmadı). Gerçek Claude/Firefox ile çubuk tıklaması denenmedi.

- Pencere arkada kalıyordu, "masaüstünü göster" sırayı bozuyordu: pencereler aynı anda küçülüp açılınca her biri başkasını öne atıyor,
  Windows'un "önde" dediği pencere arkada kalabiliyordu; çubuk da onu öne almak yerine küçültüyordu. Artık `toggle_desktop` ayrı iş
  parçacığında pencereleri tek tek ve eski z-sırasıyla açar; küçülmeyi reddeden pencere geri getirmeyi engellemez. `activate` z-sırasını
  da kurar, sonucu denetler, yeni istek gelince (`ASK`) bırakır. Test masaüstünde göster+geri 0/6 → 6/6, "önde ama arkada" 0/3 → 3/3.
  Reddeden (yönetici) pencere durumu ve gerçek uygulamalarla çubuk tıklaması denenmedi.

- Mağaza uygulaması (hesap makinesi) kapanmıyordu: çerçeve pencere (`ApplicationFrameWindow`) WM_CLOSE'u Explorer'a bırakır. `close` artık
  Explorer yokken isteği içteki `CoreWindow`'a gönderir, boş çerçeveyi gizler. Gerçek hesap makinesinde aynı adımlar betikle, çubuk menüsü
  ise taklit pencereyle denendi. **Kalan:** pencerenin kendi çarpısı Explorer yokken hâlâ işlemez (başka sürecin penceresi).
- Etkin pencere çizgisi: tıklamada hemen (`expect`), olayda beklemeden (`follow`) ve daha hızlı çizilir; 157 → 42 ms (test masaüstü).
- Gizli simgeler: renkler alfayla çarpılmıyordu ve 16 → 20 büyütülüyordu; `Image::from_icon`, 16 birim, en çok 7 sütun.

- Açılan programlar Görev Yöneticisi'nde Gezgin Fare'nin altında görünüyordu (Riot Client): artık `--open` kopyası açıyor (ADR 0020).
- **Çözülmedi:** kullanıcı, Riot Client açıldıktan sonra Claude vb. pencerelerin çubuktan öne gelmediğini bildirdi. Yinelenemedi: canlıda
  çubuğa ileti göndererek 7/7, test masaüstünde meşgul/açılış penceresi/öne atılan taklitlerle 20/20 öne geldi. Tahmini düzeltme yapılmadı.

- **Öne getirme yolu baştan sona okundu ve düzeltildi; derlendi, gerçek kullanımda denenmedi** (kullanıcı bilgisayarda deneme istemedi). Kullanıcı denedi:
  sorun sürdü (sonraki madde). Buradaki "3 sonuçsuz tıklama" kanıtı yanlıştı: izleyici basılı tutulan düğmede kaydı erken kesiyordu. Düzeltilenler:
  - Yeni programın simgesi çubuğun kendi iş parçacığında yükleniyordu, yüklenemeyen her yenilemede yeniden deneniyordu → arka planda, bir kez.
  - Basma ile bırakma arasında liste değişince ya da düğme kayınca tıklama kayboluyordu → uygulama kimliğiyle eşleşir (`Bar::press`/`release`).
  - Düğmelerin arasında ve üst/alt 4 birimde ölü yer vardı → yok (`spans`).
  - Çok pencereli uygulama yalnızca önizleme açıyordu → son penceresi öne gelir (ADR 0021).
  - Araya giren üçüncü pencere yeniden denemeyi hemen bitiriyordu → ilk 400 ms sürer; sonra kullanıcının seçimi sayılır.
  - İletişim kutusu açık pencere: odak kutuya verilir, uygulama önde sayılır (`focusable`, `listed`).
  - Yanıt vermeyen pencere: iş parçacığı ona bağlanmaz (`bring_to_front`), Windows'un "Ghost" kopyası listelenmez.
  - `on_top` örtmeyen ve tıklama geçiren pencereleri saymaz; panel/menü açılınca ya da yeni istekte eski istek durur (`ASK`).
  - Yeni testler: `only_overlapping_windows_cover`, `buttons_leave_no_dead_gap` (geçti; tümü 98 / 2 / 8: hız testi ve tek başına geçen `icon_fallback_chain_works`). Tıklama zincirinin tamamı gerçek pencere
    istediği için birim testiyle kilitlenmedi.

- **Öne getirme yeniden yazıldı** (`src/shell/focus.rs`, ADR 0022). Yinelenen iki hata: küçülme işlenmeden tıklanınca pencere bir daha
  açılmıyordu; odak verilmeyince açılan pencere arkada kalıyordu. Gizli masaüstünde (ekran değişmeden) gerçek çubuk + 0/150/400 ms geç yanıt
  veren pencere: önceki paket 0/8, yeni kod 14/14, paketteki exe 5/5; "masaüstünü göster" 4/4. **Sınır:** o masaüstünde Windows odağı hiç
  vermez, küçültmeyi betik yapar; Riot/League açıkken gerçek fareyle denenmedi, kullanıcının gördüğü hatanın bu olduğu kanıtlı değil.
  Yine olursa ilk bakılacak yer `%LOCALAPPDATA%\RustFare\one-getirme.log`.

## Devam eden
- Kullanıcıda görev çubuğu geri gelmedi: kutu kapanınca açılan Explorer 0,8 sn sonra çöktü (yeni çubuk süreci aynı anda ona dokunuyordu)
  ve not silindiği için bir daha açılmadı. `ensure_explorer` artık oturmasını bekliyor ve yeniden deniyor. Uygulamanın kendi ayar koduyla
  (`shell::configure`) canlı denendi: önce kutu sonra çubuk, bir de hepsi birden kapatıldı; ikisinde de Explorer tek kopya döndü, çökmedi.
- **Denenmedi:** ayarın Ayarlar'daki kutudan açılıp kapatılması, ana uygulamayla birlikte tam akış (denemede ana uygulamanın yerini
  bir betik tuttu), oturum açılışı, Win+S/Q/X, simge sürükleme/silme, açık renk, %100 dışı ölçek, çok ekran.
- Mağaza uygulamaları Explorer yokken sessizce açılmıyor; kullanıcıya uyarı gösterme denemesi çalışmadı ve geri alındı.
- Ayrı masaüstü denemelerinin birinde duvar kâğıdı ve simgeler hiç görünmedi; neden kesin bulunamadı. Başarısız kare artık yeniden
  çiziliyor ve simgeler duvar kâğıdını beklemiyor; sonraki denemelerde yinelenmedi.

## Sıradaki adım
- Paket 22:34'te yeniden üretildi (`dist/GezginFare-Setup-0.2.1.exe`), kurulmadı. Riot/League açıkken çubuk tıklamaları denenecek.
- Kullanıcının yeni paketi kurup kutuyu açarak denemesi.

## Açık sorular
- Yok.

## Dokunulan dosyalar
src/shell/*, src/gui/{app,settings_ui}.rs, src/platform/win.rs, Cargo.toml, README.md, CONTEXT.md, AGENTS.md, docs/decisions/{0019,0020,0021,0022}, src/main.rs
