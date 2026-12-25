//! UIPetInfoWnd (window id 0x58, Create(280, 160); title MSI 584; bars UIPetInfoBarGraph) and the feed question
//! (MSI 601). Coordinates are the exe's window coordinates; the row positions inside the window are measured from the
//! exe's draw only where noted, the rest is unproven (see the handoff).

use korangar_interface::layout::WindowLayout;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::input::PetsInput;
use crate::features::party::windows::widgets::{Clicks, image_button};
use crate::features::party::windows::{Body, Draw, Origin, TITLE, fill, party_window, text, text_width};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::{recipe, selectors};
use crate::interface::windows::WindowClass;
use crate::interface::skin::selectors::Design;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

pub const DESIGN: Design = (280.0, 160.0);
const W: f32 = DESIGN.0;
const FONT: u8 = 12;
const LINE: Color = Color::rgb_u8(0xC0, 0xC0, 0xC0);
const BAR_BACK: Color = Color::rgb_u8(0xE8, 0xE8, 0xE8);
const BAR_FILL: Color = Color::rgb_u8(0x73, 0x9C, 0xEF);
const BAR_X: f32 = 90.0;
const BAR_WIDTH: f32 = 150.0;

fn event(input: PetsInput) -> InputEvent {
    InputEvent::Pets(input)
}

/// The msgstringtable texts of the info window.
pub struct PetTexts {
    hunger: String,
    intimacy: String,
}

impl PetTexts {
    pub fn new(msg: impl Fn(u32) -> String) -> Self {
        Self {
            hunger: msg(585),
            intimacy: msg(586),
        }
    }
}

struct PetBody {
    texts: PetTexts,
}

/// One bar of UIPetInfoBarGraph: a frame with the filled share `value / maximum`.
fn bar(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, y: f32, value: u16, maximum: u16) {
    fill(layout, origin.at(BAR_X, y, BAR_WIDTH, 12.0), LINE);
    fill(layout, origin.at(BAR_X + 1.0, y + 1.0, BAR_WIDTH - 2.0, 10.0), BAR_BACK);
    let share = (f32::from(value.min(maximum)) / f32::from(maximum.max(1))) * (BAR_WIDTH - 2.0);
    if share >= 1.0 {
        fill(layout, origin.at(BAR_X + 1.0, y + 1.0, share, 10.0), BAR_FILL);
    }
}

impl Draw for PetBody {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let path = client_state().pets();
        let pets = state.get(&path);
        image_button(layout, origin, clicks, "sys_close", (W - 14.0, 3.0, 11.0, 11.0), event(PetsInput::CloseInfo));
        let Some(info) = pets.info.as_ref() else { return };
        text(layout, origin, 12.0, 28.0, &info.name, Color::BLACK, FONT);
        let level = format!("Lv. {}", info.level);
        text(layout, origin, W - 12.0 - text_width(&level, FONT), 28.0, &level, Color::BLACK, FONT);
        for (row, (label, value, maximum)) in [(&self.texts.hunger, info.hunger, 100u16), (&self.texts.intimacy, info.intimacy, 1000)]
            .into_iter()
            .enumerate()
        {
            let y = 60.0 + 24.0 * row as f32;
            text(layout, origin, 12.0, y, label, Color::BLACK, FONT);
            bar(layout, origin, y, value, maximum);
            text(layout, origin, BAR_X + BAR_WIDTH + 6.0, y, &value.to_string(), Color::BLACK, FONT);
        }
    }
}

/// UIPetInfoWnd.
pub struct PetInfoWindow {
    pub title: String,
    pub texts: PetTexts,
}

impl CustomWindow<ClientState> for PetInfoWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::PetInfo)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let elements = fixed_layout! {
            width: W,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (at(0.0, 0.0, W, DESIGN.1 - TITLE, Body::new(PetBody { texts: self.texts })),),
        };
        party_window!(self.title, Self::window_class(), recipe::PET_INFO, DESIGN, false, (elements,))
    }
}

/// The yes / no box of the feed command (MSI 601, 280 x 120).
pub struct PetFeedConfirmWindow {
    pub text: String,
}

impl CustomWindow<ClientState> for PetFeedConfirmWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::PetFeedConfirm)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        crate::features::party::windows::message_box(
            self.text,
            Self::window_class(),
            "Message",
            event(PetsInput::FeedConfirm { accept: true }),
            event(PetsInput::FeedConfirm { accept: false }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_is_280_by_160() {
        assert_eq!(DESIGN, (280.0, 160.0));
    }
}
