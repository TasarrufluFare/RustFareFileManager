# 0025. GSMTC açılamadığında Spotify bilgisi yerel kaynaklardan okunur

Date: 2026-12-26 · Status: Proposed · Agent: Codex

## Context
Explorer kapalıyken Windows medya yöneticisinin `RequestAsync` çağrısı `0x80040154` döndürdü. Görev çubuğu ve medya widget’ı aynı izleyiciyi kullanıyor ve ilk bağlantı hatasında o izleyici kapanıyordu. Aynı durumda Core Audio, Spotify ses oturumunu listeleyebildi.

## Decision
- GSMTC birincil medya kaynağıdır. Bağlantı kurulamadığında izleyici çalışmaya devam eder ve beş saniyede bir yeniden dener.
- GSMTC yokken Spotify’ın varsayılan çıkış aygıtındaki etkin ses oturumu ve Spotify sürecinin pencere başlığı okunur. Başlık uygun biçimdeyse parça ve sanatçı gösterilir. Yalnızca ses oturumu biliniyorsa uygulama adı gösterilir.
- Yedek medya görünümü salt okunur. Oynatma komutları GSMTC üzerinden sunulur.

## Consequences
- Explorer kapalıyken farklı uygulamaların parça bilgisi, kullanılabilir bir medya oturumu veya uygulamaya özgü bir kaynak gerektirir.
