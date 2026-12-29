# 2026-12-29-02 Windows araçları araması

Agent: Codex · Branch: main · Son commit: ab395d8

## Yapılan

- Gezgin Ara kataloğuna ortam değişkenleri, Komut İstemi ve sık kullanılan Windows yönetim araçları eklendi.
- Türkçe ve ASCII arama yazımları eşitlendi. Katalog ifadelerinde çok sözcüklü eşleşme desteklendi.
- Araçlar sabit hedeflerle açılıyor. Sorgu komut olarak çalıştırılmıyor.
- ADR 0049 eklendi.
- Hedefli testler ve cargo build geçti. Genel testlerde 137 geçti, 4 başarısız, 8 atlandı. Üç kayıt defteri erişim hatası ve bilinen indeks hız sınırı hatası görüldü.

## Devam eden

- Windows araçlarının gerçek arayüzden açılması elle doğrulanmadı.

## Sıradaki adım

- Gezgin Ara'da ortam değişkenlerini ve cmd sonuçlarını açarak doğrula.

## Açık sorular

- Yok.

## Dokunulan dosyalar

- src/gui/search_commands.rs
- src/gui/search_popup.rs
- docs/decisions/0049-windows-araclari-arama.md
