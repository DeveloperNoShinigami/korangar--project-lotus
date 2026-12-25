//! Character sprite previews for the original character select and creation windows.
//!
//! A preview uses the same sprite compositing path as the world: `player_part_files` (one part list with palettes,
//! headgear, weapon, ...) and the `AnimationLoader` (palette loading and part merging). The animation is loaded the first
//! time a part list is drawn and cached by that list. Frame 0 of the idle action facing south is drawn part by part with
//! the skin scale.
//!
//! Limit (not drawn): mirrored frame parts (the interface renderer has no flipped quad); rare in the idle south frame.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::current_fixed_scale;
use korangar_networking::EntityLookData;
use ragnarok_packets::{JobId, Sex};
use rust_state::{Selector, State};

use crate::loaders::{ActionLoader, AnimationLoader, SpriteLoader};
use crate::renderer::{LayoutExt, TextureRegion};
use crate::state::ClientState;
use crate::world::{AnimationData, EntityType, Library, player_part_files};

/// Doram job ids (summoner line); the body sprite is the summoner one, the head comes from the doram head folder.
pub const DORAM_JOB: u16 = 4218;

/// What a preview shows: a job, a sex and the look data the character packet carries (hair style and colour, clothes
/// colour, headgear, weapon, ...).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PreviewKey {
    pub job: u16,
    pub female: bool,
    pub look: EntityLookData,
    /// ACT action: 0..7 are idle S, SW, W, NW, N, NE, E, SE; 9 is the SW walking demonstration.
    pub direction: u8,
    /// Motion of the ACT action, for the race-card demonstration pose.
    pub motion: u8,
    pub card: bool,
}

impl PreviewKey {
    /// A bare character of the creation window.
    pub fn new(job: u16, female: bool, hair_style: usize, hair_color: usize, direction: u8) -> Self {
        Self {
            job,
            female,
            look: EntityLookData {
                hair_style: hair_style as u16,
                hair_color: hair_color as u16,
                ..Default::default()
            },
            direction,
            motion: 0,
            card: false,
        }
    }
}

struct Loaders {
    sprites: Arc<SpriteLoader>,
    actions: Arc<ActionLoader>,
    animations: Arc<AnimationLoader>,
    library: Arc<Library>,
}

static LOADERS: OnceLock<Loaders> = OnceLock::new();
static CACHE: Mutex<Option<HashMap<Vec<String>, Option<Arc<AnimationData>>>>> = Mutex::new(None);

/// Gives the previews the loaders of the client. Called once from the client constructor.
pub fn install(sprites: Arc<SpriteLoader>, actions: Arc<ActionLoader>, _animations: Arc<AnimationLoader>, library: Arc<Library>) {
    let _ = LOADERS.set(Loaders {
        sprites: Arc::new(sprites.for_original_ui()),
        actions,
        animations: Arc::new(AnimationLoader::new()),
        library,
    });
}

/// `이팩트\emotion.spr` / `.act` for the Emoji List cells, loaded on first use.
pub fn emotion_sprite() -> Option<&'static (Arc<crate::loaders::Sprite>, Arc<crate::world::Actions>)> {
    sprite_files("이팩트\\emotion")
}

/// `이팩트\<name>.spr` / `.act` (the sprite buttons of 0x577B30 and the Emoji List), `None` before the loaders are
/// installed or when a file is missing. Loaded through [`sprite_files`] (one cache).
pub fn effect_sprite(name: &str) -> Option<(Arc<crate::loaders::Sprite>, Arc<crate::world::Actions>)> {
    sprite_files(&format!("이팩트\\{name}")).cloned()
}

