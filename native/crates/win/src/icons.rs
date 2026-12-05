//! Shell icons and thumbnails as plain BGRA pixels, so worker threads can produce them and the
//! UI thread can upload them to Direct2D without sharing GDI or COM objects.

use crate::wide;
use windows::core::PCWSTR;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, FILE_FLAGS_AND_ATTRIBUTES};
use windows::Win32::UI::Controls::{IImageList, ILD_TRANSPARENT};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};

/// Premultiplied BGRA, top-down rows.
#[derive(Clone)]
pub struct Pixels {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

impl std::fmt::Debug for Pixels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Pixels({}x{})", self.w, self.h)
    }
}

/// Read a 32-bit HBITMAP into premultiplied BGRA. When the bitmap carries no alpha at all it is
/// treated as opaque (photo thumbnails), otherwise as premultiplied (icons, PNG thumbnails).
pub fn hbitmap_pixels(hbm: HBITMAP) -> Option<Pixels> {
    unsafe {
        let mut bm = BITMAP::default();
        if GetObjectW(hbm.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut _)) == 0 {
            return None;
        }
        let (w, h) = (bm.bmWidth.max(0) as u32, bm.bmHeight.unsigned_abs());
        if w == 0 || h == 0 || w > 4096 || h > 4096 {
            return None;
        }
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: -(h as i32), biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
            ..Default::default()
        };
        let mut px = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(None);
        let lines = GetDIBits(dc, hbm, 0, h, Some(px.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        if lines == 0 {
            return None;
        }
        if bm.bmBitsPixel < 32 || px.chunks_exact(4).all(|p| p[3] == 0) {
            px.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        } else {
            // Shell bitmaps are usually premultiplied already; repair any that are not.
            for p in px.chunks_exact_mut(4) {
                let a = p[3];
                if p[0] > a || p[1] > a || p[2] > a {
                    p[0] = (p[0] as u16 * a as u16 / 255) as u8;
                    p[1] = (p[1] as u16 * a as u16 / 255) as u8;
                    p[2] = (p[2] as u16 * a as u16 / 255) as u8;
                }
            }
        }
        Some(Pixels { w, h, bgra: px })
    }
}

pub fn hicon_pixels(icon: HICON) -> Option<Pixels> {
    unsafe {
        let mut ii = ICONINFO::default();
        GetIconInfo(icon, &mut ii).ok()?;
        let color = hbitmap_pixels(ii.hbmColor);
        let mask = if !ii.hbmMask.is_invalid() { hbitmap_pixels(ii.hbmMask) } else { None };
        let _ = DeleteObject(ii.hbmColor.into());
        let _ = DeleteObject(ii.hbmMask.into());
        let mut c = color?;
        // Old icons without alpha: the AND mask decides transparency.
        if let Some(m) = mask {
            let opaque = c.bgra.chunks_exact(4).all(|p| p[3] == 255);
            if opaque && m.w == c.w && m.h >= c.h {
                for (p, q) in c.bgra.chunks_exact_mut(4).zip(m.bgra.chunks_exact(4)) {
                    if q[0] > 127 {
                        p.copy_from_slice(&[0, 0, 0, 0]);
                    }
                }
            }
        }
        Some(c)
    }
}

/// System image list index for a path. With `generic`, only the extension / folder-ness is used
/// (no disk access), which is what lists use for ordinary files.
pub fn icon_index(path: &str, is_dir: bool, generic: bool) -> i32 {
    let w = wide(if generic && !is_dir { probe_name(path) } else { path.to_string() }.as_str());
    let mut info = SHFILEINFOW::default();
    let mut flags = SHGFI_SYSICONINDEX;
    let attrs: FILE_FLAGS_AND_ATTRIBUTES = if is_dir { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
    if generic {
        flags |= SHGFI_USEFILEATTRIBUTES;
    }
    let r = unsafe { SHGetFileInfoW(PCWSTR(w.as_ptr()), attrs, Some(&mut info), std::mem::size_of::<SHFILEINFOW>() as u32, flags) };
    if r == 0 {
        -1
    } else {
        info.iIcon
    }
}

fn probe_name(path: &str) -> String {
    let ext = rivet_core::item::extension_of(rivet_core::names::leaf(path));
    if ext.is_empty() {
        "file".into()
    } else {
        format!("file.{ext}")
    }
}

/// Files whose icon depends on the file itself rather than its extension.
pub fn needs_own_icon(path: &str) -> bool {
    let e = rivet_core::item::extension_of(path);
    matches!(e.as_str(), "exe" | "lnk" | "ico" | "url" | "cpl" | "msc" | "appref-ms" | "scr" | "cur" | "ani")
}

/// Image list size for a pixel size: 16 small, 32 large, 48 extra large, 256 jumbo.
fn list_for(px: u32) -> u32 {
    match px {
        0..=16 => SHIL_SMALL,
        17..=32 => SHIL_LARGE,
        33..=48 => SHIL_EXTRALARGE,
        _ => SHIL_JUMBO,
    }
}

pub fn icon_pixels(index: i32, px: u32) -> Option<Pixels> {
    if index < 0 {
        return None;
    }
    unsafe {
        let list: IImageList = SHGetImageList(list_for(px) as i32).ok()?;
        let icon = list.GetIcon(index, ILD_TRANSPARENT.0).ok()?;
        let p = hicon_pixels(icon);
        let _ = DestroyIcon(icon);
        p
    }
}

/// Thumbnail (or icon fallback when `thumb_only` is false) through the Shell's image factory.
pub fn thumbnail(path: &str, px: u32, thumb_only: bool) -> Option<Pixels> {
    unsafe {
        let item = crate::shell::item_for(path).ok()?;
        let f: IShellItemImageFactory = windows::core::Interface::cast(&item).ok()?;
        let mut flags = SIIGBF_BIGGERSIZEOK;
        if thumb_only {
            flags |= SIIGBF_THUMBNAILONLY;
        }
        let hbm = f.GetImage(SIZE { cx: px as i32, cy: px as i32 }, flags).ok()?;
        let p = hbitmap_pixels(hbm);
        let _ = DeleteObject(hbm.into());
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_icon_pixels() {
        crate::com_init_sta();
        let i = icon_index("C:\\Windows", true, true);
        assert!(i >= 0);
        let p = icon_pixels(i, 32).expect("icon");
        assert_eq!(p.bgra.len() as u32, p.w * p.h * 4);
        assert!(p.bgra.chunks_exact(4).any(|q| q[3] > 0));
    }
}
