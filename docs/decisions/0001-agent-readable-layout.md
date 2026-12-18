# 0001. Ajanların hızlı okuyacağı klasör ve doküman düzeni
Date: 2026-12-18 · Status: Accepted · Agent: Claude Code (Opus 5.5)

## Context
Kullanıcı isteği: "RustFareFileManager dizinindeki kodları ve dizinleri profesyonel şekilde düzenle, önemli kararların tümünü backup md dosyalarında kronolojik olarak tut, sohbeti de sürekli bir md dosyasına kaydet … birden çok yapay zeka ajanın birbirinin işine aksama olmadan devam edebilmesi için handoff md dosyaları tut." `src/` altında 18 düz dosya vardı (app.rs 3.3k satır); import döngüsü yok (graphify).

## Decision
- `src/` üç klasöre ayrıldı: `engine/` (fsops, index, jobs), `platform/` (win, tray, shellwatch, jumplist, launch), `gui/` (app, ui, views, gallery, settings_ui, colors, icons, cloud). Ad `core` değil `engine`: Rust `core` crate'iyle çakışır.
- Yalnızca taşıma; davranış değişmedi. Yollar `crate::<klasör>::<modül>`.
- Test dosyaları modülün yanına: `engine/fsops/tests.rs`, `engine/index/tests.rs`, `platform/win_tests.rs`.
- Tek giriş dosyası `AGENTS.md` (`CLAUDE.md` onu içe aktarır), sözlük `CONTEXT.md`.
- `docs/decisions/` (ADR), `docs/handoff/` (devir notları), `docs/log/chat.md` (hook ile sohbet kaydı), `docs/plans/`.
- Kod haritasını (graphify) yalnızca kullanıcı üretir; ajanlar `GRAPH_REPORT.md` okur. Graf dosyaları git dışı.
- Kökteki `build_setup.ps1` yerinde kaldı: `$PSScriptRoot`'u çalışma klasörü yapar, taşınırsa bozulur.

## Consequences
- Ajan önce `AGENTS.md` → en yeni handoff → gerekirse ADR okur; kodu baştan taramaz.
- `app.rs`, `win.rs`, `ui.rs` hâlâ büyük; bölmek ayrı bir karar (sonraki ADR).
- Taşımadan sonra graphify haritası eski yolları gösterir; kullanıcı `graphify update .` çalıştırmalı.
