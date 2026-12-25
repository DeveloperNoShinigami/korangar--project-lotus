//! The friend mode of UIMessengerGroupWnd (MakeWindow 0x22, kro_c1.exe ctor 0x9E4D50, OnDraw 0x9E6A10), the request box
//! UIJoinFriendAcceptWnd (0x6D), the delete question (UIMessageBox, msgstringtable 356) and UIFriendOptionWnd (0x44).
//! The windows draw themselves in exe window coordinates (the title strip is the first 17 px).

use std::cell::Cell;

use korangar_interface::event::{ClickHandler, EventQueue, ScrollHandler};
use korangar_interface::layout::tooltip::TooltipExt;
use korangar_interface::layout::{MouseButton, WindowLayout};
use korangar_interface::window::{CustomWindow, Window};
use ragnarok_packets::{AccountId, CharacterId};
use rust_state::State;

use super::data::FriendsClanData;
use super::input::{FriendsInput, wheel_step};
use super::state::{FriendsStatePathExt, rows_of};
use crate::features::party::windows::widgets::{Clicks, checkbox, image_button};
use crate::features::party::windows::{Body, Draw, FONT, Origin, TITLE, fill, message_box, party_window, request_box, text, text_width};
use crate::features::party::{PartyInput, PartyStatePathExt};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::components::{ORIGIN, draw, scroll_bar};
use crate::interface::skin::selectors;
use crate::interface::skin::selectors::Design;
use crate::interface::windows::WindowClass;
use crate::settings::GameSettingsPathExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

/// 273 x 326 relaid out for the friend mode (0x9EA62E: h -= (h - 0x3A) mod 23).
pub const DESIGN: Design = (273.0, 311.0);
/// Layout 1 ([+0x248] = 1): 243 x 179 (0x9EA62E), snapped to 173.
const COMPACT_DESIGN: Design = (243.0, 173.0);
/// The tallest the friend mode gets (0x9EA62E clamps 13 or more rows to 12: 12 * 23 + 0x3A).
const MAXIMUM_HEIGHT: f32 = 334.0;
/// The size a messenger opens with in its layout (msg 7 with 273 x 326 / 243 x 179 after the snap).
pub fn default_design(compact: &bool) -> Design {
    match compact {
        true => COMPACT_DESIGN,
        false => DESIGN,
    }
}
/// The party window's frame (same window).
const MESSENGER_FRAME: u32 = 101;
/// The same frame at 243 wide with the maximize button (id 0x203).
const COMPACT_FRAME: u32 = 1804;
const OPTION_FRAME: u32 = 1803;
const OPTION_DESIGN: Design = (213.0, 90.0);
const ROW: f32 = 23.0;
const ROWS_TOP: f32 = 17.0;

/// colorchip.bmp (6, 2).
const SELECTION: Color = Color::rgb_u8(112, 159, 237);
const EDGE: Color = Color::rgb_u8(192, 192, 192);


fn event(input: FriendsInput) -> InputEvent {
    InputEvent::Friends(input)
}

struct Tip;

/// The row under the mouse at the last layout: left (select), right (menu) and double click (1:1 chat).
struct RowHandler {
    button: MouseButton,
    index: Cell<Option<usize>>,
    mouse: Cell<(f32, f32)>,
}

impl ClickHandler<ClientState> for RowHandler {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        let index = self.index.get();
        let (left, top) = self.mouse.get();
        queue.queue(event(match self.button {
            MouseButton::Right => FriendsInput::OpenMenu { index, left, top },
            MouseButton::DoubleLeft => FriendsInput::Chat,
            _ => FriendsInput::Select { index },
        }));
    }
}

/// The wheel over the body: the first visible row, the step and the last first row at the last layout.
struct Wheel {
    first: Cell<isize>,
    step: Cell<isize>,
    last: Cell<isize>,
}

impl ScrollHandler<ClientState> for Wheel {
    fn handle_scroll(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>, delta: f32) -> bool {
        let step = if delta > 0.0 { -self.step.get() } else { self.step.get() };
        queue.queue(event(FriendsInput::Scroll {
            first: (self.first.get() + step).clamp(0, self.last.get()),
        }));
        true
    }
}

