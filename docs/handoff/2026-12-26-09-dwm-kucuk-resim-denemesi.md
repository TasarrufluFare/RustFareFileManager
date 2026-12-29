# 2026-12-26-09 DWM küçük resim denemesi

Agent: Codex · Branch: main · Son commit: ab395d8

## Yapılan
- Kullanıcı `RedrawWindow` denemesinde Spotify’ın ilk tıklamada göründüğünü, sonraki geri yüklemede görünmediğini ve sonraki küçülme animasyonunda bir an göründüğünü bildirdi. Günlük dört çizim isteğinin Windows tarafından kabul edildiğini ve pencere sınırlarının ekrana döndüğünü gösteriyor.
- `RedrawWindow` çağrısı yerine, görev çubuğu geri yüklemesi tamamlanınca aynı kaynak için kısa süreli DWM küçük resmi açan deneme uygulandı. Normal önizleme gibi kaynak ve hedef ilişkilendiriliyor. Hedef görev çubuğu, küçük resim iki piksel ve çok düşük opaklıkta. İlişki 250 ms sonra kaldırılıyor.
- Karar ADR 0024’te. `cargo build` geçti. Güncel exe `target/debug/rustfare.exe` yolunda.
- `cargo test`: 103 geçti, 8 atlandı. Bilinen hız testi ve ortamda erişimi reddedilen üç kayıt defteri testi başarısız oldu. Yedi odak testi geçti.

## Devam eden
- Gerçek masaüstünde yeni derlemenin tek tıklamayla pencereyi gösterdiği henüz doğrulanmadı. Tanı kayıtları bu yüzden duruyor.

## Sıradaki adım
- Spotify’da birkaç geri yükleme denemesinin kullanıcı gözlemini `restore thumbnail shown` kayıtlarıyla karşılaştır.

## Açık sorular
- Yeni derleme Spotify’da üç ardışık denemede, önizleme açılmadan pencereyi gösteriyor mu?

## Dokunulan dosyalar
- `src/shell/{alone,focus,mod,preview}.rs`, ADR 0024 ve bu devir notu.
