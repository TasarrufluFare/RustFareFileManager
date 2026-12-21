//! Windows Imaging Component (WIC) ile görüntü kaydetme ve dönüştürme: panodaki görüntüyü dosyaya yapıştırma ve
//! sağ tık "Dönüştür" (ADR 0012). Yeni bağımlılık yok: Windows'un kendi kodlayıcıları; okuma tarafında Windows'un
//! tanıdığı her biçim (HEIC/WebP/AVIF, ilgili Windows uzantıları kuruluysa). Çağıran iş parçacığında COM açık olmalı.

use std::path::Path;

use windows::core::{GUID, Interface, PCWSTR};
use windows::Win32::Graphics::Gdi::{HBITMAP, HPALETTE};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::Foundation::HGLOBAL;

use super::win::{from_wide, wide};

/// Dönüştürme hedefleri: (gösterilen ad, uzantı, WIC kapsayıcı biçimi).
pub const TARGETS: [(&str, &str, GUID); 5] = [
    ("PNG", "png", GUID_ContainerFormatPng),
    ("JPEG", "jpg", GUID_ContainerFormatJpeg),
    ("BMP", "bmp", GUID_ContainerFormatBmp),
    ("TIFF", "tif", GUID_ContainerFormatTiff),
    ("GIF", "gif", GUID_ContainerFormatGif),
];

/// WIC'in okuyabildiği (Windows'ta yaygın) görüntü uzantıları: "Dönüştür" yalnızca bunlarda görünür.
pub fn is_image_ext(ext: &str) -> bool {
    matches!(ext, "png" | "jpg" | "jpeg" | "jfif" | "bmp" | "gif" | "tif" | "tiff" | "ico" | "webp" | "heic" | "heif" | "avif" | "jxr" | "dds")
}

fn factory() -> windows::core::Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

/// Görüntü kaynağını `dst` dosyasına `container` biçiminde yazar (piksel biçimini kodlayıcı seçer, WIC dönüştürür).
fn save(f: &IWICImagingFactory, src: &IWICBitmapSource, dst: &Path, container: &GUID) -> windows::core::Result<()> {
    unsafe {
        let stream = f.CreateStream()?;
        let w = wide(dst);
        stream.InitializeFromFilename(PCWSTR(w.as_ptr()), GENERIC_WRITE.0)?;
        let enc = f.CreateEncoder(container, std::ptr::null())?;
        enc.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        enc.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(windows::core::Error::empty)?;
        frame.Initialize(None)?;
        let (mut width, mut height) = (0, 0);
        src.GetSize(&mut width, &mut height)?;
        frame.SetSize(width, height)?;
        let mut fmt = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut fmt)?;
        // Kodlayıcının istediği piksel biçimine çevir (JPEG 24 bit ister, GIF paletli).
        let conv = f.CreateFormatConverter()?;
        let palette = if fmt == GUID_WICPixelFormat8bppIndexed {
            let p = f.CreatePalette()?;
            p.InitializeFromBitmap(src, 256, false)?;
            Some(p)
        } else {
            None
        };
        conv.Initialize(src, &fmt, WICBitmapDitherTypeNone, palette.as_ref(), 0.0, WICBitmapPaletteTypeCustom)?;
        if let Some(p) = &palette {
            frame.SetPalette(p)?;
        }
        frame.WriteSource(&conv.cast::<IWICBitmapSource>()?, std::ptr::null())?;
        frame.Commit()?;
        enc.Commit()?;
        stream.Commit(windows::Win32::System::Com::STGC_DEFAULT)?;
    }
    Ok(())
}

