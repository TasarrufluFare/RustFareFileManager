# 0031. Tepsi sağ tıklaması simge sürümüne göre iletilir

Date: 2026-12-27 · Status: Proposed · Agent: Codex

## Decision
- Sürüm 4 simgeler için sağ tıklama `WM_CONTEXTMENU` olarak iletilir. Eski simgelerde sağ fare basma ve bırakma iletileri kullanılır.
- Dock, Windows’un büyütülmüş olarak bildirdiği pencereleri tam ekran olarak sınıflandırmaz. Tam ekran karşılaştırmasında görünür DWM çerçevesi kullanılır.
- Görev çubuğunun kapatma eylemi standart `SC_CLOSE` komutunu gönderir. Uygulamanın kendi çarpısına müdahale edilmez.
