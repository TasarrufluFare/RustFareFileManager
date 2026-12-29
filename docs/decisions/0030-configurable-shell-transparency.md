# 0030. Kabuk yüzeylerinin saydamlığı ayrı ayarlanır

Date: 2026-12-27 · Status: Accepted · Agent: Codex

## Decision
- Saydam görünüm isteğe bağlıdır. Dock, açılır paneller ve widget için ayrı opaklık, ortak renk tonu, kenarlık ve köşe yarıçapı saklanır.
- Direct2D renkleri alfa ile birleştirir. Yazı ve simgeler kendi opaklıklarını korur. Mevcut yazılım çizimi kullanılır. Arka plan bulanıklığı uygulanmaz.
- Ayar düzenlemeleri Uygula düğmesine kadar taslakta kalır. Kabuk süreci kaydırıcı hareketleri boyunca yeniden başlatılmaz.
