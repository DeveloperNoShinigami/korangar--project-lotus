use std::cell::{Ref, RefCell};
use std::sync::Arc;

#[cfg(feature = "debug")]
use cgmath::Point3;
use cgmath::{EuclideanSpace, Vector2};

use crate::graphics::{Color, RectangleInstruction, ScreenClip, ScreenPosition, ScreenSize, Texture};
use crate::loaders::{FontLoader, FontSize, GlyphInstruction, Scaling};
#[cfg(feature = "debug")]
use crate::loaders::{ImageType, TextureLoader};
#[cfg(feature = "debug")]
use crate::renderer::MarkerRenderer;
use crate::renderer::SpriteRenderer;
#[cfg(feature = "debug")]
use crate::world::Camera;
#[cfg(feature = "debug")]
use crate::world::MarkerIdentifier;

#[derive(Copy, Clone, Debug, Ord, PartialOrd, Eq, PartialEq, Hash)]
#[allow(unused)]
pub enum AlignHorizontal {
    Left,
    Center,
}

/// Renders the in-game interface (like the FPS counter, the mouse pointer or
/// the health bars).
pub struct GameInterfaceRenderer {
    instructions: RefCell<Vec<RectangleInstruction>>,
    glyphs: RefCell<Vec<GlyphInstruction>>,
    font_loader: Arc<FontLoader>,
    window_size: ScreenSize,
    scaling: Scaling,
    highlight_color: Color,
    #[cfg(feature = "debug")]
    object_marker_texture: Arc<Texture>,
    #[cfg(feature = "debug")]
    light_source_marker_texture: Arc<Texture>,
    #[cfg(feature = "debug")]
    sound_source_marker_texture: Arc<Texture>,
    #[cfg(feature = "debug")]
    effect_source_marker_texture: Arc<Texture>,
    #[cfg(feature = "debug")]
    entity_marker_texture: Arc<Texture>,
    #[cfg(feature = "debug")]
    shadow_marker_texture: Arc<Texture>,
}

impl SpriteRenderer for GameInterfaceRenderer {
    fn render_sprite(
        &self,
        texture: Arc<Texture>,
        position: ScreenPosition,
        size: ScreenSize,
        _screen_clip: ScreenClip,
        color: Color,
        smooth: bool,
    ) {
        self.render_indexed(texture, position, size, color, 1, 0, smooth);
    }

    fn render_sdf(
        &self,
        texture: Arc<Texture>,
        screen_position: ScreenPosition,
        screen_size: ScreenSize,
        _screen_clip: ScreenClip,
        color: Color,
    ) {
        let screen_position = ScreenPosition {
            left: screen_position.left / self.window_size.width,
            top: screen_position.top / self.window_size.height,
        };

        let screen_size = ScreenSize {
            width: screen_size.width / self.window_size.width,
            height: screen_size.height / self.window_size.height,
        };

        let texture_position = Vector2::new(0.0, 0.0);
        let texture_size = Vector2::new(1.0, 1.0);

        self.instructions.borrow_mut().push(RectangleInstruction::Sdf {
            screen_position,
            screen_size,
            color,
            texture_position,
            texture_size,
            texture,
        });
    }
}

impl GameInterfaceRenderer {
    pub fn new(
        window_size: ScreenSize,
        scaling: Scaling,
        font_loader: Arc<FontLoader>,
        #[cfg(feature = "debug")] texture_loader: &TextureLoader,
    ) -> Self {
        let instructions = RefCell::new(Vec::new());
        let glyphs = RefCell::new(Vec::new());

        #[cfg(feature = "debug")]
        let object_marker_texture = texture_loader.get_or_load("marker_object.png", ImageType::Sdf).unwrap();
        #[cfg(feature = "debug")]
        let light_source_marker_texture = texture_loader.get_or_load("marker_light.png", ImageType::Sdf).unwrap();
        #[cfg(feature = "debug")]
        let sound_source_marker_texture = texture_loader.get_or_load("marker_sound.png", ImageType::Sdf).unwrap();
        #[cfg(feature = "debug")]
        let effect_source_marker_texture = texture_loader.get_or_load("marker_effect.png", ImageType::Sdf).unwrap();
        #[cfg(feature = "debug")]
        let entity_marker_texture = texture_loader.get_or_load("marker_entity.png", ImageType::Sdf).unwrap();
        #[cfg(feature = "debug")]
        let shadow_marker_texture = texture_loader.get_or_load("marker_shadow.png", ImageType::Sdf).unwrap();

        Self {
            instructions,
            glyphs,
            font_loader,
            window_size,
            scaling,
            highlight_color: Color::rgb_u8(255, 200, 150),
            #[cfg(feature = "debug")]
            object_marker_texture,
            #[cfg(feature = "debug")]
            light_source_marker_texture,
            #[cfg(feature = "debug")]
            sound_source_marker_texture,
            #[cfg(feature = "debug")]
            effect_source_marker_texture,
            #[cfg(feature = "debug")]
            entity_marker_texture,
            #[cfg(feature = "debug")]
            shadow_marker_texture,
        }
    }

