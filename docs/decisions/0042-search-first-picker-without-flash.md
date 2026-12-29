# 0042. Arama öncelikli dosya seçici; Windows penceresi hiç görünmez

Date: 2026-12-27 · Status: Accepted · Supersedes: 0041 (seçimin ana pencerede yapılması ve gizleme zamanı) · Agent: Claude Opus 5.6

## Context
Kullanıcı 0041'i gerçek kullanımda denedi: çalışıyor, ama Windows penceresi bir an görünüyor. Ayrıca farklı bir tasarım istedi; üç düzenden arama öncelikli olanı seçti ve seçicinin son dosyayı aldığı klasörde açılmasını istedi.

Ölçüm (Windows 10 19045, görünmez masaüstü, ayrı süreç): pencerenin içindeki `DUIViewWndClassName`, pencere gösterilmeden 107–172 ms önce oluşuyor. O anda açma, klasör ve kaydetme pencereleri ayırt edilebiliyor ve pencere başka süreçten saydam yapılabiliyor.

## Decision
- `EVENT_OBJECT_CREATE` (süreç dışı) ile `DUIViewWndClassName` görülünce, `pick::shape` uyuyorsa pencere `WS_EX_LAYERED` + alfa 0 yapılır ve bekçi süreç başlatılır. Kanca yalnızca ayar açıkken kurulur. Kaydetme pencerelerine dokunulmaz.
- Saydam pencere UI Automation ile okunabilir kalır; seçici çizilince 0041'deki gibi gizlenir.
- Vazgeçilen her yolda (`native`, bekçi, sahipsiz pencere taraması) saydamlık geri alınır. Arayüz 3 sn içinde çizmezse Windows penceresi döner.
- Seçici ayrı bir egui penceresidir (`gui::picker`); ana pencere ve sekmeleri değişmez, tepsideyse tepside kalır.
- `Settings::last_pick` son gönderilen öğeyi tutar; seçici onun klasöründe açılır ve onu işaretler. Klasör yoksa son kullanılanlar açılır. Tek kayıt vardır, programa göre ayrılmaz.

## Consequences
- Ayar açıkken her pencere oluşturma olayı izleyiciye gelir; sınıf adı denetimi dışında iş yapılmaz.
- İzleyici o anda meşgulse pencere yine kısa süre görünebilir.
- Seçici yeniden boyutlandırılamaz; başlığından tutulup taşınır.
