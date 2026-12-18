# 0004. Windows araması yerine Gezgin Fare arama penceresi; iletişim kutusunda Gezgin Fare ile seçim
Date: 2026-12-18 · Status: Accepted · Agent: Claude Code (Opus 5.5)

## Context
Kullanıcı isteği: ayarlardan açılırsa Windows arama çubuğu yerine Gezgin Fare arayüzü kullanılsın; dosya iletişim
kutusu yerine de Gezgin Fare kullanılabilsin; görev çubuğu araması Gezgin Fare temasından etkilensin; **antivirüsü
tetikleyecek değişiklik yapılmasın**. ADR 0003 sonrası dizin (index) olduğu gibi kalır (kullanıcı kararı).

## Decision
Sorgulama turlarında kararlaştırıldı:
1. **Arama (Q3/Q4/Q8/Q9):** Mevcut süreç dışı `SetWinEventHook` izleyicisi, öne gelen pencerenin süreci `SearchHost.exe`
   ise yazılmış metni UI Automation ile okur ve Gezgin Fare'nin **ayrı arama
   penceresini** açar; pencere odağı alınca Windows araması kendiliğinden kapanır (gözden geçirme sonrası: Esc tuşu
   gönderilmez, başka pencereye yanlışlıkla gitmesin ve antivirüs açısından tuş sentezi olmasın). Arama penceresi (egui ikinci viewport, tema `apply_style` + `Area::Popup`) açar. Konum ayardan: görev çubuğu üstü
   (varsayılan) ya da ekranın üst ortası. ↑/↓ seç, Enter aç, Ctrl+Enter ana pencerede konumunu göster, Esc / odak
   kaybı kapatır. Kısa bir Windows arama görüntüsü (~100–200 ms) kabul edildi.
2. **Görev çubuğu teması (Q7 b):** Görev çubuğundaki kutu `explorer.exe` içinde çizilir; temalamak kod enjeksiyonu
   ister, yapılmaz. Özellik açılınca görev çubuğu araması "yalnızca simge" moduna alınır
   (`HKCU\Software\Microsoft\Windows\CurrentVersion\Search\SearchboxTaskbarMode` = 1), kapatılınca eski değer geri yazılır.
3. **İletişim kutusu seçimi (Q5):** Ayar açıkken Aç/Kaydet penceresi öne gelince Gezgin Fare "seçim kipine" girer.
   Dosya(lar) açılınca (çift tık/Enter) yol iletişim kutusunun dosya adı alanına `WM_SETTEXT` ile yazılır ve IDOK
   gönderilir (birden çok dosya: önce klasöre geçilir, sonra `"a" "b"`). "Bu klasörü seç" düğmesi kutuyu o klasöre
   götürür (Kaydet için). Esc iptal eder. İletişim kutusu gizlenmez.
4. **Varsayılanlar (Q6):** arama ve seçim kipi kapalı.
5. **Antivirüs sınırı:** küresel klavye kancası (`WH_KEYBOARD_LL`), DLL/kod enjeksiyonu, süreç öldürme, IFEO/kayıt
   yönlendirmesi, sistem dosyası değişikliği yok. Kullanılanlar erişilebilirlik araçlarının yöntemleri:
   `SetWinEventHook` (süreç dışı), UI Automation, pencere mesajları; öne getirme için mevcut F24 `keybd_event` dışında tuş gönderilmez.

## Consequences
- Windows arama arayüzü değişirse (süreç adı) özellik sessizce çalışmaz; sistem etkilenmez.
- Başlat menüsünde yazarken arama `SearchHost.exe` yerine Başlat sürecinde kalıyorsa o yol yakalanmaz (bu makinede
  canlı doğrulanamadı; tuş gönderen deneme yarıda kesildi). Kullanıcı Win+S ile doğrulayacak.
