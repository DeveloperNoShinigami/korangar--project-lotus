//! UIChangeNameWnd (kro_c1.exe OnCreate 0x005C2A20): the painted `login_interface\change_name.bmp` (184x105) is the
//! window; OK (`btn_ok`, command 0xB0) at (w - 0x5D, h - 0x18), Cancel (`btn_cancel`, command 0xB1) at
//! (w - 0x2E, h - 0x18) and the name edit control (`login_interface\name-edit.bmp` 101x20, 24 bytes at most, command
//! 0xB0 on Enter) at (0x3C, 0x2C).

use korangar_components::{skin_button, skin_image, skin_text};
use korangar_interface::components::text_box::DefaultHandler;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::{Path, State};

use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors, skin_text_box, strings};
use crate::interface::windows::WindowClass;
use crate::loaders::OverflowBehavior;
use crate::features::char_server::CharServerInput;
use crate::features::char_server::CharServerStatePathExt;
use crate::graphics::{CornerDiameter, ShadowPadding};
use crate::interface::skin::components::PageState;
use crate::renderer::LayoutExt;
use crate::state::{ClientStatePathExt, client_state};
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::event::{ClickHandler, EventQueue};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::{HorizontalAlignment, current_fixed_scale};
use crate::state::ClientState;
use crate::state::theme::InterfaceThemeType;

/// The size of `change_name.bmp`.
const DESIGN: Design = (184.0, 105.0);
/// The edit control holds 24 bytes (`[edit+0x88]` = 0x18, 0x005C3002).
const MAXIMUM_LENGTH: usize = 24;

pub struct ChangeNameWindow<P> {
    text: P,
}

impl<P> ChangeNameWindow<P> {
    pub fn new(text: P) -> Self {
        Self { text }
    }
}

impl<P> CustomWindow<ClientState> for ChangeNameWindow<P>
where
    P: Path<ClientState, String>,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::ChangeName)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        struct NameField;

        let text_path = self.text;
        let submit = move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            queue.queue(InputEvent::CharServer(CharServerInput::SubmitRename));
        };

        let skin_elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1,
            scale: selectors::scale_selector(DESIGN),
            children: (
                // The edit control (0x005C2FCA: name-edit.bmp moved to (0x3C, 0x2C)).
                at(60.0, 44.0, 101.0, 20.0, skin_image! { texture: String::from("name_edit") }),
                at(62.0, 46.0, 97.0, 16.0, skin_text_box!(
                    text_path,
                    DefaultHandler::<_, _, MAXIMUM_LENGTH>::new(text_path, submit),
                    NameField,
                    false,
                    "",
                )),
                // OK 0xB0 at (w - 0x5D, h - 0x18) = (91, 81), Cancel 0xB1 at (w - 0x2E, h - 0x18) = (138, 81).
                at(91.0, 81.0, 42.0, 20.0, skin_button! {
                    recipe: "ok",
                    event: submit,
                }),
                at(138.0, 81.0, 42.0, 20.0, skin_button! {
                    recipe: "cancel",
                    event: InputEvent::CloseTopWindow,
                }),
            ),
        };

        window! {
            title: strings::title("Change name", |_| "Change name".to_owned()),
            class: Self::window_class(),
            theme: InterfaceThemeType::Menu,
            closable: true,
            frame: selectors::frame(recipe::CHANGE_NAME),
            title_height: selectors::sized(theme().window().title_height(), 0.0, DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), DESIGN.0, DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), DESIGN.0, DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), DESIGN.1, DESIGN),
            maximum_height: selectors::sized(theme().window().maximum_height(), DESIGN.1, DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin_elements,
                on_false: (
                    text_box! {
                        ghost_text: "",
                        state: text_path,
                        input_handler: DefaultHandler::<_, _, MAXIMUM_LENGTH>::new(text_path, submit),
                        focus_id: NameField,
                        overflow_behavior: OverflowBehavior::Shrink,
                    },
                    button! {
                        text: "OK",
                        event: submit,
                    },
                ),
            },
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The second password pad

/// The size of `2ndpassword_bg.bmp` (kro_c1.exe OnCreate 0x005ADCF0).
const PIN_DESIGN: Design = (540.0, 320.0);
/// The recipes of the keys by the digit that the key shows (`original.ron`).
const KEY_RECIPES: [&str; 10] = [
    "pin_key_0", "pin_key_1", "pin_key_2", "pin_key_3", "pin_key_4", "pin_key_5", "pin_key_6", "pin_key_7", "pin_key_8", "pin_key_9",
];
/// The rows of the entries (`[this+0xDC]`, `[this+0xE0]`, `[this+0xE4]`) and the left edge and pitch of the asterisks
/// (0x005A6229: `[this+0xD0] + 0x1A0`, `[this+0xD0]` grows by 5 per digit).
const ROWS: [f32; 3] = [91.0, 130.0, 168.0];
const STAR_X: f32 = 416.0;
const STAR_PITCH: f32 = 5.0;

