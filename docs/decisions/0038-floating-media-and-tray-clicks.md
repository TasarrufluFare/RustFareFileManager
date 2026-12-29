# 0038. Medya panelinin kendi penceresi ve kayıtlı konumu vardır

Date: 2026-12-27 · Status: Accepted · Agent: Codex

## Decision

- Dock’un medya düğmesi bağımsız yüzen paneli açıp kapatır. Başlık alanı paneli taşır, çarpı paneli kapatır. Ekran koordinatları taşıma bitince kaydedilir ve yeniden açılışta geçerli ekrana sığdırılır.
- Medya penceresi başka bir pencere öne geldiğinde açık kalır. Tam ekran etkinleştiğinde gizlenir.
- Tepsi sağ tıklaması v4 kayıtları için ikon kimliği ve ekran konumuyla bir bağlam menüsü olayı gönderir. Eski kayıtlar sağ fare düğmesi olaylarını alır. Çağrı Windows tarafından reddedilirse tepsi günlüğüne yazılır.
