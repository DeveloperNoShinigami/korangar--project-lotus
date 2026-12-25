use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::{Arc, Mutex};

use image::RgbaImage;
#[cfg(feature = "debug")]
use korangar_container::CacheStatistics;
use korangar_container::{Cacheable, SimpleCache};
#[cfg(feature = "debug")]
use korangar_debug::logging::{Colorize, Timer, print_debug};
use korangar_interface::element::StateElement;
use korangar_loaders::FileLoader;
use ragnarok_bytes::{ByteReader, FromBytes};
use ragnarok_formats::sprite::{PaletteColor, RgbaImageData, SpriteData};
use ragnarok_formats::version::GenericFormatMetadata;
use rust_state::RustState;

use super::TextureLoader;
use crate::graphics::Texture;
use crate::loaders::GameFileLoader;
use crate::loaders::color::premultiply_alpha;
use crate::loaders::error::LoadError;

const MAX_CACHE_COUNT: u32 = 4096;
const MAX_CACHE_SIZE: usize = 256 << 20;

#[derive(Clone, Debug, RustState, StateElement)]
pub struct Sprite {
    pub palette_size: usize,
    #[hidden_element]
    pub textures: Vec<Arc<Texture>>,
    #[hidden_element]
    pub ui_card_textures: Vec<Arc<Texture>>,
    #[cfg(feature = "debug")]
    sprite_data: SpriteData,
}

impl Cacheable for Sprite {
    fn size(&self) -> usize {
        self.textures.iter().chain(&self.ui_card_textures).map(|t| t.get_byte_size()).sum()
    }
}

pub struct SpriteLoader {
    game_file_loader: Arc<GameFileLoader>,
    texture_loader: Arc<TextureLoader>,
    cache: Mutex<SimpleCache<String, Arc<Sprite>>>,
    original_ui: bool,
}

impl SpriteLoader {
    pub fn new(game_file_loader: Arc<GameFileLoader>, texture_loader: Arc<TextureLoader>) -> Self {
        Self {
            original_ui: false,
            game_file_loader,
            texture_loader,
            cache: Mutex::new(SimpleCache::new(
                NonZeroU32::new(MAX_CACHE_COUNT).unwrap(),
                NonZeroUsize::new(MAX_CACHE_SIZE).unwrap(),
            )),
        }
    }

    /// Independent cache for the original UI's five-bit preview textures.
    pub fn for_original_ui(&self) -> Self {
        let mut loader = Self::new(self.game_file_loader.clone(), self.texture_loader.clone());
        loader.original_ui = true;
        loader
    }

    #[cfg(feature = "debug")]
    pub fn cache_statistics(&self) -> CacheStatistics {
        self.cache.lock().unwrap().statistics()
    }

    pub fn load(&self, path: &str) -> Result<Arc<Sprite>, LoadError> {
        self.load_with_palette(path, None)
    }

    /// True when `data\sprite\<path>` exists (headgear, weapon, shield and garment parts are optional).
    pub fn exists(&self, path: &str) -> bool {
        self.game_file_loader.exists_unresolved(&format!("data\\sprite\\{path}"))
    }

