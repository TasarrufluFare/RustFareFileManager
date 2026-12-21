# Kristal Görünüm Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Gezgin Fare'ye Ayarlar'dan seçilen, bütün özellikleri koruyan geometrik "Kristal" arayüzü eklemek.

**Architecture:** Etkileşim kodu ortak kalır. Kristal yalnızca çerçeveyi (sekmeler, üst çubuk, eylem şeridi, ray, HUD,
Giriş peteği) kendisi çizer ve klasör alanında `Lay::new` ile `paint_item`'i dallandırır. Saf hesaplar (geometri, tür
sınıflandırma, palet, kip eşlemesi) `src/gui/kristal.rs` içinde ve birim testli; çizim kodu oradan bunları kullanır.

**Tech Stack:** Rust, eframe/egui 0.32 (glow), mevcut `App`/`Action`/`Tab` yapısı.

**Spec:** `docs/superpowers/specs/2026-12-21-kristal-gorunum-design.md` (görsel: `.superpowers/brainstorm/kovan-kristal-v2.html`)

## Global Constraints

- Yeni crate bağımlılığı yok; `engine` ve `platform` değişmez.
- Varsayılan arayüz Klasik; Klasik görünümün davranışı ve görüntüsü değişmez.
- Bütün klavye kısayolları ve bütün özellikler Kristal'de erişilebilir (spec "Hedefler" listesi).
- Boşta yeniden çizim yok (ADR 0002): parıltı durağan, animasyon yok.
- Tür renkleri: klasör `#f5c542`, görüntü/video `#ff6fb1`, belge `#ffb347`, metin/kod `#7ce38b`, arşiv `#b18cff`,
  uygulama/kısayol `#6fb8ff`, diğer gri.
- Koyu palet: zemin `#05090b`→`#11232a`, panel `#0b171c`, kenar `#1f4b46`, vurgu = ayardaki vurgu yoksa `#22d3a6`,
  yazı `#e6f6f1`, ikincil yazı `#7fb8ab`.
- Arayüz metinleri Türkçe. Her görevin sonunda `cargo build` uyarısız ve `cargo test` beklenen sayılarla
  (bilinen başarısız: `query_speed_on_one_million_names`).
- Commit sonu: `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. 10.000 öğelik klasörde Kristal ızgara ve liste klasik kadar akıcı kaydırılır (yalnız görünen öğeler çizilir) → Task 3'teki `Lay` testi ve Task 9 canlı ölçüm.
2. Çok uzun dosya adları kart taşırmaz, "…" ile kısalır; tam ad ipucunda görünür → Task 3 `fit_name` testi.
3. Açık temada yazılar okunur (paletin açık sürümünde yazı/zemin karşıtlığı ≥ 4.5) → Task 2 `contrast` testi.
4. Bölünmüş görünüm, gruplama ve arama sonuçları Kristal ızgarada çalışır (grup başlıkları, klasör satırı) → Task 3 gruplu `Lay` testi + Task 9 canlı.
5. Yeniden adlandırma kutusu ya da hızlı önizleme açıkken arayüz değiştirilirse çökme/takılma olmaz → Task 9 canlı adım.

---

### Task 1: Arayüz ayarı (Klasik / Kristal)

**Files:**
- Modify: `src/gui/app.rs` (Settings), `src/gui/settings_ui.rs` (`settings_appearance`)
- Test: `src/gui/settings_ui.rs` sonuna `#[cfg(test)] mod tests`

**Interfaces:**
- Produces: `pub enum UiStyle { Classic, Kristal }` (`app.rs`, `Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default` — `Classic` varsayılan); `Settings::ui_style: UiStyle`.

- [ ] **Step 1: Failing test** — `default_ui_style_is_classic`: `assert_eq!(Settings::default().ui_style, UiStyle::Classic)`. (`Settings` zaten yapı düzeyinde `#[serde(default)]` taşıdığı için alanı olmayan eski ayar dosyaları bu varsayılanla yüklenir; ayrı bir RON testi gerekmez, yeni bağımlılık eklenmez.)
- [ ] **Step 2: Run** `cargo test default_ui_style_is_classic` → FAIL (alan yok).
- [ ] **Step 3:** `UiStyle` ve `Settings::ui_style` ekle; `settings_appearance` içinde "Tema" bölümünün üstüne "Arayüz" bölümü: iki `radio_value` ("Klasik", "Kristal (geometrik)") ve bir satır açıklama.
- [ ] **Step 4: Run** `cargo test` → yeni test geçer.
- [ ] **Step 5: Commit** `feat: UiStyle setting (Klasik / Kristal)`.

