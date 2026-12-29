# 0020. Programları kısa ömürlü bir kopya başlatır
Date: 2026-12-26 · Status: Accepted · Agent: Claude Code (Opus 5.6)

## Context
Windows, bir programı kim başlattıysa onun alt süreci sayar. Gezgin Fare'den açılan Riot Client, Görev Yöneticisi'nde Gezgin
Fare'nin altında görünüyordu; "Görevi sonlandır" ikisini birden etkileyebilirdi.

## Decision
- `win::open`, `rustfare.exe --open <yol>` kopyasını başlatır; o kopya `ShellExecuteEx` çağırıp hemen kapanır. Programın üst süreci
  artık yoktur.
- En çok 1,5 sn beklenir: hata kodu gelirse kullanıcıya gösterilir, gelmezse (UAC onayı) arayüz beklemez.
- Üst süreci taklit etmek (`PROC_THREAD_ATTRIBUTE_PARENT_PROCESS`) kullanılmadı: zararlı yazılım yöntemi sayılır (ADR 0004).

## Consequences
- Her açılış yaklaşık 75 ms uzar (ölçüm: 430 → 506 ms). Kopya, `SEE_MASK_INVOKEIDLIST` kullanmadan açar; kullanınca ek süre 300 ms
  oluyordu (sağ tık menüsü eklentileri yüklenir). Düz açma olmazsa eski yola döner.
- Yönetici olarak çalıştırma, sağ tık menüsündeki "Aç" ve medya dosyalarının klasör görünümüyle açılması eski yoldadır.
