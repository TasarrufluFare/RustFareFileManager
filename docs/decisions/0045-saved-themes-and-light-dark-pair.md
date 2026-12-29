# 0045. Kayıtlı temalar, paylaşım kodu ve açık/koyu tema çifti

Date: 2026-12-27 · Status: Accepted · Agent: Claude Opus 5.6

## Context
Hazır tema seçmek kullanıcının özel renklerini siliyordu; kendi görünümünü saklama ve paylaşma yolu yoktu. Hazır temaların çoğu arayüzü açık ya da koyuya sabitlediği için Windows modu değişince uymuyordu. Fikirler WinRust deposunun (MIT/Apache-2.0) incelenmesinden geldi; kod kopyalanmadı.

## Decision
- `src/gui/themes.rs`: `Look` temanın taşıdığı ayarlardır (arayüz biçimi, açık/koyu, vurgu, renkler, opaklıklar, arka plan efekti, köşe, sekme kapanış efekti). Satır yüksekliği, ölçek ve bölmeler yerleşimdir, temaya girmez.
- Temalar `Settings::my_themes`'te durur. Adlar hazır temalarla birlikte benzersizdir; çift bu adlarla kurulur.
- Paylaşım kodu `GEZGINFARE-TEMA-1:` + base64url(JSON); dosya `{"themes":[…]}` JSON'dur. Dışarıdan gelen değerler sınırlandırılır.
- Tema seçilince kaydedilmemiş görünüm `last_look`'ta kalır ("Önceki görünüme dön").
- Çift açıkken Windows modu değişince öbür tema uygulanır. Görünüm elle değiştirilirse izleme kapanır; değişiklik ezilmez. Hazır temada yalnızca renkler ve açık/koyu sayılır.
- Windows modu kayıt defterinden okunur, `WM_SETTINGCHANGE` ile tazelenir. `egui::Context::system_theme` pencereye tema dayatılınca güncellenmediği için kullanılmaz.
- "Okunur yap" seçilen rengi siyah/beyaza dönmek yerine tonunu koruyarak gerektiği kadar değiştirir.
- Açılış, sekme kapanışı ve arama patlaması animasyonları Windows'un animasyon ayarına uyar.

## Consequences
- `Settings`'e görünümle ilgili yeni alan eklenirse `Look`, `Settings::look` ve `set_look`'a da eklenmelidir.
- `base64` doğrudan bağımlılık oldu; `ron` ile zaten derleniyordu.
- Tema dosyaları Windows'un kendi penceresiyle seçilir; kendi seçicimiz kendi sürecimizin pencerelerini izlemez.
