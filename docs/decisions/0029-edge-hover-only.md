# 0029. Gizlenen görev çubuğu fareyle kenardan açılır

Date: 2026-12-27 · Status: Accepted · Agent: Codex

Supersedes: 0028’in çubuğu çağıran klavye kısayolu.

## Context
Kullanıcı gizlenen çubuğun sabitlendiği kenarda fare bekleyince açılmasını istedi.

## Decision
- Çubuğu çağıran klavye kısayolu ve ilgili ayar kaldırıldı.
- Fare, çubuğun ekran kenarına izdüşen bölümündeki dört birimlik şeritte kısa süre kalınca çubuk açılır.
- Fare kenarla çubuk arasındaki boşluktayken çubuk açık kalır. Tam ekranda kenar çağırması çalışmaz.
