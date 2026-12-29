# 0018. Gizli simgeler kutusu, yüzen çubuk, ağ göstergesi, zeminsiz uygulama simgesi
Date: 2026-12-26 · Status: Accepted · Agent: Claude Code (Opus 5.6)

## Context
Ok düğmesi Gezgin Fare çubuğunu kapatıp Windows çubuğunu gösteriyordu (ADR 0016); kullanıcı bunu hata olarak bildirdi. Claude
simgesinin köşeleri mavi görünüyordu. Kullanıcı ayrıca yüzen çubuk ve Ethernet göstergesi istedi.

## Decision
- Ok düğmesi, Windows'un kendi taşma kutusunu (`NotifyIconOverflowWindow`) bizim çubuğun üstünde açar. Simgeler gerçek düğmeler
  olarak kalır; enjeksiyon ya da simge kopyalama yok (ADR 0004). Kutu yoksa ya da boşsa eski davranışa döner.
- Windows çubuğunu geçici gösterme çubuğun sağ tık menüsüne taşındı.
- Kabuk, paketli uygulama simgelerini vurgu renkli karenin üstüne koyuyor. Önce paketin `altform-unplated` dosyası okunur
  (`apps::app_icon`), yoksa kabuk simgesi kullanılır.
- Yüzen çubuk: `Settings::taskbar_float`, varsayılan kapalı. Kenarlardan 6 birim ayrık, köşeleri yuvarlak; ayrılan alan boşluğu da kapsar.
- Ağ durumu bildirimlerle aynı 5 saniyelik yoklamada okunur; tıklayınca Windows'un ağ ayarları açılır.

## Consequences
- Windows'ta görev çubuğunda "her zaman görünen" bildirim simgeleri taşma kutusunda yer almaz; onlar için sağ tık menüsündeki geçici gösterme gerekir.
- `NotifyIconOverflowWindow` Windows 10'a özgüdür.
