//! Status icon column of the original client (R5): the own character's active statuses as their
//! `data\texture\effect\*.tga` icons in a column below the minimap, with the `stateiconinfo.lub` tooltip on hover.
//! Not a window in the original client either (no UIWindow id), so it is drawn straight into the interface layer.

use std::cell::RefCell;
use std::sync::Arc;

use hashbrown::HashMap;
use korangar_interface::application::Clip;

use crate::features::status::EntityStatus;
use crate::graphics::{Color, CornerDiameter, ScreenClip, ScreenPosition, ScreenSize, ShadowPadding, Texture};
use crate::loaders::{FontSize, ImageType, OverflowBehavior, TextureLoader};
use crate::renderer::{InterfaceRenderer, SpriteRenderer};
use crate::world::{Library, StateIcon};

/// Icon size and column origin, measured on the original 1152x864 capture (social-80): icon at (1104, 169), so the
/// column's right edge is 16 px from the screen edge.
pub const ICON_SIZE: f32 = 32.0;
pub const COLUMN_RIGHT: f32 = 16.0;
pub const COLUMN_TOP: f32 = 169.0;
/// Remaining-time clock hand: 1 px semi-transparent white line from the icon centre (social-80: x=1120, y=169..184 at 12 o'clock).
const CLOCK_HAND: Color = Color::rgba_u8(255, 255, 255, 128);
const TOOLTIP_FONT: f32 = 11.0;
const TOOLTIP_PADDING: f32 = 4.0;
const TOOLTIP_GAP: f32 = 1.0;

thread_local! {
    static ICONS: RefCell<HashMap<String, Option<Arc<Texture>>>> = RefCell::new(HashMap::new());
}

fn icon_texture(texture_loader: &TextureLoader, image: &str) -> Option<Arc<Texture>> {
    ICONS.with(|icons| {
        icons
            .borrow_mut()
            .entry(image.to_owned())
            .or_insert_with(|| texture_loader.get_or_load(&format!("effect\\{image}"), ImageType::Color).ok())
            .clone()
    })
}

/// Remaining time as the tooltip shows it.
fn remaining_text(ms: u32) -> String {
    let seconds = ms.div_ceil(1000);
    match (seconds / 3600, seconds / 60 % 60, seconds % 60) {
        (0, 0, s) => format!("{s} sec"),
        (0, m, s) => format!("{m} min {s} sec"),
        (h, m, _) => format!("{h} hour {m} min"),
    }
}

/// Draws the icon column of `status` (the own entity) and the tooltip of the hovered icon.
pub fn render_status_icons(
    renderer: &InterfaceRenderer,
    texture_loader: &TextureLoader,
    library: &Library,
    status: Option<&EntityStatus>,
    screen_size: ScreenSize,
    mouse: ScreenPosition,
) {
    let Some(status) = status else { return };

    let mut icons: Vec<(&StateIcon, Option<u32>, u32, usize)> = status
        .effects
        .iter()
        .enumerate()
        .map(|(order, effect)| (library.get::<StateIcon>(effect.index), effect.remaining_now(), effect.duration_ms, order))
        .filter(|(icon, ..)| !icon.image.is_empty())
        .collect();
    icons.sort_by_key(|(icon, _, _, order)| (icon.priority, *order));

    // Icons that do not fit above the screen bottom wrap into the next column to the left.
    let per_column = (((screen_size.height - COLUMN_TOP) / ICON_SIZE).floor() as usize).max(1);
    let mut hovered = None;
    for (slot, (icon, remaining, duration, _)) in icons.iter().enumerate() {
        let Some(texture) = icon_texture(texture_loader, &icon.image) else { continue };
        let position = ScreenPosition {
            left: screen_size.width - COLUMN_RIGHT - ICON_SIZE * (1 + slot / per_column) as f32,
            top: COLUMN_TOP + (slot % per_column) as f32 * ICON_SIZE,
        };
        let size = ScreenSize {
            width: ICON_SIZE,
            height: ICON_SIZE,
        };
        renderer.render_sprite(texture, position, size, ScreenClip::unbound(), Color::WHITE, false);
        if let (Some(remaining), true) = (remaining, *duration > 0) {
            render_clock_hand(renderer, position, 1.0 - (*remaining as f32 / *duration as f32).clamp(0.0, 1.0));
        }

        if (position.left..position.left + ICON_SIZE).contains(&mouse.left) && (position.top..position.top + ICON_SIZE).contains(&mouse.top) {
            hovered = Some((*icon, *remaining, position));
        }
    }

    if let Some((icon, remaining, position)) = hovered {
        render_tooltip(renderer, icon, remaining, position);
    }
}

