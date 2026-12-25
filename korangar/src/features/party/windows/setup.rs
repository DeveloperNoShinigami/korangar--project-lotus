//! UIPartySettingWnd: create (MakeWindow 53, items only, 130x180 in capture social-02) and the leader's options
//! (MakeWindow 207, 130x245 in social-13), both at (f(200), g(120)). Groups 65 px apart from y 25 (label at x 11),
//! radios (radiobtn_on / radiobtn_off) at x 20, y +17 and +37; OK / cancel (42x20) at (38, h - 23) / (84, h - 23).

use korangar_components::skin_button;
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::event::{ClickHandler, EventQueue};
use korangar_interface::layout::{Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::current_fixed_scale;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::{FONT, Origin, SETUP_FRAME, TITLE, party_window, radio, text};
use crate::features::party::state::SetupMode;
use crate::features::party::{PartyInput, PartyStatePathExt};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::selectors;
use crate::interface::skin::selectors::Design;
use crate::interface::windows::WindowClass;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

/// Sets one radio group of the draft (0 exp, 1 pickup, 2 share).
struct Pick {
    group: usize,
    value: u8,
}

impl ClickHandler<ClientState> for Pick {
    fn handle_click(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        let (group, value) = (self.group, self.value);
        state.update_value_with(client_state().party().draft(), move |draft: &mut [u8; 3]| draft[group] = value);
    }
}

struct Body {
    /// Group label and the two choices: (draft group, label, first, second).
    groups: Vec<(usize, String, String, String)>,
    picks: Vec<[Pick; 2]>,
}

impl Element<ClientState> for Body {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| BaseLayoutInfo {
            area: crate::interface::skin::components::whole_area(resolver),
        })
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let origin = Origin {
            area: info.area,
            scale: current_fixed_scale(),
        };
        let draft_path = client_state().party().draft();
        let draft = state.get(&draft_path);
        for (index, ((group, label, first, second), picks)) in self.groups.iter().zip(&self.picks).enumerate() {
            let y = 22.0 + 65.0 * index as f32;
            text(layout, origin, 10.0, y, label, Color::BLACK, FONT);
            radio(layout, origin, (20.0, y + 20.0), draft[*group] == 0, first, &picks[0]);
            radio(layout, origin, (20.0, y + 40.0), draft[*group] == 1, second, &picks[1]);
        }
    }
}

pub struct PartySetupWindow {
    pub mode: SetupMode,
    /// msgstringtable 101, 292, 289, 288, 293, 289, 290, 738, 739, 740.
    pub texts: [String; 10],
}

impl CustomWindow<ClientState> for PartySetupWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::PartySetup)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let [title, exp, exp0, exp1, items, items0, items1, share, share0, share1] = self.texts;
        let mut groups = vec![(0, exp, exp0, exp1), (1, items, items0, items1), (2, share, share0, share1)];
        if self.mode == SetupMode::Create {
            groups.remove(0);
        }
        let picks = groups
            .iter()
            .map(|(group, ..)| [Pick { group: *group, value: 0 }, Pick { group: *group, value: 1 }])
            .collect();
        let design: Design = (130.0, if self.mode == SetupMode::Create { 180.0 } else { 245.0 });
        let ok = match self.mode {
            SetupMode::Create => InputEvent::Party(PartyInput::Create),
            SetupMode::Options => InputEvent::Party(PartyInput::ApplyOptions),
        };
        let ok = move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(ok.clone());
        let cancel = |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(InputEvent::Party(PartyInput::CloseSetup));

        let elements = fixed_layout! {
            width: design.0,
            height: design.1 - TITLE,
            scale: selectors::scale_selector(design),
            children: (
                at(0.0, 0.0, design.0, design.1 - TITLE, Body { groups, picks }),
                at(38.0, design.1 - 23.0 - TITLE, 42.0, 20.0, skin_button! { recipe: "ok", event: ok }),
                at(84.0, design.1 - 23.0 - TITLE, 42.0, 20.0, skin_button! { recipe: "cancel", event: cancel }),
            ),
        };

        party_window!(title, Self::window_class(), SETUP_FRAME, design, true, (elements,))
    }
}
