# 0008. "Windows araması yerine Gezgin Fare" özelliği kaldırıldı
Date: 2026-12-19 · Status: Accepted · Agent: Claude Code (Opus 5.5) · Supersedes: 0004 (arama bölümü), 0006 (aç/kapa ve Esc bölümleri)

## Context
"Gezgin Ara" görev çubuğu düğmesi (ADR 0007) geldikten sonra kullanıcı: "Hâlâ Windows arama çubuğuna tıklayınca Gezgin
Fare araması açılıyor, bunu kaldır. Böyle olmamalı." Windows araması her zaman Windows'un kendi araması olarak kalmalı.

## Decision
Özellik koddan tamamen çıkarıldı:
- `SearchHost.exe` izleme (`EVENT_OBJECT_UNCLOAKED` kancası, öne gelme kontrolü), UI Automation ile metin okuma,
  Windows aramasına Esc gönderme, aç/kapa ve tekrar engelleme kuralları ve testleri.
- Görev çubuğu aramasını "yalnızca simge" yapma (`SearchboxTaskbarMode` yazma/geri yükleme) ve `search_replace`,
  `taskbar_search_prev` ayarları (eski ayar dosyalarındaki bu alanlar yok sayılır).
Kalanlar: arama penceresi, "Gezgin Ara" düğmesi (`--search`), Aç/Kaydet seçim kipi, kapanış animasyonu.

## Consequences
- Gezgin Fare artık Windows aramasına hiç dokunmuyor; sentetik tuş gönderme yalnızca mevcut F24 öne getirme hilesinde kaldı.
- Görev çubuğu araması bu özellik tarafından değiştirilmişse kullanıcı bir kez Windows Ayarlar'dan geri seçer (bu makinede
  2026-12-19'da `SearchboxTaskbarMode`/`...Cache` = 2 olarak geri yazıldı).
