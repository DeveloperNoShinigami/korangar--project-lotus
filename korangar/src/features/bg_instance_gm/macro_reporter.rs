//! UIMacroReporterWnd (MakeWindow 0x11E, ctor 0xABB630, vtable 0xD75320, OnCreate 0xABCA80, OnDraw 0xABD090), 209 x 308, empty title:
//!
//! - radio buttons 50 x 12 at (14, 31) "Character" (msgstringtable 2887) and (69, 31) "Range" (2888), hover texts 2889 / 2890;
//! - the radius edit 15 x 14 at (83 + width of the Range label, 30), text 7D7D7D, default "1", shown in the range mode only;
//! - the toggle `btn_q_active` 42 x 20 at (157, 27): while on, the left click of the world takes the area select / actor pick
//!   (CGameMode 0x77A380);
//! - ten list rows at y 56 + 22 i: the 169 x 18 rectangle at x 14 in E6E6E6, the 11 x 11 `que_close` button at (15, y + 2), the name at
//!   (36, y) in 2D2D2D; the scroll bar at (186, 56) 216 high;
//! - `btn_ok` at (157, 285): the confirm "Do you want to announce %d to player?" (2876), then 0x0A56 per distinct account id;
//! - the hover window 0x11F (200 x 37, fill FAFAFA, name at (5, 5), job at (5, 0x14), at the window + (15, 78 + 22 row)) is drawn by
//!   this body over the list.
//!
//! Window 0x120 (220 x 90, ctor 0xAB9BD0) belongs to the captcha preview 0x0A6A, not to this flow.

use korangar_interface::layout::WindowLayout;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::input::BgInstanceGmInput;
use super::state::BgInstanceGmStatePathExt;
use super::widgets::rich;
use crate::features::party::windows::widgets::{Clicks, image_button};
use crate::features::party::windows::{Body, Draw, FONT, Origin, Send, TITLE, edit_box, fill, party_window, radio, text, text_width};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::components::scroll_bar;
use crate::interface::skin::selectors;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::strings::job_name;
use crate::interface::windows::WindowClass;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

const DESIGN: Design = (209.0, 308.0);
/// `original.ron` frame 2703.
const FRAME: u32 = 2703;
pub(crate) const ROWS: usize = 10;
const ROW_TOP: f32 = 56.0;
const ROW_STEP: f32 = 22.0;
const ROW_FILL: Color = Color::rgb_u8(0xE6, 0xE6, 0xE6);
const ROW_TEXT: Color = Color::rgb_u8(0x2D, 0x2D, 0x2D);
const TIP_FILL: Color = Color::rgb_u8(0xFA, 0xFA, 0xFA);
const GREY: Color = Color::rgb_u8(0x8E, 0x8E, 0x8E);
const EDIT_BORDER: Color = Color::rgb_u8(0x64, 0x64, 0x64);

fn event(input: BgInstanceGmInput) -> InputEvent {
    InputEvent::BgInstanceGm(input)
}

/// The first line of an actor's details (its name) and its job name.
fn describe(state: &State<ClientState>, account_id: u32) -> (String, String) {
    let path = client_state().entities();
    let entities = state.get(&path);
    match entities.iter().find(|entity| entity.get_entity_id().0 == account_id) {
        Some(entity) => (
            entity.get_details().map_or_else(|| account_id.to_string(), |details| details.lines().next().unwrap_or_default().to_owned()),
            job_name(entity.get_job_id()),
        ),
        None => (account_id.to_string(), String::new()),
    }
}

struct Macro {
    /// msgstringtable 2887 2888 2889 2890.
    texts: [String; 4],
    character: Send,
    range: Send,
}

impl Draw for Macro {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let path = client_state().bg_instance_gm();
        let panel = state.get(&path);
        let (mode, active) = (panel.macro_mode, panel.macro_active);
        let total = panel.macro_rows.len();
        let scroll = panel.macro_scroll.min(total.saturating_sub(ROWS));

        // Wheel first: it does not take the mouse, so it is registered before the areas it covers.
        let list = origin.at(14.0, ROW_TOP, 183.0, 216.0);
        clicks.wheel(layout, list, event(BgInstanceGmInput::MacroScroll(-1)), event(BgInstanceGmInput::MacroScroll(1)));

