//! The shop signs above vending players (`UIMerchantShopTitleWnd`, vtable 0xD17EE4, created by actor SendMsg 0x37 at
//! 0x7543AD): 140 x 34, moved every frame to (screen x - 70, screen y - [actor + 0x5C] * zoom - 34) (0x74DAB9). OnDraw
//! 0x52DAE0: colour key 0xA8D880(0xFFFF00FF), the chamfered box 0xA8E3F0 (0, 0, w, h - 6) in white (0x7DFAFF for
//! [0x113946C]) (0x52DB18), the 1 px chamfered outline 0xA8E0A0 (2, 2, w - 4, h - 10) in 0xC3C3C3 (0x52DB36),
//! shop.bmp / buyingshop.bmp at (3, 3); OnCreate 0x52B880: the text static (w - 34) x 15 at (31, 8) in font height 12.

use super::state::VendingState;
use crate::Client;
use crate::features::cart::windows::{chamfer_box, chamfer_outline};
use crate::graphics::{Color, ScreenPosition, ScreenSize};
use crate::interface::skin::bitmap_font::glyph;
use crate::renderer::GameInterfaceRenderer;
use crate::state::{ClientStatePathExt, client_state};
use crate::Entity;
use crate::world::Camera;

pub const SIGN_SIZE: (f32, f32) = (140.0, 34.0);
/// Bitmap font height of the exe's height 12 text.
const FONT: u8 = 9;

/// The sign box of an actor whose screen position is (`x`, `y`) (feet) and whose head is `head` pixels above:
/// Move([+0xAC] - 70, trunc([+0xB0] - head - 17 - 17)) (0x74DAB9, 17.0 at 0xD164F4).
pub(crate) fn sign_area(x: f32, y: f32, head: f32) -> [f32; 4] {
    [x.trunc() - SIGN_SIZE.0 / 2.0, (y - head - 17.0 - 17.0).trunc(), SIGN_SIZE.0, SIGN_SIZE.1]
}

/// The head term [actor + 0x5C] * [0x111F37C] of 0x74DAB9 in pixels. [actor + 0x5C] = [view + 0] * oow / 7.0
/// (0x4EB130, 7.0 at 0xD13C64) * the size scale / 1.34 (0xE93F8C), where [view + 0] * oow (0x4EB970: oow = 1 / view z)
/// is the pixels per world unit at the actor's depth; [0x111F37C] = trunc(window height * 81 / 480)
/// (0x74DC29..0x74DC4C).
pub(crate) fn head_pixels(pixels_per_unit: f32, size_scale: f32, window_height: f32) -> f32 {
    pixels_per_unit / 7.0 * size_scale / 1.34 * (window_height * 81.0 / 480.0).trunc()
}

/// The size scale in [actor + 0x5C]. The PC render 0x832DF0 (CPc / CPlayer vtable slot 3) runs 0x74F960 only when
/// [actor + 0x454] != 0 (`size_path`; set to 0xF by the CGrannyPc ctor 0x82E350 only, 0 by CPc 0x82E5E0 and CPlayer
/// 0x831F80); otherwise 0x8341A0 -> 0x90F850 stores [actor + 0x5C] = 0x4EB130 / 1.34 with no size term (0x90FA21..
/// 0x90FA41). 0x74F960 (base 0.0 from 0x832F6B): + [0x96B6C0(AID [actor + 0x110], EFST 0x946) + 0x48] when present
/// (0x74FB6A..0x74FB82; set by 0xA121F0 to val * 0.01 (0xD13D38)), + 0x923E60(job [actor + 0x10C]) when 0x923EA0
/// (ChampionMonsterMgr MonsterSize of System\monster_size_effect_EN.lub, fadd at 0x74FBB0); a sum of 0 multiplies nothing
/// (0x74FBCB..0x74FBE9).
pub(crate) fn size_scale(size_path: bool, efst_2374: Option<i32>, monster_size: Option<f32>) -> f32 {
    if !size_path {
        return 1.0;
    }
    let sum = efst_2374.map_or(0.0, |value| value as f32 * 0.01) + monster_size.unwrap_or(0.0);
    if sum == 0.0 { 1.0 } else { sum }
}

