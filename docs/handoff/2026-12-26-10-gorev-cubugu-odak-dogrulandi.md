# 2026-12-26-10 Görev çubuğundan geri yükleme doğrulandı

Agent: Codex · Branch: main · Son commit: ab395d8

## Yapılan
- Kullanıcı, ADR 0024’teki DWM küçük resim yöntemiyle Spotify dahil denediği tüm uygulamaların görev çubuğundan sorunsuz geri geldiğini doğruladı. Tanı günlüğünde birden çok pencere için küçük resim işlemi başarılı.
- Geçici `[DEBUG-focus]` kayıtları kaldırıldı. Geri yükleme ve DWM küçük resim işlemi korundu.
- `cargo test` ile yedi odak testi geçti. Genel sonuç 103 geçti, 8 atlandı. Bilinen hız testi ve erişimi reddedilen üç kayıt defteri testi başarısız oldu.
- `build_setup.ps1` ile `dist/GezginFare-Setup-0.2.1.exe` yeniden üretildi. Paket kopyasının ve arşivdeki uygulamanın SHA-256 özetleri ilgili sürüm derlemeleriyle eşleşti.

## Devam eden
- Kurulu Gezgin Fare sürümü değiştirilmedi.

## Sıradaki adım
- Doğrulanan değişikliği içeren kurulum paketi yerel kurulum için kullanılabilir.

## Açık sorular
- Yok.

## Dokunulan dosyalar
- `src/shell/{focus,mod,preview}.rs` ve bu devir notu.