### Task 2: Kristal çekirdeği (saf hesaplar)

**Files:**
- Create: `src/gui/kristal.rs` (+ `src/gui/mod.rs`'e `pub mod kristal;`)
- Test: aynı dosyada `#[cfg(test)] mod tests`

**Interfaces:**
- Produces:
  - `pub enum Kind { Dir, Image, Doc, Text, Archive, App, Other }`; `pub fn kind_of(e: &Entry) -> Kind` (uzantı küçük harf; görüntü/video uzantıları, belge: pdf doc docx xls xlsx ppt pptx odt ods odp rtf epub, metin: `fsops::is_text_ext`, arşiv: `fsops::is_archive`, uygulama: exe msi lnk url bat cmd appx msix; `is_dir` → Dir).
  - `pub fn kind_color(k: Kind) -> Color32` (Global Constraints renkleri; Other = `#9aa5b1`).
  - `pub fn cut_corners(r: Rect, k: f32) -> Vec<Pos2>` (sol üst ve sağ alt köşesi `k` kadar kesik 6 nokta, saat yönünde, örnek ekrandaki `cut` ile aynı sıra).
  - `pub fn regular(n: usize, c: Pos2, r: f32, rot_deg: f32) -> Vec<Pos2>`; `pub fn hex_flat(c: Pos2, r: f32) -> Vec<Pos2>` (= `regular(6, c, r, 0.0)`).
  - `pub struct Palette { pub bg_inner, bg_outer, panel, edge, accent, text, text_weak: Color32 }`; `pub fn palette(dark: bool, accent: Option<[u8; 3]>) -> Palette` (koyu değerler Global Constraints'te; açık: bg `#eef4f2`→`#dbe7e4`, panel `#ffffff`, kenar vurgunun %35 alfası, yazı `#10201c`, ikincil `#4a6b63`).
  - `pub fn contrast(a: Color32, b: Color32) -> f32` (WCAG göreli parlaklık oranı).
  - `pub enum KMode { List, Cards(CardSize) }`, `pub enum CardSize { Small, Medium, Large }`; `pub fn kmode(v: ViewMode) -> KMode` (Details/List → List; ExtraLarge/Large → Cards(Large); Medium/Tiles/Content → Cards(Medium); Small → Cards(Small)); `pub fn card_size(s: CardSize) -> Vec2` (Small 92×116, Medium 110×140, Large 150×180).
  - `pub fn grid_button(v: ViewMode) -> ViewMode` (kart kipindeyse `v`, değilse `Large`); `pub fn list_button(v: ViewMode) -> ViewMode` (List/Details ise `v`, değilse `Details`); `pub fn wheel_step(v: ViewMode, up: bool) -> ViewMode` (sıra: Details → Small → Medium → Large; uçlarda kalır; sıra dışı kip önce `kmode` karşılığına oturur).
  - `pub fn fit_name(name: &str, max_chars: usize) -> String` (uzunsa `max_chars-1` karakter + "…", karakter sayısıyla, UTF-8 güvenli).

- [ ] **Step 1: Failing tests** (hepsi aynı dosyada):
  - `kinds_by_extension`: `kind_of` → "a.JPG"=Image, "b.pdf"=Doc, "c.rs"=Text, "d.7z"=Archive, "e.tar.gz"=Archive, "f.exe"=App, "g.xyz"=Other, klasör=Dir.
  - `cut_corners_has_six_points_inside_rect`: 6 nokta, hepsi `r` içinde, ilk nokta `(r.min.x + k, r.min.y)`.
  - `hex_flat_has_flat_top`: 6 nokta; en üst iki noktanın y'leri eşit.
  - `palettes_are_readable`: koyu ve açık için `contrast(text, panel) >= 4.5` ve `contrast(text_weak, panel) >= 3.0`.
  - `view_mapping_round_trips`: `kmode(Tiles)==Cards(Medium)`; `grid_button(Tiles)==Tiles`; `grid_button(Details)==Large`; `list_button(List)==List`; `list_button(Large)==Details`; `wheel_step(Details,true)==Small`; `wheel_step(Large,true)==Large`; `wheel_step(Tiles,false)==Small`; `wheel_step(Small,false)==Details`.
  - `fit_name_is_char_safe`: `fit_name("ğğğğğğ", 4)=="ğğğ…"`; kısa ad aynen.
- [ ] **Step 2: Run** `cargo test kristal` → FAIL (modül/fonksiyon yok).
- [ ] **Step 3:** Fonksiyonları yaz.
- [ ] **Step 4: Run** `cargo test kristal` → PASS.
- [ ] **Step 5: Commit** `feat: Kristal core - shapes, kinds, palette, view mapping`.

### Task 3: Klasör alanı — Kristal ızgara ve liste

**Files:**
- Modify: `src/gui/views.rs` (`Lay::new`, `draw_folder`, `paint_item`, `details_header`)
- Test: `src/gui/views.rs` sonuna `#[cfg(test)] mod tests` (yoksa ekle)

**Interfaces:**
- Consumes: Task 2 `kmode`, `card_size`, `kind_of`, `kind_color`, `cut_corners`, `regular`, `palette`, `fit_name`; Task 1 `UiStyle`.
- Produces: `Lay::new(view, n, avail, details_w, row_h, groups, style: UiStyle)` (yeni son parametre; Kristal kartlarında `cell = card_size(..) + vec2(10, 10)`, satır yönlü; Kristal liste = mevcut Details ölçüsü); `fn paint_item_kristal(&mut self, ui: &egui::Ui, rect: Rect, e: &Entry, mode: KMode, cols: &[usize], selected: bool, hovered: bool, focused: bool)`; `fn kristal_sort_header(&mut self, ui: &mut egui::Ui)` (kart kipinde AD/TARİH/TÜR/BOYUT, tıklayınca mevcut sıralama eylemi).

- [ ] **Step 1: Failing tests:**
  - `kristal_cards_wrap_by_width`: `Lay::new(ViewMode::Large, 25, vec2(800.,600.), 0., 24., &[], UiStyle::Kristal)` → `cols == ((800-8)/(150+10)).floor() == 4`, `rows == 7`, `column_major == false`.
  - `kristal_list_is_one_column`: `ViewMode::List` + Kristal → `cols == 1`, `column_major == false` (klasik List sütun yönlü; Kristal liste değil).
  - `kristal_groups_keep_headers`: iki grup (`[(0,"A"),(3,"B")]`, n=5) → `headers.len()==2`, `rects.len()==5`.
  - `kristal_visible_range_is_small`: n=10_000, Medium kartlar, `visible(vp)` 800×600 görünümde 60'tan az öğe döndürür.
- [ ] **Step 2: Run** `cargo test kristal_` → FAIL (imza farklı).
- [ ] **Step 3:** `Lay::new`'e `style` ekle, bütün çağıranları güncelle (klasik çağrılar `self.settings.ui_style`). `draw_folder` içinde `paint_item` çağrısı Kristal'de `paint_item_kristal`'e dallanır; liste kipinde `details_header` Kristal biçimiyle (vurgu renginde etkin sütun, büyük harf başlıklar); kart kipinde `kristal_sort_header`. Kart çizimi: `cut_corners` zemin (seçili: vurgu %25 dolgu; odak: vurgu kenar + `glow` benzeri 2 kat yarı saydam çizgi), ortada tür şekli `regular`/daire (`kind_color` %15 dolgu + kenar), görüntü/videoda mevcut küçük resim dokusu şeklin içinde (daire kırpma yerine kare doku + daire kenar yeterli), altta `fit_name` ad ve ikinci satır (klasör: öğe sayısı biliniyorsa, dosya: `format_size`), seçili kartın sağ üstünde küçük elmas; bulut rozeti klasikteki gibi şeklin sağ altında. Liste satırı: satır zemini kesik köşeli seçim, adın solunda küçük tür şekli, Boyut sütununun solunda 120 nokta genişlik çubuk (genişlik `min(120, log10(bytes/1000+1)*30)`), görünür klasik sütunlar aynen. Yeniden adlandırma kutusunun dikdörtgeni Kristal'de kartın ad satırı.
- [ ] **Step 4: Run** `cargo test` → PASS (eski testler dahil).
- [ ] **Step 5: Commit** `feat: Kristal folder area - crystal cards and list`.

### Task 4: Kristal çerçevesi — sekmeler, üst çubuk, eylem şeridi

**Files:**
- Create: `src/gui/kristal_chrome.rs` (+ `mod.rs`)
- Modify: `src/gui/ui.rs` (`draw`, `draw_commands`'tan Geri Dönüşüm düğmelerini `fn bin_buttons(&mut self, ui: &mut egui::Ui)` olarak ayır; `new_menu/sort_menu/view_menu/more_menu` `pub(crate)` olsun)

**Interfaces:**
- Consumes: Task 2 `palette`, `cut_corners`, `regular`, `grid_button`, `list_button`; mevcut `draw_breadcrumb` mantığı (Loc → düzeyler), `draw_search_scope`, `draw_search_box`, `new_menu`, `sort_menu`, `view_menu`, `more_menu`, `bin_buttons`.
- Produces: `impl App { pub fn kristal_tabs(&mut self, ctx); pub fn kristal_topbar(&mut self, ctx); pub fn kristal_actions(&mut self, ctx) }`.

- [ ] **Step 1:** `ui.rs::draw`: `UiStyle::Kristal` ise `draw_tabs/draw_address/draw_commands` yerine bu üçü; diğerleri aynı. Klasik yol değişmez (aynı fonksiyonlar, aynı sıra).
- [ ] **Step 2:** `kristal_tabs`: klasik `draw_tabs`'ın davranışı (özel başlık çubuğu, sürükleme alanı, pencere düğmeleri, yeni sekme, kapatma, orta tık, sürükle-bırak) korunur; yalnızca sekme şekli kesik köşeli ve etkin sekme vurgu kenarlı. Uygulama: `draw_tabs`'ın çizim kısmını `tab_shape(ui, rect, active, hovered)` gibi bir yardımcıya ayırıp stile göre dallandırmak (davranışı kopyalamak değil).
- [ ] **Step 3:** `kristal_topbar`: geri/ileri/yukarı/yenile; yol zinciri (her düzey `regular(4,…)` elmas + ad, son düzey dolu; tıklayınca `Navigate`; zincirin boş yerine tıklama ya da Ctrl+L yol düzenleme kutusunu açar — klasikteki ile aynı durum alanları); ızgara/liste iki düğme (`SetView(grid_button(..))` / `SetView(list_button(..))`, etkin olan vurgulu); kapsam seçici ve arama kutusu klasik işlevlerle.
- [ ] **Step 4:** `kristal_actions`: "Yeni" (menü `new_menu`), kes/kopyala/yapıştır/yeniden adlandır/sil/özellikler kesik köşeli simge düğmeleri (klasikteki etkinlik koşullarıyla), Sırala (`sort_menu`), Görünüm (`view_menu`; Kristal'de boyut alt menüsü üç seçenek: Küçük/Orta/Büyük kart → `SetView(Small/Medium/Large)` ve "Liste"), ⋯ (`more_menu`), sağda önizleme aç/kapa ve ayarlar; `Loc::Recycle`'da `bin_buttons`.
- [ ] **Step 5: Verify** `cargo build` uyarısız; `cargo test` geçer; Klasik'te uygulamayı açıp ekran görüntüsü değişmedi (Task 9 betikleri: `%TEMP%\rf_shot.ps1`).
- [ ] **Step 6: Commit** `feat: Kristal chrome - tabs, path chain, action strip`.

### Task 5: Sol ray ve diskler

**Files:**
- Modify: `src/gui/ui.rs` (`nav_row` çizim kısmı, `draw_nav` sonu)

**Interfaces:**
- Consumes: Task 2 `palette`, `regular`; `self.drives` (sürücü listesi: `root`, `display()`; doluluk için mevcut sürücü bilgisinde boyut alanları — yoksa `fsops`/`win` içindeki disk alanı çağrısı, Bu bilgisayar görünümünün kullandığı kaynakla aynı).
- Produces: `fn kristal_disk_rings(&mut self, ui: &mut egui::Ui)`.

- [ ] **Step 1:** `nav_row`'da satır zemini ve simge çizimi `UiStyle`'a göre dallanır: Kristal'de satır başında küçük elmas (etkin: dolu vurgu; açılabilir satırda elmas açıkken 45° döner), seçili satır kesik köşeli vurgu zemin; simge, ad, sağ tık menüsü, bırakma hedefi aynı kod.
- [ ] **Step 2:** `draw_nav` sonunda Kristal'de "DİSKLER" başlığı + `kristal_disk_rings`: her sürücü için halka (iz `edge`, dolu kısım vurgu; %90 üstü dolulukta `#ff6f6f`), ortada harf, altında "kullanılan / toplam"; tıklayınca o sürücüye `Navigate`.
- [ ] **Step 3: Verify** `cargo build`, `cargo test`; Klasik ray değişmedi.
- [ ] **Step 4: Commit** `feat: Kristal rail and disk rings`.

### Task 6: HUD ve İşlemler penceresi

**Files:**
- Modify: `src/gui/ui.rs` (`draw` içinde `draw_status` yerine Kristal'de `kristal_hud`; `draw_jobs`)
- Modify: `src/gui/app.rs` (`pub jobs_raise: bool`)

**Interfaces:**
- Produces: `fn kristal_hud(&mut self, ctx: &egui::Context)`.

- [ ] **Step 1:** `kristal_hud` (`show_status` ayarına uyar): kesik köşeli şerit; solda "◈ N öğe" ya da "◈ N seçili · boyut" (klasik durum çubuğunun hesabıyla), ortada ilk etkin işin adı + yüzde + kalan süre (klasik iş penceresindeki değerler) ve "+N iş", sağda ilerleme çubuğu; ızgara/liste hızlı düğmeleri klasik durum çubuğundaki gibi sağ uçta. Şeride tıklamak `jobs_raise = true`.
- [ ] **Step 2:** `draw_jobs`: davranış aynı (400 ms sonra kendiliğinden açılır); `jobs_raise` ise pencere görünür kılınır ve `ctx.move_to_top` ile öne alınır, sonra bayrak temizlenir.
- [ ] **Step 3: Verify** `cargo build`, `cargo test`.
- [ ] **Step 4: Commit** `feat: Kristal HUD`.

### Task 7: Giriş peteği

**Files:**
- Modify: `src/gui/views.rs` (`draw_home`, `draw_recent`)

**Interfaces:**
- Consumes: Task 2 `hex_flat`, `cut_corners`, `kind_of`, `kind_color`, `palette`; mevcut `folder_tile_menu`, `Action::Navigate/NewTab/Drop`, sabitleme eylemi (sağ tık "Hızlı erişime sabitle" ile aynı `Action`).
- Produces: `fn kristal_home(&mut self, ui: &mut egui::Ui)`; `pub fn hive_center(i: usize, origin: Pos2, r: f32) -> Pos2` (kristal.rs'de, saf: `x = origin.x + i*(1.5r+6)`, `y = origin.y + (i%2)*(√3·r+6)/2`).

- [ ] **Step 1: Failing test** (`kristal.rs`) `hive_cells_do_not_overlap`: r=50 için ardışık 12 merkez arasında her çiftin uzaklığı ≥ `√3·r`.
- [ ] **Step 2: Run** → FAIL; **Step 3:** `hive_center` yaz → PASS.
- [ ] **Step 4:** `draw_home` Kristal'de `kristal_home`: ilk 12 sabit petek gözünde (`hex_flat`; tık/çift tık/orta tık/bırakma/sağ tık klasik `draw_home` kutucuğuyla aynı eylemler), 13. göz kesikli "+ Sabitle": bırakılan klasörleri sabitler, tıklayınca ipucu toast'u ("Bir klasörü buraya sürükleyin ya da klasöre sağ tıklayıp Sabitle'yi seçin"); 12'den fazlası peteğin altında Kristal kartlarıyla; ardından `draw_recent` Kristal kartlarıyla (3 sütun, `cut_corners`, tür şekli, ad, "konum · zaman · boyut").
- [ ] **Step 5: Verify** `cargo test` → PASS.
- [ ] **Step 6: Commit** `feat: Kristal home hive`.

### Task 8: Önizleme, Ctrl+tekerlek, diğer konumların paleti

**Files:**
- Modify: `src/gui/ui.rs` (`draw_preview` çerçevesi), `src/gui/app.rs` (Ctrl+tekerlek bloğu ~3284, `apply_style`)

**Interfaces:**
- Consumes: Task 2 `wheel_step`, `palette`, `cut_corners`.

- [ ] **Step 1:** Ctrl+tekerlek: Kristal'de `self.settings.view = wheel_step(self.settings.view, delta > 0.0)`; Klasik sıra aynen.
- [ ] **Step 2:** Önizleme paneli Kristal'de kesik köşeli çerçeve, görüntünün üstüne 4 noktada bir 1 noktalık `#ffffff0a` tarama çizgileri, ayrıntı satırları ikincil yazı/yazı renkleriyle; içerik ve düğmeler aynı (`draw_preview` gövdesi ortak, yalnızca çerçeve dallanır).
- [ ] **Step 3:** `apply_style`: Kristal'de `Visuals` paletten (panel, kenar, vurgu, seçim) kurulur; kullanıcı bölge renkleri (`settings.colors`) tanımlıysa `area_fill` klasikteki gibi önceliklidir (Title→sekme/üst çubuk, Toolbar→eylem şeridi, Nav→ray, Content→klasör alanı, Preview→önizleme, Status→HUD). Bu bilgisayar, Geri Dönüşüm, Galeri, ağ böylece Kristal renklerini alır.
- [ ] **Step 4: Verify** `cargo build`, `cargo test`.
- [ ] **Step 5: Commit** `feat: Kristal preview frame, view wheel, palette for other places`.

### Task 9: Canlı doğrulama ve belgeler

**Files:**
- Create: `docs/decisions/0013-kristal-ui.md`, `docs/handoff/2026-12-21-02-kristal.md`
- Modify: `CONTEXT.md` (Kristal, UiStyle terimleri), `AGENTS.md` (beklenen test sayıları), `README.md` (bir cümle)

- [ ] **Step 1:** `cargo build --release` (çalışan Gezgin Fare `rf_close.ps1` ile nazikçe kapatılarak), `testfiles/_rf_live` test verisi (Task 8 öncesi canlı test bölümündeki betik), Kristal'e geç; `%TEMP%\rf_shot.ps1`, `rf_click.ps1`, `rf_pop.ps1` ile ekran görüntüsü alarak her özelliği bir kez dene: sekme aç/kapa, yol zinciri, arama, seçim (tık/Ctrl/Shift/sürükle), kopyala-yapıştır, yeniden adlandır, sağ tık, Space, Ctrl+Shift+S + karşılaştır, 7z aç, Geri Dönüşüm düğmeleri, Giriş peteği ve "+ Sabitle" bırakma, HUD'a tıklama.
- [ ] **Step 2:** `testfiles/_rf_bench/liste_10000` klasöründe Kristal ızgara ve listede PageDown ile sonuna kadar kaydır; `bench/idle_bench.ps1` ile boşta CPU Klasik ve Kristal karşılaştır (fark ≤ ölçüm gürültüsü).
- [ ] **Step 3:** Review Focus 5: yeniden adlandırma kutusu açıkken ve hızlı önizleme açıkken Ayarlar'dan arayüzü değiştir; çökme/takılma yok.
- [ ] **Step 4:** Klasik'e geri dön; ilk ekran görüntüsüyle karşılaştır (aynı).
- [ ] **Step 5:** Belgeler (ADR: seçilen kaplama yaklaşımı ve nedeni; handoff şablonu `docs/handoff/README.md`); test verisini sil; kullanıcının sekmesini eski yerine getir.
- [ ] **Step 6: Commit** `docs: Kristal UI ADR 0013, handoff, context`.
