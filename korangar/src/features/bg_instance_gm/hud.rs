//! Battleground screen indicators (w4-r27-bg-instance-gm): the 0x02DE score board (CGameMode draw 0x4E7BA0, called from 0x4ED33F when the
//! world flag +0x50 is set) and the 0x02DD enemy team marker (UIWordDisplayWnd, vtable 0xD1806C, bitmap `유저인터페이스\전장적표시.bmp`).
//! Both are drawn as pixel runs like the other overlays (`chatroom::render_signs`).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use korangar_loaders::FileLoader;
use ragnarok_bytes::{ByteReader, FromBytes};
use ragnarok_formats::action::ActionsData;
use ragnarok_formats::sprite::SpriteData;
use ragnarok_formats::version::GenericFormatMetadata;

use super::state::BgInstanceGmState;
use crate::Entity;
use crate::graphics::{Color, ScreenPosition, ScreenSize};
use crate::loaders::GameFileLoader;
use crate::renderer::GameInterfaceRenderer;
use crate::world::Camera;

const LION_ICON: &str = "data\\texture\\effect\\사자(a).bmp";
const EAGLE_ICON: &str = "data\\texture\\effect\\독수리(b).bmp";
const MARKER: &str = "data\\texture\\유저인터페이스\\전장적표시.bmp";
const RANK_FONT: &str = "data\\sprite\\이팩트\\rankfont";

/// A decoded bitmap, the magenta colour key already transparent.
pub struct Bitmap {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

/// One layer of a RankFont digit: top-left offset from the digit's origin and its pixels.
struct Layer {
    left: i32,
    top: i32,
    bitmap: Bitmap,
}

#[derive(Default)]
struct Art {
    bitmaps: HashMap<String, Option<Arc<Bitmap>>>,
    digits: Option<Option<Arc<Vec<Vec<Layer>>>>>,
}

/// Decoded once on the map change (the render context has no loader); the draw only reads it.
static ART: LazyLock<Mutex<Art>> = LazyLock::new(Mutex::default);
static OWN_ID: AtomicU32 = AtomicU32::new(0);

fn bitmap(loader: &GameFileLoader, path: &str) -> Option<Arc<Bitmap>> {
    {
        ART.lock().unwrap()
            .bitmaps
            .entry(path.to_owned())
            .or_insert_with(|| {
                let bytes = loader.get(path).ok()?;
                let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Bmp).ok()?.to_rgba8();
                let (width, height) = image.dimensions();
                let mut rgba = image.into_raw();
                for pixel in rgba.chunks_exact_mut(4) {
                    if pixel[0] == 255 && pixel[1] == 0 && pixel[2] == 255 {
                        pixel[3] = 0;
                    }
                }
                Some(Arc::new(Bitmap { width, height, rgba }))
            })
            .clone()
    }
}

fn cached(path: &str) -> Option<Arc<Bitmap>> {
    ART.lock().unwrap().bitmaps.get(path).cloned().flatten()
}

/// The ten digit actions of `RankFont.act` (action = digit, motion 0), each a list of palette sprite layers.
fn digits(loader: &GameFileLoader) -> Option<Arc<Vec<Vec<Layer>>>> {
    {
        ART.lock().unwrap()
            .digits
            .get_or_insert_with(|| {
                let act = loader.get(&format!("{RANK_FONT}.act")).ok()?;
                let spr = loader.get(&format!("{RANK_FONT}.spr")).ok()?;
                let actions = ActionsData::from_bytes(&mut ByteReader::with_default_metadata::<GenericFormatMetadata>(&act)).ok()?;
                let sprite = SpriteData::from_bytes(&mut ByteReader::with_default_metadata::<GenericFormatMetadata>(&spr)).ok()?;
                let palette = sprite.palette.as_ref()?;
                let digits = actions
                    .actions
                    .iter()
                    .take(10)
                    .map(|action| {
                        let Some(motion) = action.motions.first() else { return Vec::new() };
                        motion
                            .sprite_clips
                            .iter()
                            .filter(|clip| clip.sprite_type != Some(1))
                            .filter_map(|clip| {
                                let image = sprite.palette_image_data.get(usize::try_from(clip.sprite_number).ok()?)?;
                                let (width, height) = (u32::from(image.width), u32::from(image.height));
                                let mut rgba = Vec::with_capacity(image.data.0.len() * 4);
                                for &index in &image.data.0 {
                                    let color = palette.colors[index as usize];
                                    rgba.extend_from_slice(&[color.red, color.green, color.blue, if index == 0 { 0 } else { 255 }]);
                                }
                                Some(Layer {
                                    left: clip.position.x - width as i32 / 2,
                                    top: clip.position.y - height as i32 / 2,
                                    bitmap: Bitmap { width, height, rgba },
                                })
                            })
                            .collect()
                    })
                    .collect::<Vec<_>>();
                (digits.len() == 10).then(|| Arc::new(digits))
            })
            .clone()
    }
}

fn cached_digits() -> Option<Arc<Vec<Vec<Layer>>>> {
    ART.lock().unwrap().digits.clone().flatten()
}

