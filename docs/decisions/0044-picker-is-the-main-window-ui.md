# 0044. Dosya seçici ana pencerenin arayüzünün kendisidir

Date: 2026-12-27 · Status: Accepted · Supersedes: 0043 (seçicinin kendi listesi), 0042 (kutucukla ve klasörler arası çoklu seçim) · Agent: Claude Opus 5.6

## Context
Kullanıcı İndirilenler'e gidince klasörleri göremediğini söyledi ve seçicinin birebir Gezgin Fare olmasını istedi. Seçicinin kendi listesi klasör görünümlerini (`folder_prefs`) okumuyordu; azalan sıralamada klasörler listenin sonuna düşüyordu. Ana pencere aynı klasörü büyük kartlarla ve tarihe göre gruplu gösterir.

## Decision
- Seçicinin kendi `Tab`'ı vardır. Her karede `swap_pick` ile ana pencerenin durumu (sekmeler, eylemler, iletişim kutusu, bildirimler, görünüm ayarları) seçicininkiyle yer değiştirir; `draw_address`, `draw_commands`, `draw_status` ve `draw_panes` seçicinin penceresine çizer, sonra durum geri alınır.
- Seçiciye özgü olanlar: başlık etiketi, vurgulu çerçeve, alttaki dosya bölümü (ad, tür, Aç, İptal).
- `Tab::only` tür süzgecini ve klasör seçmeyi uygular; klasörler her zaman listelenir.
- Dosya açmak dosyayı göndermektir; yeni sekme isteği aynı yerde açılır. Kabuk menüsü, ağ sürücüsü bağlama, bölünmüş görünüm ve ayarlar seçicide yoktur; bir bildirim ana pencereyi gösterir.
- Son gönderilen dosyaya kaydırılır ama seçilmez; yanlışlıkla yeniden gönderilmez.
- Odak arama kutusunda kalır; aramanın ilk sonucu seçilir ve Enter onu gönderir.

## Consequences
- Ana penceredeki her görünüm değişikliği seçicide de görünür. Seçicide değiştirilen klasör görünümü ana pencerede de geçerlidir.
- `App`'e sekmeye bağlı yeni bir durum eklenirse `swap_pick`'e de eklenmelidir.
- Çoklu seçim Ctrl, Shift ve kutu çizerek yapılır; seçim klasör değişince silinir.
- Seçicide yeniden adlandırma, silme ve yeni klasör çalışır; dosya sürükleme çalışmaz.
