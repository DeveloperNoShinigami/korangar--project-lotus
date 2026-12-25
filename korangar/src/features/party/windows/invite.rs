//! UIPartyInvitationToWnd (MakeWindow 208, 150x100 at (f(200), g(120))): "Player Name:" (msgstringtable 2058) at
//! (10, 26), the name box (120x20) at (20, 42), OK / cancel at (58, 77) / (103, 77) (capture social-08).

use korangar_components::{skin_button, skin_gauge};
use korangar_interface::components::text_box::DefaultHandler;
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::layout::{Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::current_fixed_scale;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::{FONT, INVITE_FRAME, Origin, TITLE, party_window, text};
use crate::features::party::{PartyInput, PartyStatePathExt};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{selectors, skin_text_box};
use crate::interface::windows::WindowClass;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

const DESIGN: Design = (150.0, 100.0);

struct Label(String);

impl Element<ClientState> for Label {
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
        text(layout, origin, 10.0, 23.0, &self.0, Color::BLACK, FONT);
    }
}

pub struct PartyInviteWindow {
    /// msgstringtable 2056 (title) and 2058.
    pub texts: [String; 2],
}

impl CustomWindow<ClientState> for PartyInviteWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::PartyInvite)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        struct InviteNameField;

        let [title, label] = self.texts;
        let name_path = client_state().party().invite_name();
        let ok = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            let name = state.get(&name_path).trim().to_owned();
            if !name.is_empty() {
                queue.queue(InputEvent::Party(PartyInput::Invite { name }));
            }
        };
        let cancel = |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(InputEvent::Party(PartyInput::CloseInvite));

        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, Label(label)),
                at(20.0, 42.0 - TITLE, 120.0, 20.0, skin_gauge! { value: 0.0, recipe: "field" }),
                at(22.0, 43.0 - TITLE, 116.0, 18.0, skin_text_box!(
                    name_path,
                    DefaultHandler::<_, _, 24>::new(name_path, ok),
                    InviteNameField,
                    false,
                    "",
                )),
                at(58.0, 77.0 - TITLE, 42.0, 20.0, skin_button! { recipe: "ok", event: ok }),
                at(103.0, 77.0 - TITLE, 42.0, 20.0, skin_button! { recipe: "cancel", event: cancel }),
            ),
        };

        party_window!(title, Self::window_class(), INVITE_FRAME, DESIGN, true, (elements,))
    }
}