/// The text of a sign (SendMsg 0x22 0x534B50): cut at the first line break.
pub(crate) fn sign_text(text: &str) -> &str {
    text.split(['\r', '\n']).next().unwrap_or_default()
}

/// The sign of `account_id` under (`x`, `y`), last frame's boxes.
pub(crate) fn hit(vending: &VendingState, x: f32, y: f32) -> Option<(u32, bool)> {
    vending
        .sign_hits
        .borrow()
        .iter()
        .rev()
        .find(|(_, _, [left, top, width, height], _)| x >= *left && x < left + width && y >= *top && y < top + height)
        .map(|(account_id, buying, ..)| (*account_id, *buying))
}

impl Client {
    /// Loads shop.bmp and buyingshop.bmp once (`유저인터페이스\` of the exe strings 0x917218 / 0x9171F8).
    pub(crate) fn vending_load_sign_bitmaps(&mut self) {
        if self.client_state.follow(client_state().vending()).sign_bitmaps.is_some() {
            return;
        }
        let load = |name: &str| {
            self.texture_loader
                .load_texture_data(&format!("유저인터페이스\\{name}"), false)
                .map(|(image, _)| (image.width(), image.height(), image.into_raw()))
                .unwrap_or((0, 0, Vec::new()))
        };
        let bitmaps = [load("shop.bmp"), load("buyingshop.bmp")];
        self.client_state.follow_mut(client_state().vending()).sign_bitmaps = Some(bitmaps);
    }
}

