# 0006. Arama penceresi kapanış patlaması ve görev çubuğu aç/kapa
Date: 2026-12-18 · Status: Accepted · Agent: Claude Code (Opus 5.5) · Builds on: 0004, 0005

## Context
Kullanıcı: Gezgin Fare arama penceresi açıkken görev çubuğu arama düğmesine hızlı basınca Windows araması arada
görünüyor; ayrıca pencere kapanırken pikseller ekrana saçılan minik bir patlama animasyonu olsun, Ayarlar'dan açılıp kapansın.

## Decision
1. **Aç/kapa:** Arayüz pencere durumunu izleyiciye bildirir (`shellwatch::set_search_popup_open`). Pencere açıkken
   Windows araması gelirse aranın kendisi kapatılır, bizimki yeniden öne gelir (metin korunur). Pencere son 400 ms içinde
   kapandıysa (düğmeye basınca odağı kaybetti) bu basış "kapat" sayılır: Windows araması kapatılır, yeniden açılmaz.
2. **Patlama (`gui/burst.rs`, `search_close_burst`, varsayılan açık):** Kapanış karesinde arayüz yine tam çizilir;
   pencerenin görüntüsü GDI ile ekrandan 48×36 ızgara olarak alınır (`win::sample_screen`, `CAPTUREBLT`; `GetDIBits`
   bitmap seçili değilken). Pencere hemen gizlenir (DWM geçişi kapalı). Parçacıklar tıklamaları geçiren, odak almayan,
   kenar yumuşatması kapalı bir katmanda 0,65 sn dışa saçılır, düşer ve küçülerek kaybolur.
3. Katman katmanlı (layered) pencere olduğundan OpenGL'in saydam pikselleri siyah görünür: siyah renk anahtarı
   (`LWA_COLORKEY`) ile saydam yapılır; bu yüzden yarı saydamlık yok (sönme yerine küçülme), tam siyah pikseller 1'e çekilir.

## Consequences
- Windows aramasının bir an görünmesi tamamen kalkmaz (küresel klavye kancası gerekir; ADR 0004 antivirüs sınırı).
- Patlama yalnızca kendi pencere alanımızın ekran görüntüsünü kullanır; başka pencerelere dokunmaz.

## Addendum (kullanıcı: "animasyon çok keskin, göz yoruyor")
- Katman artık tıklamaları geçiren (katmanlı) pencere değil: katmanlı pencerede OpenGL yarı saydamlığı ve kenar
  yumuşatması çalışmıyordu, parçacıklar sert ve opaktı. Normal saydam pencere + boş bölgeli `DwmEnableBlurBehindWindow`
  (yalnızca alfa kanalı) kullanılır; pencere gizli oluşturulup saydamlık ayarlanınca gösterilir (ilk kare siyah olmaz).
  Bedel: animasyon süresince (0,5 sn) o alana tıklama gitmez; pencere odak almaz.
- Daha sakin: 0,5 sn, düşük hız (40–180 nokta/sn), yumuşak yavaşlama, hafif çekim, yuvarlatılmış kenarlı kareler,
  baştan başlayan sönme. Ekran görüntüleriyle doğrulandı (60/200/380 ms).

## Addendum (tanı günlüğüyle bulunan hata)
- Arama penceresi kullanırken kendiliğinden kapanıyordu. Geçici günlük: kapanma sebebi Esc tuşu, öndeki pencere
  Gezgin Fare'nin kendisi. Windows araması açılırken hem açılma hem öne gelme olayında Esc gönderiliyordu; ilki aramayı
  kapatınca ikincisi öne geçen Gezgin Fare penceresine gidiyor, tepsideyken uyuyan çizim döngüsü bunu bir sonraki fare
  hareketinde işliyordu.
- Düzeltme: Esc yalnızca arama öndeyken ve 700 ms içinde bir kez; pencere ilk 1 sn Esc'i yok sayar; açıkken girdi en geç
  250 ms'de işlenir.
- İkinci tanı turu: Windows araması üzerinden açılınca egui ikinci pencerenin odağını hiç "true" bildirmiyordu; "2 sn'de
  odak yoksa kapan" kuralı her açılışı 2 sn sonra kapatıyordu (kullanıcı tıklasa da). Odak artık `GetForegroundWindow`
  ile okunur; vazgeçip kapanma yok: odak hiç alınamadıysa kullanıcı başka bir pencereye geçince kapanır.

## Addendum (görev çubuğu büyüteç ikonuna peş peşe tıklama)
- Esc tekrar engeli 700 ms idi: ikinci tıklamanın Esc'i engelleniyor, Windows araması açık kalıyordu. Artık yalnızca
  aynı açılışın art arda olayları (açılma + öne gelme, ~10 ms arayla) tek sayılır: 150 ms (`SAME_OPENING`).
- Öndeki pencere değişince (ör. görev çubuğuna basınca) izleyici arama penceresini hemen uyandırır; pencere 250 ms'e kadar
  gecikmeden kapanır. Kapanıştan sonra 250 ms içinde gelen Windows araması "kapatma düğmesinin yan etkisi" sayılır
  (`TOGGLE_OFF_WINDOW`; eskiden 400 ms: sonraki tıklamayı da yutuyordu).
- Karar fonksiyonları (`is_new_opening`, `is_toggle_off`) saf ve testli.
- Canlı ölçüm (gerçek fare tıklamalarıyla, 1 ms yoklama, 6 tıklama / 220 ms aralık): pencere açıkken büyüteç düğmesine
  tıklayınca Windows araması her seferinde yaklaşık **215–227 ms** öndeki pencere oluyor (6 tıklamada 2–3 kez, toplam
  ~430–665 ms). Odak görev çubuğuna değil doğrudan Windows aramasına geçiyor.
- Süreyi kısaltmak için iki yol denendi ve **işe yaramadı** (aynı ölçüm): (a) arama penceresini arayüz karesini
  beklemeden izleyici iş parçacığından öne almak: 211–229 ms; (b) Windows araması penceresini `ShowWindow(SW_HIDE)` ile
  gizlemek: 209–668 ms. Süre Windows aramasının kendi açılış geçişinden geliyor; dışarıdan kısaltılamıyor. İkisi de geri alındı.
- Kalıcı çözüm adayı (yapılmadı, kullanıcı kararı bekliyor): görev çubuğu aramasını gizlemek (`SearchboxTaskbarMode=0`) ve
  Win+S'i `DisabledHotkeys` + `RegisterHotKey` ile doğrudan Gezgin Fare'ye bağlamak; böylece Windows araması hiç açılmaz.