        radio(layout, origin, (14.0, 31.0), mode == 0, &self.texts[0], &self.character);
        radio(layout, origin, (69.0, 31.0), mode == 1, &self.texts[1], &self.range);
        if mode == 1 {
            let x = 83.0 + text_width(&self.texts[1], FONT);
            fill(layout, origin.at(x, 30.0, 15.0, 14.0), EDIT_BORDER);
            fill(layout, origin.at(x + 1.0, 31.0, 13.0, 12.0), Color::WHITE);
        }
        image_button(layout, origin, clicks, "mr_active", (157.0, 27.0, 42.0, 20.0), event(BgInstanceGmInput::MacroActive));
        if active {
            // Pressed: the toggle shows its `_press` bitmap over the button.
            crate::interface::skin::components::draw(layout, "mr_active_press", origin.at(157.0, 27.0, 42.0, 20.0), crate::interface::skin::components::ORIGIN);
        }

        let mut hovered_row = None;
        for (row, index) in (scroll..total).take(ROWS).enumerate() {
            let top = ROW_TOP + ROW_STEP * row as f32;
            let account_id = panel.macro_rows[index];
            // The close button first: the first hover check takes the mouse.
            image_button(layout, origin, clicks, "mr_close", (15.0, top + 2.0, 11.0, 11.0), event(BgInstanceGmInput::MacroRemove(account_id)));
            let area = origin.at(14.0, top, 169.0, 18.0);
            if area.check().dont_mark().run(layout) {
                hovered_row = Some((row, account_id));
            }
            fill(layout, area, ROW_FILL);
            let (name, _) = describe(state, account_id);
            text(layout, origin, 36.0, top, &name, ROW_TEXT, FONT);
        }

        // UIScrollBar at (186, 56): the arrows scroll one row, the wheel scrolls the list.
        clicks.area(layout, origin.at(186.0, ROW_TOP + 1.0, 13.0, 13.0), event(BgInstanceGmInput::MacroScroll(-1)));
        clicks.area(layout, origin.at(186.0, ROW_TOP + 216.0 - 14.0, 13.0, 13.0), event(BgInstanceGmInput::MacroScroll(1)));
        scroll_bar(layout, |y, height| origin.at(186.0, ROW_TOP + y, 13.0, height), 216.0, total, ROWS, scroll);

        image_button(layout, origin, clicks, "btn_ok", (157.0, 285.0, 42.0, 20.0), event(BgInstanceGmInput::MacroOk));

        if let Some((row, account_id)) = hovered_row {
            let top = 78.0 + ROW_STEP * row as f32;
            let (name, job) = describe(state, account_id);
            fill(layout, origin.at(15.0, top, 200.0, 37.0), TIP_FILL);
            rich(layout, origin, 20.0, top + 5.0, &name);
            rich(layout, origin, 20.0, top + 20.0, &job);
        }
        super::widgets::grey_border(layout, origin, GREY, DESIGN);
    }
}

/// The modal UIMessageBox of `btn_ok` (title "Message").
pub struct MacroConfirmWindow {
    pub text: String,
}

impl CustomWindow<ClientState> for MacroConfirmWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::BgMacroConfirm)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        crate::features::party::windows::message_box(
            self.text,
            Self::window_class(),
            "Message",
            event(BgInstanceGmInput::MacroConfirm(true)),
            event(BgInstanceGmInput::MacroConfirm(false)),
        )
    }
}

/// The macro reporter window. `texts`: msgstringtable 2887 2888 2889 2890.
pub struct MacroWindow {
    pub texts: [String; 4],
}

impl CustomWindow<ClientState> for MacroWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::BgMacro)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        struct RadiusField;

        let radius = client_state().bg_instance_gm().macro_radius();
        let range_x = 83.0 + text_width(&self.texts[1], FONT);
        let body = Body::new(Macro {
            texts: self.texts,
            character: Send(event(BgInstanceGmInput::MacroMode(0))),
            range: Send(event(BgInstanceGmInput::MacroMode(1))),
        });
        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, body),
                at(range_x + 1.0, 30.0 - TITLE, 13.0, 14.0, either! {
                    selector: ComputedSelector::new_default(|state: &ClientState| state.bg_instance_gm.macro_mode == 1),
                    on_true: edit_box!(radius, 1, RadiusField, ""),
                    on_false: (),
                }),
            ),
        };

        party_window!(String::new(), Self::window_class(), FRAME, DESIGN, true, (elements,))
    }
}
