use std::cell::OnceCell;
use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::{Arc, Mutex};

use cgmath::Deg;
use image::{Rgba, RgbaImage};
#[cfg(feature = "debug")]
use korangar_container::CacheStatistics;
use korangar_container::SimpleCache;
#[cfg(feature = "debug")]
use korangar_debug::logging::{Colorize, Timer, print_debug};
use korangar_loaders::FileLoader;
use ragnarok_bytes::{ByteReader, FromBytes};
use ragnarok_formats::effect::EffectData;
use ragnarok_formats::version::GenericFormatMetadata;
use wgpu::BlendFactor;

use super::error::LoadError;
use super::TextureLoader;
use crate::graphics::Color;
use crate::loaders::GameFileLoader;
use crate::world::{AnimationType, Effect, Frame, FrameType, Layer, MultiTexturePresent};

const MAX_CACHE_COUNT: u32 = 256;
// We cache effects only by count.
const MAX_CACHE_SIZE: usize = usize::MAX;

pub struct EffectLoader {
    game_file_loader: Arc<GameFileLoader>,
    cache: Mutex<SimpleCache<String, Arc<Effect>>>,
}

impl EffectLoader {
    pub fn new(game_file_loader: Arc<GameFileLoader>) -> Self {
        Self {
            game_file_loader,
            cache: Mutex::new(SimpleCache::new(
                NonZeroU32::new(MAX_CACHE_COUNT).unwrap(),
                NonZeroUsize::new(MAX_CACHE_SIZE).unwrap(),
            )),
        }
    }

    #[cfg(feature = "debug")]
    pub fn cache_statistics(&self) -> CacheStatistics {
        self.cache.lock().unwrap().statistics()
    }

    #[allow(clippy::mut_range_bound)]
    fn load(&self, path: &str, texture_loader: &TextureLoader) -> Result<Arc<Effect>, LoadError> {
        #[cfg(feature = "debug")]
        let timer = Timer::new_dynamic(format!("load effect from {}", path.magenta()));

        // A .str that is missing or does not parse is a CResMgr::Get failure (kro_c1.exe 0x500D00): the red report of
        // 0x5008E0 (w3-m2-map-load); the callers skip the effect (w3-f3-main-crashes).
        let file_path = format!("data\\texture\\effect\\{path}");
        let bytes = self.game_file_loader.get(&file_path).map_err(|error| {
            self.game_file_loader.report_load_failure(&file_path);
            LoadError::File(error)
        })?;
        let mut byte_reader: ByteReader = ByteReader::with_default_metadata::<GenericFormatMetadata>(&bytes);

        // TODO: Add fallback
        let effect_data = EffectData::from_bytes(&mut byte_reader).map_err(|error| {
            self.game_file_loader.report_load_failure(&file_path);
            LoadError::Conversion(error)
        })?;

        let prefix = match path.chars().rev().position(|character| character == '\\') {
            Some(offset) => path.split_at(path.len() - offset).0,
            None => "",
        };

        // CTexMgr::GetTexture (0x4EB3E0) hands out the 1x1 dummy 0xEE5BF8 for a texture that doesn't load (see map-load.md).
        let dummy = OnceCell::new();
        let dummy_texture = || {
            dummy
                .get_or_init(|| texture_loader.create_color("effect dummy", RgbaImage::from_pixel(1, 1, Rgba([255; 4])), false))
                .clone()
        };

        let effect = Arc::new(Effect::new(
            effect_data.frames_per_second as usize,
            effect_data.max_key as usize,
            effect_data
                .layers
                .into_iter()
                .map(|layer_data| {
                    let mut previous_source_blend_factor = None;
                    let mut previous_destination_blend_factor = None;

                    let mut textures: Vec<_> = layer_data
                        .texture_names
                        .into_iter()
                        .map(|name| {
                            let path = format!("effect\\{}{}", prefix, name.name);
                            texture_loader.get_or_load_world(&path)
                        })
                        .collect();

                    // CEZeffectRes::GetTexture (kro_c1.exe 0x9F6660) hands out the texture manager's dummy for an index
                    // past the layer's textures (0x9F667C, 0xEE5BF8), so such a frame is drawn without a picture. The slot
                    // after the last texture holds the dummy.
                    let texture_count = textures.len();
                    if layer_data.frames.iter().any(|frame| frame.texture_index as usize >= texture_count) {
                        textures.push(dummy_texture());
                    }

                    Layer::new(
                        textures,
                        {
                            let frame_count = layer_data.frames.len();
                            let mut map = Vec::with_capacity(frame_count);
                            let mut list_index = 0;

                            if frame_count > 0 {
                                let mut previous = None;

                                for _ in 0..layer_data.frames[0].frame_index {
                                    map.push(None);
                                    list_index += 1;
                                }

                                for (index, frame) in layer_data.frames.iter().skip(1).enumerate() {
                                    for _ in list_index..frame.frame_index as usize {
                                        map.push(previous);
                                        list_index += 1;
                                    }

                                    previous = Some(index);
                                }

                                // TODO: conditional
                                map.push(previous);
                                list_index += 1;
                            }

                            for _ in list_index..effect_data.max_key as usize {
                                map.push(None)
                            }

                            map
                        },
                        layer_data
                            .frames
                            .into_iter()
                            .map(|frame| {
                                let source_blend_factor = parse_blend_factor(frame.source_blend_factor, previous_source_blend_factor, true);
                                previous_source_blend_factor = Some(source_blend_factor);

                                let destination_blend_factor =
                                    parse_blend_factor(frame.destination_blend_factor, previous_destination_blend_factor, false);
                                previous_destination_blend_factor = Some(destination_blend_factor);

                                let animation_type = parse_animation_type(frame.animation_type);
                                let frame_type = parse_frame_type(frame.frame_type);
                                let mt_present = parse_mt_present(frame.mt_present);

                                Frame::new(
                                    frame.frame_index as usize,
                                    frame_type,
                                    frame.offset,
                                    frame.uv,
                                    frame.xy,
                                    (frame.texture_index as usize).min(texture_count),
                                    animation_type,
                                    frame.delay,
                                    Deg(frame.angle / (1024.0 / 360.0)).into(),
                                    Color::rgba(
                                        frame.color[0] / 255.0,
                                        frame.color[1] / 255.0,
                                        frame.color[2] / 255.0,
                                        frame.color[3] / 255.0,
                                    ),
                                    source_blend_factor,
                                    destination_blend_factor,
                                    mt_present,
                                )
                            })
                            .collect(),
                    )
                })
                .collect(),
        ));

        let _result = self.cache.lock().unwrap().insert(path.to_string(), effect.clone());

        #[cfg(feature = "debug")]
        if let Err(error) = _result {
            print_debug!(
                "[{}] effect could not be added to cache. Path: '{}': {:?}",
                "error".red(),
                &path,
                error
            );
        }

        #[cfg(feature = "debug")]
        timer.stop();

        Ok(effect)
    }

