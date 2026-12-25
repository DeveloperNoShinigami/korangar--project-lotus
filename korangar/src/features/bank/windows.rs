//! UIBank_NewWnd (window id 0x113, kro_c1.exe ctor 0xA46D10, `Create(0x118, 0x99)` = 280 x 153 at 0x63A4C4, centred by
//! `Move(W/2 - 140, H/2 - 77)` at 0x63A4D9-0x63A51C). OnCreate 0xA4E6D0 creates the buttons (0x578750: id, x, y, image,
//! text), OnDraw 0xA55980 draws the background and the texts.

use korangar_interface::layout::WindowLayout;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::BankInput;
use super::state::BankStatePathExt;
use crate::features::items::windows::thousands;
use crate::features::party::windows::widgets::{Clicks, image_button};
use crate::features::party::windows::{Body, Draw, Origin, TITLE, edit_box, fill, party_window, text, text_width};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::components::{ORIGIN, draw};
use crate::interface::skin::selectors;
use crate::interface::skin::selectors::Design;
use crate::interface::windows::WindowClass;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state, this_player};

/// 0x63A4C9 / 0x63A4C4.
const DESIGN: Design = (280.0, 153.0);
/// `original.ron` frame: the title strip with sys_base and the close button (0x57AF70 with 1 at 0xA559C8).
const BANK_FRAME: u32 = 2301;
/// 0xA55A89: size 0xB (bitmap font em 8: 0x4D9A70 gives em = size * 3 / 4); the labels use size 0xC (em 9, 0xA55A06).
const VALUE_SIZE: u8 = 8;
const LABEL_SIZE: u8 = 9;

fn event(input: BankInput) -> InputEvent {
    InputEvent::Bank(input)
}

struct Bank {
    /// msgstringtable 0xAD4 / 0xAD5 (the two labels) and 0xAD6..0xADA (the button texts).
    texts: [String; 7],
}

impl Draw for Bank {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let bank_path = client_state().bank();
        let bank = state.get(&bank_path);
        // 0xA55995: bg_bank.bmp below the 17 px title strip.
        draw(layout, "bank_bg", origin.at(0.0, TITLE, 280.0, 136.0), ORIGIN);

        // 0xA55A06..0xA55A95: label 0xAD4 at (30, 29), its value at (label width + 0x2B, 29); the vault balance.
        text(layout, origin, 30.0, 29.0, &self.texts[0], Color::BLACK, LABEL_SIZE);
        let balance = format!("{} z", thousands(bank.balance.max(0) as u64));
        text(layout, origin, text_width(&self.texts[0], LABEL_SIZE) + 43.0, 29.0, &balance, Color::BLACK, VALUE_SIZE);
        // 0xA55AA6..: label 0xAD5 at (30, 46), the zeny on hand `[0x11352E0]` after it.
        text(layout, origin, 30.0, 46.0, &self.texts[1], Color::BLACK, LABEL_SIZE);
        let zeny = state.try_get(&this_player()).map_or(0, |player| u64::from(player.zeny));
        let zeny = format!("{} z", thousands(zeny));
        text(layout, origin, text_width(&self.texts[1], LABEL_SIZE) + 43.0, 46.0, &zeny, Color::BLACK, VALUE_SIZE);

        // The amount edit (OnCreate 0xA4E84C: Create(99, 17), Move(78, 90)).
        fill(layout, origin.at(78.0, 90.0, 99.0, 17.0), Color::rgb_u8(0xC6, 0xC6, 0xC6));
        fill(layout, origin.at(79.0, 91.0, 97.0, 15.0), Color::rgb_u8(0xF7, 0xF7, 0xF7));

        // OnCreate 0xA4E712..0xA4E818: (id, x, y) of the buttons.
        for (name, x, y, w, h, input) in [
            ("bank_deposit", 209.0, 77.0, 42.0, 20.0, BankInput::Deposit),
            ("bank_withdraw", 209.0, 102.0, 42.0, 20.0, BankInput::Withdraw),
            ("bank_upper", 177.0, 89.0, 18.0, 10.0, BankInput::Step(1)),
            ("bank_buttom", 177.0, 99.0, 18.0, 9.0, BankInput::Step(-1)),
            ("bank_10mil", 189.0, 132.0, 46.0, 16.0, BankInput::Add(100_000)),
            ("bank_100mil", 141.0, 132.0, 46.0, 16.0, BankInput::Add(1_000_000)),
            ("bank_1000mil", 93.0, 132.0, 46.0, 16.0, BankInput::Add(10_000_000)),
            ("bank_max", 45.0, 132.0, 46.0, 16.0, BankInput::Max),
        ] {
            image_button(layout, origin, clicks, name, (x, y, w, h), event(input));
        }
    }
}

/// The bank window. `texts`: msgstringtable 0xAD4 0xAD5 0xAD6 0xAD7 0xAD8 0xAD9 0xADA; `title`: 0xAD3.
pub struct BankWindow {
    pub title: String,
    pub texts: [String; 7],
}

impl CustomWindow<ClientState> for BankWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Bank)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        struct AmountField;

        let title = self.title;
        let amount = client_state().bank().amount();
        let body = Body::new(Bank { texts: self.texts });
        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, body),
                at(80.0, 92.0 - TITLE, 95.0, 14.0, edit_box!(amount, 10, AmountField, "")),
            ),
        };

        party_window!(title, Self::window_class(), BANK_FRAME, DESIGN, true, (elements,))
    }
}
