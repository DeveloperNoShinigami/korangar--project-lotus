//! UIJoinGuildAcceptWnd (MakeWindow 0x46) and UIAllyGuildAcceptWnd (MakeWindow 0x48), both derived from
//! UIExchangeAcceptWnd: 280x120 at (f(200), g(200)), title "message", "(guild)" + msgstringtable 377 / 393, OK / cancel
//! at (190, 97) / (235, 97). OK sends `CZ_JOIN_GUILD` / `CZ_ALLY_GUILD` answer 1, cancel answer 0.

use korangar_components::skin_button;
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::layout::{Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::current_fixed_scale;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::{FONT, Origin, TITLE, guild_window, text, wrap};
use crate::features::guild::GuildInput;
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors};
use crate::interface::windows::WindowClass;
use crate::state::ClientState;
use crate::state::theme::InterfaceThemeType;

const DESIGN: Design = (280.0, 120.0);
// ponytail: width-based wrap measured on the friend request capture; the exe's own break rule is not traced.
const WRAP: f32 = 160.0;

struct Message(Vec<String>);

impl Element<ClientState> for Message {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| BaseLayoutInfo {
            area: crate::interface::skin::components::whole_area(resolver),
        })
    }

    fn lay_out<'a>(&'a self, _: &'a State<ClientState>, _: ElementStore<'a>, info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let origin = Origin {
            area: info.area,
            scale: current_fixed_scale(),
        };
        for (index, line) in self.0.iter().enumerate() {
            text(layout, origin, 12.0, 29.0 + 19.0 * index as f32, line, Color::BLACK, FONT);
        }
    }
}

/// `ALLY` false: the guild invitation, true: the alliance request.
pub struct GuildAcceptWindow<const ALLY: bool> {
    pub text: String,
}

fn answer(ally: bool, accept: bool) -> InputEvent {
    InputEvent::Guild(match ally {
        true => GuildInput::AnswerAlly { accept },
        false => GuildInput::Answer { accept },
    })
}

impl<const ALLY: bool> CustomWindow<ClientState> for GuildAcceptWindow<ALLY> {
    fn window_class() -> Option<WindowClass> {
        Some(match ALLY {
            true => WindowClass::GuildAllyAccept,
            false => WindowClass::GuildAccept,
        })
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let ok = |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(answer(ALLY, true));
        let cancel = |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(answer(ALLY, false));
        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, Message(wrap(&self.text, WRAP))),
                at(190.0, 97.0 - TITLE, 42.0, 20.0, skin_button! { recipe: "ok", event: ok }),
                at(235.0, 97.0 - TITLE, 42.0, 20.0, skin_button! { recipe: "cancel", event: cancel }),
            ),
        };

        guild_window!("message", Self::window_class(), recipe::DIALOG, DESIGN, false, (elements,))
    }
}
