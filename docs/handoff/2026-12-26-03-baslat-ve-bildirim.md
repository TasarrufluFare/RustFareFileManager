# 2026-12-26-03 Başlat ve bildirim panelleri, net simgeler
Agent: Claude Code (Opus 5.6) · Branch: main · Son commit: ab395d8 (Hafifletme, görev çubuğu ve bu iş commit'lenmedi)

## Yapılan
- `src/shell/{panel,start,center,notes}.rs` ve simge küçültme (ADR 0017).
- Canlı denendi: iki panel, arama, uygulama açma, sağ tık ve güç menülerinin açılması, takvim, ses çubuğu, bildirim listesi.

## Devam eden
- Windows tuşu: yeniden kontrol edildi, Windows Başlat'ını açıyor. Neden ADR 0017'de; kullanıcı düzeltilmesini istemedi.
- Denenmedi: güç komutları, bildirim silme/temizleme, Başlat'a sabitleme, yönetici olarak çalıştırma, Wi-Fi/Bluetooth (bu makinede yok).

## Sıradaki adım
- Kullanıcı yeni paketi kurup deneyecek; Windows tuşu için kararı beklenecek.

## Açık sorular
- Windows tuşu bizim Başlat'ı açsın mı?

## Dokunulan dosyalar
src/shell/*, Cargo.toml, README.md, CONTEXT.md, AGENTS.md, docs/decisions/0017
