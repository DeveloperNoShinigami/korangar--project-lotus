//! Command List (Alt+Y, UICommandListWnd 0x70, 250x200; OnDraw 0x590811). The ON/OFF tab lists `CmdOnOffOderList`
//! in two columns, 25 + column * (W - 40) / 2 wide apart, 8 rows of 20 px: grp_online / grp_offline at (x + 2,
//! 20 r + 22), the command at (x + 25, 20 r + 22), the selected entry framed in colorchip (6, 2). The EXE tab draws a
//! vector nothing fills (0x1138B14), so it is empty.

use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::event::{ClickHandler, EventQueue, ScrollHandler};
use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::current_fixed_scale;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::{FONT, Origin, TITLE, fill, text};
use crate::features::options::{OptionsInput, OptionsStatePathExt, data};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::components::{ORIGIN, draw, scroll_bar};
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors};
use crate::interface::windows::WindowClass;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

const DESIGN: Design = (250.0, 200.0);
const VISIBLE_ROWS: usize = 8;
const SEPARATOR: Color = Color::rgb_u8(200, 200, 200);
const SELECTED: Color = Color::rgb_u8(112, 159, 237);

fn rows() -> usize {
    data::data().on_off.len().div_ceil(2)
}

/// Click on an entry: selects it and switches the command.
struct Pick(usize);

impl ClickHandler<ClientState> for Pick {
    fn handle_click(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        state.update_value(client_state().options().command_row(), Some(self.0));
        if let Some(name) = data::data().on_off.get(self.0) {
            queue.queue(InputEvent::Options(OptionsInput::SetCommand {
                name: name.clone(),
                value: None,
            }));
        }
    }
}

struct SetTab(usize);

impl ClickHandler<ClientState> for SetTab {
    fn handle_click(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        state.update_value(client_state().options().command_tab(), self.0);
        state.update_value(client_state().options().command_scroll(), 0);
    }
}

struct Scroll(bool);

impl ClickHandler<ClientState> for Scroll {
    fn handle_click(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        let maximum = rows().saturating_sub(VISIBLE_ROWS);
        let up = self.0;
        state.update_value_with(client_state().options().command_scroll(), move |scroll: &mut usize| {
            *scroll = match up {
                true => scroll.saturating_sub(1),
                false => (*scroll + 1).min(maximum),
            }
        });
    }
}

struct Body {
    picks: Vec<Pick>,
    tabs: [SetTab; 2],
    up: Scroll,
    down: Scroll,
}

impl ScrollHandler<ClientState> for Body {
    fn handle_scroll(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>, delta: f32) -> bool {
        match delta > 0.0 {
            true => self.up.handle_click(state, queue),
            false => self.down.handle_click(state, queue),
        }
        true
    }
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
        let (w, h) = DESIGN;
        let options_path = client_state().options();
        let options = state.get(&options_path);
        let settings_path = client_state().game_settings();
        let settings = state.get(&settings_path);

        for index in 0..((h - 42.0) / 8.0).ceil() as usize {
            draw(layout, "itemwin_left", origin.at(0.0, 19.0 + 8.0 * index as f32, 20.0, 8.0), ORIGIN);
        }
        for index in 0..((h - 38.0) / 8.0).ceil() as usize {
            draw(layout, "itemwin_right", origin.at(w - 20.0, 17.0 + 8.0 * index as f32, 20.0, 8.0), ORIGIN);
        }
        fill(layout, origin.at(18.0, 17.0, 1.0, h - 21.0), SEPARATOR);

        // tab_cmd_01 (ON/OFF selected) / tab_cmd_02 (EXE selected), 20x89 at (0, 17); the upper half is ON/OFF.
        let tab = options.command_tab.min(1);
        draw(layout, &format!("tab_cmd_0{}", tab + 1), origin.at(0.0, 17.0, 20.0, 89.0), ORIGIN);
        for (index, handler) in self.tabs.iter().enumerate() {
            let area = origin.at(0.0, 17.0 + 44.0 * index as f32, 20.0, 44.0);
            if area.check().run(layout) {
                layout.register_click_handler(MouseButton::Left, handler);
            }
        }

        if origin.at(0.0, TITLE, w, h - TITLE).check().dont_mark().run(layout) {
            layout.register_scroll_handler(self);
        }

        let column_width = (w - 40.0) / 2.0;
        let entries = match tab {
            0 => data::data().on_off.as_slice(),
            _ => &[],
        };
        for row in 0..VISIBLE_ROWS {
            for column in 0..2 {
                let index = (options.command_scroll + row) * 2 + column;
                let Some(name) = entries.get(index) else { continue };
                let x = 25.0 + column_width * column as f32;
                let y = 20.0 * row as f32;
                if options.command_row == Some(index) {
                    fill(layout, origin.at(x, y + 19.0, column_width, 20.0), SELECTED);
                    fill(layout, origin.at(x + 1.0, y + 20.0, column_width - 2.0, 18.0), Color::WHITE);
                }
                let area = origin.at(x, y + 19.0, column_width, 20.0);
                if area.check().run(layout) {
                    layout.register_click_handler(MouseButton::Left, &self.picks[index]);
                }
                let icon = if settings.command(name) { "grp_online" } else { "grp_offline" };
                draw(layout, icon, origin.at(x + 2.0, y + 22.0, 15.0, 15.0), ORIGIN);
                text(layout, origin, x + 25.0, y + 22.0, name, Color::BLACK, FONT);
            }
        }

        let total = if tab == 0 { rows() } else { 0 };
        let (bar_left, bar_top, bar_height) = (w - 15.0, 14.0, h - 38.0);
        let bar = |y: f32, height: f32| origin.at(bar_left, bar_top + y, 13.0, height);
        scroll_bar(layout, &bar, bar_height, total, VISIBLE_ROWS, options.command_scroll);
        if total > VISIBLE_ROWS {
            for (area, handler) in [(bar(1.0, 13.0), &self.up), (bar(bar_height - 14.0, 13.0), &self.down)] {
                if area.check().run(layout) {
                    layout.register_click_handler(MouseButton::Left, handler);
                }
            }
        }
    }
}

#[derive(Default)]
pub struct CommandListWindow;

impl CustomWindow<ClientState> for CommandListWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::CommandList)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let body = Body {
            picks: (0..data::data().on_off.len()).map(Pick).collect(),
            tabs: [SetTab(0), SetTab(1)],
            up: Scroll(true),
            down: Scroll(false),
        };
        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, body),),
        };

        window! {
            // msgstringtable 2010, drawn at (17, 2).
            title: String::from("Command List"),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            frame: selectors::frame(recipe::COMMAND),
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