/// Hand from the icon centre towards the elapsed fraction of the duration, clockwise from 12 o'clock.
fn render_clock_hand(renderer: &InterfaceRenderer, icon: ScreenPosition, elapsed: f32) {
    let angle = elapsed * std::f32::consts::TAU;
    let (centre_left, centre_top) = (icon.left + ICON_SIZE / 2.0, icon.top + ICON_SIZE / 2.0);
    for step in 1..=(ICON_SIZE / 2.0) as i32 {
        let left = (centre_left + angle.sin() * step as f32).floor();
        let top = (centre_top - angle.cos() * step as f32).floor();
        pixel(renderer, left, top, 1.0, 1.0, CLOCK_HAND);
    }
}

fn pixel(renderer: &InterfaceRenderer, left: f32, top: f32, width: f32, height: f32, color: Color) {
    renderer.render_rectangle(
        ScreenPosition { left, top },
        ScreenSize { width, height },
        ScreenClip::unbound(),
        CornerDiameter::default(),
        color,
        Color::TRANSPARENT,
        ShadowPadding::default(),
    )
}

fn render_tooltip(renderer: &InterfaceRenderer, icon: &StateIcon, remaining: Option<u32>, icon_position: ScreenPosition) {
    let lines: Vec<(String, Color)> = icon
        .description
        .iter()
        .enumerate()
        .map(|(index, (text, color))| {
            let text = match (remaining, index + 1 == icon.time_line as usize) {
                (Some(ms), true) => text.replace("%s", &remaining_text(ms)),
                _ => text.replace("%s", ""),
            };
            let color = color.map_or(Color::WHITE, |[r, g, b]| Color::rgb_u8(r, g, b));
            (text, color)
        })
        .collect();
    if lines.is_empty() {
        return;
    }

    let font_size = FontSize(TOOLTIP_FONT);
    let sizes: Vec<ScreenSize> = lines
        .iter()
        .map(|(text, color)| renderer.get_text_dimensions(text, *color, *color, font_size, f32::MAX, OverflowBehavior::Shrink).0)
        .collect();
    let width = sizes.iter().map(|size| size.width).fold(0.0, f32::max) + TOOLTIP_PADDING * 2.0;
    let height = sizes.iter().map(|size| size.height).sum::<f32>() + TOOLTIP_PADDING * 2.0;
    let position = ScreenPosition {
        left: icon_position.left - TOOLTIP_GAP - width,
        top: icon_position.top,
    };

    // ui-reference: rgba(0,0,0,.5) body inside a 1 px #c6c6c6 border with radius 3 corners. Outer box includes the
    // border; each corner arc is the pixels (0,2), (1,1), (2,0) and the body is cut to stay inside them.
    let (x, y, w, h) = (position.left - 1.0, position.top - 1.0, width + 2.0, height + 2.0);
    let edge = Color::rgb_u8(198, 198, 198);
    let body = Color::rgba_u8(0, 0, 0, 128);
    pixel(renderer, x + 1.0, y + 2.0, w - 2.0, h - 4.0, body);
    pixel(renderer, x + 2.0, y + 1.0, w - 4.0, 1.0, body);
    pixel(renderer, x + 2.0, y + h - 2.0, w - 4.0, 1.0, body);
    pixel(renderer, x + 3.0, y, w - 6.0, 1.0, edge);
    pixel(renderer, x + 3.0, y + h - 1.0, w - 6.0, 1.0, edge);
    pixel(renderer, x, y + 3.0, 1.0, h - 6.0, edge);
    pixel(renderer, x + w - 1.0, y + 3.0, 1.0, h - 6.0, edge);
    for (dx, dy) in [(0.0, 2.0), (1.0, 1.0), (2.0, 0.0)] {
        pixel(renderer, x + dx, y + dy, 1.0, 1.0, edge);
        pixel(renderer, x + w - 1.0 - dx, y + dy, 1.0, 1.0, edge);
        pixel(renderer, x + dx, y + h - 1.0 - dy, 1.0, 1.0, edge);
        pixel(renderer, x + w - 1.0 - dx, y + h - 1.0 - dy, 1.0, 1.0, edge);
    }
    let mut top = position.top + TOOLTIP_PADDING;
    for ((text, color), line_size) in lines.iter().zip(&sizes) {
        renderer.render_text(
            text,
            ScreenPosition {
                left: position.left + TOOLTIP_PADDING,
                top,
            },
            f32::MAX,
            ScreenClip::unbound(),
            *color,
            *color,
            font_size,
        );
        top += line_size.height;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn remaining_text() {
        assert_eq!(super::remaining_text(59_001), "1 min 0 sec");
        assert_eq!(super::remaining_text(5_000), "5 sec");
        assert_eq!(super::remaining_text(3_661_000), "1 hour 1 min");
    }
}
