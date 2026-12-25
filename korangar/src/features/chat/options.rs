//! The battle message option window of the original client (`UIBattleMsgOptionWnd`, kro_c1.exe OnCreate 0x5C1710,
//! OnDraw 0x5CCE20): the message categories of the selected chat tab, 280x200. `battle_option2` opens it.

use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::event::{ClickHandler, EventQueue, ScrollHandler};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::window::{CustomWindow, Window};
use rust_state::{Path, PathExt, State};

use crate::graphics::Color;
use crate::interface::skin::{recipe, selectors};
use crate::interface::windows::{ChatWindowState, ChatWindowStatePathExt, WindowClass};
use crate::state::ClientState;
use crate::state::theme::InterfaceThemeType;

const WIDTH: f32 = 280.0;
const HEIGHT: f32 = 200.0;
const TITLE: f32 = 17.0;
/// msgstringtable rows of the 22 categories (ctor 0x5B3A60); 1549 (search party) is not listed (0x5CCF92).
pub const CATEGORY_MESSAGES: [u32; 22] = [
    1291, 1277, 1278, 1279, 1280, 1281, 1282, 1283, 1284, 1285, 1286, 1287, 1288, 1331, 1549, 1618, 1619, 1620, 1622, 1623, 2365, 2980,
];
const HIDDEN: usize = 14;
const VISIBLE_ROWS: usize = 8;
/// colorchip.bmp (14, 6) and (6, 2): the separator line and the selected row.
const SEPARATOR: Color = Color::rgb_u8(200, 200, 200);
const SELECTED: Color = Color::rgb_u8(112, 159, 237);

fn listed() -> impl Iterator<Item = usize> {
    (0..CATEGORY_MESSAGES.len()).filter(|category| *category != HIDDEN)
}

fn all_listed() -> u32 {
    listed().fold(0, |mask, category| mask | 1 << category)
}

/// Click on a row: selects it and toggles the category in the selected tab.
struct PickCategory<A> {
    window: A,
    category: usize,
}

impl<A: Path<ClientState, ChatWindowState>> ClickHandler<ClientState> for PickCategory<A> {
    fn handle_click(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        let bit = 1 << self.category;
        state.update_value_with(self.window, move |window| {
            if let Some(tab) = window.option_tab_mut() {
                tab.categories ^= bit;
            }
        });
        state.update_value(self.window.option_row(), self.category);
    }
}

/// The checkbox at the bottom: every listed category on, or all off when they are on already.
struct AllOn<A>(A);

impl<A: Path<ClientState, ChatWindowState>> ClickHandler<ClientState> for AllOn<A> {
    fn handle_click(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        state.update_value_with(self.0, move |window| {
            if let Some(tab) = window.option_tab_mut() {
                tab.categories = match tab.categories & all_listed() == all_listed() {
                    true => tab.categories & !all_listed(),
                    false => tab.categories | all_listed(),
                };
            }
        });
    }
}

struct OptionsBody<A> {
    window: A,
    labels: Vec<String>,
    picks: Vec<PickCategory<A>>,
    all_on: AllOn<A>,
    up: ScrollRows<A>,
    down: ScrollRows<A>,
}

/// Moves the category list by one row (wheel, scroll bar arrows), within 0..=listed - visible.
struct ScrollRows<A>(A, bool);

impl<A: Path<ClientState, ChatWindowState>> ClickHandler<ClientState> for ScrollRows<A> {
    fn handle_click(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        let maximum = listed().count() - VISIBLE_ROWS;
        let up = self.1;
        state.update_value_with(self.0.option_scroll(), move |scroll| {
            *scroll = match up {
                true => scroll.saturating_sub(1),
                false => (*scroll + 1).min(maximum),
            }
        });
    }
}

impl<A: Path<ClientState, ChatWindowState>> ScrollHandler<ClientState> for OptionsBody<A> {
    fn handle_scroll(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>, delta: f32) -> bool {
        match delta > 0.0 {
            true => self.up.handle_click(state, queue),
            false => self.down.handle_click(state, queue),
        }
        true
    }
}

