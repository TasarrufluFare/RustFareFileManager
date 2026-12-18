# 0002. GPU ve kaynak kullanımı hedefleri
Date: 2026-12-18 · Status: Accepted · Agent: Claude Code (Opus 5.5)

## Context
Kullanıcı isteği: "Uygulama CPU üzerinde çalışıyor, GPU üzerine çalıştırıp minimum kaynak kullanımı ve maksimum hızı elde etmek istiyorum. Kodu dokümante et." Bulgu: arayüz zaten GPU'da çiziliyor (eframe varsayılanı `glow`/OpenGL); `wgpu` da derleniyor ama kullanılmıyor. Asıl CPU yükü bilinmiyordu.

## Decision (kullanıcıyla sorgulama turunda kararlaştırıldı)
1. Önce ölç, sonra değiştir. Ölçülenler: boşta CPU %, RAM (MB), 10 bin dosyalı klasör açılışı, arama süresi, exe boyutu. Sonuçlar `docs/BENCHMARK.md`.
2. "GPU" = çizim GPU'da kalır, CPU'daki gereksiz iş azaltılır. OpenGL→wgpu (DX12) geçişi yalnızca ölçüm kazanç gösterirse. GPU compute (arama/küçük resim) yapılmaz: iş disk ve Windows Shell'e bağlı.
3. Çatışmada: boşta kaynak ~0; kullanıcı işlem yaptığında hız öncelikli, bellek makul sınırda.
4. Her Windows 10/11'de açılmalı; GPU sorunluysa yazılımsal çizime düşen geri dönüş zorunlu.
5. Dokümantasyon: yalnızca değişen koda `///` yorumları + bu ve sonraki ADR'lar.
6. Yeni crate yok; kullanılmayan çizim katmanı `Cargo.toml`'dan kapatılabilir.

## Consequences
- Değişiklikler ölçüm sonuçlarına bağlı; plan `docs/plans/` altında onaya sunulur.