/// Draws `bitmap` stretched to `size` at (`left`, `top`) in client pixels; equal pixels of a row become one rectangle.
fn draw(renderer: &GameInterfaceRenderer, bitmap: &Bitmap, left: f32, top: f32, size: (u32, u32), scale: f32, alpha: u8) {
    for row in 0..size.1 {
        let source_row = (row * bitmap.height / size.1.max(1)).min(bitmap.height.saturating_sub(1));
        let mut column = 0;
        while column < size.0 {
            let pixel = |column: u32| {
                let source = (column * bitmap.width / size.0.max(1)).min(bitmap.width.saturating_sub(1));
                let at = ((source_row * bitmap.width + source) * 4) as usize;
                [bitmap.rgba[at], bitmap.rgba[at + 1], bitmap.rgba[at + 2], bitmap.rgba[at + 3]]
            };
            let color = pixel(column);
            let mut end = column + 1;
            while end < size.0 && pixel(end) == color {
                end += 1;
            }
            if color[3] != 0 {
                let alpha = (u16::from(color[3]) * u16::from(alpha) / 255) as u8;
                renderer.render_rectangle(
                    ScreenPosition {
                        left: (left + column as f32) * scale,
                        top: (top + row as f32) * scale,
                    },
                    ScreenSize {
                        width: (end - column) as f32 * scale,
                        height: scale,
                    },
                    Color::rgba_u8(color[0], color[1], color[2], alpha),
                );
            }
            column = end;
        }
    }
}

/// 0x4E7BA0: the two scores (kept by 0x02DE) as the lion (A) and eagle (B) icons with their RankFont digits.
fn render_score(scores: (i32, i32), renderer: &GameInterfaceRenderer, width: f32, scale: f32) {
    let wide = scores.0 > 9 || scores.1 > 9;
    for (index, (icon, score, icon_top, digit_top)) in [(LION_ICON, scores.0, 26.0, 50.0), (EAGLE_ICON, scores.1, 84.0, 108.0)].into_iter().enumerate() {
        let _ = index;
        if let Some(icon) = cached(icon) {
            draw(renderer, &icon, width - 280.0, icon_top, (48, 48), scale, 0xCD);
        }
        let Some(digits) = cached_digits() else { continue };
        let value = score.max(0) as u32;
        let numbers = if value > 9 { vec![value % 10, value / 10 % 10] } else { vec![value] };
        // The origin of the first (ones) digit; every further digit is 32 pixels to the left.
        let mut x = width - if wide { 175.0 } else { 207.0 };
        for number in numbers {
            for layer in &digits[number as usize % 10] {
                draw(
                    renderer,
                    &layer.bitmap,
                    x + layer.left as f32,
                    digit_top + layer.top as f32,
                    (layer.bitmap.width, layer.bitmap.height),
                    scale,
                    255,
                );
            }
            x -= 32.0;
        }
    }
}

/// 0x777550: the 24 x 24 enemy marker over every other actor of a different team (`state.emblems`, 0x02DD).
fn render_markers(
    state: &BgInstanceGmState,
    entities: &[Entity],
    renderer: &GameInterfaceRenderer,
    camera: &dyn Camera,
    window_size: ScreenSize,
    scale: f32,
) {
    let own_id = OWN_ID.load(Ordering::Relaxed);
    let Some(own_team) = state.emblems.get(&own_id).copied() else { return };
    let Some(marker) = cached(MARKER) else { return };
    for entity in entities {
        let id = entity.get_entity_id().0;
        if id == own_id || state.emblems.get(&id).is_none_or(|team| *team as u8 == own_team as u8) {
            continue;
        }
        let clip = camera.view_projection_matrix() * entity.get_position().to_homogeneous();
        let screen = camera.clip_to_screen_space(clip);
        // The window follows the actor's screen position; its offset scales with the client size (0x5305D0).
        let (width, height) = (window_size.width / scale, window_size.height / scale);
        let left = screen.x * width - 5.0 * width / 640.0;
        let top = screen.y * height - 100.0 * height / 480.0;
        draw(renderer, &marker, left.floor(), top.floor(), (24, 24), scale, 255);
    }
}

/// The per-frame battleground indicators (score board and enemy markers).
pub fn render_bg_hud(
    state: &BgInstanceGmState,
    score_map: bool,
    entities: &[Entity],
    renderer: &GameInterfaceRenderer,
    camera: &dyn Camera,
    window_size: ScreenSize,
    scale: f32,
) {
    if score_map && let Some(scores) = state.score.filter(|(lion, eagle)| *lion >= 0 && *eagle >= 0) {
        render_score(scores, renderer, window_size.width / scale, scale);
    }
    render_markers(state, entities, renderer, camera, window_size, scale);
}

impl crate::Client {
    /// The scores are reset with the map (0x65AA1F); the art is decoded here for the render context.
    pub(crate) fn bg_hud_change_map(&mut self) {
        use super::state::BgInstanceGmStatePathExt;
        use crate::state::{ClientStatePathExt, client_state};

        *self.client_state.follow_mut(client_state().bg_instance_gm().score()) = None;
        OWN_ID.store(self.own_account_id(), Ordering::Relaxed);
        for icon in [LION_ICON, EAGLE_ICON, MARKER] {
            bitmap(&self.game_file_loader, icon);
        }
        digits(&self.game_file_loader);
    }
}