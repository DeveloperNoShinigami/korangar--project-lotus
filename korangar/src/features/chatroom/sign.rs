//! The room signs over their owners (sign window vtable 0xD17E20, created by actor msg 0x20 at 0x7544A0): 140 x 34 at
//! (screen x - 70, screen y - 110 * H / 480). OnDraw 0x52D0F0 on a magenta (transparent) window: sysbox_lu at (0, 0),
//! sysbox_ru at (w - 14, 0), sysbox_mu from x 12 every 12 px (ceil((w - 24) / 12) tiles, over ru), the same row with
//! ld / rd / md at y h - 14 - 6, sysbox_arr_l at (w / 2 - 7, h - 14), chat_open (type != 0) or chat_close (type 0) at
//! (3, 3); OnCreate 0x52B720: the text static (106 x 15) at (31, 8) in height 12, colour 0. The sign of the room the
//! client is in is hidden (0x00DB).

use super::state::ChatroomState;
use super::sign_text;
use crate::Client;
use crate::Entity;
use crate::graphics::{Color, ScreenPosition, ScreenSize};
use crate::interface::skin::bitmap_font::glyph;
use crate::renderer::GameInterfaceRenderer;
use crate::state::{ClientStatePathExt, client_state};
use crate::world::Camera;

pub const SIGN_SIZE: (f32, f32) = (140.0, 34.0);
/// Bitmap font height of the exe's height 12 text.
const FONT: u8 = 9;
/// The bitmaps of [`ChatroomState::sign_bitmaps`], in this order.
const BITMAPS: [&str; 9] = [
    "sysbox_lu", "sysbox_ru", "sysbox_mu", "sysbox_ld", "sysbox_rd", "sysbox_md", "sysbox_arr_l", "chat_open", "chat_close",
];

/// How far the sign sits above its owner in a window `height` pixels high (0x7544A0: 110 * H / 480).
pub(crate) fn sign_lift(height: f32) -> f32 {
    (110.0 * height / 480.0).floor()
}

/// The sign box (interface units) whose owner is at (`x`, `y`) less the lift.
pub(crate) fn sign_area(x: f32, y: f32) -> [f32; 4] {
    [(x - SIGN_SIZE.0 / 2.0).floor(), y.floor(), SIGN_SIZE.0, SIGN_SIZE.1]
}

/// The (x, y, bitmap index) of every piece of 0x52D0F0 for a sign of width `w`, height `h` and room type `kind`.
pub(crate) fn sign_pieces(w: f32, h: f32, kind: u8) -> Vec<(f32, f32, usize)> {
    let tiles = ((w - 24.0) / 12.0).ceil().max(0.0) as usize;
    let bottom = h - 14.0 - 6.0;
    let mut pieces = vec![(0.0, 0.0, 0), (w - 14.0, 0.0, 1)];
    pieces.extend((0..tiles).map(|tile| (12.0 + 12.0 * tile as f32, 0.0, 2)));
    pieces.extend([(0.0, bottom, 3), (w - 14.0, bottom, 4)]);
    pieces.extend((0..tiles).map(|tile| (12.0 + 12.0 * tile as f32, bottom, 5)));
    pieces.push(((w / 2.0).floor() - 7.0, h - 14.0, 6));
    pieces.push((3.0, 3.0, if kind == 0 { 8 } else { 7 }));
    pieces
}

/// The room under (`x`, `y`) (screen pixels, last frame's boxes): (room id, type).
pub fn hit(room: &ChatroomState, x: f32, y: f32) -> Option<(u32, u8)> {
    room.sign_hits
        .borrow()
        .iter()
        .rev()
        .find(|(_, _, [left, top, width, height])| x >= *left && x < left + width && y >= *top && y < top + height)
        .map(|(room_id, kind, _)| (*room_id, *kind))
}

