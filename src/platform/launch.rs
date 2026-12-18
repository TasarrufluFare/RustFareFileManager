//! Dosyaları Dosya Gezgini gibi açma.
//!
//! Gezgin bir dosyayı açarken "Aç" komutunu kendi klasör görünümü üzerinden çalıştırır;
//! Fotoğraflar, Medya Oynatıcı gibi uygulamalar klasördeki diğer dosyaları (aynı sırayla)
//! bu görünümden okur ve ok tuşlarıyla aralarında geçilebilir. Birden çok seçim de tek
//! pencerede küme olarak açılır. Aynısını görünmez bir Gezgin görünümüyle yapıyoruz
//! (`win::open_in_view`).

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Storage::EnhancedStorage::{PKEY_DateCreated, PKEY_DateModified, PKEY_ItemNameDisplay, PKEY_ItemTypeText, PKEY_Size};

use crate::engine::fsops::SortKey;

const IMAGE: &[&str] = &[
    "jpg", "jpeg", "jpe", "jfif", "png", "gif", "bmp", "dib", "tif", "tiff", "ico", "webp", "heic", "heif", "avif", "jxr", "wdp",
    "arw", "cr2", "cr3", "crw", "dng", "erf", "kdc", "mrw", "nef", "nrw", "orf", "pef", "raf", "raw", "rw2", "rwl", "sr2", "srw",
];
const AUDIO: &[&str] = &["mp3", "wav", "wma", "m4a", "aac", "flac", "ogg", "opus", "aif", "aiff", "ac3", "mka", "amr", "3ga"];
const VIDEO: &[&str] = &["mp4", "m4v", "mov", "wmv", "avi", "mkv", "webm", "mpg", "mpeg", "m2ts", "mts", "ts", "3gp", "3g2", "asf", "flv"];

/// Uzantının medya türü grubu (komşu dosyalar bu gruptan seçilir).
pub fn media_group(ext: &str) -> Option<&'static [&'static str]> {
    let e = ext.to_ascii_lowercase();
    [IMAGE, AUDIO, VIDEO].into_iter().find(|g| g.contains(&e.as_str()))
}

/// Uygulamanın sıralama anahtarının Windows özellik anahtarı karşılığı.
pub fn sort_property(key: SortKey) -> PROPERTYKEY {
    match key {
        SortKey::Name => PKEY_ItemNameDisplay,
        SortKey::Modified => PKEY_DateModified,
        SortKey::Type => PKEY_ItemTypeText,
        SortKey::Size => PKEY_Size,
        SortKey::Created => PKEY_DateCreated,
        #[allow(unreachable_patterns)]
        _ => PKEY_ItemNameDisplay,
    }
}

/// Komşu dosyalarla açmaya değer mi? (görsel, müzik, video)
pub fn wants_neighbors(path: &Path) -> bool {
    let ext = path.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
    media_group(&ext).is_some() && path.parent().is_some() && path.is_absolute()
}

/// Dosyaları Gezgin gibi açar: tek medya dosyası klasör görünümü üzerinden (komşularıyla),
/// birden çok dosya klasör başına tek "Aç" çağrısıyla. Diğer tek dosyalar normal açılır.
pub fn open_files(files: Vec<PathBuf>, sort: SortKey, ascending: bool) {
    let sort = (sort_property(sort), ascending);
    let mut groups: Vec<(PathBuf, Vec<PathBuf>)> = Vec::new();
    for f in files {
        let parent = f.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        match groups.iter_mut().find(|(p, _)| crate::engine::fsops::same_path(p, &parent)) {
            Some((_, v)) => v.push(f),
            None => groups.push((parent, vec![f])),
        }
    }
    for (folder, items) in groups {
        let via_view = !folder.as_os_str().is_empty() && (items.len() > 1 || wants_neighbors(&items[0]));
        if via_view {
            crate::platform::win::open_in_view(items, folder, sort);
        } else {
            crate::platform::win::push_event(crate::platform::win::ShellEvent::OpenFallback(items));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_groups() {
        assert_eq!(media_group("PNG"), Some(IMAGE));
        assert_eq!(media_group("mp3"), Some(AUDIO));
        assert_eq!(media_group("mkv"), Some(VIDEO));
        assert_eq!(media_group("pdf"), None);
        assert!(wants_neighbors(Path::new(r"C:\a\b.jpg")));
        assert!(!wants_neighbors(Path::new(r"C:\a\b.docx")));
        assert!(!wants_neighbors(Path::new("b.jpg")));
    }
}

