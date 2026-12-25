//! The windows of a player without a guild:
//!
//! - UIGuildHelperWnd (MakeWindow 0xD4): 200x100 at Move(f(220), g(120)), title MSI 2074, MSI 2075 at (15, 32),
//!   `guild_helper\` btn_help (54x20) at (8, 76) toggles 0xD6, create_guild (71x20) at (70, 76) toggles 0xD5, btn_ok
//!   (42x20) at (148, 76) closes 0xD6 / 0xD5 / 0xD4. Alt+G (0x63E9BD) and the menu (0x5D561C) open it without a guild.
//! - UIGuildTipWnd (0xD6): 330x230, title MSI 2078, an empty list box at (10, 22) of 315x175 (GuildTip.txt is not in
//!   the client), btn_close at (280, 206).
//! - UICreateGuildWnd (0xD5, variant 0) / its disband variant (0xD7): 150x100, label at (16, 23) (MSI 2077 / 2089),
//!   edit box 124x20 at (13, 42) (23 characters, background (230, 230, 230), Enter = OK), btn_ok at (58, 76),
//!   btn_cancel at (104, 76).

use korangar_components::skin_button;
use korangar_interface::components::text_box::DefaultHandler;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::{Paint, TITLE, guild_window};
use crate::features::guild::{GuildInput, GuildStatePathExt};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{selectors, skin_text_box};
use crate::interface::windows::WindowClass;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

const HELPER: Design = (200.0, 100.0);
const TIP: Design = (330.0, 230.0);
const NAME: Design = (150.0, 100.0);
/// `original.ron` frames of the three sizes (title strip, white body, btnbar footer).
const HELPER_FRAME: u32 = 112;
const NAME_FRAME: u32 = 113;
const TIP_FRAME: u32 = 114;
const LIST_BORDER: Color = Color::rgb_u8(0xC6, 0xC6, 0xC6);
const EDIT_BACKGROUND: Color = Color::rgb_u8(230, 230, 230);

fn send(input: GuildInput) -> impl Fn(&State<ClientState>, &mut korangar_interface::event::EventQueue<ClientState>) + 'static {
    move |_, queue| queue.queue(InputEvent::Guild(input.clone()))
}

pub struct GuildHelperWindow {
    pub title: String,
    pub text: String,
}

impl CustomWindow<ClientState> for GuildHelperWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::GuildHelper)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let paint = Paint {
            texts: vec![(15.0, 32.0, self.text, Color::BLACK)],
            ..Paint::default()
        };
        let elements = fixed_layout! {
            width: HELPER.0,
            height: HELPER.1 - TITLE,
            scale: selectors::scale_selector(HELPER),
            children: (
                at(0.0, 0.0, HELPER.0, HELPER.1 - TITLE, paint),
                at(8.0, 76.0 - TITLE, 54.0, 20.0, skin_button! { recipe: "guild_help", event: send(GuildInput::ToggleTip) }),
                at(70.0, 76.0 - TITLE, 71.0, 20.0, skin_button! { recipe: "guild_create", event: send(GuildInput::ToggleCreate) }),
                at(148.0, 76.0 - TITLE, 42.0, 20.0, skin_button! { recipe: "guild_ok", event: send(GuildInput::HelperOk) }),
            ),
        };
        guild_window!(self.title, Self::window_class(), HELPER_FRAME, HELPER, false, (elements,))
    }
}

pub struct GuildTipWindow {
    pub title: String,
}

impl CustomWindow<ClientState> for GuildTipWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::GuildTip)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let paint = Paint {
            fills: vec![(10.0, 22.0, 315.0, 175.0, LIST_BORDER), (11.0, 23.0, 313.0, 173.0, Color::WHITE)],
            ..Paint::default()
        };
        let close = send(GuildInput::Close { class: WindowClass::GuildTip });
        let elements = fixed_layout! {
            width: TIP.0,
            height: TIP.1 - TITLE,
            scale: selectors::scale_selector(TIP),
            children: (
                at(0.0, 0.0, TIP.0, TIP.1 - TITLE, paint),
                at(280.0, 206.0 - TITLE, 42.0, 20.0, skin_button! { recipe: "close", event: close }),
            ),
        };
        guild_window!(self.title, Self::window_class(), TIP_FRAME, TIP, false, (elements,))
    }
}

/// `DISBAND` false: UICreateGuildWnd (create), true: the disband window (0xD7, the typed name is the key).
pub struct GuildNameWindow<const DISBAND: bool> {
    pub title: String,
    pub label: String,
}

impl<const DISBAND: bool> CustomWindow<ClientState> for GuildNameWindow<DISBAND> {
    fn window_class() -> Option<WindowClass> {
        Some(match DISBAND {
            true => WindowClass::GuildDisband,
            false => WindowClass::GuildCreate,
        })
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        struct NameField;

        let class = Self::window_class().unwrap_or(WindowClass::GuildCreate);
        let name_path = client_state().guild().name_edit();
        let ok = send(GuildInput::NameOk { disband: DISBAND });
        let paint = Paint {
            fills: vec![(13.0, 42.0, 124.0, 20.0, EDIT_BACKGROUND)],
            texts: vec![(16.0, 23.0, self.label, Color::BLACK)],
        };
        let elements = fixed_layout! {
            width: NAME.0,
            height: NAME.1 - TITLE,
            scale: selectors::scale_selector(NAME),
            children: (
                at(0.0, 0.0, NAME.0, NAME.1 - TITLE, paint),
                at(13.0, 42.0 - TITLE, 124.0, 20.0, skin_text_box!(
                    name_path,
                    DefaultHandler::<_, _, 23>::new(name_path, send(GuildInput::NameOk { disband: DISBAND })),
                    NameField,
                    false,
                    "",
                )),
                at(58.0, 76.0 - TITLE, 42.0, 20.0, skin_button! { recipe: "ok", event: ok }),
                at(104.0, 76.0 - TITLE, 42.0, 20.0, skin_button! { recipe: "cancel", event: send(GuildInput::Close { class }) }),
            ),
        };
        guild_window!(self.title, Self::window_class(), NAME_FRAME, NAME, false, (elements,))
    }
}
