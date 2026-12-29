# 0040. Tepsi vekili her istekten sonra önde kalır

Date: 2026-12-27 · Status: Accepted · Agent: Claude Opus 5.6

## Context
OpenRGB (Qt) ve ChatGPT simgelerinde sağ tık menüsü açılmıyordu. Kayıt günlüğünde Explorer'ın başarıyla işlediği ekleme ve silmelerden hemen sonraki ileti eksikti: OpenRGB'de `NIM_SETVERSION`, ChatGPT'de `NIM_DELETE` ardından gelen `NIM_ADD`. Olası neden (günlükten çıkarıldı, canlı izlenmedi): Explorer simge değişince kendi `Shell_TrayWnd` penceresini öne alıyor, vekil ise bunu 500 ms'de bir düzeltiyordu. Qt menüyü yalnızca sürüm 4 biçimli `WM_CONTEXTMENU` ile açar; Electron ise `NIM_ADD` ile verilen geri çağırma iletisini bekler. EarTrumpet `WM_RBUTTONUP` da kabul ettiği için çalışıyordu.

## Decision
- Vekil, `Shell_NotifyIcon` isteğini Explorer'a ilettikten sonra yanıt dönmeden önce ilk sırada olduğunu denetler; ardından 500 ms boyunca 15 ms arayla yineler.
- Geri çağırma iletisi bilinmeyen simgenin sahibinden bir kez `TaskbarCreated` ile yeniden kayıt istenir.
- Sürüm bildirimi görülmediyse sağ tıkta eski biçimli iletilere sürüm 4 biçimli tek bir `WM_CONTEXTMENU` eklenir. Yeniden ekleme bilinen sürümü silmez.

## Consequences
- Sürüm bildirmeyen eski programlar fazladan bir `WM_CONTEXTMENU` alır. Electron simge kimliği uyuşmadığı için bunu yok sayar; iki iletiyi de işleyen bir programda menünün iki kez açılma olasılığı vardır.
- Kanca, enjeksiyon ya da süreç öldürme eklenmedi (ADR 0004).
