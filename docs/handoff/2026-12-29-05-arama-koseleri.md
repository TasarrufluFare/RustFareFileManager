# 2026-12-29-05 Arama köşeleri ve sıvı akışı

Agent: Codex · Branch: main

## Yapılan
- Arama penceresine DPI uyumlu yuvarlak Windows bölgesi uygulandı.
- Kapanış ayarlarına sıvı akışı eklendi.
- Hedefli arama ve animasyon testleri ile derleme geçti.

## Devam eden (yarım kalan, nerede kaldı)
- Gerçek ekranda köşe ve animasyon görünümü doğrulanmadı.

## Sıradaki adım (tek, net)
- Büyüteçten açıp farklı köşe yarıçaplarıyla kapanışı kontrol et.

## Açık sorular (kullanıcıya)
- Yok.

## Dokunulan dosyalar
- src/platform/win.rs
- src/gui/search_popup.rs
- src/gui/burst.rs
- src/gui/app.rs
- src/gui/settings_ui.rs
- docs/decisions/0051-arama-koseleri-ve-sivi-akisi.md

Genel testler 138 geçti, 4 bilinen hata ve 8 atlama var. Üç kayıt defteri erişim hatası ve indeks hız sınırı hatası.