struct List {
    /// msgstringtable 98, 99, 100, 355, 351, 1626, 1627, 102, 103, 581.
    texts: [String; 10],
    rows: [RowHandler; 3],
    wheel: Wheel,
    /// Layout 1 (243 wide, no backdrops).
    compact: bool,
    /// The exe tables (the name colours).
    data: &'static FriendsClanData,
}

impl Draw for List {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let friends_path = client_state().friends();
        let friends = state.get(&friends_path);
        let locked = *state.get(&client_state().party().locked());
        let width = if self.compact { COMPACT_DESIGN.0 } else { DESIGN.0 };
        // The window height in design pixels: the body starts below the 17 px title strip.
        let height = (origin.area.height / origin.scale).round() + TITLE;
        let toolbar_y = height - 40.0;
        let rows = rows_of(height);

        // The title bar button at (w - 28, 3): minimize 0xC2 (layout 1) or, in layout 1, maximize 0x203 (layout 0).
        clicks.area(layout, origin.at(width - 28.0, 3.0, 11.0, 11.0), event(FriendsInput::SetLayout { compact: !self.compact }));

        // 0x9E6A10: white body with a C0C0C0 outline over (0, 17, w, h - 38), then the toolbar band at h - 40.
        fill(layout, origin.at(0.0, 17.0, width, height - 38.0), EDGE);
        fill(layout, origin.at(1.0, 18.0, width - 2.0, height - 40.0), Color::WHITE);
        draw(layout, "mesbtn_left", origin.at(0.0, toolbar_y, 7.0, 20.0), ORIGIN);
        let tiles = ((width - 14.0) / 7.0).ceil() as usize;
        for tile in 0..tiles {
            draw(layout, "mesbtn_mid", origin.at(7.0 + 7.0 * tile as f32, toolbar_y, 7.0, 20.0), ORIGIN);
        }
        draw(layout, "mesbtn_right", origin.at(width - 7.0, toolbar_y, 7.0, 20.0), ORIGIN);
        // 0x9E6BE4: the backdrops only in layout 0.
        if !self.compact {
            draw(layout, "img_friend1", origin.at(147.0, 36.0, 112.0, 130.0), ORIGIN);
            draw(layout, "img_friend2", origin.at(99.0, 193.0, 172.0, 74.0), ORIGIN);
        }

        // Toolbar (x 5 + 26 i): Send Message and Information stay disabled in friend mode.
        let slot = |index: f32| (5.0 + 26.0 * index, toolbar_y, 26.0, 20.0);
        let buttons: [(&str, Option<InputEvent>, usize); 6] = [
            ("mesbtn_01_disable", None, 0),
            ("mesbtn_02", Some(event(FriendsInput::Chat)), 1),
            ("mesbtn_03_disable", None, 2),
            ("mesbtn_04", Some(event(FriendsInput::ToggleOptions)), 3),
            ("mesbtn_05", Some(event(FriendsInput::AskRemove)), 4),
            match locked {
                true => ("mesbtn_06", Some(InputEvent::Party(PartyInput::ToggleLock)), 5),
                false => ("mesbtn_07", Some(InputEvent::Party(PartyInput::ToggleLock)), 6),
            },
        ];
        for (index, (name, action, tip)) in buttons.into_iter().enumerate() {
            let rect = slot(index as f32);
            let hovered = match action {
                Some(action) => image_button(layout, origin, clicks, name, rect, action),
                None => {
                    let area = origin.at(rect.0, rect.1, rect.2, rect.3);
                    draw(layout, name, area, ORIGIN);
                    area.check().run(layout)
                }
            };
            if hovered {
                layout.add_tooltip(&self.texts[tip], Tip.tooltip_id());
            }
        }

        // Radios Friend (4, h - 16) checked and Party (64, h - 16).
        let footer = height - 16.0;
        clicks.area(layout, origin.at(64.0, footer, 13.0 + text_width(&self.texts[8], FONT), 12.0), InputEvent::Party(PartyInput::ToggleWindow));
        draw(layout, "radiobtn_on", origin.at(4.0, footer, 12.0, 12.0), ORIGIN);
        text(layout, origin, 17.0, footer - 1.0, &self.texts[7], Color::BLACK, FONT);
        draw(layout, "radiobtn_off", origin.at(64.0, footer, 12.0, 12.0), ORIGIN);
        text(layout, origin, 77.0, footer - 1.0, &self.texts[8], Color::BLACK, FONT);

