//! The roulette window (UIRouletteWnd, OnCreate 0xAD61C0, OnDraw 0xAD66C0, button layout 0xAD7150). The frame is 0x57AF70 with
//! close flag 1 and the title msg 0xA51; `basic_interface\roullette\roulletteBG.bmp` (640 x 480) is drawn at (0, 0x11).
//!
//! OnCreate: three 25 x 12 text fields show the coin counts "%d" at (0x23F, 0x86) bronze ([session + 0x26C]), (0x23F, 0xDA)
//! silver (+0x270) and (0x23F, 0x12E) gold (+0x274) (0xAD658C..0xAD66A1); the start button (`StartRoullette_a / _b`, 99 x 99)
//! is moved to (0x153, 0x18E) by 0xAD7150 while the stage ([+0x14]) is not 6 and the player has a gold coin, 10 silver or 10
//! bronze coins (0xAD7166..0xAD7199), and the get-prize button (`GetWinPrize_a / _b`, 99 x 99) to (0xCB, 0x18E) while a prize
//! is waiting ([+0x278] == 1, 0xAD71BD..0xAD71FE). OnDraw: the stage arrow (`stageArrow.bmp`, 28 x 31) at (0x1E2, 0x158 - 40 *
//! stage) (0xAD67CF..0xAD67E4); the prize icon of row r, position p at ((r + p) * 36 + 0x9F, 0x158 - 40 * r) (0xAD6810..0xAD6854);
//! the bonus icon at (0xBD, 0x91) when [+0x294] != 0 and the last prize at (0x3C, 0x87) when [+0x37C] != 0 (0xAD68E9 / 0xAD6911).
//!
//! Unproven (not decoded or not implemented): the item icons of the prize cells (0xA4B750 draws the item sprite, it needs the
//! async item sprite load), the bonus / last-prize icons, the SPR / ACT animations of the buttons (`roullette\Start.spr` ...), the
//! alignment and colour of the three text fields (0x537E20 with 0, 0, 0) and the meaning of the flags [+0x10] / [+0x279] that
//! gate the stage arrow (0xAD6797..0xAD67AF): the arrow is drawn while the window is open.

use korangar_interface::layout::WindowLayout;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::RouletteInput;
use crate::features::cash_shop::windows::{Align, put};
use crate::features::party::windows::widgets::{Clicks, image_button};
use crate::features::party::windows::{Body, Draw, Origin, TITLE, party_window};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::components::draw;
use crate::interface::skin::selectors;
use crate::interface::skin::selectors::Design;
use crate::interface::windows::WindowClass;
use crate::renderer::{LayoutExt, TextureRegion};
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

const DESIGN: Design = (640.0, 497.0);
const ROULETTE_FRAME: u32 = 2305;

struct Roulette;

impl Draw for Roulette {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let roulette_path = client_state().roulette();
        let roulette = state.get(&roulette_path);
        draw(layout, "roul_bg", origin.at(0.0, TITLE, 640.0, 480.0), TextureRegion::Pixels { source_x: 0.0, source_y: 0.0 });

        // The coin counts (0xAD658C..0xAD66A1).
        for (y, count) in [(134.0, roulette.bronze), (218.0, roulette.silver), (302.0, roulette.gold)] {
            put(layout, origin, 575.0, y, Align::Left, &count.to_string(), Color::BLACK, 12, false);
        }

        // The prize icons (0xAD6810..0xAD6854, 0xA4B750): row r, position p at ((r + p) * 36 + 0x9F, 0x158 - 40 r); the bonus icon
        // (0xAD68E9) at (0xBD, 0x91) while a prize waits.
        let shop_path = client_state().cash_shop();
        let shop = state.get(&shop_path);
        for (row, position, item_id, _count) in &roulette.prizes {
            if let Some(texture) = shop.icon(*item_id) {
                let area = origin.at(f32::from(row + position) * 36.0 + 159.0, 344.0 - 40.0 * f32::from(*row), 24.0, 24.0);
                layout.add_texture(area, texture.clone(), Color::WHITE, false);
            }
        }
        if roulette.bonus_item_id != 0 && let Some(texture) = shop.icon(roulette.bonus_item_id) {
            layout.add_texture(origin.at(189.0, 145.0, 24.0, 24.0), texture.clone(), Color::WHITE, false);
        }

        // The stage arrow (0xAD67CF).
        draw(layout, "roul_arrow", origin.at(482.0, 344.0 - 40.0 * f32::from(roulette.step), 28.0, 31.0), TextureRegion::Pixels { source_x: 0.0, source_y: 0.0 });

        // The buttons (0xAD7150).
        let coins = roulette.gold > 0 || roulette.silver >= 10 || roulette.bronze >= 10;
        if roulette.step != 6 && coins {
            image_button(layout, origin, clicks, "roul_start", (339.0, 398.0, 99.0, 99.0), InputEvent::Roulette(RouletteInput::Spin));
        }
        if matches!(roulette.last_spin, Some(0 | 3)) && roulette.last_claim != Some(0) {
            image_button(layout, origin, clicks, "roul_prize", (203.0, 398.0, 99.0, 99.0), InputEvent::Roulette(RouletteInput::Claim));
        }
    }
}

/// The roulette window. `title`: msgstringtable 0xA51.
pub struct RouletteWindow {
    pub title: String,
}

impl CustomWindow<ClientState> for RouletteWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Roulette)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let title = self.title;
        let body = Body::new(Roulette);
        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, body),),
        };
        party_window!(title, Self::window_class(), ROULETTE_FRAME, DESIGN, true, (elements,))
    }
}