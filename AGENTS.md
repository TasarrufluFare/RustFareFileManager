# AGENTS.md — RustFare (Gezgin Fare)

Windows 11 için Rust ile yazılmış dosya gezgini: egui (eframe 0.32) + Windows Shell API (`windows` 0.62). Tek exe: `rustfare.exe`; kurulum paketi ayrı crate `installer/`.

## Önce bunları oku (bu sırayla, gerektiği kadar)

1. `docs/handoff/` içindeki **en yeni** dosya: önceki ajan ne yaptı, sıradaki adım ne.
2. `CONTEXT.md`: alan terimleri (Entry, Tab, Job…) — kodda bu adları kullan.
3. `docs/decisions/`: neden böyle yapıldığı (ADR, numara sırasıyla).
4. Kod haritası: `graphify-out/GRAPH_REPORT.md` (varsa). Dosyaları tek tek okumadan önce buna bak.

## Klasör haritası

| Yol | İçerik |
|-----|--------|
| `src/main.rs` | giriş noktası, yazı tipleri, pencere |
| `src/engine/` | arayüzsüz dosya motoru: `fsops` (dosya işlemleri, Entry), `index` (tüm bilgisayar dizini), `jobs` (arka plan işleri) |
| `src/platform/` | Windows kabuğu: `win` (Shell/COM), `tray`, `shellwatch`, `pick` (dosya açma penceresinin yerine geçme, ADR 0041), `jumplist`, `launch` |
| `src/gui/` | egui ekranları: `app` (App, Settings, Tab), `ui`, `views`, `gallery`, `settings_ui`, `picker` (dosya seçici penceresi, ADR 0042, 0044), `colors`, `themes` (Temalarım, ADR 0045), `icons`, `cloud`, `search_popup` ("Gezgin Ara" düğmesiyle açılan arama penceresi) |
| `src/shell/` | görev çubuğu ve masaüstü widget'ları; ayrı süreç (`--shell`), egui yok: `mod` (süreç yönetimi, ileti döngüsü), `gfx` (Direct2D), `apps`, `bar`, `focus` (pencere öne getirme, ADR 0022), `flow` ve `mesh` (pencerelerin simgeye akması, Direct3D, ADR 0047, 0048), `preview`, `panel`/`start`/`center` (Başlat ve bildirim panelleri), `pop` (ses, gizli simgeler, bildirim kutusu), `tray` (bildirim simgelerini alma), `desktop`/`alone` (Explorer'sız masaüstü, ADR 0019), `notes`, `widgets`, `sys` |
| `installer/` | kurulum programı (ayrı crate) |
| `examples/bench.rs`, `bench/` | hız ölçümü; sonuçlar `docs/BENCHMARK.md` |
| `assets/` | simge ve exe kaynak dosyası |
| `testfiles/` | depoda yok (`.gitignore`); testler örnek dosyaları kod içinde üretir ve yalnızca `testfiles/_rf_*` altında çalışır |
| `docs/` | kararlar, devir notları, sohbet kaydı, planlar |

Bağımlılıklar: `gui` → `platform` + `engine` + `shell`; `shell` → `platform`. `engine` ↔ `platform` iki yönlü: `engine::index` → `platform::win`; `platform::launch`/`jumplist` → `engine::fsops`. `engine::fsops` hiçbir modüle bağlı değil. `platform` yalnızca testlerde `gui` kullanır.

## Komutlar

- Derle: `cargo build` · Test: `cargo test` · Kurulum paketi: `powershell -File .\build_setup.ps1` · Sürüm yayımla (GitHub Release, ADR 0014): `powershell -File .\release.ps1 <sürüm>`
- Bilinen durum (taşımadan önce de vardı):
  - `engine::index::tests::query_speed_on_one_million_names` debug derlemede hep başarısız (hız sınırı; `--release` ile denenmedi).
  - `platform::win_tests::type_names_and_icons` ya da `icon_fallback_chain_works` tüm testlerle paralel koşunca sık sık başarısız (Shell simge çağrısı); tek başına geçer.
  - Beklenen: 140 geçer / 1 başarısız / 8 atlanır (kararsız test tetiklenirse 139 / 2 / 8).

## Çalışma kuralları

- **Token tasarrufu**
  - Hata incelemesinde önce ilgili günlükleri oku ve nedeni ayırt eden kayıtları bul. Çalışan ve çalışmayan örnekleri karşılaştır.
  - Düzeltmeden sonra önce ilgili modülün hedefli testlerini çalıştır. Depo kontrollerini değişiklik tamamlanınca yap.
  - Uzun komut ve test çıktılarını özetle. Bağlama yalnızca ilgili hata, sonuç ve gerekli kod bölümlerini al.
  - Kurulum paketini doğrulama tamamlandıktan sonra en sonda bir kez üret. Ara denemelerde yeniden paketleme.
- **Karar aldıysan** `docs/decisions/` altına yeni ADR ekle (eskisini değiştirme; geçersizse yenisinde "Supersedes" yaz).
- **Oturumu bitirirken** `docs/handoff/YYYY-MM-DD-NN-konu.md` yaz (şablon: `docs/handoff/README.md`).
- **Sohbet kaydı** `docs/log/chat.md` dosyasına hook ile otomatik eklenir; elle düzenleme.
- **Graphify'ı çalıştırma**: haritayı kullanıcı günceller (`/graphify` veya `graphify update .`). Kod taşındıysa kullanıcıdan iste.
- Geniş aramaları alt ajana ver; ana bağlama yalnızca sonucu al.
- Küçük adımlar: her adım sonunda `cargo build` + `cargo test`.
- **Antivirüs sınırı (ADR 0004):** küresel klavye kancası, kod/DLL enjeksiyonu, süreç öldürme, kayıt defteriyle süreç yönlendirme yok. Başka programlarla tümleşme yalnızca süreç dışı `SetWinEventHook`, UI Automation ve pencere mesajlarıyla.