        // Scrollbar (w - 15, 17), h - 58 high, only with more rows than fit (0x9E8610).
        let bar_height = height - 58.0;
        let total = friends.list.len();
        let last = total.saturating_sub(rows) as isize;
        let scroll = (friends.scroll as isize).min(last) as usize;
        if total > rows {
            let first = scroll as isize;
            clicks.area(layout, origin.at(width - 15.0, 17.0, 13.0, 13.0), event(FriendsInput::Scroll { first: (first - 1).max(0) }));
            clicks.area(layout, origin.at(width - 15.0, 17.0 + bar_height - 14.0, 13.0, 13.0), event(FriendsInput::Scroll { first: (first + 1).min(last) }));
            scroll_bar(layout, |y, h| origin.at(width - 15.0, 17.0 + y, 13.0, h), bar_height, total, rows, scroll);
        }

        // Rows: badge (X0 + 2, 21 + 23 r) when online, selection bar (X0 + 17, 21 + 23 r), name (X0 + 19, 22 + 23 r) with
        // X0 = 5 (layout 0) or 4 (layout 1) (0x9E6CFC).
        let x0 = if self.compact { 4.0 } else { 5.0 };
        for (row, index) in (scroll..total).take(rows).enumerate() {
            let friend = &friends.list[index];
            let y = ROWS_TOP + ROW * row as f32;
            let name = match friend.name.is_empty() {
                true => self.texts[9].as_str(),
                false => friend.name.as_str(),
            };
            if friends.selected == Some(index) {
                fill(layout, origin.at(x0 + 17.0, y + 4.0, text_width(name, FONT) + 3.0, 16.0), SELECTION);
            }
            let (red, green, blue) = self.data.name_color(friends.color_index(index));
            text(layout, origin, x0 + 19.0, y + 4.0, name, Color::rgb_u8(red, green, blue), FONT);
            if friends.is_online(friend) {
                draw(layout, "grp_online", origin.at(x0 + 2.0, y + 4.0, 15.0, 15.0), ORIGIN);
            }
        }

        // The body below the title (0x9E7DE0 / 0x9E5240): x in [2, w - 2], rows from y 17.
        let body = origin.at(0.0, ROWS_TOP, width, height - ROWS_TOP);
        if body.check().run(layout) {
            let mouse = layout.get_mouse_position();
            let x = (mouse.left - origin.area.left) / origin.scale;
            let y = (mouse.top - origin.area.top) / origin.scale + TITLE;
            let row = ((y - ROWS_TOP) / ROW).floor();
            let index = (x >= 2.0 && x < width - 2.0 && row >= 0.0 && (row as usize) < rows)
                .then(|| scroll + row as usize)
                .filter(|index| *index < total);
            // 0x9E85C0: the wheel scrolls min(3, visible - 1) rows while the list needs the scrollbar.
            if total > rows {
                self.wheel.first.set(scroll as isize);
                self.wheel.step.set(wheel_step(rows));
                self.wheel.last.set(last);
                layout.register_scroll_handler(&self.wheel);
            }
            for handler in &self.rows {
                handler.index.set(index);
                // The menu opens at the mouse in interface pixels (the units of `open_window_at`).
                let menu = layout.to_interface_position(mouse);
                handler.mouse.set((menu.left, menu.top));
                layout.register_click_handler(handler.button, handler);
            }
        }
    }
}

/// The friend mode of the messenger (Alt+H).
pub struct FriendListWindow {
    pub texts: [String; 10],
    /// Layout 1 ([+0x248]): 243 wide.
    pub compact: bool,
    pub data: &'static FriendsClanData,
}

