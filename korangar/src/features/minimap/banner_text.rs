//! The banner titles of 0x928700: GDI text in the client's own `system\font\SCDream6.otf` (face 0x1D, 0x4D9214).
//! The exe registers the file privately (AddFontResourceExA FR_PRIVATE, 0x4D9270), takes the GDI+ family name of the
//! file (GdipGetFamilyName with language 0, 0x4D9480) and creates the font with CreateFontIndirectA from a zeroed
//! LOGFONT: height -MulDiv(h, 72, 72), weight 700 (bold), lfQuality 0 (DEFAULT_QUALITY). The text goes white onto the
//! W x Hs surface with TextOutW (0x4DA1A0) and the surface alpha is the average of red, green and blue (0x4D28D0).
//! The exe reads the file from the client folder (system\font\ below the folder of kro_c1.exe). Korangar reads it through
//! the game file loader, which serves it from the player's client folder (`client_files.ron`); it is never part of this
//! repository. A missing file is logged
//! and the banner falls back to the interface font.

use image::{Rgba, RgbaImage};

/// "system\font\SCDream6.otf" (0xD13ED8), below the client folder; the loader path is lower case and backslashed.
pub const BOLD_FONT: &str = "system\\font\\scdream6.otf";

/// The family name GDI+ gives the font file with language 0: the name table entry 1 (family) of the Windows platform
/// in US English, else the first Windows entry 1.
pub fn family_name(data: &[u8]) -> Option<String> {
    let u16_at = |offset: usize| Some(u16::from_be_bytes(data.get(offset..offset + 2)?.try_into().ok()?));
    let u32_at = |offset: usize| Some(u32::from_be_bytes(data.get(offset..offset + 4)?.try_into().ok()?));
    let tables = usize::from(u16_at(4)?);
    let name = (0..tables).find_map(|index| {
        let record = 12 + index * 16;
        (data.get(record..record + 4)? == b"name").then(|| u32_at(record + 8).map(|offset| offset as usize))?
    })?;
    let (count, strings) = (usize::from(u16_at(name + 2)?), name + usize::from(u16_at(name + 4)?));
    let mut found = None;
    for index in 0..count {
        let record = name + 6 + index * 12;
        let (platform, language, id) = (u16_at(record)?, u16_at(record + 4)?, u16_at(record + 6)?);
        if platform != 3 || id != 1 {
            continue;
        }
        let (length, offset) = (usize::from(u16_at(record + 8)?), usize::from(u16_at(record + 10)?));
        let bytes = data.get(strings + offset..strings + offset + length)?;
        let units: Vec<u16> = bytes.chunks_exact(2).map(|pair| u16::from_be_bytes([pair[0], pair[1]])).collect();
        let text = String::from_utf16(&units).ok()?;
        if language == 0x409 {
            return Some(text);
        }
        found.get_or_insert(text);
    }
    found
}

/// The surface alpha of 0x4D28D0: the average of red, green and blue of the white GDI text on black.
pub fn surface_alpha(bgr: [u8; 3]) -> u8 {
    ((u32::from(bgr[0]) + u32::from(bgr[1]) + u32::from(bgr[2])) / 3) as u8
}

/// The registered family of [`BOLD_FONT`], set by the first banner.
#[cfg(windows)]
static FACE: std::sync::OnceLock<Option<Vec<u16>>> = std::sync::OnceLock::new();

/// The family name the banner titles are drawn in, once a banner loaded the font file (None before or without it).
#[cfg(feature = "mcp")]
pub fn font_face() -> Option<String> {
    #[cfg(windows)]
    return FACE.get()?.as_ref().map(|face| String::from_utf16_lossy(face));
    #[cfg(not(windows))]
    None
}

