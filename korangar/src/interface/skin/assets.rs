//! Skin descriptor and the textures it names.
//!
//! The descriptor (`original.ron`) maps a short skin name to a texture path below `data\texture` and lists the recipes
//! the skin components use: window frames, button triples, tab strips, gauges, scroll bars, check boxes and the
//! default window positions. All art comes from the game archives (data.grf) or the client loose files; nothing is
//! drawn by the client.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::Deserialize;

use crate::graphics::Texture;
use crate::loaders::TextureLoader;

/// The embedded descriptor of the original skin. `client/skins/original.ron` overrides it when present.
const EMBEDDED_ORIGINAL: &str = include_str!("original.ron");
const OVERRIDE_PATH: &str = "client/skins/original.ron";

/// How a window frame recipe is drawn.
#[derive(Clone, Debug, Deserialize)]
pub enum FrameRecipe {
    /// A classic title strip window: a strip tiled from three textures with the system buttons, a plain body and an
    /// optional footer strip. `design_width` is the width of the window at scale 1, the skin scale is
    /// `area.width / design_width`.
    ItemWin {
        design_width: f32,
        title_height: f32,
        left: String,
        mid: String,
        right: String,
        base: String,
        /// The minimize button; message boxes have none.
        #[serde(default)]
        mini: Option<String>,
        /// Pixels between the minimize and the close button (1; the messenger of the original has 3: 0x9E696B, w - 0x1C).
        #[serde(default = "default_mini_gap")]
        mini_gap: f32,
        close: String,
        /// Texture drawn at the bottom right corner of resizable windows.
        grip: String,
        /// Distance of the grip from the right and bottom edges in design pixels (its hit area moves with it).
        #[serde(default)]
        grip_inset: f32,
        /// Body colour (rgb).
        body: (u8, u8, u8),
        /// A strip tiled along the bottom edge (the button band of message boxes).
        #[serde(default)]
        footer: Option<String>,
        /// Draw the window title in the strip.
        #[serde(default = "default_true")]
        title: bool,
        /// Font size of the title in design pixels.
        #[serde(default = "default_title_size")]
        title_size: f32,
        /// Distance of the title from the left edge in design pixels.
        #[serde(default = "default_title_left")]
        title_left: f32,
        /// Moves the title down in design pixels. The 12 px cell is centred in the strip (cell top = title_top + 3 for a
        /// 17 px strip), so an exe title static at y 2 is -1.
        #[serde(default)]
        title_top: f32,
    },
    /// A front end window that is a single baked texture; the window is dragged by its whole body.
    Baked { texture: String },
    /// A window whose frame draws nothing (the element draws everything, for example the loading screen).
    Plain,
    /// Drawn by the window's elements, dragged by a strip of `title_height` design pixels at the top (whisper
    /// windows). The skin scale is `area.width / design_width`.
    Strip { design_width: f32, title_height: f32 },
    /// The 2022 skill tree (UINewSkillListWnd OnDraw 0xAFE470): left of `tab_width` the tab column is undrawn; right of it
    /// a white body with two 0xC3C3C3 outline rectangles, `skill_upbar_*` (20 high) at the top and `skill_botbar_*`
    /// (32 high) at the bottom, the title at (40,5) over a white shadow and the base / minimize / close buttons at
    /// (22,5) / (W-30,5) / (W-16,5).
    SkillList { design_width: f32, tab_width: f32 },
    /// A box made of a 3x3 grid: `<prefix>_lu/_mu/_ru/_lm/_rm/_ld/_md/_rd` corners and edges around `background`.
    NineSlice {
        design_width: f32,
        prefix: String,
        background: String,
    },
}

fn default_mini_gap() -> f32 {
    1.0
}

fn default_title_size() -> f32 {
    12.0
}

fn default_title_left() -> f32 {
    20.0
}

fn default_true() -> bool {
    true
}

/// A button: the normal texture and the optional hover and pressed ones.
#[derive(Clone, Debug, Deserialize)]
pub struct ButtonRecipe {
    pub normal: String,
    #[serde(default)]
    pub hover: Option<String>,
    #[serde(default)]
    pub press: Option<String>,
    /// Drawn while the button is switched on (race, gender, hair and colour choices).
    #[serde(default)]
    pub selected: Option<String>,
}

