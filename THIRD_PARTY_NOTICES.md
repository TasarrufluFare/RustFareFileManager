# Üçüncü taraf bildirimleri

Gezgin Fare'nin kendi kodu PolyForm Noncommercial 1.0.0 ile lisanslıdır (`LICENSE`). Aşağıdaki parçalar kendi
lisanslarıyla gelir; bu lisanslar Gezgin Fare lisansının ticari kullanım kısıtından etkilenmez.

## rustyfiles
`src/platform/fastrecycle.rs`, https://github.com/gelenmedya/rustyfiles deposundaki
`crates/rf-win/src/fastrecycle.rs` dosyasından uyarlanmıştır (Türkçe açıklamalar, Gezgin Fare'ye bağlama, yardımcıların
dosyaya alınması).
`src/engine/fsops.rs` içindeki paralel kopya (`copy_many`, `order_jobs`, `copy_threads`) aynı depodaki
`crates/rf-win/src/fastcopy.rs` dosyasının fikirlerinden ve iş sıralama kodundan uyarlanmıştır.

```
MIT License

Copyright (c) 2026 Özer Güzel (gelenmedya)

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Fikir alınan projeler (kod kopyalanmadı)

- **Flow Launcher** (MIT, https://github.com/Flow-Launcher/Flow.Launcher): Gezgin Ara'daki sonuç sıralaması,
  sık seçilenleri öne alma, kısaltma eşleşmesi, sistem komutları ve web araması fikirleri. Kod Gezgin Fare için
  Rust ile yeniden yazıldı.
- **Arke** (AGPL-3.0, https://github.com/Koimsurai/Arke): yalnızca incelendi; kodu alınmadı.

## Rust bağımlılıkları

Derlenen programa giren ~240 crate'in lisansları: MIT ve/veya Apache-2.0 (büyük çoğunluk), Unicode-3.0, Zlib,
BSD-2/3-Clause, ISC, BSL-1.0, CC0-1.0, Unlicense, 0BSD. Tam liste ve metinler her crate'in kaynağında (crates.io)
bulunur; `cargo metadata` ile çıkarılabilir.

- **option-ext** (MPL-2.0; `dirs` crate'inin bağımlılığı): değiştirilmeden kullanılır. Kaynak kodu:
  https://crates.io/crates/option-ext
- **egui varsayılan yazı tipleri** (`epaint_default_fonts`): Ubuntu Font Licence 1.0 ve SIL Open Font License 1.1.
