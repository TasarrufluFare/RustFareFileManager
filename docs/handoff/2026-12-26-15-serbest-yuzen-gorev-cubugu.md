# 2026-12-26-15 Serbest yüzen görev çubuğu

Agent: Codex · Branch: main · Son commit: ab395d8

## Yapılan
- Yüzen panel, mevcut Gezgin Fare yüzen görev çubuğu kipinde uygulandı. Üst tutamak çubuğu taşır, dört köşe boyutlandırır. Sağ tık menüsündeki boyut kilidi köşeleri devre dışı bırakır. Konum, boyut ve kilit kalıcıdır.
- Yüzen çubuk AppBar kaydı yapmaz ve çalışma alanından yer ayırmaz. Tam ekran pencerede açık çubuk ve paneller gizlenir. Önizleme ve açılır paneller üst veya alt tarafta monitöre sığdırılır.
- `cargo build` geçti. Üç yeni geometri testi dahil genel sonuç 107 geçti, 8 atlandı. Bilinen dizin hız testi ve erişimi reddedilen üç kayıt defteri testi başarısız oldu.
- Karar ADR 0027’de.
- `dist/GezginFare-Setup-0.2.1.exe` üretildi. Kurulum programı ve paket içindeki uygulama, ilgili sürüm derlemeleriyle özet üzerinden doğrulandı. Kurulum yapılmadı.

## Devam eden
- Etkileşim gerçek fareyle, farklı DPI’lı ekranlarda ve tam ekran video/oyunla doğrulanmadı. Ayrı masaüstünde ikinci kabuk başlatma denemesi yapıldı. Kurulu kabuk tek örnek kilidini kullanıyordu. Çalışan kabuk kapatılmadı.

## Sıradaki adım
- Kullanıcı masaüstünde yüzen çubuğu taşı, dört köşeyi dene, boyutu kilitle ve çubuğun aynı monitördeki tam ekran YouTube videosunda gizlenip çıkışta döndüğünü doğrula.

## Açık sorular
- Yok.

## Dokunulan dosyalar
- `src/shell/{bar,floating,gfx,mod,preview}.rs`, `src/gui/settings_ui.rs`, ADR 0027 ve bu devir notu.
