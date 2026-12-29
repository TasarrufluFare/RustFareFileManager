# CONTEXT.md — alan sözlüğü

Kodda ve dokümanlarda bu adları aynen kullan. Tanım değişirse burayı ve ilgili ADR'ı güncelle.

| Terim | Nerede | Anlamı |
|-------|--------|--------|
| **App** | `src/gui/app.rs` | Uygulamanın tüm durumu; egui `update` döngüsü buradan döner. En çok bağlantılı tip. |
| **Tab** | `src/gui/app.rs` | Bir gezinme sekmesi: konum, geçmiş, seçim, görünüm. |
| **Settings** | `src/gui/app.rs` | Kalıcı kullanıcı ayarları (eframe persistence). |
| **Entry** | `src/engine/fsops.rs` | Bir klasördeki tek öğe (ad, boyut, tarih, öznitelik). Liste, dizin ve galeri bunu paylaşır. |
| **Progress** | `src/engine/fsops.rs` | Uzun dosya işleminin ilerleme/iptal durumu. |
| **Job** | `src/engine/jobs.rs` | Arka planda çalışan işlem (kopyala, taşı, sil, sıkıştır, aç, geri al). |
| **IndexData** | `src/engine/index.rs` | Tüm bilgisayar dosya adı dizini; anlık arama bunu sorgular. |
| **Gallery** | `src/gui/gallery.rs` | Resim klasörleri için küçük resim görünümü. |
| **IconCache** | `src/gui/icons.rs` | Shell'den alınan dosya simgelerinin önbelleği. |
| **CloudCache** | `src/gui/cloud.rs` | OneDrive/bulut eşitleme durumu rozetleri. |
| **shell watch** | `src/platform/shellwatch.rs` | Windows dosya iletişim kutularını izleyip RustFare'e yönlendirme. |
| **jump list** | `src/platform/jumplist.rs` | Görev çubuğu atlama listesi (sık klasörler). |
| **tray** | `src/platform/tray.rs` | Bildirim alanı simgesi ve otomatik başlatma. |
| **SearchPopup** | `src/gui/search_popup.rs` | "Gezgin Ara" düğmesiyle açılan, temalı tüm bilgisayar arama penceresi (egui ikinci viewport); Windows aramasına dokunmaz. |
| **dosya seçici (Picker)** | `src/gui/picker.rs`, `src/platform/pick.rs` | Başka programın dosya açma penceresi görünmez yapılır; dosya ya da klasör, ana pencerenin kendi sekme ve çizim kodunu kullanan ayrı bir pencerede seçilip ona gönderilir (ADR 0041–0044). |
| **Burst** | `src/gui/burst.rs` | Arama penceresi kapanırken pikselleri ekrana saçılan animasyon (ayardan kapatılabilir). |
| **Gezgin Ara** | `win::create_search_shortcut`, `--search` | Görev çubuğuna sabitlenen ayrı büyüteç düğmesi; çalışan Gezgin Fare'de arama penceresini açar (ADR 0007). |
| **UiStyle** | `app::UiStyle`, `Settings::ui_style` | Arayüz biçimi: Klasik (varsayılan) ya da Kristal; Ayarlar → Görünüm → Arayüz. |
| **Kristal** | `src/gui/kristal.rs` + `UiStyle::Kristal` dalları (`views.rs`, `ui.rs`, `colors.rs`) | Geometrik arayüz: kesik köşeli kartlar, tür şekilleri, altıgen Giriş peteği, disk halkaları, HUD (ADR 0013). Etkileşim klasikle ortak. |
| **KMode** | `kristal::kmode` | Kristal'in iki kipi (liste / kart boyutu); mevcut `ViewMode`'dan türetilir. |
| **Theme / Look** | `src/gui/themes.rs`, `Settings::my_themes` | Kullanıcının kaydettiği görünüm ve taşıdığı ayarlar; paylaşım kodu, dosya ve Windows açık/koyu moduna bağlı tema çifti (ADR 0045). Hazır renk temaları `colors::Preset`. |
| **CloseFx / TabCut** | `src/gui/slash.rs`, `Settings::tab_close_fx` | Sekme kapanış efekti: kılıç kesiği, canavar pençesi, vampir yarasaları ya da yok; bazı renk temaları (`Preset::fx`) kendi efektini seçer. |
| **Updater** | `src/platform/update.rs`, `src/gui/updater_ui.rs` | GitHub Releases'tan sürüm denetimi, onaylı indirme + SHA-256 doğrulama + kurulum; Ayarlar → Sürüm (ADR 0014). |
| **Hafifletme (Tune)** | `src/platform/tune.rs`, `src/gui/tune_ui.rs` | Ayarlar sayfası: bellek/CPU kullananlar, açılış programları, animasyonlar, Windows Search hizmeti (ADR 0015). |
| **Kabuk süreci (Shell)** | `src/shell/` | `--shell` ile açılan ayrı süreç: Gezgin Fare görev çubuğu (Bar), Başlat (Start) ve bildirim (Center) panelleri, küçük kutular (Pop: gizli simgeler, ses, bildirim), pencere önizlemesi, masaüstü widget'ları ve Explorer'sız masaüstü (Desk) (ADR 0016–0019). |
