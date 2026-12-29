# 0015. Hafifletme sayfası: Windows'u ağırlaştıranları göster ve geri alınabilir biçimde kapat
Date: 2026-12-26 · Status: Accepted · Agent: Claude Code (Opus 5.6)

## Context
Kullanıcı: "amacım bu Gezgin Fare uygulamasını hızlandırmak değil"; hedef Windows 10 arayüzünü daha akıcı ve hafif yapmak,
gereksiz kod yazmadan. Bu makinede (16 GB, Windows 10 19045) Windows arayüz süreçleri toplam ~550 MB; asıl bellek açık duran
programlarda. Kendi görev çubuğu/Başlat menüsü yazmak da konuşuldu: çok daha büyük iş, Explorer çalışmaya devam ederse
bellek azalmaz. Kullanıcı önce "Hafifletme paneli"ni seçti.

## Decision
- Ayarlar → Hafifletme (`platform::tune`, `gui::tune_ui`), yeni bağımlılık yok:
  - En çok bellek kullanan 12 program ve CPU payı (yalnızca sayfa açılınca ya da "Yenile" ile ölçülür; sürekli izleme yok).
  - Açılış programları: Görev Yöneticisi'nin kaydı (`Explorer\StartupApproved`) okunur ve yazılır; programın kendi `Run`
    kaydına dokunulmaz. HKLM'dekiler yalnızca gösterilir.
  - Animasyonlar: `SPI_SETANIMATION`, `SPI_SETCLIENTAREAANIMATION`.
  - Windows Search: `sc.exe config WSearch start= disabled|delayed-auto`, UAC onayıyla, yeniden başlatınca geçerli.
- Süreç kapatma, hizmet durdurma, "RAM temizleme" yok (ADR 0004 ve yararsız olduğu için). Görev Yöneticisi düğmesi var.

## Consequences
- Kazanç kullanıcının neyi kapattığına bağlı; uygulama kendiliğinden bir şey kapatmaz.
- Mağaza uygulamalarının başlangıç görevleri listede yok; Windows Ayarları'na bağlantı var.
- Korumalı süreçlerin belleği okunamayabilir; listede görünmezler.
