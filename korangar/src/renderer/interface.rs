use std::cell::{Cell, Ref, RefCell};
use std::ops::Range;
use std::sync::Arc;

use cgmath::EuclideanSpace;
use korangar_interface::application::Clip;
use korangar_interface::application::{RenderLayer, ShadowPadding as _};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{ClipId, Icon, WindowLayout};
use korangar_interface::prelude::HorizontalAlignment;

use crate::graphics::{
    Color, CornerDiameter, InterfaceRectangleInstruction, ScreenClip, ScreenPosition, ScreenSize, ShadowPadding, Texture,
};
use crate::loaders::{FontLoader, FontSize, GlyphInstruction, ImageType, OverflowBehavior, Sprite, TextureLoader};
use crate::renderer::SpriteRenderer;
use crate::state::ClientState;
use crate::world::{Actions, SpriteAnimationState};

/// One string drawn by [`InterfaceRenderer::render_text`] while the text probe was on (MCP `kg_window_tree`).
///
/// Glyph instructions carry no string, so the probe remembers it together with the range of
/// instructions its glyphs produced.
#[cfg(feature = "mcp")]
#[derive(Clone, Debug)]
pub struct TextProbeEntry {
    pub text: String,
    pub color: Color,
    /// Index of the first instruction of this text in [`InterfaceRenderer::get_instructions`].
    pub first: usize,
    /// One past the last instruction of this text.
    pub last: usize,
}

#[cfg(feature = "mcp")]
#[derive(Default)]
struct TextProbe {
    enabled: bool,
    entries: Vec<TextProbeEntry>,
}

/// Renders the interface provided by [`korangar_interface`].
pub struct InterfaceRenderer {
    instructions: RefCell<Vec<InterfaceRectangleInstruction>>,
    glyphs: RefCell<Vec<GlyphInstruction>>,
    #[cfg(feature = "mcp")]
    probe: RefCell<TextProbe>,
    font_loader: Arc<FontLoader>,
    filled_box_texture: Arc<Texture>,
    unfilled_box_texture: Arc<Texture>,
    arrow_left_texture: Arc<Texture>,
    arrow_right_texture: Arc<Texture>,
    expanded_arrow_texture: Arc<Texture>,
    collapsed_arrow_texture: Arc<Texture>,
    eye_open_texture: Arc<Texture>,
    eye_closed_texture: Arc<Texture>,
    trash_can_texture: Arc<Texture>,
    window_size: ScreenSize,
    interface_size: ScreenSize,
    high_quality_interface: bool,
    /// Set while a grey scale sprite instruction is rendered (see `LayoutExt::add_sprite_greyscale`).
    grey_sprites: Cell<u8>,
    /// Set while a mirrored layer of a cell frame is rendered (see `render_cell_frame`).
    mirror_sprites: Cell<bool>,
    /// The windows of this frame as instruction ranges and whether each is colour keyed (see `begin_window`).
    windows: RefCell<Vec<(Range<usize>, bool)>>,
    /// The first instruction of the window being rendered and whether its last sprite was a TGA / PNG bitmap.
    window: Cell<Option<(usize, bool)>>,
    #[cfg(feature = "debug")]
    show_rectangle_instructions: bool,
    #[cfg(feature = "debug")]
    show_glyph_instructions: bool,
    #[cfg(feature = "debug")]
    show_sprite_instructions: bool,
    #[cfg(feature = "debug")]
    show_sdf_instructions: bool,
}

impl InterfaceRenderer {
    /// Create a new interface renderer.
    ///
    /// This include loading the textures icons for rendering components.
    pub fn new(
        window_size: ScreenSize,
        font_loader: Arc<FontLoader>,
        texture_loader: &TextureLoader,
        high_quality_interface: bool,
    ) -> Self {
        let instructions = RefCell::new(Vec::default());
        let glyphs = RefCell::new(Vec::default());

        let filled_box_texture = texture_loader.get_or_load("filled_box.png", ImageType::Sdf).unwrap();
        let unfilled_box_texture = texture_loader.get_or_load("unfilled_box.png", ImageType::Sdf).unwrap();
        let arrow_left_texture = texture_loader.get_or_load("arrow_left.png", ImageType::Sdf).unwrap();
        let arrow_right_texture = texture_loader.get_or_load("arrow_right.png", ImageType::Sdf).unwrap();
        let expanded_arrow_texture = texture_loader.get_or_load("expanded_arrow.png", ImageType::Sdf).unwrap();
        let collapsed_arrow_texture = texture_loader.get_or_load("collapsed_arrow.png", ImageType::Sdf).unwrap();
        let eye_open_texture = texture_loader.get_or_load("eye_open.png", ImageType::Sdf).unwrap();
        let eye_closed_texture = texture_loader.get_or_load("eye_closed.png", ImageType::Sdf).unwrap();
        let trash_can_texture = texture_loader.get_or_load("trash_can.png", ImageType::Sdf).unwrap();

        crate::interface::skin::install(texture_loader);

        let interface_size = if high_quality_interface { window_size * 2.0 } else { window_size };

        #[cfg(feature = "debug")]
        let show_rectangle_instructions = false;
        #[cfg(feature = "debug")]
        let show_glyph_instructions = false;
        #[cfg(feature = "debug")]
        let show_sprite_instructions = false;
        #[cfg(feature = "debug")]
        let show_sdf_instructions = false;

        Self {
            instructions,
            glyphs,
            #[cfg(feature = "mcp")]
            probe: RefCell::new(TextProbe::default()),
            font_loader,
            filled_box_texture,
            unfilled_box_texture,
            arrow_left_texture,
            arrow_right_texture,
            expanded_arrow_texture,
            collapsed_arrow_texture,
            eye_open_texture,
            eye_closed_texture,
            trash_can_texture,
            window_size,
            interface_size,
            high_quality_interface,
            grey_sprites: Cell::new(0),
            mirror_sprites: Cell::new(false),
            windows: RefCell::new(Vec::new()),
            window: Cell::new(None),
            #[cfg(feature = "debug")]
            show_rectangle_instructions,
            #[cfg(feature = "debug")]
            show_glyph_instructions,
            #[cfg(feature = "debug")]
            show_sprite_instructions,
            #[cfg(feature = "debug")]
            show_sdf_instructions,
        }
    }

