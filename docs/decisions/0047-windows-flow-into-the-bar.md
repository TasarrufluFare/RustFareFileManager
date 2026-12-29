# 0047. Pencereler çubuktaki simgesine akarak küçülür

Date: 2026-12-27 · Status: Accepted · Agent: Claude Opus 5.6

Supersedes: 0046'nın Consequences bölümündeki "pencere yamultma yapılmadı" maddesi.

## Context
Kullanıcı pencere animasyonunu zayıf buldu; pencerelerin akışkan biçimde akarak küçülmesini istedi. Kod enjeksiyonu yasak (ADR 0004).

## Decision
- `shell/flow.rs`: pencerenin DWM küçük resmi 24–80 şeride bölünür, şeritler simgeye doğru daralan huniden kayar (küçülürken 0,36 sn, açılırken ters yönde 0,30 sn). Saydam bir üst pencerede, ayrı iş parçacığında çizilir. Uygulamanın penceresine dokunulmaz.
- Çubuktan küçültme ve açmada, bir de pencere kendi düğmesiyle küçülünce çalışır (`EVENT_SYSTEM_MINIMIZESTART`, süreç dışı).
- Çubuk açıkken Windows'un küçültme animasyonu yalnızca oturum için kapatılır; kayıtlı tercih (`MinAnimate`) değişmez. Çubuk kapanınca ya da çökünce kayıtlı tercihe dönülür. `tune::anim(Anim::Windows)` bu yüzden oturumu değil kaydı okur.
- Kullanıcı Windows'ta küçültme ya da denetim animasyonlarını kapattıysa akış da çalışmaz.

## Consequences
- Aynı anda tek pencere akar; ötekiler animasyonsuz küçülür.
- Büyütme/geri alma ve çubuk dışından (Alt+Tab) açma animasyonsuzdur: Windows'un ayarı hepsini birden kapatır.
- Akış sürerken kapladığı alana yapılan tıklama alttaki pencereye geçmeyebilir.
- Görüntü boyutu bilinen yerle uyuşmazsa akış atlanır, işlem hemen yapılır.
- 110 şeridi güncellemek görünmez pencerede 9 ms sürdü (Python ile ölçüldü); sınır 80'e indirildi.