    pub fn from_renderer(other: &Self) -> Self {
        Self {
            instructions: RefCell::new(Vec::default()),
            glyphs: RefCell::new(Vec::default()),
            font_loader: Arc::clone(&other.font_loader),
            window_size: other.window_size,
            scaling: other.scaling,
            highlight_color: other.highlight_color,
            #[cfg(feature = "debug")]
            object_marker_texture: other.object_marker_texture.clone(),
            #[cfg(feature = "debug")]
            light_source_marker_texture: other.light_source_marker_texture.clone(),
            #[cfg(feature = "debug")]
            sound_source_marker_texture: other.sound_source_marker_texture.clone(),
            #[cfg(feature = "debug")]
            effect_source_marker_texture: other.effect_source_marker_texture.clone(),
            #[cfg(feature = "debug")]
            entity_marker_texture: other.entity_marker_texture.clone(),
            #[cfg(feature = "debug")]
            shadow_marker_texture: other.shadow_marker_texture.clone(),
        }
    }

    pub fn clear(&self) {
        self.instructions.borrow_mut().clear();
    }

    pub fn get_instructions(&self) -> Ref<'_, Vec<RectangleInstruction>> {
        self.instructions.borrow()
    }

    pub fn update_window_size(&mut self, window_size: ScreenSize) {
        self.window_size = window_size;
    }

    pub fn update_scaling(&mut self, scaling: Scaling) {
        self.scaling = scaling;
    }

    pub fn render_text(
        &self,
        text: &str,
        text_position: ScreenPosition,
        color: Color,
        font_size: FontSize,
        align_horizontal: AlignHorizontal,
    ) {
        let font_size = FontSize(font_size.0 * self.scaling.get_factor());

        let mut glyphs = self.glyphs.borrow_mut();

        let size = self
            .font_loader
            .layout_text(text, color, self.highlight_color, font_size, 1.0, None, Some(&mut glyphs));

        let horizontal_offset = match align_horizontal {
            AlignHorizontal::Left => 0.0,
            AlignHorizontal::Center => -size.x / 2.0,
        };

        let mut instructions = self.instructions.borrow_mut();

        glyphs.drain(..).for_each(
            |GlyphInstruction {
                 position,
                 texture_coordinate,
                 color,
             }| {
                let screen_position = ScreenPosition {
                    left: text_position.left + position.min.x + horizontal_offset,
                    top: text_position.top + position.min.y,
                } / self.window_size;

                let screen_size = ScreenSize {
                    width: position.width(),
                    height: position.height(),
                } / self.window_size;

                let texture_position = texture_coordinate.min.to_vec();
                let texture_size = texture_coordinate.max - texture_coordinate.min;

                instructions.push(RectangleInstruction::Text {
                    screen_position,
                    screen_size,
                    color,
                    texture_position,
                    texture_size,
                });
            },
        );
    }

    pub fn render_hover_text(&self, text: &str, color: Color, scaling: Scaling, mouse_position: ScreenPosition) {
        let offset = ScreenPosition {
            left: 15.0 * scaling.get_factor(),
            top: 15.0 * scaling.get_factor(),
        };

        self.render_text(
            text,
            mouse_position + offset,
            color,
            FontSize(16.0),
            AlignHorizontal::Center,
        );
    }

    pub fn render_damage_text(&self, text: &str, position: ScreenPosition, color: Color, font_size: FontSize) {
        self.render_text(text, position, color, font_size, AlignHorizontal::Center);
    }

    pub fn render_bar(&self, position: ScreenPosition, size: ScreenSize, color: Color, maximum: f32, current: f32) {
        let bar_offset = ScreenSize::only_width(size.width / 2.0);
        let bar_size = ScreenSize {
            width: (size.width / maximum) * current,
            height: size.height,
        };

        self.render_rectangle(position - bar_offset, bar_size, color);
    }

    /// Speech balloon of the original client (`UITransBalloonText`, exe 0x525890 size / 0x52E9F0 draw): lines of at
    /// most 35 characters, white text with a black 1 px shadow at (6, 4 + 16 * line), box `widest + 12` x
    /// `4 + 16 * lines`, a rounded 0x5C5C5C frame (0xA8E0A0) and the translucent dark inside measured on the
    /// captures (gaps-17, social-12: inside = 0.45 * ground + 12). `bottom_center` is the balloon's bottom middle;
    /// the box is kept 3 px inside the screen. `font` is the `ZC_FONT` id of the speaker.
    pub fn render_speech_balloon(&self, text: &str, bottom_center: ScreenPosition, font: u16, scale: f32) {
        let (width, height) = balloon_size(text, font);
        let left = (bottom_center.left / scale - width / 2.0).floor().clamp(3.0, (self.window_size.width / scale - width - 3.0).max(3.0));
        let top = (bottom_center.top / scale - height).floor().clamp(3.0, (self.window_size.height / scale - height - 3.0).max(3.0));
        balloon_rects(text, font, |x: f32, y: f32, w: f32, h: f32, color: Color| {
            self.render_rectangle(
                ScreenPosition { left: (left + x) * scale, top: (top + y) * scale },
                ScreenSize { width: w * scale, height: h * scale },
                color,
            )
        });
    }

    pub fn render_rectangle(&self, position: ScreenPosition, size: ScreenSize, color: Color) {
        let screen_position = position / self.window_size;
        let screen_size = size / self.window_size;

        self.instructions.borrow_mut().push(RectangleInstruction::Solid {
            screen_position,
            screen_size,
            color,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn render_indexed(
        &self,
        texture: Arc<Texture>,
        screen_position: ScreenPosition,
        screen_size: ScreenSize,
        color: Color,
        column_count: usize,
        cell_index: usize,
        smooth: bool,
    ) {
        let screen_position = ScreenPosition {
            left: screen_position.left / self.window_size.width,
            top: screen_position.top / self.window_size.height,
        };

        let screen_size = ScreenSize {
            width: screen_size.width / self.window_size.width,
            height: screen_size.height / self.window_size.height,
        };

        let unit = 1.0 / column_count as f32;
        let offset_x = unit * (cell_index % column_count) as f32;
        let offset_y = unit * (cell_index / column_count) as f32;
        let texture_position = Vector2::new(offset_x, offset_y);
        let texture_size = Vector2::new(unit, unit);

        self.instructions.borrow_mut().push(RectangleInstruction::Sprite {
            screen_position,
            screen_size,
            color,
            texture_position,
            texture_size,
            linear_filtering: smooth,
            texture,
        });
    }
}

#[cfg(feature = "debug")]
impl MarkerRenderer for GameInterfaceRenderer {
    fn render_marker(&mut self, camera: &dyn Camera, marker_identifier: MarkerIdentifier, position: Point3<f32>, hovered: bool) {
        let (top_left_position, bottom_right_position) = camera.billboard_coordinates(position, MarkerIdentifier::SIZE);

        if top_left_position.w >= 0.1 && bottom_right_position.w >= 0.1 {
            let (screen_position, screen_size) = camera.screen_position_size(top_left_position, bottom_right_position);

            let (texture, color) = match marker_identifier {
                MarkerIdentifier::Object(..) if hovered => (&self.object_marker_texture, Color::rgb_u8(235, 180, 52)),
                MarkerIdentifier::Object(..) => (&self.object_marker_texture, Color::rgb_u8(235, 103, 52)),
                MarkerIdentifier::LightSource(..) if hovered => (&self.light_source_marker_texture, Color::rgb_u8(150, 52, 235)),
                MarkerIdentifier::LightSource(..) => (&self.light_source_marker_texture, Color::rgb_u8(52, 235, 217)),
                MarkerIdentifier::SoundSource(..) if hovered => (&self.sound_source_marker_texture, Color::rgb_u8(128, 52, 235)),
                MarkerIdentifier::SoundSource(..) => (&self.sound_source_marker_texture, Color::rgb_u8(235, 52, 140)),
                MarkerIdentifier::EffectSource(..) if hovered => (&self.effect_source_marker_texture, Color::rgb_u8(235, 52, 52)),
                MarkerIdentifier::EffectSource(..) => (&self.effect_source_marker_texture, Color::rgb_u8(52, 235, 156)),
                MarkerIdentifier::Particle(..) if hovered => return,
                MarkerIdentifier::Particle(..) => return,
                MarkerIdentifier::Entity(..) if hovered => (&self.entity_marker_texture, Color::rgb_u8(235, 92, 52)),
                MarkerIdentifier::Entity(..) => (&self.entity_marker_texture, Color::rgb_u8(189, 235, 52)),
                MarkerIdentifier::Shadow(..) if hovered => (&self.shadow_marker_texture, Color::rgb_u8(200, 200, 200)),
                MarkerIdentifier::Shadow(..) => (&self.shadow_marker_texture, Color::rgb_u8(170, 170, 170)),
            };

            self.instructions.borrow_mut().push(RectangleInstruction::Sdf {
                screen_position,
                screen_size,
                color,
                texture_position: Vector2::new(0.0, 0.0),
                texture_size: Vector2::new(1.0, 1.0),
                texture: texture.clone(),
            });
        }
    }
}

/// Size of a `UITransBalloonText` box (0x525890): lines of at most 35 characters, `widest + 12` x `4 + 16 * lines`.
pub fn balloon_size(text: &str, font: u16) -> (f32, f32) {
    use crate::interface::skin::bitmap_font::balloon_glyph;

    let characters: Vec<char> = text.chars().collect();
    let lines: Vec<&[char]> = characters.chunks(35).collect();
    let line_width = |line: &[char]| line.iter().filter_map(|ch| balloon_glyph(*ch, font)).map(|g| f32::from(g.advance)).sum::<f32>();
    let width = lines.iter().map(|line| line_width(line)).fold(0.0, f32::max) + 12.0;
    (width, 4.0 + 16.0 * lines.len() as f32)
}

/// The `UITransBalloonText` draw 0x52E9F0 (speech balloons and the UIBitmapButton tooltip 0x661830) as rectangles in
/// box units: the translucent inside, the rounded 0x5C5C5C frame 0xA8E0A0 and white text with a black 1 px shadow.
pub fn balloon_rects(text: &str, font: u16, mut rect: impl FnMut(f32, f32, f32, f32, Color)) {
    use crate::interface::skin::bitmap_font::balloon_glyph;

    let (width, height) = balloon_size(text, font);
    let characters: Vec<char> = text.chars().collect();
    let lines: Vec<&[char]> = characters.chunks(35).collect();
    // Inside, then the frame: corners cut by one pixel step (rows 0/1/2 and mirrored).
    let inside = Color::rgba_u8(21, 21, 21, 140);
    rect(3.0, 1.0, width - 6.0, 1.0, inside);
    rect(2.0, 2.0, width - 4.0, 1.0, inside);
    rect(1.0, 3.0, width - 2.0, height - 6.0, inside);
    rect(2.0, height - 3.0, width - 4.0, 1.0, inside);
    rect(3.0, height - 2.0, width - 6.0, 1.0, inside);
    let frame = Color::rgb_u8(0x5C, 0x5C, 0x5C);
    rect(3.0, 0.0, width - 6.0, 1.0, frame);
    rect(3.0, height - 1.0, width - 6.0, 1.0, frame);
    rect(0.0, 3.0, 1.0, height - 6.0, frame);
    rect(width - 1.0, 3.0, 1.0, height - 6.0, frame);
    for (x, y) in [(1.0, 1.0), (2.0, 1.0), (1.0, 2.0)] {
        rect(x, y, 1.0, 1.0, frame);
        rect(width - 1.0 - x, y, 1.0, 1.0, frame);
        rect(x, height - 1.0 - y, 1.0, 1.0, frame);
        rect(width - 1.0 - x, height - 1.0 - y, 1.0, 1.0, frame);
    }

    for (index, line) in lines.iter().enumerate() {
        for (offset, color) in [(1.0, Color::BLACK), (0.0, Color::WHITE)] {
            let mut x = 6.0 + offset;
            let y = 4.0 + 16.0 * index as f32 + offset;
            for glyph in line.iter().filter_map(|ch| balloon_glyph(*ch, font)) {
                for (row, bits) in glyph.rows.iter().copied().enumerate() {
                    let mut column = 0;
                    while column < 16 {
                        if bits & (1 << column) == 0 {
                            column += 1;
                            continue;
                        }
                        let start = column;
                        while column < 16 && bits & (1 << column) != 0 {
                            column += 1;
                        }
                        rect(x + start as f32, y + row as f32, (column - start) as f32, 1.0, color);
                    }
                }
                x += f32::from(glyph.advance);
            }
        }
    }
}
