use korangar_components::{skin_button, skin_text};
use korangar_interface::window::{CustomWindow, Window};
use rust_state::{PathExt, State};

use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors, strings};
use crate::interface::windows::WindowClass;
use crate::state::localization::LocalizationPathExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

/// The design size of the message box: the title strip, the white body and the button band.
const DESIGN: Design = (280.0, 120.0);

pub struct ErrorWindow {
    message: String,
    /// A confirm box: OK queues this event (and closes the box), Cancel only closes it.
    confirm: Option<InputEvent>,
    /// Whether the box has a Cancel button next to OK.
    cancel: bool,
}

impl ErrorWindow {
    pub fn new(message: String) -> Self {
        Self {
            message,
            confirm: None,
            cancel: false,
        }
    }

    /// The OK / Cancel variant of the message box ("Do you want to return to the login screen?").
    pub fn confirm(message: String, on_ok: InputEvent) -> Self {
        Self {
            message,
            confirm: Some(on_ok),
            cancel: true,
        }
    }

    /// The message box whose OK queues an event (w4-r26-charserver: the rename messages that reopen the rename
    /// window, the refused entry that returns to the login), without a Cancel button.
    pub fn then(message: String, on_ok: InputEvent) -> Self {
        Self {
            message,
            confirm: Some(on_ok),
            cancel: false,
        }
    }
}

impl CustomWindow<ClientState> for ErrorWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Error)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        // The message box: the message in the white area, the OK button in the band at the bottom right. The y
        // positions are below the title strip (17 design pixels).
        let is_confirm = self.cancel;
        let lines = strings::wrap(&self.message, 37, 4);
        let ok_handler = |confirm: Option<InputEvent>| {
            move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
                // Close first: an OK event that opens a window (the delete input box after MSI 19) must not have that
                // window closed in place of the message box.
                queue.queue(InputEvent::CloseTopWindow);
                if let Some(event) = confirm.clone() {
                    queue.queue(event);
                }
            }
        };

        let skin_elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - 17.0,
            scale: selectors::scale_selector(DESIGN),
            children: (
                // R04 (login-char-36 / 40): the text starts 14 px from the left, the first line is centred 33 px below the
                // top edge of the box (16 below the title strip), 18 px line pitch, wrapped at 37 characters.
                at(14.0, 7.0, 256.0, 16.0, skin_text! { text: lines[0].clone(), font_size: 8.3 }),
                at(14.0, 25.0, 256.0, 16.0, skin_text! { text: lines[1].clone(), font_size: 8.3 }),
                at(14.0, 43.0, 256.0, 16.0, skin_text! { text: lines[2].clone(), font_size: 8.3 }),
                at(14.0, 61.0, 256.0, 16.0, skin_text! { text: lines[3].clone(), font_size: 8.3 }),
                // OK (and Cancel) sit in the bottom right corner, 4 px from the right and bottom edges.
                at(if is_confirm { 189.0 } else { 234.0 }, 79.0, 42.0, 20.0, skin_button! {
                    recipe: "ok",
                    event: ok_handler(self.confirm.clone()),
                }),
                at(234.0, 79.0, if is_confirm { 42.0 } else { 0.0 }, if is_confirm { 20.0 } else { 0.0 }, skin_button! {
                    recipe: if is_confirm { "cancel" } else { "none" },
                    disabled: !is_confirm,
                    event: InputEvent::CloseTopWindow,
                }),
            ),
        };

        window! {
            title: strings::title("Message", |state| client_state().localization().error_window_title().follow_safe(state).clone()),
            class: Self::window_class(),
            theme: InterfaceThemeType::Menu,
            closable: true,
            frame: selectors::frame(recipe::MESSAGE),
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
                    text! {
                        text: self.message,
                        color: Color::rgb_u8(220, 100, 100)
                    },
                    button! {
                        text: "OK",
                        event: ok_handler(self.confirm),
                    },
                ),
            },
        }
    }
}