/// The pad of the second password (`UISecondPasswordWnd`, kro_c1.exe OnCreate 0x005ADCF0, OnMessage 0x005A57D0): the
/// painted 540x320 background, ten keys in the slots of a 3 x 4 grid (the digit of a slot comes from the keypad of
/// 0x08B9), the reset key, the big buttons OK / Next / Change / Cancel at x 414 and the two text lines at (200, 30)
/// and (200, 50).
pub struct PincodeWindow;

impl PincodeWindow {
    pub fn new() -> Self {
        Self
    }
}

impl CustomWindow<ClientState> for PincodeWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Pincode)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        macro_rules! event {
            ($event:expr) => {
                InputEvent::CharServer($event)
            };
        }
        // One asterisk: the digit `index` of the field (0 = first entry, 1 = new, 2 = repeat).
        macro_rules! star {
            ($row:literal, $index:literal) => {
                at(STAR_X + STAR_PITCH * $index as f32, ROWS[$row], 8.0, 14.0, skin_text! {
                    text: ComputedSelector::new_default(move |state: &ClientState| {
                        let fields = &state.char_server;
                        let field = match $row {
                            0 => &fields.pin_a,
                            1 => &fields.pin_b,
                            _ => &fields.pin_c,
                        };
                        match field.len() > $index {
                            true => "*".to_owned(),
                            false => String::new(),
                        }
                    }),
                    color: Color::BLACK,
                    font_size: 12.0,
                })
            };
        }
        macro_rules! row {
            ($row:literal) => {
                (star!($row, 0), star!($row, 1), star!($row, 2), star!($row, 3))
            };
        }
        macro_rules! key {
            ($slot:literal) => {
                at(
                    219.0 + 60.0 * ($slot % 3) as f32,
                    78.0 + 60.0 * ($slot / 3) as f32,
                    60.0,
                    60.0,
                    skin_button! {
                        recipe: ComputedSelector::new_default(move |state: &ClientState| {
                            KEY_RECIPES[super::keypad(state.char_server.pin_seed)[state.char_server.pin_key_at($slot) as usize] as usize]
                        }),
                        event: event!(CharServerInput::PinKey { slot: $slot }),
                    },
                )
            };
        }
        let ok_shown = ComputedSelector::new_default(|state: &ClientState| state.char_server.pin_ok_visible());
        let next_shown = ComputedSelector::new_default(|state: &ClientState| !state.char_server.pin_ok_visible());

        let skin_elements = fixed_layout! {
            width: PIN_DESIGN.0,
            height: PIN_DESIGN.1,
            scale: selectors::scale_selector(PIN_DESIGN),
            children: (
                // The two lines (MSI 0x771 / 0x772); the label objects start in the grey of 0x00522 9A6.
                at(200.0, 30.0, 300.0, 15.0, skin_text! { text: super::PIN_LINE_1.to_owned(), color: Color::rgb_u8(150, 150, 150), font_size: 12.0 }),
                at(200.0, 50.0, 320.0, 15.0, skin_text! { text: super::PIN_LINE_2.to_owned(), color: Color::rgb_u8(150, 150, 150), font_size: 12.0 }),
                (row!(0), row!(1), row!(2)),
                (key!(0), key!(1), key!(2), key!(3), key!(4), key!(5), key!(6), key!(7), key!(8), key!(9)),
                at(279.0, 258.0, 119.0, 60.0, skin_button! {
                    recipe: "pin_reset",
                    event: event!(CharServerInput::PinReset),
                }),
                either! {
                    selector: ok_shown,
                    on_true: at(414.0, 192.0, 100.0, 20.0, skin_button! { recipe: "pin_ok", event: event!(CharServerInput::PinConfirm) }),
                    on_false: (),
                },
                either! {
                    selector: next_shown,
                    on_true: at(414.0, 192.0, 100.0, 20.0, skin_button! { recipe: "pin_next", event: event!(CharServerInput::PinConfirm) }),
                    on_false: (),
                },
                at(414.0, 220.0, 100.0, 20.0, skin_button! {
                    recipe: "pin_change",
                    selected: ComputedSelector::new_default(|state: &ClientState| state.char_server.pin_change_off()),
                    disabled: ComputedSelector::new_default(|state: &ClientState| state.char_server.pin_change_off()),
                    event: event!(CharServerInput::PinChange),
                }),
                at(414.0, 276.0, 100.0, 20.0, skin_button! { recipe: "pin_cancel", event: event!(CharServerInput::PinCancel) }),
            ),
        };

        window! {
            title: strings::title("Second password", |_| "Second password".to_owned()),
            class: Self::window_class(),
            theme: InterfaceThemeType::Menu,
            closable: false,
            frame: selectors::frame(recipe::PINCODE),
            title_height: selectors::sized(theme().window().title_height(), 0.0, PIN_DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, PIN_DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, PIN_DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, PIN_DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), PIN_DESIGN.0, PIN_DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), PIN_DESIGN.0, PIN_DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), PIN_DESIGN.1, PIN_DESIGN),
            maximum_height: selectors::sized(theme().window().maximum_height(), PIN_DESIGN.1, PIN_DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin_elements,
                on_false: (
                    text! { text: super::PIN_LINE_2 },
                    button! { text: "OK", event: event!(CharServerInput::PinConfirm) },
                    button! { text: "Cancel", event: event!(CharServerInput::PinCancel) },
                ),
            },
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The map list of 0x0840