/// Draws every sign whose actor is in view and remembers the boxes for the click test.
pub fn render_signs(vending: &VendingState, entities: &[Entity], renderer: &GameInterfaceRenderer, camera: &dyn Camera, window_size: ScreenSize, scale: f32) {
    let mut hits = vending.sign_hits.borrow_mut();
    hits.clear();
    // /showshop off ([0xEEBFA8] 0, 0x643EF0) hides every sign; new ones are created hidden (0x75447F).
    if vending.hide_signs {
        return;
    }
    let (_, projection) = camera.view_projection_matrices();
    for sign in &vending.signs {
        let Some(entity) = entities.iter().find(|entity| entity.get_entity_id().0 == sign.account_id) else {
            continue;
        };
        let clip = camera.view_projection_matrix() * entity.get_position().to_homogeneous();
        let screen = camera.clip_to_screen_space(clip);
        // [view + 0] * oow: the projection's x scale over the depth, in pixels (NDC to window: width / 2).
        let pixels_per_unit = projection.x.x * window_size.width / 2.0 / clip.w;
        // Sign actors are players (0x0131 / 0x0814 -> actor message 0x37): CPc / CPlayer, [actor + 0x454] = 0.
        let size = size_scale(false, None, None);
        let head = head_pixels(pixels_per_unit, size, window_size.height) / scale;
        let (x, y) = (screen.x * window_size.width / scale, screen.y * window_size.height / scale);
        let [left, top, width, height] = sign_area(x, y, head);
        hits.push((
            sign.account_id,
            sign.buying,
            [left * scale, top * scale, width * scale, height * scale],
            [x, y, head, pixels_per_unit, size, window_size.height, scale],
        ));
        let rect = |x: f32, y: f32, w: f32, h: f32, color: Color| {
            renderer.render_rectangle(
                ScreenPosition {
                    left: (left + x) * scale,
                    top: (top + y) * scale,
                },
                ScreenSize {
                    width: w * scale,
                    height: h * scale,
                },
                color,
            );
        };
        // 0x52DAE0: the box is 0x7DFAFF for the AID selected in the store search ([0x113946C]), else white.
        let frame = match vending.search_selected == Some(sign.account_id) {
            true => Color::rgb_u8(0xFF, 0xFA, 0x7D),
            false => Color::WHITE,
        };
        for (x, y, w, h) in chamfer_box(0.0, 0.0, width, height - 6.0) {
            rect(x, y, w, h, frame);
        }
        for (x, y, w, h) in chamfer_outline(2.0, 2.0, width - 4.0, height - 10.0) {
            rect(x, y, w, h, Color::rgb_u8(0xC3, 0xC3, 0xC3));
        }
        if let Some(bitmaps) = &vending.sign_bitmaps {
            let (bitmap_width, _, rgba) = &bitmaps[usize::from(sign.buying)];
            for (index, pixel) in rgba.chunks_exact(4).enumerate() {
                if pixel[3] == 0 || *bitmap_width == 0 {
                    continue;
                }
                let (x, y) = ((index as u32 % bitmap_width) as f32, (index as u32 / bitmap_width) as f32);
                rect(3.0 + x, 3.0 + y, 1.0, 1.0, Color::rgb_u8(pixel[0], pixel[1], pixel[2]));
            }
        }
        let mut x = 31.0;
        for character in sign_text(&sign.text).chars() {
            let Some(glyph) = glyph(character, FONT, false) else { continue };
            if x + f32::from(glyph.advance) > width - 3.0 {
                break;
            }
            for (row, bits) in glyph.rows.iter().copied().enumerate() {
                for column in 0..16 {
                    if bits & (1 << column) != 0 {
                        rect(x + column as f32, 8.0 + row as f32, 1.0, 1.0, Color::BLACK);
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
        assert_eq!(sign_area(400.0, 300.0, 50.0), [330.0, 216.0, 140.0, 34.0]);
        assert_eq!(sign_area(400.7, 300.0, 50.5), [330.0, 215.0, 140.0, 34.0]);
        // 600 px high: trunc(101.25) = 101; 9.38 px per unit / 7 / 1.34 = 1.0.
        assert!((head_pixels(9.38, 1.0, 600.0) - 101.0).abs() < 0.01);
        assert_eq!(sign_text("Shop\r\nsecond"), "Shop");
    }

    /// Real data: the vending Merchant (job 5) is a CPc, so no size term; job 5 is no key of monster_size_effect_EN.lub
    /// (615 entries, ids 1039..23000) either. On the 0x74F960 path: mob 2603 MonsterSize 1.2, mob 3809 0.5, an EFST
    /// 0x946 value 150 adds 1.5, and nothing at all leaves the factor out (sum 0).
    #[test]
    fn sign_size_scale() {
        assert_eq!(size_scale(false, Some(150), Some(1.2)), 1.0);
        assert_eq!(size_scale(true, None, Some(1.2)), 1.2);
        assert_eq!(size_scale(true, None, Some(0.5)), 0.5);
        assert!((size_scale(true, Some(150), Some(1.2)) - 2.7).abs() < 1e-6);
        assert_eq!(size_scale(true, None, None), 1.0);
        // 600 px high, 9.38 px per unit: 101 for a player, 121.2 at MonsterSize 1.2.
        assert!((head_pixels(9.38, size_scale(true, None, Some(1.2)), 600.0) - 121.2).abs() < 0.01);
    }

    /// 0x52DAE0 on the 140 x 34 sign: the white chamfered box (0, 0, 140, 28), then the 1 px C3C3C3 chamfered outline
    /// (2, 2, 136, 24); the inside stays white.
    #[test]
    fn sign_body_pixels() {
        let (white, grey) = (1u8, 2u8);
        let mut pixels = vec![[0u8; 140]; 34];
        let boxes = chamfer_box(0.0, 0.0, 140.0, 28.0).map(|r| (r, white));
        for ((x, y, w, h), color) in boxes.chain(chamfer_outline(2.0, 2.0, 136.0, 24.0).into_iter().map(|r| (r, grey))) {
            for row in y as usize..(y + h) as usize {
                for column in x as usize..(x + w) as usize {
                    pixels[row][column] = color;
                }
            }
        }
        let at = |x: usize, y: usize| pixels[y][x];
        assert_eq!([at(70, 22), at(120, 14), at(2, 14), at(137, 14), at(70, 2), at(70, 25)], [white, white, grey, grey, grey, grey]);
        assert_eq!([at(0, 0), at(1, 0), at(0, 2), at(1, 1), at(139, 27), at(138, 27)], [0, 0, 0, white, 0, 0]);
        assert_eq!([at(2, 2), at(3, 3), at(4, 3), at(3, 4), at(137, 25), at(136, 24), at(135, 24)], [white, grey, grey, grey, white, grey, grey]);
        assert_eq!([at(1, 14), at(138, 14), at(70, 27), at(70, 28)], [white, white, white, 0]);
    }
}
