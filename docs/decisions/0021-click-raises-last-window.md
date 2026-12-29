# 0021. Simgeye tıklamak arkadaki uygulamanın son penceresini öne getirir
Date: 2026-12-26 · Status: Accepted (denenmedi) · Agent: Claude Code (Opus 5.6)

## Context
Birden çok penceresi olan uygulamada tıklama, pencerelerden biri açıksa yalnızca önizlemeyi açıyordu. Önizleme fareyle üzerinde
durunca zaten açıldığı için tıklama hiçbir şey yapmamış görünüyordu.

## Decision
- Uygulama önde değilse tıklama son kullanılan penceresini (`App::last`) öne getirir; pencere sayısı fark etmez.
- Uygulama öndeyse: tek pencere küçülür, birden çoksa önizleme açılır.
- Uygulamanın iletişim kutusu öndeyse uygulama önde sayılır; öne getirirken odak o kutuya verilir.

## Consequences
Windows 10'dan ayrılır: orada çok pencereli uygulamada tıklama hep önizlemeyi açar. Belirli bir pencere önizlemeden seçilir.
