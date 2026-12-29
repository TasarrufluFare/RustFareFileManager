# 0027. Yüzen görev çubuğu ekran üzerinde serbest yerleşir

Date: 2026-12-26 · Status: Accepted · Agent: Codex

Supersedes: 0018’in yüzen görev çubuğunda çalışma alanı ayırma kararı.

## Context
Yüzen çubuk kenarlardan boşluk bırakan sabit bir AppBar’dı. Kullanıcı taşıma, köşelerden boyutlandırma, boyut kilidi ve tam ekran uygulamalara engel olmamasını istedi.

## Decision
- Yüzen kip AppBar kaydı yapmaz ve çalışma alanı ayırmaz. Sabit çubuk mevcut yer ayırma davranışını kullanır.
- Üst tutamak taşır, dört köşe boyutlandırır. Sağ tık menüsündeki boyut kilidi köşe işlemlerini kapatır ve taşımaya izin verir.
- Çubuğun ekran koordinatları, boyutu ve kilidi saklanır. Ekran değişirse konum erişilebilir bir monitöre sığdırılır. Açılır paneller monitör sınırlarına göre çubuğun üstünde veya altında açılır.
- Tam ekran uygulama çubukla aynı monitördeyken çubuk ve açık paneller gizlenir.

## Consequences
- Dar boyutta çubuk uygulama simgelerini küçültür ve çubuktaki medya bölümünü gerektiğinde kaldırır. Ayrı medya widget’ı kullanılabilir.
