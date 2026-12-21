# 2026-12-21-01 rustyfiles ve Flow Launcher özellikleri
Agent: Claude Code (Opus 5.5) · Branch: main · Son commit: (bu notun commit'i)

## Yapılan
- Arke (AGPL, kod alınmadı), rustyfiles (MIT) ve Flow Launcher (MIT) incelendi; hiçbiri çalıştırılmadı.
- ADR 0009 hızlı Geri Dönüşüm Kutusu, 0010 paralel kopya, 0011 arama sıralaması (push edildi: c097dbd).
- ADR 0012: varsayılan FM yedeği, kutu güvenliği, yapıştırınca dosya, görüntü dönüştürme, arşivler, hızlı önizleme,
  bölünmüş görünüm + karşılaştırma, Gezgin Ara komutları (bu commit'ler henüz push edilmedi).

## Devam eden
- Yok. Yeni özellikler yalnızca birim testleriyle doğrulandı; arayüzde elle denenmedi.

## Sıradaki adım
- Release derleyip arayüzde dene: Ctrl+Shift+S bölünmüş görünüm (tıklayınca etkin bölme, karşılaştır), Space hızlı önizleme,
  7z çift tıklama, Ctrl+V ile ekran görüntüsü yapıştırma, Gezgin Ara'da "kilit", "bluetooth", "yt …", "vsc".

## Açık sorular
- Push ve kurulum paketi yeniden oluşturulsun mu?

## Dokunulan dosyalar
src/platform/{fastrecycle,imaging,win,win_tests,mod}.rs, src/engine/{fsops,jobs}.rs + testler,
src/gui/{app,ui,views,settings_ui,search_popup,search_commands,mod}.rs, Cargo.toml, docs/decisions/0012, AGENTS.md
