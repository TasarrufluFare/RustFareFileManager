# 0028. Görev çubuğu varsayılan olarak solda dikey ve kilitli

Date: 2026-12-26 · Status: Accepted · Agent: Codex

Supersedes: 0027’nin serbest yerleşim ve yalnızca boyut kilidi varsayımları. Serbest yerleşim bir seçenek olarak sürer.

## Context
Kullanıcı serbest yüzen çubuğun çalıştığını doğruladı. Günlük kullanım için kenara sabitleme, konum ve boyutu birlikte kilitleme, gerektiğinde çağırma ve dikey yerleşim istedi.

## Decision
- Görev çubuğu açıldığında ilk yerleşim sol kenarda, dikey ve kilitlidir. Sağ tık menüsünden dört kenar veya serbest yerleşim seçilir. Sol ve sağ kenarda düğmeler dikey sıralanır.
- Yerleşimi düzenleme kipinde tutamakla taşıma ve köşelerden boyutlandırma açılır. Kenara yakında bırakılan çubuk o kenara sabitlenir. Yerleşim ve kilit saklanır.
- Kilitli kenar çubuğu öndeki pencereyle çakıştığında gizlenir. Fare barın hizasındaki ekran kenarında kısa süre kaldığında ya da ayarlanabilir yerel bir kısayol kullanıldığında görünür. Tam ekranda fare tetikleyicisi kapalıdır. Hiçbir yerleşim çalışma alanından yer ayırmaz.
- Kenar kontrolü için klavye kancası kullanılmaz. Hızlı işaretçi zamanlayıcısı çakışma veya geçici görünme sırasında çalışır. Ön pencerenin sınırları mevcut kabuk olaylarında ve saniyelik yenilemede okunur.

## Consequences
- Dikey çubukta pencere önizlemeleri ve paneller ekranın içine açılır. Ayrıntılı medya görünümü ayrı medya widget’ında kalır.
