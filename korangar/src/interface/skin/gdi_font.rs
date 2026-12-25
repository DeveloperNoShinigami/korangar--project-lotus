//! Glyphs rasterised by GDI on first use, with the setup of the original client (NONANTIALIASED_QUALITY):
//! - every character beyond ASCII from the face "Gulim", HANGEUL_CHARSET (Windows' substitute where Gulim is not
//!   installed, as for the original client);
//! - the speech balloon fonts from the client's own `system\font\*.eot`, loaded privately with t2embed like the exe.
//!   Those files are the player's: nothing of them is part of this repository.

use super::bitmap_font::Glyph;

/// The `ZC_FONT` ids 1..=9 (height -13).
pub(super) const BALLOON_FONTS: [&str; 9] = [
    "rixloveangel_10",
    "rixsquirrel_10",
    "rixnhcgogo_10",
    "rixdiary_10",
    "rixminiheart_10",
    "rixfreshman_10",
    "rixkid_10",
    "rixmagic_10",
    "rixjjangu_10",
];

/// A character of the client's code page (CP949, the packet text encoding).
fn code_of(character: char) -> Option<u16> {
    let mut buffer = [0; 4];
    let (_, _, unmapped) = encoding_rs::EUC_KR.encode(character.encode_utf8(&mut buffer));
    (!unmapped).then(|| u16::try_from(u32::from(character)).ok()).flatten()
}

/// Which font a glyph comes from.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Font {
    /// Gulim in the style 0..=4 of [`super::bitmap_font::glyph`].
    Gulim(u8),
    /// Index into [`BALLOON_FONTS`].
    Balloon(u8),
}

/// The glyph of `character`, None where the font (or GDI) has none.
pub(super) fn glyph(character: char, font: Font) -> Option<&'static Glyph> {
    let code = code_of(character).filter(|_| !character.is_control())?;
    // ASCII of the Gulim styles is in the tables of `bitmap_font`.
    if matches!(font, Font::Gulim(_)) && code < 0x80 {
        return None;
    }
    platform::glyph(code, font)
}

#[cfg(not(windows))]
mod platform {
    use super::{Font, Glyph};

    pub(super) fn glyph(_code: u16, _font: Font) -> Option<&'static Glyph> {
        None
    }
}

#[cfg(windows)]
mod platform {
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::sync::{Mutex, OnceLock};

    use windows_sys::Win32::Foundation::SIZE;
    use windows_sys::Win32::Graphics::Gdi::*;

    use super::{BALLOON_FONTS, Font, Glyph};
    use crate::loaders::client_file;

    const WIDTH: usize = 48;
    const HEIGHT: usize = 32;

    struct Gdi {
        dc: HDC,
        /// The pixels of the 32 bit top-down surface selected into `dc`.
        pixels: *mut u32,
        fonts: HashMap<Font, Option<HFONT>>,
        glyphs: HashMap<(Font, u16), Option<&'static Glyph>>,
    }

    // SAFETY: the handles are only used while the mutex is held; a memory DC is not bound to a thread.
    unsafe impl Send for Gdi {}

    impl Gdi {
        fn new() -> Option<Self> {
            // SAFETY: the DC and its surface live as long as the process.
            unsafe {
                let dc = CreateCompatibleDC(null_mut());
                if dc.is_null() {
                    return None;
                }
                let mut info: BITMAPINFO = std::mem::zeroed();
                info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
                info.bmiHeader.biWidth = WIDTH as i32;
                info.bmiHeader.biHeight = -(HEIGHT as i32);
                info.bmiHeader.biPlanes = 1;
                info.bmiHeader.biBitCount = 32;
                info.bmiHeader.biCompression = BI_RGB;
                let mut bits = null_mut();
                let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
                if bitmap.is_null() || bits.is_null() {
                    DeleteDC(dc);
                    return None;
                }
                SelectObject(dc, bitmap);
                Some(Self {
                    dc,
                    pixels: bits.cast(),
                    fonts: HashMap::new(),
                    glyphs: HashMap::new(),
                })
            }
        }

        fn glyph(&mut self, code: u16, font: Font) -> Option<&'static Glyph> {
            if let Some(glyph) = self.glyphs.get(&(font, code)) {
                return *glyph;
            }
            let handle = *self.fonts.entry(font).or_insert_with(|| create(font));
            let glyph = handle.and_then(|handle| self.rasterise(code, font, handle));
            // Leaked once per glyph ever drawn: at most the characters of CP949.
            let glyph = glyph.map(|glyph| &*Box::leak(Box::new(glyph)));
            self.glyphs.insert((font, code), glyph);
            glyph
        }

