use korangar_components::{skin_button, skin_gauge, skin_text};
use korangar_interface::components::text_box::DefaultHandler;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::{Path, PathExt, State};

use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{FrontEndState, FrontEndStatePathExt, recipe, selectors, skin_text_box, strings};
use crate::interface::windows::WindowClass;
use crate::loaders::OverflowBehavior;
use crate::state::ClientState;
use crate::state::theme::InterfaceThemeType;

const MAXIMUM_LENGTH: usize = 40;

/// The design size of the input box (sysbox art).
const DESIGN: Design = (280.0, 130.0);

/// The input box (sysbox art, one text field, OK and Cancel). It asks for the e-mail address of the account that
/// confirms deleting the character in `FrontEndState::delete_target`.
pub struct InputBoxWindow<P> {
    front_end: P,
}

impl<P> InputBoxWindow<P> {
    pub fn new(front_end: P) -> Self {
        Self { front_end }
    }
}

impl<P> CustomWindow<ClientState> for InputBoxWindow<P>
where
    P: Path<ClientState, FrontEndState>,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::InputBox)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        struct InputField;

        let text_path = self.front_end.input_box_text();
        let target_path = self.front_end.delete_target();

        let confirm = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            let email = state.get(&text_path).clone();
            // The character server decides what the key is (e-mail or birth date, empty when the account has none).
            if let Some(character_id) = *state.get(&target_path) {
                queue.queue(InputEvent::DeleteCharacter { character_id, email });
                queue.queue(InputEvent::CloseTopWindow);
            }
        };
        let empty = move |state: &ClientState| target_path.follow_safe(state).is_none();

        let skin_elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(16.0, 12.0, 248.0, 16.0, skin_text! {
                    text: strings::text("input.delete_title"),
                    color: Color::rgb_u8(40, 60, 90),
                }),
                at(16.0, 34.0, 248.0, 16.0, skin_text! {
                    text: strings::text("input.delete_text"),
                    font_size: 11.0,
                }),
                // The three-slice field art (the `field` recipe of the gauges, with nothing filled).
                at(16.0, 62.0, 248.0, 22.0, skin_gauge! {
                    value: 0.0,
                    recipe: "field",
                }),
                at(22.0, 64.0, 236.0, 18.0, skin_text_box!(
                    text_path,
                    DefaultHandler::<_, _, MAXIMUM_LENGTH>::new(text_path, confirm),
                    InputField,
                    false,
                    "",
                )),
                at(172.0, 96.0, 42.0, 20.0, skin_button! {
                    recipe: "ok",
                    disabled: ComputedSelector::new_default(empty),
                    event: confirm,
                }),
                at(220.0, 96.0, 42.0, 20.0, skin_button! {
                    recipe: "cancel",
                    event: InputEvent::CloseTopWindow,
                }),
            ),
        };

        window! {
            title: strings::text("input.delete_title"),
            class: Self::window_class(),
            theme: InterfaceThemeType::Menu,
            closable: true,
            frame: selectors::frame(recipe::INPUT),
            title_height: selectors::sized(theme().window().title_height(), 0.0, DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), DESIGN.0, DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), DESIGN.0, DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), 0.0, DESIGN),
            // The first layout of a centered window uses this height.
            maximum_height: selectors::sized(theme().window().maximum_height(), DESIGN.1, DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin_elements,
                on_false: (
                    text! { text: strings::text("input.delete_text") },
                    text_box! {
                        ghost_text: "",
                        state: text_path,
                        input_handler: DefaultHandler::<_, _, MAXIMUM_LENGTH>::new(text_path, confirm),
                        focus_id: InputField,
                        overflow_behavior: OverflowBehavior::Shrink,
                    },
                    button! {
                        text: "OK",
                        event: confirm,
                    },
                ),
            },
        }
    }
}
