# 2026-12-27-15 Tepsi menüsü ve arama tıklaması

Agent: Codex · Branch: main · Son commit: ab395d8

## Yapılan

- Tepsi sağ tık öncesinde ön plan devri mevcut foreground yardımcısıyla güçlendirildi.
- Gezgin Ara'da uygulama sonuçları ve sabitlenmiş uygulamalar tek tıkla açılır. Dosya ve klasörler önceki davranışını korur.
- Debug derlemesi, tepsi ve arama testleri geçti.

## Devam eden

- OpenRGB ve Argus sağ tık menüleri gerçek kullanıcı oturumunda doğrulanmalı. Argus süreci incelemede görünmedi.

## Sıradaki adım

- Yeni kurulumla iki menüyü ve uygulama aramasında tek tıklamayı dene.

## Açık sorular

- Odak devri OpenRGB ve Argus menülerini açmak için yeterli mi?

## Dokunulan dosyalar

- `src/shell/mod.rs`, `src/gui/search_popup.rs` ve bu devir notu.
