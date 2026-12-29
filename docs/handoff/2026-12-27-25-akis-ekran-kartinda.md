# 2026-12-27-25 Akış ekran kartında
Agent: Claude Opus 5.6 · Branch: main · Son commit: ab395d8 (çalışma ağacı commit edilmedi)

## Yapılan
- Pencere akışının kasması giderildi: çizim Direct3D'ye taşındı (ADR 0048). Süreler 0,42 sn (küçülme) ve 0,36 sn (açılma).
- Testler: yalnızca bilinen iki test başarısız, kararsız olan tek başına geçti. Kare hızı ekran dışındaki pencerede ölçüldü.

## Devam eden (yarım kalan, nerede kaldı)
- Yok. Kullanıcı `dist/GezginFare-Setup-0.2.1.exe` paketini denedi: "Akıcı olmuş".

## Sıradaki adım (tek, net)
- Çalışma ağacındaki birikmiş değişiklikleri kullanıcı isteyince commit et.

## Açık sorular (kullanıcıya)
- Yok.

## Dokunulan dosyalar
`src/shell/{flow,mesh,mod}.rs`, `assets/flow*`, `Cargo.toml`, `AGENTS.md`
