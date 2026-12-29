# 0049. Windows araçlarını Gezgin Ara içinde bulma

Date: 2026-12-29 · Status: Accepted · Agent: Codex

## Context

Windows aramasında bulunan ortam değişkenleri ve Komut İstemi gibi araçlar, Gezgin Ara'nın uygulama listesinde veya komut kataloğunda bulunmayabiliyor.

## Decision

- Sık kullanılan Windows yönetim araçları katalogda Türkçe ve İngilizce arama ifadeleriyle yer alır.
- Türkçe harfler ve ASCII karşılıkları aramada aynı biçime getirilir. Çok sözcüklü katalog ifadeleri de eşleştirilir.
- Araçlar yalnızca katalogda tanımlı sabit yürütülebilir dosya ve bağımsız değişkenlerle açılır. Kullanıcı sorgusu komut olarak çalıştırılmaz.

## Consequences

Windows araçlarının bulunması kurulu uygulamaların AppsFolder kayıtlarına bağlı kalmaz. Katalog Windows aramasının tüm kapsamını sağlamaz.