    #[cfg(feature = "debug")]
    pub fn update_render_options(&mut self, render_options: &crate::RenderOptions) {
        self.show_rectangle_instructions = render_options.show_rectangle_instructions;
        self.show_glyph_instructions = render_options.show_glyph_instructions;
        self.show_sprite_instructions = render_options.show_sprite_instructions;
        self.show_sdf_instructions = render_options.show_sdf_instructions;
    }

    /// Don't show rectangle instructions for the duration of the closure. This
    /// is only used to render other debug areas.
    #[cfg(feature = "debug")]
    pub fn with_rectangles_direct(&mut self, f: impl Fn(&Self)) {
        let previous_state = self.show_rectangle_instructions;
        self.show_rectangle_instructions = false;

        f(self);

        self.show_rectangle_instructions = previous_state;
    }

    /// Clear render instructions.
    pub fn clear(&self) {
        self.instructions.borrow_mut().clear();
        self.windows.borrow_mut().clear();
        #[cfg(feature = "mcp")]
        self.probe.borrow_mut().entries.clear();
    }

    /// The windows of [`Self::get_instructions`]: instruction ranges and whether each is colour keyed.
    pub fn get_windows(&self) -> Ref<'_, Vec<(Range<usize>, bool)>> {
        self.windows.borrow()
    }

    /// Turns the text probe on or off (it only records while on).
    #[cfg(feature = "mcp")]
    pub fn probe_set(&self, enabled: bool) {
        let mut probe = self.probe.borrow_mut();
        probe.enabled = enabled;
        if !enabled {
            probe.entries.clear();
        }
    }

    /// The strings recorded since the last [`Self::clear`].
    #[cfg(feature = "mcp")]
    pub fn probe_entries(&self) -> Vec<TextProbeEntry> {
        self.probe.borrow().entries.clone()
    }

    /// Get render instructions.
    pub fn get_instructions(&self) -> Ref<'_, Vec<InterfaceRectangleInstruction>> {
        self.instructions.borrow()
    }

    /// Inform the renderer of a change in the high quality interface setting.
    pub fn update_high_quality_interface(&mut self, high_quality_interface: bool) {
        self.high_quality_interface = high_quality_interface;
        self.interface_size = if self.high_quality_interface {
            self.window_size * 2.0
        } else {
            self.window_size
        };
    }

    /// Inform the renderer of new window size.
    pub fn update_window_size(&mut self, window_size: ScreenSize) {
        self.window_size = window_size;
        self.interface_size = if self.high_quality_interface {
            self.window_size * 2.0
        } else {
            self.window_size
        };
    }

    /// Get the bounds of a given text, respecting the loaded font.
    pub fn get_text_dimensions(
        &self,
        text: &str,
        color: Color,
        highlight_color: Color,
        mut font_size: FontSize,
        mut available_width: f32,
        overflow_behavior: OverflowBehavior,
    ) -> (ScreenSize, FontSize) {
        if self.high_quality_interface {
            // We need to adjust the font size, or else we would create glyphs for a font
            // size, that we don't use.
            font_size = font_size * 2.0;
            available_width *= 2.0;
        }

        let (mut size, mut font_size) =
            self.font_loader
                .get_text_dimensions(text, color, highlight_color, font_size, 1.0, available_width, overflow_behavior);

        if self.high_quality_interface {
            size = size / 2.0;
            font_size = FontSize(font_size.0 / 2.0);
        }

        (size, font_size)
    }

    /// Add instruction for rendering a rectangle.
    #[allow(clippy::too_many_arguments)]
    pub fn render_rectangle(
        &self,
        position: ScreenPosition,
        size: ScreenSize,
        mut screen_clip: ScreenClip,
        mut corner_diameter: CornerDiameter,
        color: Color,
        shadow_color: Color,
        mut shadow_padding: ShadowPadding,
    ) {
        // If the rectangle is not even within the bounds of the clip, discard it early
        // saving GPU resources.
        if position.left > screen_clip.right
            || position.top > screen_clip.bottom
            || position.left + size.width < screen_clip.left
            || position.top + size.height < screen_clip.top
        {
            #[cfg(feature = "debug")]
            if self.show_rectangle_instructions {
                let screen_position = position / self.window_size;
                let screen_size = size / self.window_size;

                self.instructions.borrow_mut().push(InterfaceRectangleInstruction::Solid {
                    screen_position,
                    screen_size,
                    screen_clip: ScreenClip::unbound(),
                    color: Color::rgba_u8(255, 0, 0, 90),
                    corner_diameter: CornerDiameter::default(),
                    shadow_color: Color::rgba_u8(255, 150, 0, 150),
                    shadow_padding: ShadowPadding::uniform(5.0),
                });
            }

            return;
        }

        if self.high_quality_interface {
            screen_clip = screen_clip * 2.0;
            corner_diameter = corner_diameter * 2.0;
            shadow_padding = shadow_padding.scaled(2.0);
        }

        let screen_position = position / self.window_size;
        let screen_size = size / self.window_size;

        #[cfg(feature = "debug")]
        if self.show_rectangle_instructions {
            self.instructions.borrow_mut().push(InterfaceRectangleInstruction::Solid {
                screen_position,
                screen_size,
                screen_clip,
                color: Color::rgba_u8(170, 0, 170, 90),
                corner_diameter: CornerDiameter::default(),
                shadow_color: Color::rgba_u8(0, 255, 255, 150),
                shadow_padding: ShadowPadding::uniform(5.0),
            });

            return;
        }

        let corner_diameter = corner_diameter * 0.5;

        self.instructions.borrow_mut().push(InterfaceRectangleInstruction::Solid {
            screen_position,
            screen_size,
            screen_clip,
            color,
            corner_diameter,
            shadow_color,
            shadow_padding,
        });
    }

    /// Add instructions for rendering glyphs.
    #[allow(clippy::too_many_arguments)]
    pub fn render_text(
        &self,
        text: &str,
        mut text_position: ScreenPosition,
        mut available_width: f32,
        mut screen_clip: ScreenClip,
        color: Color,
        highlight_color: Color,
        mut font_size: FontSize,
    ) -> f32 {
        // TODO: Can't we scale after laying out the text? Would cut down on
        // multiplications.
        if self.high_quality_interface {
            text_position = text_position * 2.0;
            available_width *= 2.0;
            screen_clip = screen_clip * 2.0;
            font_size = font_size * 2.0;
        }

        let mut glyphs = self.glyphs.borrow_mut();

        let mut size = self.font_loader.layout_text(
            text,
            color,
            highlight_color,
            font_size,
            1.0,
            Some(available_width),
            Some(&mut glyphs),
        );

        let mut instructions = self.instructions.borrow_mut();
        #[cfg(feature = "mcp")]
        let probe_first = instructions.len();

        glyphs.drain(..).for_each(
            |GlyphInstruction {
                 position,
                 texture_coordinate,
                 color,
             }| {
                // If the character is not even within the bounds of the clip, discard it early
                // saving GPU resources.
                //
                // TODO: For some reason the min.y is actually max.y and vice versa. Not sure
                // how this rendering code works but that's why the check is
                // using max.y and min.y inverted.
                if text_position.left + position.min.x > screen_clip.right
                    || text_position.top + position.max.y > screen_clip.bottom
                    || text_position.left + position.max.x < screen_clip.left
                    || text_position.top + position.min.y < screen_clip.top
                {
                    #[cfg(feature = "debug")]
                    if self.show_glyph_instructions {
                        let screen_position = ScreenPosition {
                            left: text_position.left + position.min.x,
                            top: text_position.top + position.min.y,
                        } / self.interface_size;

                        let screen_size = ScreenSize {
                            width: position.width(),
                            height: position.height(),
                        } / self.interface_size;

                        instructions.push(InterfaceRectangleInstruction::Solid {
                            screen_position,
                            screen_size,
                            screen_clip: ScreenClip::unbound(),
                            color: Color::rgba_u8(255, 0, 0, 150),
                            corner_diameter: CornerDiameter::default(),
                            shadow_color: Color::rgba_u8(255, 150, 0, 150),
                            shadow_padding: ShadowPadding::uniform(0.0),
                        });
                    }

                    return;
                }

                let screen_position = ScreenPosition {
                    left: text_position.left + position.min.x,
                    top: text_position.top + position.min.y,
                } / self.interface_size;

                let screen_size = ScreenSize {
                    width: position.width(),
                    height: position.height(),
                } / self.interface_size;

                #[cfg(feature = "debug")]
                if self.show_glyph_instructions {
                    instructions.push(InterfaceRectangleInstruction::Solid {
                        screen_position,
                        screen_size,
                        screen_clip: ScreenClip::unbound(),
                        color: Color::rgba_u8(180, 255, 0, 150),
                        corner_diameter: CornerDiameter::default(),
                        shadow_color: Color::rgba_u8(0, 255, 0, 150),
                        shadow_padding: ShadowPadding::uniform(0.0),
                    });

                    return;
                }

                let texture_position = texture_coordinate.min.to_vec();
                let texture_size = texture_coordinate.max - texture_coordinate.min;

                instructions.push(InterfaceRectangleInstruction::Text {
                    screen_position,
                    screen_size,
                    screen_clip,
                    texture_position,
                    texture_size,
                    color,
                });
            },
        );

        #[cfg(feature = "mcp")]
        {
            let mut probe = self.probe.borrow_mut();
            if probe.enabled {
                probe.entries.push(TextProbeEntry {
                    text: text.to_owned(),
                    color,
                    first: probe_first,
                    last: instructions.len(),
                });
            }
        }

        if self.high_quality_interface {
            size.y /= 2.0;
        }

        size.y
    }

    /// Draws a full screen picture below everything that is drawn afterwards.
    pub fn render_backdrop(&self, picture: Arc<Texture>) {
        self.render_sprite(
            picture,
            ScreenPosition { left: 0.0, top: 0.0 },
            ScreenSize {
                width: self.window_size.width,
                height: self.window_size.height,
            },
            ScreenClip::unbound(),
            Color::WHITE,
            true,
        );
    }

    /// Unlit, 1:1 GPU sample of the actual live-world head texture, for exact
    /// SPR/PAL acceptance.
    #[cfg(feature = "mcp")]
    pub(crate) fn render_head_probe(&self, texture: Arc<Texture>) {
        let size = texture.get_size();
        self.render_sprite(
            texture,
            ScreenPosition { left: 16.0, top: 16.0 },
            ScreenSize {
                width: size.width as f32,
                height: size.height as f32,
            },
            ScreenClip::unbound(),
            Color::WHITE,
            false,
        );
    }

    /// Render a checkbox icon using an SDF.
    pub fn render_checkbox(&self, position: ScreenPosition, size: ScreenSize, clip: ScreenClip, color: Color, checked: bool) {
        let texture = match checked {
            true => self.filled_box_texture.clone(),
            false => self.unfilled_box_texture.clone(),
        };

        self.render_sdf(texture, position, size, clip, color);
    }

    /// Render a left arrow icon using an SDF.
    pub fn render_arrow_left(&self, position: ScreenPosition, size: ScreenSize, clip: ScreenClip, color: Color) {
        self.render_sdf(self.arrow_left_texture.clone(), position, size, clip, color);
    }

    /// Render a right arrow icon using an SDF.
    pub fn render_arrow_right(&self, position: ScreenPosition, size: ScreenSize, clip: ScreenClip, color: Color) {
        self.render_sdf(self.arrow_right_texture.clone(), position, size, clip, color);
    }

    /// Render an expand arrow icon using an SDF.
    pub fn render_expand_arrow(&self, position: ScreenPosition, size: ScreenSize, clip: ScreenClip, color: Color, expanded: bool) {
        let texture = match expanded {
            true => self.expanded_arrow_texture.clone(),
            false => self.collapsed_arrow_texture.clone(),
        };

        self.render_sdf(texture, position, size, clip, color);
    }

    /// Render an eye icon using an SDF.
    pub fn render_eye(&self, position: ScreenPosition, size: ScreenSize, clip: ScreenClip, color: Color, open: bool) {
        let texture = match open {
            true => self.eye_open_texture.clone(),
            false => self.eye_closed_texture.clone(),
        };

        self.render_sdf(texture, position, size, clip, color);
    }

    /// One still frame drawn like the exe's UISpriteButton (draw 0x52E020, motion lookup 0x9F1140): frame
    /// `frame_index` of `action_index`, frame 0 when the action has fewer frames. The first layer's image is centred
    /// in the cell, every other layer's centre is moved by its offset from the first layer (`W/2 + x - x0 - w/2`),
    /// matching the R27 capture; images keep their own size (no ACT zoom) and their mirror flag, and everything is
    /// clipped to the cell.
    #[allow(clippy::too_many_arguments)]
    fn render_cell_frame(
        &self,
        actions: &Actions,
        sprite: &Sprite,
        action_index: usize,
        frame_index: usize,
        cell: Area,
        mut screen_clip: ScreenClip,
        color: Color,
        scaling: f32,
    ) {
        let action = &actions.actions[action_index % actions.actions.len()];
        let Some(motion) = action.motions.get(frame_index).or(action.motions.first()) else {
            return;
        };
        screen_clip.combine(ScreenClip {
            left: cell.left,
            right: cell.left + cell.width,
            top: cell.top,
            bottom: cell.top + cell.height,
        });
        let half_cell_width = (cell.width / scaling).round() as i32 / 2;
        let half_cell_height = (cell.height / scaling).round() as i32 / 2;
        // Offset of the first layer (zero when it has no image, like the exe's locals).
        let mut first = (0, 0);

        for (index, sprite_clip) in motion.sprite_clips.iter().enumerate() {
            let Some(texture) = sprite.textures.get(sprite_clip.sprite_number as usize) else {
                continue;
            };
            let size = texture.get_size();
            let (width, height) = (size.width as i32, size.height as i32);
            let (x, y) = (sprite_clip.position.x, sprite_clip.position.y);
            if index == 0 {
                first = (x, y);
            }
            let left = half_cell_width + x - first.0 - width / 2;
            let top = half_cell_height + y - first.1 - height / 2;

            self.mirror_sprites.set(sprite_clip.mirror_on != 0);
            self.render_sprite(
                texture.clone(),
                ScreenPosition {
                    left: cell.left + left as f32 * scaling,
                    top: cell.top + top as f32 * scaling,
                },
                ScreenSize {
                    width: width as f32 * scaling,
                    height: height as f32 * scaling,
                },
                screen_clip,
                color,
                false,
            );
        }
        self.mirror_sprites.set(false);
    }

    /// Render a trash can icon using an SDF.
    pub fn render_trash_can(&self, position: ScreenPosition, size: ScreenSize, clip: ScreenClip, color: Color) {
        self.render_sdf(self.trash_can_texture.clone(), position, size, clip, color);
    }
}