impl CustomWindow<ClientState> for FriendListWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::FriendList)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let handler = |button| RowHandler {
            button,
            index: Cell::new(None),
            mouse: Cell::new((0.0, 0.0)),
        };
        let compact = self.compact;
        let body = Body::new(List {
            texts: self.texts,
            rows: [handler(MouseButton::Left), handler(MouseButton::Right), handler(MouseButton::DoubleLeft)],
            wheel: Wheel {
                first: Cell::new(0),
                step: Cell::new(1),
                last: Cell::new(0),
            },
            compact,
            data: self.data,
        });
        let (design, frame, minimum_height) = match compact {
            true => (COMPACT_DESIGN, COMPACT_FRAME, COMPACT_DESIGN.1),
            false => (DESIGN, MESSENGER_FRAME, DESIGN.1),
        };
        // The body fills the window below the title strip; the window is as wide as the layout and snaps in rows of 23
        // between its default height and 334 (0x9EA62E).
        let elements = fixed_layout! {
            width: design.0,
            height: 0.0,
            scale: selectors::scale_selector(DESIGN),
            children: (at_relative(0.0, 0.0, design.0, 0.0, [0.0, 0.0, 0.0, 1.0], body),),
        };

        window! {
            title: client_state().friends().title(),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            resizable: selectors::is_original(),
            frame: selectors::frame(frame),
            title_height: selectors::sized(theme().window().title_height(), TITLE, DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), design.0, DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), design.0, DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), minimum_height, DESIGN),
            maximum_height: selectors::sized(theme().window().maximum_height(), MAXIMUM_HEIGHT, DESIGN),
            elements: (elements,),
        }
    }
}

/// UIJoinFriendAcceptWnd: msgstringtable 818 with the name; OK / Cancel answer 0x0208.
pub struct FriendRequestWindow {
    pub text: String,
}

impl CustomWindow<ClientState> for FriendRequestWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::FriendRequest)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        request_box(
            self.text,
            Self::window_class(),
            event(FriendsInput::Answer { accept: true }),
            event(FriendsInput::Answer { accept: false }),
        )
    }
}

/// The delete question (msgstringtable 356, caption "Message").
pub struct FriendConfirmWindow {
    pub text: String,
    pub target: Option<(AccountId, CharacterId)>,
}

impl CustomWindow<ClientState> for FriendConfirmWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::FriendConfirm)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        message_box(
            self.text,
            Self::window_class(),
            "Message",
            event(FriendsInput::ConfirmRemove { target: self.target }),
            event(FriendsInput::ConfirmRemove { target: None }),
        )
    }
}

struct Options {
    /// msgstringtable 361, 359, 362.
    labels: [String; 3],
}

impl Draw for Options {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let options_path = client_state().game_settings().whisper_options();
        let options = state.get(&options_path);
        // 0x9E48D0: 1 px 0xC0C0C0 line across the window at h - 0x579790(0, 0, 1), the height (21) of basic_interface\btnbar_mid.bmp.
        fill(layout, origin.at(0.0, OPTION_DESIGN.1 - 21.0, OPTION_DESIGN.0, 1.0), EDGE);
        // 0x9E4650: strangers (6, 21), friends (6, 37), alarm (6, 53); 12 high, min(text + 12, w - 15) wide.
        for (row, (index, label)) in [(0, &self.labels[0]), (1, &self.labels[1]), (2, &self.labels[2])].into_iter().enumerate() {
            let y = 21.0 + 16.0 * row as f32;
            let width = (text_width(label, FONT) + 12.0).min(OPTION_DESIGN.0 - 15.0);
            checkbox(
                layout,
                origin,
                clicks,
                (6.0, y, width, 12.0),
                ("checkbox_1", "checkbox_0", 10.0),
                options[index],
                label,
                event(FriendsInput::ToggleOption { index }),
            );
        }
    }
}

/// UIFriendOptionWnd (213 x 90, title msgstringtable 355).
pub struct FriendOptionsWindow {
    /// msgstringtable 355, 361, 359, 362.
    pub texts: [String; 4],
}

impl CustomWindow<ClientState> for FriendOptionsWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::FriendOptions)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let [title, strangers, friends, alarm] = self.texts;
        let body = Body::new(Options {
            labels: [strangers, friends, alarm],
        });
        let elements = fixed_layout! {
            width: OPTION_DESIGN.0,
            height: OPTION_DESIGN.1 - TITLE,
            scale: selectors::scale_selector(OPTION_DESIGN),
            children: (at(0.0, 0.0, OPTION_DESIGN.0, OPTION_DESIGN.1 - TITLE, body),),
        };

        party_window!(title, Self::window_class(), OPTION_FRAME, OPTION_DESIGN, true, (elements,))
    }
}