    pub fn get_or_load(&self, path: &str, texture_loader: &TextureLoader) -> Result<Arc<Effect>, LoadError> {
        let Some(effect) = self.cache.lock().unwrap().get(path).cloned() else {
            return self.load(path, texture_loader);
        };

        Ok(effect)
    }
}

fn parse_blend_factor(value: i32, previous: Option<BlendFactor>, is_source: bool) -> BlendFactor {
    match value {
        // A key without a blend factor keeps the one before it. The first key of a layer has none: kro_c1.exe sets
        // SRCBLEND 5 (SRCALPHA) and DESTBLEND 6 (INVSRCALPHA) when the device starts (0x4D5586 / 0x4D5595) and passes the
        // key's value on unchanged (0x4E8B7B, 0x4E8B8C), where a 0 is no valid D3DBLEND and keeps the state.
        0 => previous.unwrap_or(match is_source {
            true => BlendFactor::SrcAlpha,
            false => BlendFactor::OneMinusSrcAlpha,
        }),
        1 => BlendFactor::Zero,
        2 => BlendFactor::One,
        3 => BlendFactor::Src,
        4 => BlendFactor::OneMinusSrc,
        5 => BlendFactor::SrcAlpha,
        6 => BlendFactor::OneMinusSrcAlpha,
        7 => BlendFactor::DstAlpha,
        8 => BlendFactor::OneMinusDstAlpha,
        9 => BlendFactor::Dst,
        10 => BlendFactor::OneMinusDst,
        11 => BlendFactor::SrcAlphaSaturated,
        // D3DBLEND_BOTHSRCALPHA
        //
        // Obsolete. Starting with DirectX 6, you can achieve the same effect
        // by setting the source and destination blend factors to D3DBLEND_SRCALPHA
        // and D3DBLEND_INVSRCALPHA in separate calls.
        12 if is_source => BlendFactor::SrcAlpha,
        12 if !is_source => BlendFactor::OneMinusSrcAlpha,
        _ => {
            #[cfg(feature = "debug")]
            print_debug!("[{}] unknown blend factor found in frame data: {value}", "error".red());
            BlendFactor::Zero
        }
    }
}

fn parse_animation_type(value: i32) -> AnimationType {
    match value {
        0 => AnimationType::Type0,
        1 => AnimationType::Type1,
        2 => AnimationType::Type2,
        3 => AnimationType::Type3,
        _ => {
            #[cfg(feature = "debug")]
            print_debug!("[{}] unknown animation type found in frame data: {value}", "error".red());
            AnimationType::Type1
        }
    }
}

fn parse_frame_type(value: i32) -> FrameType {
    match value {
        0 => FrameType::Basic,
        1 => FrameType::Morphing,
        _ => {
            #[cfg(feature = "debug")]
            print_debug!("[{}] unknown frame type found in frame data: {value}", "error".red());
            FrameType::Basic
        }
    }
}

fn parse_mt_present(value: i32) -> MultiTexturePresent {
    match value {
        0 => MultiTexturePresent::None,
        _ => {
            #[cfg(feature = "debug")]
            print_debug!("[{}] unknown multi texture present found in frame data: {value}", "error".red());
            MultiTexturePresent::None
        }
    }
}

#[cfg(test)]
mod tests {
    use wgpu::BlendFactor;

    use super::parse_blend_factor;

    // kro_c1.exe: the device starts with SRCBLEND SRCALPHA / DESTBLEND INVSRCALPHA (0x4D5586, 0x4D5595); a key without a
    // blend factor leaves the state alone. The first key of a layer used to hit `previous.unwrap()`.
    #[test]
    fn a_first_key_without_a_blend_factor_gets_the_device_default() {
        assert_eq!(parse_blend_factor(0, None, true), BlendFactor::SrcAlpha);
        assert_eq!(parse_blend_factor(0, None, false), BlendFactor::OneMinusSrcAlpha);
    }

    #[test]
    fn a_key_without_a_blend_factor_keeps_the_previous_one() {
        assert_eq!(parse_blend_factor(0, Some(BlendFactor::One), true), BlendFactor::One);
        assert_eq!(parse_blend_factor(2, Some(BlendFactor::Zero), true), BlendFactor::One);
    }
}
