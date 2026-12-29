# 0041. Dosya açma penceresinin yerine Gezgin Fare seçicisi

Date: 2026-12-27 · Status: Accepted · Supersedes: 0004 (yalnızca 3. madde) · Agent: Claude Opus 5.6

## Context
Kullanıcı, herhangi bir programda (ör. Claude → Add files) Windows'un dosya penceresi yerine Gezgin Fare'nin açılmasını istiyor. ADR 0004'teki seçim kipi Windows penceresini gizlemiyor, iptalde onu öne getiriyor ve öne gelmeyi bir kez deniyordu. Enter ve sağ tık → Aç (`Action::OpenSelected`) seçim kipine hiç bakmıyor, dosyayı programa göndermek yerine kendi uygulamasında açıyordu.

Windows 10 19045'te, görünmez bir masaüstünde gerçek pencerelerle ölçülenler:
- Yeni açma penceresi gizliyken yazma, onay ve iptali işler; `"tam yol" "tam yol"` farklı klasörlerden de kabul edilir.
- Klasör seçmede `IDOK` iletisi yalnızca klasöre girer; düğmeye `BM_CLICK` seçer.
- Çoklu seçim izni UI Automation ile, süzgeçler tür kutusundan okunur. Pencere gizlenince UI Automation bilgisi okunamaz.
- Kancalı eski pencerelerde açma ile kaydetme dışarıdan ayırt edilemez.

## Decision
- `platform::pick` pencereyi tanır, özelliklerini okur, seçim kipini ister. Windows penceresi ancak arayüz seçim kipini çizdikten sonra gizlenir.
- Seçim ayrı bir sekmede yapılır (`gui::picker`); iptal özgün pencereyi de iptal eder. "Windows penceresi" düğmesi seçimi geri verir.
- Yazma başarısızsa, dosya reddedilirse, pencere 5 sn içinde kapanmazsa, Gezgin Fare tepsiye iner ya da donarsa Windows penceresi yeniden gösterilir.
- Pencere gizliyken Gezgin Fare ölürse `--dialog-guard` süreci pencereyi gösterir. Bekçi başlamazsa pencere gizlenmez.
- Eski tarz pencereler gizlenmez; 0004'teki yardımcı kip onlarda sürer. Yeni kaydetme pencereleri kapsam dışıdır.
- Seçim sürerken açılan ikinci pencere Windows'ta kalır.
- İzleyici, başka bir Gezgin Fare süreci mutex'i tutuyorsa vazgeçmek yerine kapanmasını bekler.

## Consequences
- Windows penceresi, seçim kipi hazır olana kadar kısa süre görünür.
- Yönetici olarak çalışan programlara ileti gönderilemez; orada Windows penceresi kalır. Kendi penceresini çizen programlar algılanmaz.
- Seçim sırasında ikinci, penceresiz bir `rustfare.exe` süreci görünür; pencere kapanınca biter.
- Yeni kanca, enjeksiyon, süreç öldürme ya da kayıt defteri değişikliği yok (0004 sınırı).
