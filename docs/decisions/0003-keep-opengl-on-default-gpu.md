# 0003. OpenGL ve varsayılan (tümleşik) GPU'da kal
Date: 2026-12-18 · Status: Accepted (ölçüme dayalı; kullanıcı onayı bekleniyor) · Agent: Claude Code (Opus 5.5)

## Context
ADR 0002 hedefi: boşta ~0 kaynak, işlemde hız. Ölçümler `docs/BENCHMARK.md` §4'te. Üç GPU seçeneği denendi
(geçici değişikliklerle, hiçbiri commit'lenmedi): wgpu (eframe `wgpu` özelliği + `Renderer::Wgpu`), NVIDIA'yı
zorlama (`NvOptimusEnablement` / `AmdPowerXpressRequestHighPerformance` dışa aktarımı, `/EXPORT` bağlayıcı argümanı gerekli), mevcut OpenGL.

## Decision
- Çizim katmanı OpenGL (`glow`, eframe varsayılanı) kalır; wgpu eklenmez.
- Harici GPU zorlanmaz; Windows'un seçtiği GPU (hibrit dizüstünde Intel) kullanılır.

## Consequences
- wgpu: +6 MB exe, ~2× açılış CPU, ~3× bellek, daha yavaş pencere. NVIDIA: ~2× açılış CPU, +107 MB bellek, pil tüketimi; pencere süresi aynı.
- Kalan iyileştirme alanları GPU dışı: dizinin bellekteki boyutu (~57 MB) ve temel uygulama belleği (~85 MB, büyük kısmı OpenGL sürücüsü + yazı tipleri olabilir — ölçülmedi).
- NVIDIA isteğe bağlı bir ayar olarak istenirse: `build.rs`'e `/EXPORT` satırları + `main.rs`'e iki `#[unsafe(no_mangle)] static` yeterli.