impl SpriteRenderer for InterfaceRenderer {
    fn render_sprite(
        &self,
        texture: Arc<Texture>,
        position: ScreenPosition,
        size: ScreenSize,
        mut screen_clip: ScreenClip,
        color: Color,
        smooth: bool,
    ) {
        // The window's DrawBitmap helpers (0xA8DC00 / 0xA8DC50) set its buffer to alpha mode when the bitmap is a TGA
        // or PNG (CBitmapRes +0x110: 0x9F5844 / 0x9F557C) and back for BMP / JPG, so the last one decides.
        if let Some((first, _)) = self.window.get() {
            let alpha = texture
                .get_label()
                .is_some_and(|label| [".tga", ".png"].iter().any(|extension| label.to_lowercase().ends_with(extension)));
            self.window.set(Some((first, alpha)));
        }

        // If the sprite is not even within the bounds of the clip, discard it early
        // saving GPU resources.
        if position.left > screen_clip.right
            || position.top > screen_clip.bottom
            || position.left + size.width < screen_clip.left
            || position.top + size.height < screen_clip.top
        {
            #[cfg(feature = "debug")]
            if self.show_sprite_instructions {
                let screen_position = position / self.window_size;
                let screen_size = size / self.window_size;

                self.instructions.borrow_mut().push(InterfaceRectangleInstruction::Solid {
                    screen_position,
                    screen_size,
                    screen_clip: ScreenClip::unbound(),
                    color: Color::rgba_u8(255, 0, 0, 90),
                    corner_diameter: CornerDiameter::default(),
                    shadow_color: Color::rgba_u8(255, 150, 0, 150),
                    shadow_padding: ShadowPadding::uniform(5.0),
                });
            }

            return;
        }

        if self.high_quality_interface {
            screen_clip = screen_clip * 2.0;
        }

        // Normalize screen_position and screen_size in range 0.0 and 1.0.
        let screen_position = position / self.window_size;
        let screen_size = size / self.window_size;

        #[cfg(feature = "debug")]
        if self.show_sprite_instructions {
            self.instructions.borrow_mut().push(InterfaceRectangleInstruction::Solid {
                screen_position,
                screen_size,
                screen_clip: ScreenClip::unbound(),
                color: Color::rgba_u8(150, 0, 255, 90),
                corner_diameter: CornerDiameter::default(),
                shadow_color: Color::rgba_u8(255, 0, 255, 150),
                shadow_padding: ShadowPadding::uniform(5.0),
            });

            return;
        }

        let corner_diameter = CornerDiameter::default();

        self.instructions.borrow_mut().push(InterfaceRectangleInstruction::Sprite {
            screen_position,
            screen_size,
            screen_clip,
            color,
            corner_diameter,
            texture,
            smooth,
            grey: self.grey_sprites.get(),
            mirror: self.mirror_sprites.get(),
        });
    }