/// A strip of tabs: the strip texture drawn for every selected tab.
#[derive(Clone, Debug, Deserialize)]
pub struct TabsRecipe {
    pub textures: Vec<String>,
    pub vertical: bool,
}

/// A horizontal gauge: `<background>_left/_mid/_right` with `<fill>_left/_mid/_right` inside.
#[derive(Clone, Debug, Deserialize)]
pub struct GaugeRecipe {
    pub background: String,
    pub fill: String,
    /// Distance of the fill from the frame in design pixels.
    pub inset: f32,
}

/// A vertical scroll bar.
#[derive(Clone, Debug, Deserialize)]
pub struct ScrollRecipe {
    pub up: String,
    pub down: String,
    pub background: String,
    pub bar: String,
}

/// A check box.
#[derive(Clone, Debug, Deserialize)]
pub struct CheckboxRecipe {
    pub on: String,
    pub off: String,
}

/// Where a window opens the first time (the window cache remembers where the player drags it).
#[derive(Clone, Copy, Debug, Deserialize)]
pub enum DefaultPosition {
    /// Centered on the screen.
    Center,
    /// Horizontally centered, the top edge at this fraction of the screen height.
    Top(f32),
    /// Horizontally centred, the bottom edge on the bottom of the screen.
    Bottom,
    /// The bottom left corner of the screen (the chat window).
    BottomLeft,
    /// At the left edge, the top edge at this fraction of the screen height (whisper windows).
    Left(f32),
    /// The exe's saved rect (`UIWindowMgr` defaults, 0x6250C0): left and top in original pixels for a window of
    /// the given design width (the window's scale is its width over that design width).
    At(f32, f32, f32),
    /// The top-left corner at (x, y) design pixels (times the skin scale); a negative x is the distance of the right
    /// edge from the right of the screen. (w2-u1-hud `At(x, y)`, renamed at the wave-2 merge: `At` is w2-r03-items'.)
    AtScaled(f32, f32),
    /// kro_c1.exe Move(f(x), g(y) + dy): left (screen width - 640) / 2 + x (0x644540), top screen height * y / 480
    /// (0x5AC530), plus dy.
    Exe640(f32, f32, f32),
    /// wndinfo.lub (x, y) of a 1024x768 screen: left x * width / 1024, top y * height / 768 (GetWindowInfo, 0x63CE41).
    Wnd1024(f32, f32),
    /// Move(width / 2 + dx, height / 2 + dy) in screen pixels, truncated.
    CenterOffset(f32, f32),
}

#[derive(Clone, Debug, Deserialize)]
pub struct SkinDescriptor {
    /// Texture path prefix below `data\texture` (the original UI folder).
    pub texture_root: String,
    /// Skin name to path below `texture_root`.
    pub textures: BTreeMap<String, String>,
    pub frames: BTreeMap<u32, FrameRecipe>,
    #[serde(default)]
    pub buttons: BTreeMap<String, ButtonRecipe>,
    #[serde(default)]
    pub tabs: BTreeMap<String, TabsRecipe>,
    #[serde(default)]
    pub gauges: BTreeMap<String, GaugeRecipe>,
    #[serde(default)]
    pub scrolls: BTreeMap<String, ScrollRecipe>,
    #[serde(default)]
    pub checkboxes: BTreeMap<String, CheckboxRecipe>,
    /// Window class name (as in `WindowClass`) to its default position.
    #[serde(default)]
    pub positions: BTreeMap<String, DefaultPosition>,
}

/// One loaded skin texture.
pub struct SkinTexture {
    pub texture: Arc<Texture>,
    pub width: f32,
    pub height: f32,
}

/// The skin descriptor together with its textures.
pub struct SkinAssets {
    pub descriptor: SkinDescriptor,
    textures: BTreeMap<String, SkinTexture>,
    /// The 12 tiles `title_<row>_<column>` stitched into one picture (a single quad has no seams).
    title_mosaic: Option<Arc<Texture>>,
}