impl<A: Path<ClientState, ChatWindowState>> Element<ClientState> for OptionsBody<A> {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| {
            let available = resolver.push_available_area();
            BaseLayoutInfo {
                area: resolver.with_height(available.height.unwrap_or(0.0)),
            }
        })
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        use korangar_interface::prelude::{HorizontalAlignment, current_fixed_scale};

        use crate::graphics::{CornerDiameter, ShadowPadding};
        use crate::interface::skin::components::{ORIGIN, draw, scroll_bar};
        use crate::renderer::LayoutExt;

        // Window coordinates of the exe; the element starts below the title strip.
        let scale = current_fixed_scale();
        let at = |x: f32, y: f32, width: f32, height: f32| Area {
            left: info.area.left + x * scale,
            top: info.area.top + (y - TITLE) * scale,
            width: width * scale,
            height: height * scale,
        };
        let fill = |layout: &mut WindowLayout<'a, ClientState>, area: Area, color: Color| {
            layout.add_rectangle(area, CornerDiameter::uniform(0.0), color, Color::TRANSPARENT, ShadowPadding::default());
        };
        let (w, h) = (WIDTH, HEIGHT);

        // itemwin_left from y 19 and itemwin_right from y 17 in 8 px steps, the separator at x 18.
        for index in 0..((h - 42.0) / 8.0).ceil() as usize {
            draw(layout, "itemwin_left", at(0.0, 19.0 + 8.0 * index as f32, 20.0, 8.0), ORIGIN);
        }
        for index in 0..((h - 38.0) / 8.0).ceil() as usize {
            draw(layout, "itemwin_right", at(w - 20.0, 17.0 + 8.0 * index as f32, 20.0, 8.0), ORIGIN);
        }
        fill(layout, at(18.0, 17.0, 1.0, h - 21.0), SEPARATOR);

        if at(0.0, TITLE, w, h - TITLE).check().dont_mark().run(layout) {
            layout.register_scroll_handler(self);
        }

        let window = state.get(&self.window);
        let categories = window.option_tab().map_or(0, |tab| tab.categories);
        let left = HorizontalAlignment::Left { offset: 0.0, border: 0.0 };
        for (row, category) in listed().skip(window.option_scroll).take(VISIBLE_ROWS).enumerate() {
            let y = 22.0 + 20.0 * row as f32;
            if category == window.option_row {
                fill(layout, at(25.0, y - 3.0, w - 40.0, 20.0), SELECTED);
                fill(layout, at(26.0, y - 2.0, w - 42.0, 18.0), Color::WHITE);
            }
            let row_area = at(25.0, y - 3.0, w - 40.0, 20.0);
            if row_area.check().run(layout) {
                layout.register_click_handler(MouseButton::Left, &self.picks[category]);
            }
            let icon = match categories & (1 << category) != 0 {
                true => "grp_online",
                false => "grp_offline",
            };
            draw(layout, icon, at(27.0, y, 15.0, 15.0), ORIGIN);
            layout.add_bitmap_text(at(50.0, y, w - 70.0, 14.0), &self.labels[category], Color::BLACK, left, 9, false, scale);
        }

        // UIScrollBar at (w - 15, 14), h - 38 high (0x5C1765).
        let (bar_left, bar_top, bar_height) = (w - 15.0, 14.0, h - 38.0);
        let bar = |y: f32, height: f32| at(bar_left, bar_top + y, 13.0, height);
        scroll_bar(layout, &bar, bar_height, listed().count(), VISIBLE_ROWS, window.option_scroll);
        for (area, handler) in [(bar(1.0, 13.0), &self.up), (bar(bar_height - 14.0, 13.0), &self.down)] {
            if area.check().run(layout) {
                layout.register_click_handler(MouseButton::Left, handler);
            }
        }

        let checkbox = match categories & all_listed() == all_listed() {
            true => "checkbox_1",
            false => "checkbox_0",
        };
        let checkbox_area = at(20.0, h - 16.0, 70.0, 12.0);
        if checkbox_area.check().run(layout) {
            layout.register_click_handler(MouseButton::Left, &self.all_on);
        }
        draw(layout, checkbox, at(20.0, h - 16.0, 10.0, 10.0), ORIGIN);
    }
}

/// The option window of one chat tab ([`ChatWindowState::option_tab`]) of the chat window at `window`.
pub struct BattleOptionsWindow<A> {
    window: A,
    suffix: String,
    labels: Vec<String>,
}

impl<A> BattleOptionsWindow<A> {
    /// `labels`: the msgstringtable rows of [`CATEGORY_MESSAGES`]. The title is the tab name followed by `suffix`,
    /// msgstringtable 1777 " message log settings": the ctor's 1289 is replaced by message 6 / 0xB9 (0x5D5389),
    /// which every opening sends.
    pub fn new(window: A, suffix: String, labels: Vec<String>) -> Self {
        Self { window, suffix, labels }
    }
}

impl<A: Path<ClientState, ChatWindowState>> CustomWindow<ClientState> for BattleOptionsWindow<A> {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::BattleOptions)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let design = (WIDTH, HEIGHT);
        let window = self.window;
        let body = fixed_layout! {
            width: WIDTH,
            height: HEIGHT - TITLE,
            scale: selectors::scale_selector(design),
            children: (
                at(0.0, 0.0, WIDTH, HEIGHT - TITLE, OptionsBody {
                    window,
                    labels: self.labels,
                    picks: (0..CATEGORY_MESSAGES.len()).map(|category| PickCategory { window, category }).collect(),
                    all_on: AllOn(window),
                    up: ScrollRows(window, true),
                    down: ScrollRows(window, false),
                }),
            ),
        };

        let suffix = self.suffix;
        let title = ComputedSelector::new_default(move |state: &ClientState| {
            let name = window.follow_safe(state).option_tab().map_or("", |tab| tab.name.as_str());
            format!("{name}{suffix}")
        });

        window! {
            title: title,
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            frame: selectors::frame(recipe::DIALOG),
            title_height: selectors::sized(theme().window().title_height(), TITLE, design),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, design),
            gaps: selectors::sized(theme().window().gaps(), 0.0, design),
            border: selectors::sized(theme().window().border(), 0.0, design),
            minimum_width: selectors::sized(theme().window().minimum_width(), WIDTH, design),
            maximum_width: selectors::sized(theme().window().maximum_width(), WIDTH, design),
            minimum_height: selectors::sized(theme().window().minimum_height(), HEIGHT, design),
            maximum_height: selectors::sized(theme().window().maximum_height(), HEIGHT, design),
            elements: body,
        }
    }
}