    fn render_sdf(&self, texture: Arc<Texture>, position: ScreenPosition, size: ScreenSize, mut screen_clip: ScreenClip, color: Color) {
        // If the SDF is not even within the bounds of the clip, discard it early
        // saving GPU resources.
        if position.left > screen_clip.right
            || position.top > screen_clip.bottom
            || position.left + size.width < screen_clip.left
            || position.top + size.height < screen_clip.top
        {
            #[cfg(feature = "debug")]
            if self.show_sdf_instructions {
                let screen_position = position / self.window_size;
                let screen_size = size / self.window_size;

                self.instructions.borrow_mut().push(InterfaceRectangleInstruction::Solid {
                    screen_position,
                    screen_size,
                    screen_clip: ScreenClip::unbound(),
                    color: Color::rgba_u8(255, 0, 0, 90),
                    corner_diameter: CornerDiameter::default(),
                    shadow_color: Color::rgba_u8(255, 150, 0, 150),
                    shadow_padding: ShadowPadding::uniform(5.0),
                });
            }

            return;
        }

        if self.high_quality_interface {
            screen_clip = screen_clip * 2.0;
        }

        // Normalize screen_position and screen_size in range 0.0 and 1.0.
        let screen_position = position / self.window_size;
        let screen_size = size / self.window_size;

        #[cfg(feature = "debug")]
        if self.show_sdf_instructions {
            self.instructions.borrow_mut().push(InterfaceRectangleInstruction::Solid {
                screen_position,
                screen_size,
                screen_clip: ScreenClip::unbound(),
                color: Color::rgba_u8(150, 255, 0, 90),
                corner_diameter: CornerDiameter::default(),
                shadow_color: Color::rgba_u8(255, 255, 0, 150),
                shadow_padding: ShadowPadding::uniform(5.0),
            });

            return;
        }

        let corner_diameter = CornerDiameter::default();

        self.instructions.borrow_mut().push(InterfaceRectangleInstruction::Sdf {
            screen_position,
            screen_size,
            screen_clip,
            color,
            corner_diameter,
            texture,
        });
    }
}