impl Client {
    /// Loads the sign bitmaps once (`유저인터페이스\` names of 0x52D0F0).
    pub(crate) fn room_load_sign_bitmaps(&mut self) {
        if self.client_state.follow(client_state().chatroom()).sign_bitmaps.is_some() {
            return;
        }
        let bitmaps = BITMAPS
            .iter()
            .map(|name| {
                self.texture_loader
                    .load_texture_data(&format!("유저인터페이스\\{name}.bmp"), false)
                    .map(|(image, _)| (image.width(), image.into_raw()))
                    .unwrap_or((0, Vec::new()))
            })
            .collect();
        self.client_state.follow_mut(client_state().chatroom()).sign_bitmaps = Some(bitmaps);
    }
}

/// Draws every sign whose owner is in view (but the own room's) and remembers the boxes for the click test.
pub fn render_signs(room: &ChatroomState, entities: &[Entity], renderer: &GameInterfaceRenderer, camera: &dyn Camera, window_size: ScreenSize, scale: f32) {
    let mut hits = room.sign_hits.borrow_mut();
    hits.clear();
    let Some(bitmaps) = &room.sign_bitmaps else { return };
    let current = room.current.as_ref().map(|current| current.room_id);
    for sign in &room.signs {
        if current == Some(sign.room_id) {
            continue;
        }
        let Some(entity) = entities.iter().find(|entity| entity.get_entity_id().0 == sign.owner_id) else {
            continue;
        };
        let clip = camera.view_projection_matrix() * entity.get_position().to_homogeneous();
        let screen = camera.clip_to_screen_space(clip);
        let lift = sign_lift(window_size.height);
        let [left, top, width, height] = sign_area(screen.x * window_size.width / scale, (screen.y * window_size.height - lift) / scale);
        hits.push((sign.room_id, sign.kind, [left * scale, top * scale, width * scale, height * scale]));
        let pixel = |x: f32, y: f32, color: Color| {
            renderer.render_rectangle(
                ScreenPosition {
                    left: (left + x) * scale,
                    top: (top + y) * scale,
                },
                ScreenSize {
                    width: scale,
                    height: scale,
                },
                color,
            );
        };
        for (x, y, index) in sign_pieces(width, height, sign.kind) {
            let (bitmap_width, rgba) = &bitmaps[index];
            if *bitmap_width == 0 {
                continue;
            }
            for (offset, rgba) in rgba.chunks_exact(4).enumerate() {
                let (column, row) = ((offset as u32 % bitmap_width) as f32, (offset as u32 / bitmap_width) as f32);
                if rgba[3] == 0 || x + column >= width || y + row >= height {
                    continue;
                }
                pixel(x + column, y + row, Color::rgb_u8(rgba[0], rgba[1], rgba[2]));
            }
        }
        let mut x = 31.0;
        for character in sign_text(sign).chars() {
            let Some(glyph) = glyph(character, FONT, false) else { continue };
            if x + f32::from(glyph.advance) > 31.0 + 106.0 {
                break;
            }
            for (row, bits) in glyph.rows.iter().copied().enumerate() {
                for column in 0..16 {
                    if bits & (1 << column) != 0 {
                        pixel(x + column as f32, 8.0 + row as f32, Color::BLACK);
                    }
                }
            }
            x += f32::from(glyph.advance);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_geometry() {
        // 600 high: lifted floor(110 * 600 / 480) = 137.
        assert_eq!(sign_lift(600.0), 137.0);
        assert_eq!(sign_area(400.0, 300.0 - 137.0), [330.0, 163.0, 140.0, 34.0]);
        let pieces = sign_pieces(140.0, 34.0, 1);
        // ceil(116 / 12) = 10 top tiles from x 12 to 120, the bottom row at y 14, the arrow at (63, 20).
        assert_eq!(pieces.iter().filter(|piece| piece.2 == 2).count(), 10);
        assert!(pieces.contains(&(120.0, 0.0, 2)));
        assert!(pieces.contains(&(0.0, 14.0, 3)));
        assert!(pieces.contains(&(63.0, 20.0, 6)));
        assert_eq!(pieces.last(), Some(&(3.0, 3.0, 7)));
        assert_eq!(sign_pieces(140.0, 34.0, 0).last(), Some(&(3.0, 3.0, 8)));
    }
}
