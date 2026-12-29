# 0048. Akan pencere ekran kartında tek yüzey olarak çizilir

Date: 2026-12-27 · Status: Accepted · Agent: Claude Opus 5.6

Supersedes: 0047'nin çizim yöntemi (DWM küçük resmi şeritleri). Ne zaman çalıştığı ve Windows animasyonunun kapatılması aynen geçerli.

## Context
Kullanıcı akışın düşük kare hızında kastığını bildirdi. Ekranı 144 Hz (6,9 ms). 110 küçük resmi güncellemek 9 ms sürmüştü (80'e indirilmişti): güncellemeler bir yenilemeye sığmıyor, kareler atlıyordu.

## Decision
- Pencerenin görüntüsü bir kez alınır: canlı küçük resmi kendi yerinde gösterilir (`Ghost`), ekranın o bölgesi kopyalanır (`Photo`). Direct3D 11 bunu 128 kesitli bir yüzey olarak büker, DirectComposition gösterir (`shell/mesh.rs`); her ekran yenilemesinde bir kare.
- Ekran kartı nesneleri tek bir iş parçacığında, çubuk açılırken bir kez kurulur (~0,7 sn).
- Küçülmüş pencere ekrandan alınamaz: son 4 pencerenin görüntüsü ekran kartında saklanır, açılırken o akar. Saklı görüntü yoksa pencere bütün olarak simgesinden büyür.
- Ekran görüntüsüne kapalı pencerelerin (`WDA_*`) görüntüsü alınmaz. Görüntüler diske yazılmaz.
- Gölgelendiriciler derlenmiş olarak gömülür (`assets/flow.hlsl`, `flow_*.cso`).

## Consequences
- Ekran dışındaki deneme penceresinde (GTX 1080, debug): 148 kare/sn, ortanca 7,1 ms, en uzun 9,6–11,2 ms.
- Kabuk süreci artık ekran kartı belleği kullanır (tam ekran görüntü başına ~11 MB, en çok 4). Öteki çizimler yazılımda kalır (ADR 0026).
- Akış sırasında pencere içindeki hareket (video) donar.