        fn rasterise(&mut self, code: u16, font: Font, handle: HFONT) -> Option<Glyph> {
            // SAFETY: `dc` and `handle` are valid; the surface is read after GdiFlush, inside its bounds.
            unsafe {
                SelectObject(self.dc, handle);
                if matches!(font, Font::Balloon(_)) {
                    // Characters the subset font lacks use the default font.
                    let mut index = 0u16;
                    GetGlyphIndicesW(self.dc, &code, 1, &mut index, GGI_MARK_NONEXISTING_GLYPHS);
                    if index == 0xFFFF {
                        return None;
                    }
                }
                let mut extent = SIZE { cx: 0, cy: 0 };
                GetTextExtentPoint32W(self.dc, &code, 1, &mut extent);
                std::ptr::write_bytes(self.pixels, 0xFF, WIDTH * HEIGHT);
                TextOutW(self.dc, 0, 0, &code, 1);
                GdiFlush();

                let mut glyph = Glyph {
                    advance: u8::try_from(extent.cx).ok()?,
                    rows: [0; 16],
                };
                for (y, row) in glyph.rows.iter_mut().enumerate() {
                    // A few balloon glyphs reach beyond their advance.
                    let width = match font {
                        Font::Gulim(_) => usize::from(glyph.advance).min(16),
                        Font::Balloon(_) => 16,
                    };
                    for x in 0..width {
                        if *self.pixels.add(y * WIDTH + x) & 0x00FF_FFFF == 0 {
                            *row |= 1 << x;
                        }
                    }
                }
                Some(glyph)
            }
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    fn create(font: Font) -> Option<HFONT> {
        let (face, height, weight, charset) = match font {
            Font::Gulim(style) => {
                let (height, weight) = [(-9, 400), (-9, 700), (-8, 400), (-8, 700), (-11, 700)][usize::from(style).min(4)];
                (wide("Gulim"), height, weight, HANGEUL_CHARSET)
            }
            Font::Balloon(index) => (load_balloon_font(BALLOON_FONTS.get(usize::from(index))?)?, -13, 400, DEFAULT_CHARSET),
        };
        // SAFETY: `face` is a terminated string; the handle lives as long as the process.
        let handle = unsafe {
            CreateFontW(
                height,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                u32::from(charset),
                0,
                0,
                u32::from(NONANTIALIASED_QUALITY),
                0,
                face.as_ptr(),
            )
        };
        (!handle.is_null()).then_some(handle)
    }

    struct Stream {
        data: Vec<u8>,
        at: usize,
    }

    /// READEMBEDPROC over the bytes of a `.eot` file.
    unsafe extern "system" fn read(stream: *mut c_void, buffer: *mut c_void, size: u32) -> u32 {
        // SAFETY: `stream` is the Stream given to TTLoadEmbeddedFont, `buffer` holds `size` bytes.
        unsafe {
            let stream = &mut *stream.cast::<Stream>();
            let count = (size as usize).min(stream.data.len() - stream.at);
            std::ptr::copy_nonoverlapping(stream.data.as_ptr().add(stream.at), buffer.cast::<u8>(), count);
            stream.at += count;
            count as u32
        }
    }

    /// Registers `system\font\<name>.eot` of the client folder for this process; returns its family name.
    fn load_balloon_font(name: &str) -> Option<Vec<u16>> {
        static FAILED: OnceLock<()> = OnceLock::new();
        let family = wide(&format!("Korangar {name}"));
        let loaded = client_file(&format!("system\\font\\{name}.eot")).is_some_and(|data| {
            let mut stream = Stream { data, at: 0 };
            let (mut handle, mut privilege, mut status) = (null_mut(), 0, 0);
            // SAFETY: the callback only runs during the call; the font stays loaded for the process.
            unsafe {
                TTLoadEmbeddedFont(
                    &mut handle,
                    TTLOAD_PRIVATE,
                    &mut privilege,
                    LICENSE_PREVIEWPRINT,
                    &mut status,
                    Some(read),
                    (&raw mut stream).cast(),
                    family.as_ptr(),
                    null(),
                    null(),
                ) == 0
            }
        });
        if !loaded && FAILED.set(()).is_ok() {
            eprintln!("[client files] the balloon font system\\font\\{name}.eot could not be loaded (the default font is used)");
        }
        loaded.then_some(family)
    }

    pub(super) fn glyph(code: u16, font: Font) -> Option<&'static Glyph> {
        static GDI: OnceLock<Option<Mutex<Gdi>>> = OnceLock::new();
        let gdi = GDI.get_or_init(|| Gdi::new().map(Mutex::new)).as_ref()?;
        gdi.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).glyph(code, font)
    }
}