/// The `<path>.spr` / `.act` pair below `data\sprite\` for the interface, loaded on first use and kept.
// ponytail: one leaked pair per distinct path (emotions, the navigation previews); evict when many paths show up.
pub fn sprite_files(path: &str) -> Option<&'static (Arc<crate::loaders::Sprite>, Arc<crate::world::Actions>)> {
    type Pair = (Arc<crate::loaders::Sprite>, Arc<crate::world::Actions>);
    static FILES: Mutex<Option<HashMap<String, Option<&'static Pair>>>> = Mutex::new(None);
    let mut guard = FILES.lock().ok()?;
    *guard.get_or_insert_with(HashMap::new).entry(path.to_owned()).or_insert_with(|| {
        let loaders = LOADERS.get()?;
        let pair = (
            loaders.sprites.get_or_load(&format!("{path}.spr")).ok()?,
            loaders.actions.get_or_load(&format!("{path}.act")).ok()?,
        );
        Some(&*Box::leak(Box::new(pair)))
    })
}

/// The Emoji List entries (`emotionlist.lub`), empty before the client installed its loaders.
pub fn emotion_list() -> &'static [crate::world::EmotionEntry] {
    LOADERS.get().map_or(&[], |loaders| loaders.library.emotion_list())
}

/// The cached animation of a preview, loaded on first use (a few sprite files, once per key).
fn animation(key: PreviewKey) -> Option<Arc<AnimationData>> {
    let loaders = LOADERS.get()?;
    let sex = if key.female { Sex::Female } else { Sex::Male };
    let part_files = player_part_files(&loaders.library, JobId(key.job), sex, &key.look);
    let mut guard = CACHE.lock().ok()?;
    let cache = guard.get_or_insert_with(HashMap::new);
    cache
        .entry(part_files)
        .or_insert_with_key(|part_files| {
            loaders
                .animations
                .load(&loaders.sprites, &loaders.actions, EntityType::Player, part_files)
                .ok()
        })
        .clone()
}

/// A character drawn from the sprites, feet at the bottom center of the area (minus `foot_margin` design pixels).
pub struct SkinCharacterPreview<A> {
    key: A,
    foot_margin: f32,
}

impl<A> SkinCharacterPreview<A> {
    #[inline(always)]
    pub fn component_new(key: A, foot_margin: f32) -> Self {
        Self { key, foot_margin }
    }
}

impl<A> Element<ClientState> for SkinCharacterPreview<A>
where
    A: Selector<ClientState, Option<PreviewKey>>,
{
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(
        &mut self,
        _: &State<ClientState>,
        _: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| {
            let available = resolver.push_available_area();
            BaseLayoutInfo {
                area: resolver.with_height(available.height.unwrap_or(0.0)),
            }
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let Some(key) = *state.get(&self.key) else { return };
        let Some(data) = animation(key) else { return };
        let Some(frame) = data
            .animations
            .get(key.direction as usize)
            .or(data.animations.first())
            .and_then(|animation| animation.frames.get(key.motion as usize).or(animation.frames.first()))
        else {
            return;
        };

        let scale = current_fixed_scale();
        let area = layout_info.area;
        // The sprite origin is the feet: bottom center of the area.
        let foot_x = area.left + area.width / 2.0 - if key.card { 2.5 * scale } else { 0.0 };
        let foot_y = area.top + area.height - self.foot_margin * scale;

        for part in &frame.frame_parts {
            let Some(texture) = data
                .animation_pair
                .get(part.animation_index)
                .and_then(|pair| if key.card { pair.sprites.ui_card_textures.get(part.sprite_number) } else { pair.sprites.textures.get(part.sprite_number) })
            else {
                continue;
            };
            let extent = texture.get_size();
            let (width, height) = (extent.width as f32, extent.height as f32);
            // Part offsets are the center of the sprite relative to the origin (y down).
            let left = foot_x + (part.offset.x as f32 - (width - if key.card { 0.0 } else { 1.0 }) / 2.0) * scale;
            let top = foot_y + (part.offset.y as f32 - (height - if key.card { 0.0 } else { 1.0 }) / 2.0) * scale;

            layout.add_texture_region(
                super::components::pixel_area(Area {
                    left,
                    top,
                    width: width * scale,
                    height: height * scale,
                }),
                texture.clone(),
                part.color,
                TextureRegion::Pixels {
                    source_x: 0.0,
                    source_y: 0.0,
                },
                scale,
            );
        }
    }
}
