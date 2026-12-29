# 2026-12-26-07 Önizleme ve odak tanısı

Agent: Codex · Branch: main · Son commit: ab395d8

## Yapılan
- Kullanıcı Spotify ve Claude’da pencerenin görev çubuğu simgesine tıklayarak görünmediğini, önizlemenin üzerine gelince görünür olup kaldığını bildirdi.
- Önizleme açılırken DWM küçük resmi kaydediliyor ve gösteriliyor. Kartın üzerine gelmek yalnızca önizleme görünümünü değiştiriyor. Kartın kendisine tıklamak ise `Act::Activate` gönderiyor.
- Mevcut `RUSTFARE_OPEN_LOG` yoluna `[DEBUG-focus]` kayıtları eklendi. Kayıtlar tıklamanın kabulünü, geri yükleme isteğini, odak sonucunu ve önizleme adımlarını pencere başlığı olmadan ilişkilendiriyor.
- `cargo build` ile `target/debug/rustfare.exe` üretildi. Kurulu uygulama ve çalışan kabuk değiştirilmedi.

## Devam eden
- Komut ortamında `EnumWindows` kullanıcı masaüstü için pencere döndürmedi. Tanı sürümüyle gerçek tıklama henüz kaydedilmedi.

## Sıradaki adım
- Kullanıcı masaüstünde tanı sürümünü `RUSTFARE_OPEN_LOG` ayarlanmış olarak başlat. Spotify simgesine bir kez tıkla, ardından önizlemeye git ve `[DEBUG-focus]` satırlarından durumu karşılaştır. Neden doğrulandığında geçici tanı kayıtlarını kaldır.

## Açık sorular
- Simgeye tıklanınca seçilen pencere küçültülmüş durumda mı kalıyor, yoksa Windows onu açık ve önde bildirirken pencere ekranda görünmüyor mu?

## Dokunulan dosyalar
- `src/shell/focus.rs`, `src/shell/mod.rs`, `src/shell/preview.rs` ve bu devir notu.