impl SkinAssets {
    pub fn load(texture_loader: &TextureLoader) -> Option<Self> {
        let source = std::fs::read_to_string(OVERRIDE_PATH).unwrap_or_else(|_| EMBEDDED_ORIGINAL.to_string());
        let descriptor: SkinDescriptor = match ron::from_str(&source) {
            Ok(descriptor) => descriptor,
            Err(_error) => {
                #[cfg(feature = "debug")]
                korangar_debug::logging::print_debug!("failed to parse the skin descriptor: {:?}", _error);
                return None;
            }
        };

        let mut textures = BTreeMap::new();
        for (name, path) in &descriptor.textures {
            let full_path = format!("{}\\{}", descriptor.texture_root, path);
            // A bitmap drawn into a window skips only exact magenta (blit 0x4D2830 flag 1), so that pixel shows
            // what is beneath it. Near magenta is copied and dropped later with the whole window (blitter.slang
            // COLOR_KEY), so it shows the world.
            let bitmap = full_path.to_ascii_lowercase().ends_with(".bmp");
            let Ok((mut pixels, transparent)) = texture_loader.load_texture_data(&full_path, bitmap) else {
                continue;
            };
            if bitmap {
                pixels
                    .pixels_mut()
                    .filter(|pixel| pixel.0 == [255, 0, 255, 255])
                    .for_each(|pixel| pixel.0 = [0; 4]);
            }
            // The reference client uploads UI art in A1R5G5B5: truncate to five bits, then
            // replicate the leading bits when displaying it in an eight-bit screenshot.
            for pixel in pixels.pixels_mut() {
                for channel in &mut pixel.0[..3] {
                    let five = *channel >> 3;
                    *channel = (five << 3) | (five >> 2);
                }
            }
            let texture = texture_loader.create_color(&full_path, pixels, transparent);
            let extent = texture.get_size();

            #[cfg(feature = "debug")]
            if format!("{texture:?}").contains("missing") {
                korangar_debug::logging::print_debug!("skin texture {} is missing ({})", name, full_path);
            }

            textures.insert(name.clone(), SkinTexture {
                texture,
                width: extent.width as f32,
                height: extent.height as f32,
            });
        }

        let title_mosaic = Self::stitch_title(texture_loader, &descriptor);

        Some(Self {
            descriptor,
            textures,
            title_mosaic,
        })
    }

    /// Stitches the 3 x 4 tiles of the title picture into one texture.
    fn stitch_title(texture_loader: &TextureLoader, descriptor: &SkinDescriptor) -> Option<Arc<Texture>> {
        let mut mosaic: Option<image::RgbaImage> = None;
        let (mut tile_width, mut tile_height) = (0, 0);
        for row in 1..=3u32 {
            for column in 1..=4u32 {
                let path = descriptor.textures.get(&format!("title_{row}_{column}"))?;
                let (tile, _) = texture_loader
                    .load_texture_data(&format!("{}\\{}", descriptor.texture_root, path), false)
                    .ok()?;
                let canvas = mosaic.get_or_insert_with(|| {
                    (tile_width, tile_height) = (tile.width(), tile.height());
                    image::RgbaImage::new(tile_width * 4, tile_height * 3)
                });
                image::imageops::replace(canvas, &tile, ((column - 1) * tile_width) as i64, ((row - 1) * tile_height) as i64);
            }
        }
        Some(texture_loader.create_color("title_mosaic", mosaic?, false))
    }

    pub fn title_mosaic(&self) -> Option<Arc<Texture>> {
        self.title_mosaic.clone()
    }

    pub fn texture(&self, name: &str) -> Option<&SkinTexture> {
        self.textures.get(name)
    }

    pub fn button(&self, name: &str) -> Option<&ButtonRecipe> {
        self.descriptor.buttons.get(name)
    }

    pub fn gauge(&self, name: &str) -> Option<&GaugeRecipe> {
        self.descriptor.gauges.get(name)
    }

    pub fn scroll(&self, name: &str) -> Option<&ScrollRecipe> {
        self.descriptor.scrolls.get(name)
    }

    pub fn checkbox(&self, name: &str) -> Option<&CheckboxRecipe> {
        self.descriptor.checkboxes.get(name)
    }

    pub fn tabs(&self, name: &str) -> Option<&TabsRecipe> {
        self.descriptor.tabs.get(name)
    }
}
