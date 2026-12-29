# 2026-12-26-04 Gizli simgeler, yüzen çubuk, Ethernet
Agent: Claude Code (Opus 5.6) · Branch: main · Son commit: ab395d8 (Hafifletme, görev çubuğu, paneller ve bu iş commit'lenmedi)

## Yapılan
- ADR 0018'deki işler. Panellerde sağ tık menüsü farenin altına açılıyor (yukarı açılıp satırı örtüyordu).
- Windows çubuğunu geçici gösterme menüden çağrılınca hemen kapanıyordu; düzeltildi.
- Canlı denendi: gizli simgeler kutusu, Ethernet düğmesi, tek bildirim silme ve tümünü temizleme (yalnızca deneme bildirimleriyle),
  Başlat'a sabitleme ve kaldırma, yüzen ve klasik görünüm.

## Devam eden
- Windows tuşu hâlâ Windows Başlat'ını açıyor (ADR 0017); kullanıcı düzeltme istemedi.
- Denenmedi: gizli simgelere tıklama/sağ tık, yönetici olarak çalıştırma, güç komutları, Ayarlar'daki yüzen çubuk kutusu, açık renk, %100 dışı ölçek.

## Sıradaki adım
- Kullanıcının yeni paketi denemesi.

## Açık sorular
- Windows tuşu bizim Başlat'ı açsın mı?

## Dokunulan dosyalar
src/shell/*, src/gui/{app,settings_ui}.rs, Cargo.toml, README.md, CONTEXT.md, docs/decisions/0018