/// The 0x0840 list window: `UISelectServerWnd` again (mode 0x1E, 0x00821A87 -> 0x0081FD21 -> MakeWindow(2), ctor
/// 0x00A47FB0, vtable 0xD6D728), so the look of the service select window (280x200). It asks the usable maps with
/// SendMsg 0x50 / 0x272C and a pick comes back as 0x272C -> mode 0x1F -> 0x0081FE2F, which sends 0x0841 with the place
/// of the entry in the packet.
pub struct AccessibleMapsWindow;

impl AccessibleMapsWindow {
    pub fn new() -> Self {
        Self
    }
}

const MAPS_DESIGN: Design = (280.0, 200.0);

impl CustomWindow<ClientState> for AccessibleMapsWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::AccessibleMaps)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let selected = PageState::default();
        let confirm = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            if let Some((map_number, _)) = state.get(&client_state().char_server().accessible_maps()).get(selected.get()) {
                queue.queue(InputEvent::CharServer(CharServerInput::PickMap { map_number: *map_number }));
            }
        };
        let skin_elements = fixed_layout! {
            width: MAPS_DESIGN.0,
            height: MAPS_DESIGN.1 - 17.0,
            scale: selectors::scale_selector(MAPS_DESIGN),
            children: (
                at(13.0, 5.0, 256.0, 145.0, MapList { selected, handlers: Vec::new() }),
                at(190.0, 159.0, 42.0, 20.0, skin_button! {
                    recipe: "ok",
                    event: confirm,
                }),
                at(235.0, 159.0, 42.0, 20.0, skin_button! {
                    recipe: "cancel",
                    event: InputEvent::CharServer(CharServerInput::CloseMaps),
                }),
            ),
        };

        window! {
            title: strings::title("Select Service:", |_| "Select Service:".to_owned()),
            class: Self::window_class(),
            theme: InterfaceThemeType::Menu,
            frame: selectors::frame(recipe::DIALOG),
            title_height: selectors::sized(theme().window().title_height(), 17.0, MAPS_DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, MAPS_DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, MAPS_DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, MAPS_DESIGN),
            minimum_width: selectors::sized(450.0, MAPS_DESIGN.0, MAPS_DESIGN),
            maximum_width: selectors::sized(450.0, MAPS_DESIGN.0, MAPS_DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), 0.0, MAPS_DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin_elements,
                on_false: (
                    text! { text: "Select Service:" },
                ),
            },
        }
    }
}

struct SelectMapRow {
    selected: PageState,
    index: usize,
}

impl ClickHandler<ClientState> for SelectMapRow {
    fn handle_click(&self, _: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        self.selected.set(self.index);
    }
}

/// One line per usable map (the name), the clicked line stays selected.
struct MapList {
    selected: PageState,
    handlers: Vec<Box<dyn ClickHandler<ClientState>>>,
}

impl Element<ClientState> for MapList {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(
        &mut self,
        state: &State<ClientState>,
        _: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        let count = state.get(&client_state().char_server().accessible_maps()).len();
        self.handlers.truncate(count);
        for index in self.handlers.len()..count {
            self.handlers.push(Box::new(SelectMapRow {
                selected: self.selected,
                index,
            }));
        }

        with_single_resolver(resolvers, |resolver| {
            let available = resolver.push_available_area();
            BaseLayoutInfo {
                area: resolver.with_height(available.height.unwrap_or(0.0)),
            }
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let scale = current_fixed_scale();
        let row_height = 15.0 * scale;
        let area = layout_info.area;

        layout.add_rectangle(
            area,
            CornerDiameter::uniform(0.0),
            Color::rgb_u8(247, 247, 247),
            Color::TRANSPARENT,
            ShadowPadding::uniform(0.0),
        );
        for (index, (_, name)) in state.get(&client_state().char_server().accessible_maps()).iter().enumerate() {
            let row = Area {
                left: area.left,
                top: area.top + index as f32 * row_height,
                width: area.width,
                height: row_height,
            };
            if row.top + row.height > area.top + area.height {
                break;
            }
            let hovered = row.check().run(layout);
            if hovered {
                layout.register_click_handler(MouseButton::Left, &*self.handlers[index]);
            }
            if hovered || self.selected.get() == index {
                layout.add_rectangle(
                    row,
                    CornerDiameter::uniform(0.0),
                    Color::rgb_u8(206, 222, 255),
                    Color::TRANSPARENT,
                    ShadowPadding::uniform(0.0),
                );
            }
            layout.add_bitmap_text(
                Area {
                    height: 12.0 * scale,
                    ..row
                },
                name,
                Color::BLACK,
                HorizontalAlignment::Left {
                    offset: 3.0 * scale,
                    border: 0.0,
                },
                9,
                false,
                scale,
            );
        }
    }
}