fn area_clip(area: Area) -> ScreenClip {
    ScreenClip {
        left: area.left,
        right: area.left + area.width,
        top: area.top,
        bottom: area.top + area.height,
    }
}

/// An instruction to render a texture.
///
/// These are not used outside this module but are exposed through
/// [`CustomInstruction`]. Thus we explicitly allow a private interface.
#[allow(private_interfaces)]
struct TextureInstruction {
    texture: Arc<Texture>,
    clip_id: ClipId,
    area: Area,
    color: Color,
    smooth: bool,
    /// The bitmap mode plus one (see `InterfaceRectangleInstruction::Sprite::grey`), 0 for none.
    grey: u8,
    region: TextureRegion,
    /// Screen pixels per texture pixel (skin scale times interface scaling).
    pixel_size: f32,
}

/// How a texture fills the area of a [`LayoutExt::add_texture_region`] call.
///
/// Neither mode needs a new shader: a source rectangle and repeating are drawn as whole-texture quads whose clip is
/// narrowed to the destination area, so the part of the texture outside the area is cut off.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum TextureRegion {
    /// The whole texture is stretched over the area (what `add_texture` does).
    #[default]
    Stretch,
    /// 1:1 (times the pixel size) drawing; `source` is the top left texture pixel shown at the top left of the area.
    Pixels { source_x: f32, source_y: f32 },
    /// The texture repeats from the top left of the area over the whole area (1:1 times the pixel size).
    Repeat,
}

