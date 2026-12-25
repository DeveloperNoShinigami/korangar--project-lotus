//! Shortcut List (Alt+M, window 0x56, 375x260): "Alt + n" at (20, 23 + 21 i), an edit box of 50 characters at
//! (83, 20 + 21 i), 270x16 on #E8E8E8, for Alt+1..Alt+0 (hotkey.lub HOTKEY_3 MACRO_1..10); "view" (btn_view) at
//! (325, 235) opens the Emoji List.

use korangar_interface::components::text_box::DefaultHandler;
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::layout::{Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::current_fixed_scale;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::{ManuallyAssertExt, State, VecIndexExt};

use super::{FONT, Origin, Send, TITLE, button, fill, text};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors};
use crate::interface::windows::WindowClass;
use crate::loaders::OverflowBehavior;
use crate::settings::GameSettingsPathExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

const DESIGN: Design = (375.0, 260.0);
const MAXIMUM_LENGTH: usize = 50;
const FIELD: Color = Color::rgb_u8(0xE8, 0xE8, 0xE8);

struct Body {
    view: Send,
}

impl Element<ClientState> for Body {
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
        for row in 0..10 {
            let y = 21.0 * row as f32;
            text(layout, origin, 20.0, 23.0 + y, &format!("Alt + {}", (row + 1) % 10), Color::BLACK, FONT);
            fill(layout, origin.at(83.0, 20.0 + y, 270.0, 16.0), FIELD);
        }
        button(layout, origin, "btn_view", 325.0, 235.0, &self.view);
    }
}

#[derive(Default)]
pub struct ShortcutListWindow;

impl CustomWindow<ClientState> for ShortcutListWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::ShortcutList)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        macro_rules! macro_field {
            ($row:literal, $focus:ident) => {{
                struct $focus;
                let path = client_state().game_settings().macros().index($row).manually_asserted();
                at(83.0, 20.0 + 21.0 * $row as f32 - TITLE, 270.0, 16.0, text_box! {
                    ghost_text: "",
                    state: path,
                    input_handler: DefaultHandler::<_, _, MAXIMUM_LENGTH>::new(path, |_: &State<ClientState>, _: &mut EventQueue<ClientState>| {}),
                    focus_id: $focus,
                    hidable: false,
                    foreground_color: Color::BLACK,
                    hovered_foreground_color: Color::BLACK,
                    focused_foreground_color: Color::BLACK,
                    background_color: Color::TRANSPARENT,
                    hovered_background_color: Color::TRANSPARENT,
                    focused_background_color: Color::TRANSPARENT,
                    hide_icon_color: Color::TRANSPARENT,
                    hovered_hide_icon_color: Color::TRANSPARENT,
                    shadow_color: Color::TRANSPARENT,
                    shadow_padding: crate::graphics::ShadowPadding::default(),
                    height: selectors::scaled(16.0),
                    font_size: selectors::scaled_font(12.0),
                    corner_diameter: crate::graphics::CornerDiameter::uniform(0.0),
                    horizontal_alignment: HorizontalAlignment::Left { offset: 2.0, border: 2.0 },
                    overflow_behavior: OverflowBehavior::Shrink,
                })
            }};
        }

        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, Body { view: Send(InputEvent::ToggleEmotionListWindow) }),
                macro_field!(0, Macro1),
                macro_field!(1, Macro2),
                macro_field!(2, Macro3),
                macro_field!(3, Macro4),
                macro_field!(4, Macro5),
                macro_field!(5, Macro6),
                macro_field!(6, Macro7),
                macro_field!(7, Macro8),
                macro_field!(8, Macro9),
                macro_field!(9, Macro10),
            ),
        };

        window! {
            // msgstringtable 574.
            title: String::from("Shortcut List"),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            frame: selectors::frame(recipe::MACRO),
            title_height: selectors::sized(theme().window().title_height(), TITLE, DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), DESIGN.0, DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), DESIGN.0, DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), DESIGN.1, DESIGN),
            maximum_height: selectors::sized(theme().window().maximum_height(), DESIGN.1, DESIGN),
            elements: (elements,),
        }
    }
}