/// The W x Hs text surface of the banner: each `(text, height, y)` in SCDream6 bold at x = (int)((W - tw) * 0.5)
/// (0x92871F). None where GDI or the font file is not available (the caller draws the interface font then).
#[cfg(windows)]
pub fn title_surface(width: u32, height: u32, titles: &[(&str, i32, i32)]) -> Option<RgbaImage> {
    use windows_sys::Win32::Foundation::SIZE;
    use windows_sys::Win32::Graphics::Gdi::*;

    let face = FACE
        .get_or_init(|| {
            let loaded = super::render::game_files().and_then(|loader| korangar_loaders::FileLoader::get(&*loader, BOLD_FONT).ok());
            let Some(data) = loaded else {
                eprintln!("[minimap] {BOLD_FONT} was not found in the client folder (KORANGAR_CLIENT_DIR or client/client_dir.txt); banner titles use the interface font");
                return None;
            };
            let mut registered = 0u32;
            // SAFETY: the data outlives the call; the font stays registered for the process (FR_PRIVATE equivalent).
            if unsafe { AddFontMemResourceEx(data.as_ptr().cast(), data.len() as u32, std::ptr::null(), &mut registered) }.is_null() {
                eprintln!("[minimap] {BOLD_FONT} could not be registered with GDI");
                return None;
            }
            Some(family_name(&data)?.encode_utf16().collect())
        })
        .as_ref()?;
    if width == 0 || height == 0 || face.len() >= 32 {
        return None;
    }

    // SAFETY: every handle is created, used and released here on this thread; the DIB bits are read after GdiFlush.
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        if dc.is_null() {
            return None;
        }
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width as i32;
        info.bmiHeader.biHeight = -(height as i32);
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if bitmap.is_null() || bits.is_null() {
            DeleteDC(dc);
            return None;
        }
        let old_bitmap = SelectObject(dc, bitmap);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0x00FF_FFFF);
        for &(text, size, y) in titles {
            if text.is_empty() || size <= 0 {
                continue;
            }
            let mut font: LOGFONTW = std::mem::zeroed();
            font.lfHeight = -size;
            font.lfWeight = 700;
            font.lfFaceName[..face.len()].copy_from_slice(face);
            let handle = CreateFontIndirectW(&font);
            if handle.is_null() {
                continue;
            }
            let old_font = SelectObject(dc, handle);
            let wide: Vec<u16> = text.encode_utf16().collect();
            let mut extent = SIZE { cx: 0, cy: 0 };
            GetTextExtentPoint32W(dc, wide.as_ptr(), wide.len() as i32, &mut extent);
            let x = ((width as f32 - extent.cx as f32) * 0.5) as i32;
            TextOutW(dc, x, y, wide.as_ptr(), wide.len() as i32);
            SelectObject(dc, old_font);
            DeleteObject(handle);
        }
        GdiFlush();
        let pixels = std::slice::from_raw_parts(bits as *const u8, (width * height * 4) as usize);
        let image = RgbaImage::from_fn(width, height, |x, y| {
            let at = ((y * width + x) * 4) as usize;
            Rgba([255, 255, 255, surface_alpha([pixels[at], pixels[at + 1], pixels[at + 2]])])
        });
        SelectObject(dc, old_bitmap);
        DeleteObject(bitmap);
        DeleteDC(dc);
        Some(image)
    }
}

#[cfg(not(windows))]
pub fn title_surface(_width: u32, _height: u32, _titles: &[(&str, i32, i32)]) -> Option<RgbaImage> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal sfnt with one `name` table holding a Korean (0x412) and an English (0x409) family entry.
    fn font_with_names() -> Vec<u8> {
        let utf16 = |text: &str| text.encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<u8>>();
        let (korean, english) = (utf16("드림"), utf16("S-Core Dream 6 Bold"));
        let mut name = vec![0, 0, 0, 2, 0, 30];
        for (language, length, offset) in [(0x412u16, korean.len(), 0), (0x409, english.len(), korean.len())] {
            for value in [3u16, 1, language, 1, length as u16, offset as u16] {
                name.extend(value.to_be_bytes());
            }
        }
        name.extend(&korean);
        name.extend(&english);
        let mut font = vec![0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        font.extend(b"name");
        font.extend([0u8; 4]);
        font.extend(28u32.to_be_bytes());
        font.extend((name.len() as u32).to_be_bytes());
        font.extend(name);
        font
    }

    #[test]
    fn family_name_prefers_us_english() {
        assert_eq!(family_name(&font_with_names()).as_deref(), Some("S-Core Dream 6 Bold"));
        assert_eq!(family_name(b"not a font"), None);
    }

    #[test]
    fn alpha_is_the_channel_average() {
        assert_eq!(surface_alpha([255, 255, 255]), 255);
        assert_eq!(surface_alpha([0, 0, 0]), 0);
        // a ClearType fringe pixel
        assert_eq!(surface_alpha([255, 128, 0]), 127);
    }
}
