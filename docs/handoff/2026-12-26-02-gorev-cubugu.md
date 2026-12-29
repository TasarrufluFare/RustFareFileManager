# 2026-12-26-02 Görev çubuğu ve widget'lar
Agent: Claude Code (Opus 5.6) · Branch: main · Son commit: ab395d8 (bu iş ve Hafifletme commit'lenmedi)

## Yapılan
- `src/shell/` (ADR 0016): görev çubuğu, canlı önizleme, medya denetimi, saat/medya/sistem widget'ları.
  Ayarlar → Başlangıç ve sistem → "Görev çubuğu ve masaüstü" (varsayılan kapalı).
- Canlı denendi (`--shell` doğrudan başlatılarak): açma/küçültme, önizleme, Başlat, Gezgin Ara, ses tekerleği, menüler, bildirim
  alanı, bildirim merkezi, masaüstünü göster, tam ekranda gizlenme, süreç öldürülünce ve kapatınca Windows çubuğunun dönmesi.

## Devam eden
- Denenmedi: ayar kutusundan uçtan uca açma (kurulu sürüm ana örnekti), menüdeki "Windows görev çubuğuna dön", medya
  düğmeleri, widget sürükleme ve konumun saklanması, Explorer yeniden başlatma, %100 dışı ölçek.
- `git stash` içindeki yarım dizin işi duruyor (bkz. 2026-12-26-01).

## Sıradaki adım
- `build_setup.ps1` ile paketi kurup ayarı açmak ve yukarıdaki denenmeyenleri kontrol etmek.

## Açık sorular
- Sonraki parça hangisi: Başlat menüsü mü, bildirimler/hızlı ayarlar mı?

## Dokunulan dosyalar
src/shell/*, src/main.rs, src/gui/{app,settings_ui}.rs, src/platform/win.rs, Cargo.toml, README.md, CONTEXT.md, AGENTS.md, docs/decisions/0016
