# 2026-12-18-04 Arama penceresi yeniden tasarımı
Agent: Claude Code (Opus 5.5) · Branch: perf/gpu-resources · Karar: docs/decisions/0005-search-popup-redesign.md

## Yapılan
- Kullanıcı testi sonrası: Windows araması korumalı Esc ile kapanıyor (yalnızca arama öndeyken); siyah ilk kare giderildi.
- Saydamlık bozulması yeniden üretilemedi (macenta zemin testi); kullanıcı tarafında düzeldi.
- Arama penceresi: Sabitlenenler (Gezgin Fare sabitlenen klasörleri + `search_pins`), Uygulamalar (`shell:AppsFolder`, arka planda yüklenir, simgeler önbellekli), Son kullanılanlar; yazınca uygulamalar + dosyalar. Sağ tık sabitle.
- Ana pencerenin arka plan efekti/panel saydamlığı arama penceresine uygulanır (efekt yoksa opak); DWM yuvarlak köşe.
- Ayarlar: neon aç/kapa + yoğunluk, köşe yuvarlaklığı (0–24 px).
- Türkçe İ/ı eşleştirme hatası test ile yakalanıp düzeltildi.
- Ekran görüntüleriyle doğrulandı (boş, "hesap", "calc").

## Doğrulanmayan
- Akrilik/Mika açıkken arama penceresinin görünümü (kullanıcının ayarında efekt kapalı).
- Sağ tık sabitleme ve uygulama başlatma tıklamayla denenmedi (Enter/çift tık yolu `win::open`).

## Sıradaki adım
- Kullanıcı Win+S ile dener; geri bildirime göre ince ayar.
