# 2026-12-27-08 Smooth güvenlik incelemesi

Agent: Codex · Branch: main · Son commit: ab395d8

## Yapılan

- `fursonek/smooth` v0.6.0 (`f8599a83c7216d11eca02cb884f4af203839281f`) kaynak kodu, bağımlılıklar, yayın iş akışı ve resmi Windows ikilisi statik olarak incelendi. İncelenen çalışma yollarında belirgin zararlı davranış görülmedi. Pano geçmişi, bildirim ve oturum verilerine yerel erişim gizlilik açısından önem taşıyor.
- Resmi EXE’nin SHA-256 özeti `bf679294d0c67624f6a3b18cb7696f0d0abe8dab573194613a09f0adfe42cfc8` yayımlanan özetle eşleşti. GitHub derleme kaydının içeriği aynı dosya ve commit’i gösterdi. Kayıt imzası bağımsız doğrulanmadı. EXE Authenticode imzası taşımıyor. OSV sorgusu kilit dosyasındaki 38 paket sürümü için kayıt döndürmedi.
- Eski sürümlerdeki Defender bildirimleri [#71](https://github.com/fursonek/smooth/issues/71), [#274](https://github.com/fursonek/smooth/issues/274) ve [#438](https://github.com/fursonek/smooth/issues/438) incelendi. Bunların doğru ya da yanlış alarm olduğuna dair bağımsız doğrulama bulunamadı. EXE çalıştırılmadı ve inceleme ortamında Defender hizmeti durmuş olduğundan yerel tarama yapılmadı.

## Devam eden

- RustFare tepsi sorunu önceki devir notunda kaldığı noktada. Bu oturumda RustFare kodu değişmedi.

## Sıradaki adım

- Tepsi çalışması yeniden ele alınırsa `2026-12-27-07-tepsi-kayit-sirasi.md` dosyasından devam et.

## Açık sorular

- Güvenlik görüşünü güçlendirmek için mevcut EXE’nin izole bir ortamda davranış analizi ve bağımsız taraması gerekir.

## Dokunulan dosyalar

- Bu devir notu. İncelenen kopya ve ikili, Git tarafından izlenmeyen `target/smooth-audit-f8599a8` dizininde.
