# 0007. Windows aramasının yanında ayrı "Gezgin Ara" görev çubuğu düğmesi
Date: 2026-12-19 · Status: Accepted · Agent: Claude Code (Opus 5.5) · Builds on: 0004, 0006

## Context
Görev çubuğu büyüteç düğmesine her tıklamada Windows araması ~215–227 ms görünüyor ve bu dışarıdan kısaltılamıyor
(ADR 0006 ölçümleri). Kullanıcı önerisi: Windows aramasıyla yarışmak yerine kendi büyütecimizi koyalım; kullanıcı hangisini
isterse onu kullansın.

## Decision
- `rustfare.exe --search`: çalışan Gezgin Fare'ye `SEARCH_REQUEST` iletilir (mevcut `WM_COPYDATA` yolu), yalnızca arama
  penceresi açılır, ana pencere tepside kalır. Çalışan yoksa uygulama tepside başlar ve pencereyi açar.
- Ayarlar'daki düğme Başlat menüsüne "Gezgin Ara" kısayolu koyar: büyüteç simgesi (`assets/search.ico`, kullanıcının
  `%LOCALAPPDATA%\RustFare` klasörüne yazılır), `--search` bağımsız değişkeni ve ayrı uygulama kimliği `GezginFare.Ara`
  (görev çubuğunda Gezgin Fare'nin kendi düğmesiyle birleşmesin).
- Görev çubuğuna sabitlemeyi kullanıcı yapar: Windows uygulamaların kendini sabitlemesine izin vermez.
- "Windows araması yerine…" ayarı yerinde kalır, varsayılan kapalı.

## Consequences
- Antivirüs açısından yeni bir şey yok: kısayol + zaten kullanılan pencere mesajı.
- Kurulum programı kısayolu henüz oluşturmuyor (sonraki adım).