/// `src` görüntüsünü (ilk karesini) `dst` dosyasına `container` biçiminde yazar. Hedef var olmamalı.
pub fn convert(src: &Path, dst: &Path, container: &GUID) -> Result<(), String> {
    let run = || -> windows::core::Result<()> {
        let f = factory()?;
        let w = wide(src);
        let dec = unsafe { f.CreateDecoderFromFilename(PCWSTR(w.as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)? };
        let frame = unsafe { dec.GetFrame(0)? };
        save(&f, &frame.cast()?, dst, container)
    };
    run().map_err(|e| {
        let _ = std::fs::remove_file(dst);
        e.message().to_string()
    })
}

/// Panoda görüntü var mı?
pub fn clipboard_has_image() -> bool {
    unsafe { IsClipboardFormatAvailable(2).is_ok() } // CF_BITMAP
}

/// Panodaki görüntüyü PNG olarak `dst` dosyasına yazar.
pub fn clipboard_image_to_png(dst: &Path) -> Result<(), String> {
    unsafe {
        if OpenClipboard(None).is_err() {
            return Err("Pano açılamadı".into());
        }
        let r = (|| -> windows::core::Result<()> {
            let h = GetClipboardData(2)?; // CF_BITMAP (Windows DIB'den kendisi üretir)
            let f = factory()?;
            let bmp = f.CreateBitmapFromHBITMAP(HBITMAP(h.0), HPALETTE::default(), WICBitmapIgnoreAlpha)?;
            save(&f, &bmp.cast()?, dst, &GUID_ContainerFormatPng)
        })();
        let _ = CloseClipboard();
        r.map_err(|e| {
            let _ = std::fs::remove_file(dst);
            e.message().to_string()
        })
    }
}

/// Panodaki metin (CF_UNICODETEXT).
pub fn clipboard_text() -> Option<String> {
    unsafe {
        IsClipboardFormatAvailable(13).ok()?; // CF_UNICODETEXT
        OpenClipboard(None).ok()?;
        let r = (|| {
            let h = GetClipboardData(13).ok()?;
            let g = HGLOBAL(h.0);
            let p = GlobalLock(g) as *const u16;
            if p.is_null() {
                return None;
            }
            let mut n = 0;
            while *p.add(n) != 0 {
                n += 1;
            }
            let s = from_wide(std::slice::from_raw_parts(p, n));
            let _ = GlobalUnlock(g);
            Some(s)
        })();
        let _ = CloseClipboard();
        r.filter(|s| !s.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Yazılan PNG, JPEG ve GIF'e dönüşür; boyutlar korunur. Yalnızca testfiles altında.
    #[test]
    fn converts_between_formats() {
        super::super::win::com_init_sta();
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testfiles").join(format!("_rf_img_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // 3×2 BMP: elle yazılmış 24 bit, alttan üste.
        let mut bmp = Vec::new();
        let row = 12; // 3 piksel × 3 bayt = 9, 4'e yuvarlanır
        let size = 54 + row * 2;
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&(size as u32).to_le_bytes());
        bmp.extend_from_slice(&[0; 4]);
        bmp.extend_from_slice(&54u32.to_le_bytes());
        bmp.extend_from_slice(&40u32.to_le_bytes());
        bmp.extend_from_slice(&3i32.to_le_bytes());
        bmp.extend_from_slice(&2i32.to_le_bytes());
        bmp.extend_from_slice(&1u16.to_le_bytes());
        bmp.extend_from_slice(&24u16.to_le_bytes());
        bmp.extend_from_slice(&[0; 24]);
        for _ in 0..2 {
            bmp.extend_from_slice(&[0, 0, 255, 0, 255, 0, 255, 0, 0, 0, 0, 0]);
        }
        let src = dir.join("kaynak.bmp");
        std::fs::write(&src, bmp).unwrap();
        for (_, ext, fmt) in TARGETS.iter().filter(|t| t.1 != "bmp") {
            let dst = dir.join(format!("hedef.{ext}"));
            convert(&src, &dst, fmt).unwrap_or_else(|e| panic!("{ext}: {e}"));
            let d = imagesize::size(&dst).unwrap();
            assert_eq!((d.width, d.height), (3, 2), "{ext}");
        }
        assert!(convert(&dir.join("yok.png"), &dir.join("x.png"), &GUID_ContainerFormatPng).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
