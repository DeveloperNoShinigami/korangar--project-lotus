use korangar_components::skin_text;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::PathExt;

use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors, strings};
use crate::interface::windows::WindowClass;
use crate::settings::InterfaceSettingsPathExt;
use crate::state::{ClientState, ClientStatePathExt, client_state};
use crate::state::theme::InterfaceThemeType;

/// The design size of the Please wait box: the title strip, the white body and the empty button band.
const DESIGN: Design = (280.0, 120.0);

/// "Please wait..." while the client waits for a server (log in, character server, ...).
pub struct WaitWindow;

impl CustomWindow<ClientState> for WaitWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Wait)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let skin_elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - 17.0,
            scale: selectors::scale_selector(DESIGN),
            children: (
                // R04: 280x120, the text starts 14 px from the left, centred 32 px below the top edge of the box; the
                // button band (29 px) is part of the frame.
                at(14.0, 6.0, 256.0, 18.0, skin_text! {
                    text: strings::text("wait.text"),
                    font_size: 8.3,
                }),
            ),
        };

        window! {
            title: strings::title("message", |state| strings::lookup(*client_state().interface_settings().language().follow_safe(state), "wait.title")),
            class: Self::window_class(),
            theme: InterfaceThemeType::Menu,
            closable: false,
            frame: selectors::frame(recipe::DIALOG),
            title_height: selectors::sized(theme().window().title_height(), 17.0, DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), DESIGN.0, DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), DESIGN.0, DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), 0.0, DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin_elements,
                on_false: (
                    text! { text: strings::text("wait.text") },
                ),
            },
        }
    }
}
