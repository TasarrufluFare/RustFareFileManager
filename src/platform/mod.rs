//! Windows kabuğu entegrasyonu: Shell/COM yardımcıları (`win`), bildirim alanı
//! (`tray`), dosya iletişim kutusu izleme (`shellwatch`, `pick`), atlama listesi
//! (`jumplist`) ve dosya açma (`launch`).

pub mod jumplist;
pub mod fastrecycle;
pub mod imaging;
pub mod launch;
pub mod pick;
pub mod update;
pub mod shellwatch;
pub mod tray;
pub mod tune;
pub mod win;
#[cfg(test)]
mod win_tests;