    /// Loads a sprite and replaces its palette with the 256 colors of the `.pal` file `palette_path` (R2: hair and
    /// clothes colors). A missing or malformed palette file leaves the sprite palette untouched.
    pub fn load_with_palette(&self, path: &str, palette_path: Option<&str>) -> Result<Arc<Sprite>, LoadError> {
        let palette_override: Option<Vec<[u8; 3]>> = palette_path.and_then(|palette_path| {
            let bytes = self.game_file_loader.get(palette_path).ok()?;
            (bytes.len() >= 1024).then(|| bytes.chunks_exact(4).take(256).map(|color| [color[0], color[1], color[2]]).collect())
        });
        let cache_key = match (&palette_override, palette_path) {
            (Some(_), Some(palette_path)) => format!("{path}|{palette_path}"),
            _ => path.to_string(),
        };

        #[cfg(feature = "debug")]
        let timer = Timer::new_dynamic(format!("load sprite from {}", path.magenta()));

        // No placeholder: a sprite that can't be loaded is reported and the caller draws nothing (CResMgr::Get
        // kro_c1.exe 0x500D00 returns NULL and reports the file, 0x5008E0).
        let file_path = format!("data\\sprite\\{path}");
        let bytes = match self.game_file_loader.get(&file_path) {
            Ok(bytes) => bytes,
            Err(error) => {
                #[cfg(feature = "debug")]
                print_debug!("[{}] failed to load sprite: {:?}", "error".red(), error);

                self.game_file_loader.report_load_failure(&file_path);
                return Err(LoadError::File(error));
            }
        };
        let mut byte_reader: ByteReader = ByteReader::with_default_metadata::<GenericFormatMetadata>(&bytes);

        let sprite_data = match SpriteData::from_bytes(&mut byte_reader) {
            Ok(sprite_data) => sprite_data,
            Err(error) => {
                #[cfg(feature = "debug")]
                print_debug!("[{}] failed to load sprite: {:?}", "error".red(), error);

                self.game_file_loader.report_load_failure(&file_path);
                return Err(LoadError::Conversion(error));
            }
        };

        #[cfg(feature = "debug")]
        let cloned_sprite_data = sprite_data.clone();

        let palette = sprite_data.palette.unwrap(); // unwrap_or_default() as soon as i know what
        let palette_override = palette_override;

        let rgba_images: Vec<RgbaImageData> = sprite_data
            .rgba_image_data
            .iter()
            .map(|image_data| {
                // Revert the rows, the image is flipped upside down
                // Convert the pixel from ABGR format to RGBA format
                let width = image_data.width;
                let data = image_data
                    .data
                    .chunks_exact(4 * width as usize)
                    .rev()
                    .flat_map(|pixels| {
                        pixels
                            .chunks_exact(4)
                            .flat_map(|pixel| [pixel[3], pixel[2], pixel[1], pixel[0]])
                            .collect::<Vec<u8>>()
                    })
                    .collect();

                RgbaImageData {
                    width: image_data.width,
                    height: image_data.height,
                    data,
                }
            })
            .collect();

        // TODO: Move this to an extension trait in `korangar_loaders`.
        pub fn color_bytes(palette: &PaletteColor, index: u8) -> [u8; 4] {
            let alpha = match index {
                0 => 0,
                _ => 255,
            };

            [palette.red, palette.green, palette.blue, alpha]
        }

        let palette_colors: Vec<PaletteColor> = match &palette_override {
            // Dye palettes only replace the leading entries, the rest of the file is magenta filler: those entries keep
            // the color of the sprite's own palette (otherwise most of a body turns magenta).
            Some(colors) => colors
                .iter()
                .zip(palette.colors.iter())
                .map(|(color, own)| match color {
                    [255, 0, 255] => own.clone(),
                    color => PaletteColor {
                        red: color[0],
                        green: color[1],
                        blue: color[2],
                        reserved: 0,
                    },
                })
                .collect(),
            None => palette.colors.to_vec(),
        };

        let palette_images = sprite_data.palette_image_data.iter().map(|image_data| {
            // Decode palette image data if necessary
            let data: Vec<u8> = image_data
                .data
                .0
                .iter()
                .flat_map(|palette_index| color_bytes(&palette_colors[*palette_index as usize], *palette_index))
                .collect();

            RgbaImageData {
                width: image_data.width,
                height: image_data.height,
                data,
            }
        });
        let palette_size = palette_images.len();

        let mut ui_card_textures = Vec::new();
        let textures = palette_images
            .chain(rgba_images)
            .map(|mut image_data| {
                premultiply_alpha(&mut image_data.data);
                if self.original_ui {
                    for pixel in image_data.data.chunks_exact_mut(4) {
                        for channel in &mut pixel[..3] {
                            let five = *channel >> 3;
                            *channel = (five << 3) | (five >> 2);
                        }
                    }
                }

                let image = RgbaImage::from_raw(image_data.width as u32, image_data.height as u32, image_data.data).unwrap();
                if self.original_ui {
                    let card = if image.width() > 1 && image.height() > 1 {
                        original_card_raster(&image)
                    } else {
                        image.clone()
                    };
                    ui_card_textures.push(self.texture_loader.create_color(path, card, false));
                }
                self.texture_loader.create_color(path, image, false)
            })
            .collect();

        let sprite = Arc::new(Sprite {
            palette_size,
            textures,
            ui_card_textures,
            #[cfg(feature = "debug")]
            sprite_data: cloned_sprite_data,
        });

        let _result = self.cache.lock().unwrap().insert(cache_key, sprite.clone());

        #[cfg(feature = "debug")]
        if let Err(error) = _result {
            print_debug!(
                "[{}] sprite could not be added to cache. Path: '{}': {:?}",
                "error".red(),
                &path,
                error
            );
        }

        #[cfg(feature = "debug")]
        timer.stop();

        Ok(sprite)
    }