/// An instruction to render a sprite.
///
/// These are not used outside this module but are exposed through
/// [`CustomInstruction`]. Thus we explicitly allow a private interface.
#[allow(private_interfaces)]
struct SpriteInstruction<'a> {
    actions: &'a Actions,
    sprite: &'a Sprite,
    animation_state: &'a SpriteAnimationState,
    /// `(action index, frame)` of a still UISpriteButton cell; `None` animates direction 0.
    cell_frame: Option<(usize, usize)>,
    /// Grey scale like the exe draws unlearned skill icons.
    grey: bool,
    clip_id: ClipId,
    area: Area,
    color: Color,
    scaling: f32,
}

/// A custom layout instruction.
///
/// Only pub to make the compiler happy, its not used outside of this module.
#[allow(private_interfaces)]
pub enum CustomInstruction<'a> {
    /// Opaque GDI glyph pixels of the original UI, with their actual text probe range.
    BitmapText {
        text: String,
        area: Area,
        color: Color,
        alignment: HorizontalAlignment,
        height: u8,
        bold: bool,
        scale: f32,
        clip_id: ClipId,
    },
    /// An instruction to render a texture.
    Texture(TextureInstruction),
    /// A solid rectangle in the order of the textures, so it covers the ones added before it (the exe paints its
    /// colour chips over bitmaps, for example the selected row of the vending lists over itemwin_right).
    Fill { area: Area, color: Color, clip_id: ClipId },
    /// An instruction to render a sprite.
    Sprite(SpriteInstruction<'a>),
}

impl RenderLayer<ClientState> for InterfaceRenderer {
    type CustomIcon = ();
    type CustomInstruction<'a> = CustomInstruction<'a>;

    fn render_rectangle(
        &self,
        position: ScreenPosition,
        size: ScreenSize,
        clip: ScreenClip,
        corner_diameter: CornerDiameter,
        color: Color,
        shadow_color: Color,
        shadow_padding: ShadowPadding,
    ) {
        self.render_rectangle(position, size, clip, corner_diameter, color, shadow_color, shadow_padding);
    }

    fn render_text(
        &self,
        text: &str,
        position: ScreenPosition,
        available_width: f32,
        clip: ScreenClip,
        color: Color,
        highlight_color: Color,
        font_size: FontSize,
    ) {
        self.render_text(text, position, available_width, clip, color, highlight_color, font_size);
    }

    fn render_icon(&self, position: ScreenPosition, size: ScreenSize, clip: ScreenClip, icon: Icon<ClientState>, color: Color) {
        match icon {
            Icon::ArrowLeft => self.render_arrow_left(position, size, clip, color),
            Icon::ArrowRight => self.render_arrow_right(position, size, clip, color),
            Icon::ExpandArrow { expanded } => self.render_expand_arrow(position, size, clip, color, expanded),
            Icon::Checkbox { checked } => self.render_checkbox(position, size, clip, color, checked),
            Icon::Eye { open } => self.render_eye(position, size, clip, color, open),
            Icon::TrashCan => self.render_trash_can(position, size, clip, color),
            Icon::Custom { .. } => {}
        }
    }

    /// Each top-level window of the original client is its own texture (CDCBitmap [+0x24], 0x4D45E0), keyed with
    /// 0xFC1F unless it is in alpha mode (0x4D2980 / 0x4D29A6); the drawer composes each window's instructions so.
    fn begin_window(&self) {
        self.window.set(Some((self.instructions.borrow().len(), false)));
    }

    fn end_window(&self) {
        if let Some((first, alpha)) = self.window.take() {
            let end = self.instructions.borrow().len();
            if end > first {
                self.windows.borrow_mut().push((first..end, !alpha));
            }
        }
    }

