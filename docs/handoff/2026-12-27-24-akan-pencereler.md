# 2026-12-27-24 Akan pencereler
Agent: Claude Opus 5.6 · Branch: main · Son commit: ab395d8 (çalışma ağacı commit edilmedi)

## Yapılan
- Pencereler çubuktaki simgesine akarak küçülür, oradan akarak açılır (ADR 0047).
- Testler: yalnızca bilinen iki test başarısız, kararsız olan tek başına geçti. Şerit geometrisi 3 yeni testle ve çizimle denetlendi.

## Devam eden (yarım kalan, nerede kaldı)
- `dist/GezginFare-Setup-0.2.1.exe` bu kodla üretildi, kurulmadı. Gerçek pencerelerle hiç denenmedi: akıcılık, küçülmüş pencerenin görüntüsü, geçişte titreme.

## Sıradaki adım (tek, net)
- Kullanıcının denemesine göre süreyi ve eğriyi ayarla (`flow.rs`: `DOWN`, `UP`, `strips`).

## Açık sorular (kullanıcıya)
- Yok.

## Dokunulan dosyalar
`src/shell/{flow,mod,bar}.rs`, `src/platform/tune.rs`, `AGENTS.md`