    pub fn get(&self, path: &str) -> Option<Arc<Sprite>> {
        self.cache.lock().unwrap().get(path).cloned()
    }

    pub fn get_or_load(&self, path: &str) -> Result<Arc<Sprite>, LoadError> {
        let Some(sprite) = self.get(path) else {
            return self.load(path);
        };

        Ok(sprite)
    }

    pub fn get_or_load_with_palette(&self, path: &str, palette_path: Option<&str>) -> Result<Arc<Sprite>, LoadError> {
        let Some(palette_path) = palette_path else {
            return self.get_or_load(path);
        };
        let key = format!("{path}|{palette_path}");
        let Some(sprite) = self.get(&key) else {
            return self.load_with_palette(path, Some(palette_path));
        };

        Ok(sprite)
    }
}

/// D3D9 card quads span w-1 by h-1 pixels. The half-pixel vertex convention produces
/// these texel coordinates; the sampler uses eight fractional weight bits. Card
/// interiors are white, so store their byte-space SRCALPHA blend as opaque pixels.
fn original_card_raster(image: &RgbaImage) -> RgbaImage {
    let width = image.width() - 1;
    let height = image.height() - 1;
    RgbaImage::from_fn(width, height, |x, y| {
        let u = (f64::from(x) + 0.5) * f64::from(image.width()) / f64::from(width) - 0.5;
        let v = (f64::from(y) + 0.5) * f64::from(image.height()) / f64::from(height) - 0.5;
        let ix = u.floor() as u32;
        let iy = v.floor() as u32;
        let fx = ((u - u.floor()) * 256.0).round() / 256.0;
        let fy = ((v - v.floor()) * 256.0).round() / 256.0;
        let mut c = [0.0f64; 4];
        for (dx, dy, weight) in [
            (0, 0, (1.0 - fx) * (1.0 - fy)),
            (1, 0, fx * (1.0 - fy)),
            (0, 1, (1.0 - fx) * fy),
            (1, 1, fx * fy),
        ] {
            let pixel = image.get_pixel(
                (ix + dx).min(image.width() - 1),
                (iy + dy).min(image.height() - 1),
            );
            for channel in 0..4 {
                c[channel] += f64::from(pixel[channel]) / 255.0 * weight;
            }
        }
        if c[3] == 0.0 {
            return image::Rgba([0, 0, 0, 0]);
        }
        let mut pixel = [0u8; 4];
        for channel in 0..3 {
            let value = c[channel] * c[3] + 1.0 - c[3];
            // The reference blend truncates to a 15-bit significand before UNORM8 conversion.
            let limited = if value > 0.0 {
                let unit = 2.0f64.powi(value.log2().floor() as i32 - 14);
                (value / unit).floor() * unit
            } else {
                0.0
            };
            pixel[channel] = (limited * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        pixel[3] = 255;
        image::Rgba(pixel)
    })
}