    fn render_custom(&self, instruction: Self::CustomInstruction<'_>, clips: &[ScreenClip]) {
        match instruction {
            CustomInstruction::BitmapText {
                text,
                area,
                color,
                alignment,
                height,
                bold,
                scale,
                clip_id,
            } => {
                use crate::interface::skin::bitmap_font::{colored_chars, glyph};
                let clip = clips[clip_id.as_index()];
                let characters = colored_chars(&text, color);
                if !characters.iter().all(|(ch, _)| glyph(*ch, height, bold).is_some()) {
                    let text: String = characters.iter().map(|(ch, _)| ch).collect();
                    self.render_text(
                        &text,
                        ScreenPosition {
                            left: area.left,
                            top: area.top,
                        },
                        area.width,
                        clip,
                        color,
                        color,
                        FontSize(9.0 * scale),
                    );
                    return;
                }
                let width = characters
                    .iter()
                    .filter_map(|(ch, _)| glyph(*ch, height, bold))
                    .map(|g| f32::from(g.advance) * scale)
                    .sum::<f32>();
                let mut x = match alignment {
                    HorizontalAlignment::Left { offset, .. } => area.left + offset,
                    HorizontalAlignment::Center { offset, .. } => area.left + (area.width - width) / 2.0 + offset,
                    HorizontalAlignment::Right { offset, .. } => area.left + area.width - width - offset,
                }
                .round();
                let y = (area.top + (area.height - 12.0 * scale) / 2.0).round();
                #[cfg(feature = "mcp")]
                let first = self.instructions.borrow().len();
                // The probe reports the drawn text, without colour codes.
                #[cfg(feature = "mcp")]
                let text: String = characters.iter().map(|(ch, _)| ch).collect();
                for (character, color) in characters {
                    let Some(g) = glyph(character, height, bold) else { continue };
                    for (row, bits) in g.rows.iter().copied().enumerate() {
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
                            self.render_rectangle(
                                ScreenPosition {
                                    left: x + start as f32 * scale,
                                    top: y + row as f32 * scale,
                                },
                                ScreenSize {
                                    width: (column - start) as f32 * scale,
                                    height: scale,
                                },
                                clip,
                                CornerDiameter::uniform(0.0),
                                color,
                                Color::TRANSPARENT,
                                ShadowPadding::uniform(0.0),
                            );
                        }
                    }
                    x += f32::from(g.advance) * scale;
                }
                #[cfg(feature = "mcp")]
                {
                    let mut probe = self.probe.borrow_mut();
                    if probe.enabled {
                        probe.entries.push(TextProbeEntry {
                            text,
                            color,
                            first,
                            last: self.instructions.borrow().len(),
                        });
                    }
                }
            }
            CustomInstruction::Fill { area, color, clip_id } => {
                self.render_rectangle(
                    ScreenPosition {
                        left: area.left,
                        top: area.top,
                    },
                    ScreenSize {
                        width: area.width,
                        height: area.height,
                    },
                    clips[clip_id.as_index()],
                    CornerDiameter::uniform(0.0),
                    color,
                    Color::TRANSPARENT,
                    ShadowPadding::uniform(0.0),
                );
            }
            CustomInstruction::Sprite(SpriteInstruction {
                actions,
                sprite,
                animation_state,
                cell_frame,
                grey,
                clip_id,
                area,
                color,
                scaling,
            }) => {
                let position = ScreenPosition {
                    left: area.left + area.width / 2.0,
                    top: area.top + area.height / 2.0,
                };
                let screen_clip = clips[clip_id.as_index()];

                self.grey_sprites.set(u8::from(grey));
                match cell_frame {
                    Some((action, frame)) => self.render_cell_frame(actions, sprite, action, frame, area, screen_clip, color, scaling),
                    None => actions.render_sprite(self, sprite, animation_state, position, 0, screen_clip, color, scaling),
                }
                self.grey_sprites.set(0);
            }
            CustomInstruction::Texture(TextureInstruction {
                texture,
                clip_id,
                area,
                color,
                smooth,
                grey,
                region,
                pixel_size,
            }) => {
                let screen_clip = clips[clip_id.as_index()];

                match region {
                    TextureRegion::Stretch => {
                        let position = ScreenPosition {
                            left: area.left,
                            top: area.top,
                        };
                        let size = ScreenSize {
                            width: area.width,
                            height: area.height,
                        };

                        self.grey_sprites.set(grey);
                        self.render_sprite(texture, position, size, screen_clip, color, smooth);
                        self.grey_sprites.set(0);
                    }
                    TextureRegion::Pixels { source_x, source_y } => {
                        let extent = texture.get_size();
                        let (width, height) = (extent.width as f32 * pixel_size, extent.height as f32 * pixel_size);
                        let mut clip = screen_clip;
                        clip.combine(area_clip(area));
                        let position = ScreenPosition {
                            left: area.left - source_x * pixel_size,
                            top: area.top - source_y * pixel_size,
                        };

                        self.render_sprite(texture, position, ScreenSize { width, height }, clip, color, smooth);
                    }
                    TextureRegion::Repeat => {
                        let extent = texture.get_size();
                        let (width, height) = (extent.width as f32 * pixel_size, extent.height as f32 * pixel_size);
                        if width < 1.0 || height < 1.0 {
                            return;
                        }
                        let mut clip = screen_clip;
                        clip.combine(area_clip(area));

                        let columns = (area.width / width).ceil().max(1.0) as u32;
                        let rows = (area.height / height).ceil().max(1.0) as u32;
                        for row in 0..rows {
                            for column in 0..columns {
                                let position = ScreenPosition {
                                    left: area.left + column as f32 * width,
                                    top: area.top + row as f32 * height,
                                };

                                self.render_sprite(texture.clone(), position, ScreenSize { width, height }, clip, color, smooth);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Extension trait to make adding custom instructions to the [`Layout`]
/// seamless by mirroring its API.
pub trait LayoutExt<'a> {
    fn add_bitmap_text(&mut self, area: Area, text: &str, color: Color, alignment: HorizontalAlignment, height: u8, bold: bool, scale: f32);
    /// Add an instruction to render a texture.
    fn add_texture(&mut self, area: Area, texture: Arc<Texture>, color: Color, smooth: bool);

    /// Add a solid rectangle drawn in texture order (see [`CustomInstruction::Fill`]).
    fn add_fill(&mut self, area: Area, color: Color);

    /// Add an instruction to render a texture recoloured like the exe's bitmap mode `mode` (0x9F3A60 through 0xA8DE70):
    /// 0 grey max((r+g+b)/3, 120), 1 grey max((r+g+b)/3, 100) with red 200.
    fn add_texture_mode(&mut self, area: Area, texture: Arc<Texture>, mode: u8);

    /// Add an instruction to render a texture with a source offset or repeating (see [`TextureRegion`]).
    /// `pixel_size` is the number of interface pixels one texture pixel covers (the skin scale).
    fn add_texture_region(&mut self, area: Area, texture: Arc<Texture>, color: Color, region: TextureRegion, pixel_size: f32);

    /// Add an instruction to render a sprite.
    fn add_sprite(
        &mut self,
        area: Area,
        actions: &'a Actions,
        sprite: &'a Sprite,
        animation_state: &'a SpriteAnimationState,
        color: Color,
        scale: f32,
    );

    /// Add an instruction to render one still frame of a sprite action the way the exe's UISpriteButton draws it
    /// (see [`Actions::render_cell_frame`]).
    #[allow(clippy::too_many_arguments)]
    fn add_sprite_cell_frame(&mut self, area: Area, actions: &'a Actions, sprite: &'a Sprite, action: usize, frame: usize, color: Color, scale: f32);

    /// Add an instruction to render a sprite in grey scale like the exe's bitmap mode 0 (0x9F3A60, used by the skill
    /// tree 0xAFC5D9 for unlearned skills): every non-magenta pixel becomes max((r+g+b)/3, 120).
    fn add_sprite_greyscale(&mut self, area: Area, actions: &'a Actions, sprite: &'a Sprite, animation_state: &'a SpriteAnimationState, scale: f32);
}

/// Animation state of the still cell frames (their frame is chosen explicitly).
const STILL: SpriteAnimationState = SpriteAnimationState {
    action_base_offset: 0,
    start_time: ragnarok_packets::ClientTick(0),
    time: 0,
};

impl<'a> LayoutExt<'a> for WindowLayout<'a, ClientState> {
    fn add_bitmap_text(
        &mut self,
        area: Area,
        text: &str,
        color: Color,
        alignment: HorizontalAlignment,
        height: u8,
        bold: bool,
        scale: f32,
    ) {
        let clip_id = self.get_active_clip_id();
        let area = self.scale_area(area);
        let scale = scale * self.get_interface_scaling();
        self.add_custom_instruction(CustomInstruction::BitmapText {
            text: text.to_owned(),
            area,
            color,
            alignment,
            height,
            bold,
            scale,
            clip_id,
        });
    }
    fn add_fill(&mut self, area: Area, color: Color) {
        let clip_id = self.get_active_clip_id();
        let area = self.scale_area(area);
        self.add_custom_instruction(CustomInstruction::Fill { area, color, clip_id });
    }

    fn add_texture(&mut self, area: Area, texture: Arc<Texture>, color: Color, smooth: bool) {
        let clip_id = self.get_active_clip_id();
        let area = self.scale_area(area);

        self.add_custom_instruction(CustomInstruction::Texture(TextureInstruction {
            texture,
            clip_id,
            area,
            color,
            smooth,
            grey: 0,
            region: TextureRegion::Stretch,
            pixel_size: 1.0,
        }));
    }

    fn add_texture_mode(&mut self, area: Area, texture: Arc<Texture>, mode: u8) {
        let clip_id = self.get_active_clip_id();
        let area = self.scale_area(area);

        self.add_custom_instruction(CustomInstruction::Texture(TextureInstruction {
            texture,
            clip_id,
            area,
            color: Color::WHITE,
            smooth: false,
            grey: mode + 1,
            region: TextureRegion::Stretch,
            pixel_size: 1.0,
        }));
    }

    fn add_texture_region(&mut self, area: Area, texture: Arc<Texture>, color: Color, region: TextureRegion, pixel_size: f32) {
        let clip_id = self.get_active_clip_id();
        let pixel_size = pixel_size * self.get_interface_scaling();
        let area = self.scale_area(area);

        self.add_custom_instruction(CustomInstruction::Texture(TextureInstruction {
            texture,
            clip_id,
            area,
            color,
            smooth: false,
            grey: 0,
            region,
            pixel_size,
        }));
    }

    fn add_sprite(
        &mut self,
        area: Area,
        actions: &'a Actions,
        sprite: &'a Sprite,
        animation_state: &'a SpriteAnimationState,
        color: Color,
        scale: f32,
    ) {
        let clip_id = self.get_active_clip_id();
        let area = self.scale_area(area);
        let scaling = scale * self.get_interface_scaling();

        self.add_custom_instruction(CustomInstruction::Sprite(SpriteInstruction {
            actions,
            sprite,
            animation_state,
            cell_frame: None,
            grey: false,
            clip_id,
            area,
            color,
            scaling,
        }));
    }

    fn add_sprite_cell_frame(&mut self, area: Area, actions: &'a Actions, sprite: &'a Sprite, action: usize, frame: usize, color: Color, scale: f32) {
        let clip_id = self.get_active_clip_id();
        let area = self.scale_area(area);
        let scaling = scale * self.get_interface_scaling();

        self.add_custom_instruction(CustomInstruction::Sprite(SpriteInstruction {
            actions,
            sprite,
            animation_state: &STILL,
            cell_frame: Some((action, frame)),
            grey: false,
            clip_id,
            area,
            color,
            scaling,
        }));
    }

    fn add_sprite_greyscale(&mut self, area: Area, actions: &'a Actions, sprite: &'a Sprite, animation_state: &'a SpriteAnimationState, scale: f32) {
        let clip_id = self.get_active_clip_id();
        let area = self.scale_area(area);
        let scaling = scale * self.get_interface_scaling();

        self.add_custom_instruction(CustomInstruction::Sprite(SpriteInstruction {
            actions,
            sprite,
            animation_state,
            cell_frame: None,
            grey: true,
            clip_id,
            area,
            color: Color::WHITE,
            scaling,
        }));
    }
}
