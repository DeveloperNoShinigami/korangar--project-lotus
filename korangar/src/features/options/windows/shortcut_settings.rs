//! Shortcut Settings (UIHotKeyWnd 156, 436x432 at wndinfo (300, 100); ctor 0x5B4110; captures gaps-06 / 07 / 07b /
//! 08 / 08b). Tabs at (3, 20); two columns of 18 rows, 20 px from y 40: the label column (135 px) from x 3 / 218,
//! the key column (80 px) at x 138 / 353 on (214, 239, 255) for Skill Bar, (255, 214, 239) for Skill Bar 2,
//! (254, 255, 223) otherwise; #C0C0C0 lines; the selected row (255, 225, 225). More than 36 rows page with
//! arw_left / arw_right and "%d / %d" at y 25. Reset, OK, cancel, close at y H - 25 and "Enable Battle mode".

use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::event::{ClickHandler, EventQueue};
use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::current_fixed_scale;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::{FONT, Flip, LINE, Origin, Send, TITLE, button, checkbox, fill, text, text_width};
use crate::features::options::{OptionsInput, OptionsStatePathExt, TAB_TABLES, data, key_of};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::components::{ORIGIN, draw};
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors};
use crate::interface::windows::WindowClass;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

const DESIGN: Design = (436.0, 432.0);
/// msgstringtable 1491, 3595, 1492, 1493.
const TABS: [&str; 4] = ["Skill Bar", "Skill Bar 2", "Interface", "Macros"];
const ROWS: usize = 18;
const PER_PAGE: usize = ROWS * 2;
const GRID: Color = Color::rgb_u8(0xC0, 0xC0, 0xC0);
const SELECTED: Color = Color::rgb_u8(255, 225, 225);

fn key_fill(table: usize) -> Color {
    match table {
        1 => Color::rgb_u8(214, 239, 255),
        4 => Color::rgb_u8(255, 214, 239),
        _ => Color::rgb_u8(254, 255, 223),
    }
}

fn tab_width(label: &str) -> f32 {
    text_width(label, FONT) + 20.0
}

struct SetTab(usize);

impl ClickHandler<ClientState> for SetTab {
    fn handle_click(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        let tab = self.0;
        state.update_value_with(client_state().options(), move |options| {
            options.shortcut_tab = tab;
            options.shortcut_page = 0;
            options.shortcut_row = None;
            options.capture = None;
        });
    }
}

struct Page(isize);

impl ClickHandler<ClientState> for Page {
    fn handle_click(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        let step = self.0;
        state.update_value_with(client_state().options(), move |options| {
            let entries = data::data().hotkeys[TAB_TABLES[options.shortcut_tab.min(3)] - 1].len();
            let last = entries.div_ceil(PER_PAGE).max(1) - 1;
            options.shortcut_page = options.shortcut_page.saturating_add_signed(step).min(last);
            options.shortcut_row = None;
            options.capture = None;
        });
    }
}

/// Click on a row: selects it and waits for its key.
struct Pick(usize);

impl ClickHandler<ClientState> for Pick {
    fn handle_click(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        let options_path = client_state().options();
        let options = state.get(&options_path);
        let table = TAB_TABLES[options.shortcut_tab.min(3)];
        let index = options.shortcut_page * PER_PAGE + self.0;
        state.update_value(client_state().options().shortcut_row(), Some(index));
        queue.queue(InputEvent::Options(OptionsInput::StartCapture { table, index }));
    }
}

struct Body {
    tabs: [SetTab; 4],
    pages: [Page; 2],
    picks: Vec<Pick>,
    battle: Flip,
    reset: Send,
    ok: Send,
    cancel: Send,
    close: Send,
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
        let tab = options.shortcut_tab.min(3);
        let table = TAB_TABLES[tab];
        let entries = &data::data().hotkeys[table - 1];
        let pages = entries.len().div_ceil(PER_PAGE).max(1);
        let page = options.shortcut_page.min(pages - 1);

        // Tabs from (3, 20): the selected one 17 px high, the others from y 22.
        let mut x0 = 3.0;
        for (index, label) in TABS.iter().enumerate() {
            let width = tab_width(label);
            let x1 = x0 + width;
            let top = if index == tab { 20.0 } else { 22.0 };
            fill(layout, origin.at(x0 + 2.0, top, width - 3.0, 1.0), LINE);
            fill(layout, origin.at(x0 + 1.0, top + 1.0, 1.0, 1.0), LINE);
            fill(layout, origin.at(x1 - 1.0, top + 1.0, 1.0, 1.0), LINE);
            fill(layout, origin.at(x0, top + 2.0, 1.0, 37.0 - top - 2.0), LINE);
            fill(layout, origin.at(x1, top + 2.0, 1.0, 37.0 - top - 2.0), LINE);
            if index != tab {
                fill(layout, origin.at(x0, 37.0, width, 1.0), LINE);
            }
            let area = origin.at(x0, 20.0, width, 17.0);
            if area.check().run(layout) {
                layout.register_click_handler(MouseButton::Left, &self.tabs[index]);
            }
            text(layout, origin, x0 + 10.0, 24.0, label, Color::BLACK, FONT);
            x0 = x1;
        }
        fill(layout, origin.at(x0 + 1.0, 37.0, w - 4.0 - x0, 1.0), LINE);
        fill(layout, origin.at(w - 4.0, 37.0, 1.0, 3.0), LINE);

        if pages > 1 {
            let current = format!("{}", page + 1);
            let rest = format!(" / {pages}");
            let width = text_width(&current, 11) + text_width(&rest, 11);
            let left = ((w - 80.0 + 11.0 + w - 20.0 - width) / 2.0).floor();
            text(layout, origin, left, 25.0, &current, Color::rgb_u8(255, 60, 127), 11);
            text(layout, origin, left + text_width(&current, 11), 25.0, &rest, Color::rgb_u8(0x66, 0x66, 0x66), 11);
            for (arrow, show, x, handler) in [("arw_left", page > 0, w - 80.0, &self.pages[0]), ("arw_right", page + 1 < pages, w - 20.0, &self.pages[1])] {
                if show {
                    let area = origin.at(x, 25.0, 11.0, 11.0);
                    if area.check().run(layout) {
                        layout.register_click_handler(MouseButton::Left, handler);
                    }
                    draw(layout, arrow, area, ORIGIN);
                }
            }
        }

        let data = data::data();
        for slot in 0..PER_PAGE {
            let index = page * PER_PAGE + slot;
            let (start, key_x) = if slot < ROWS { (3.0, 138.0) } else { (218.0, 353.0) };
            let y = 40.0 + 20.0 * (slot % ROWS) as f32;
            fill(layout, origin.at(key_x, y, 80.0, 19.0), key_fill(table));
            if options.shortcut_row == Some(index) && index < entries.len() {
                fill(layout, origin.at(start + 1.0, y, 214.0, 19.0), SELECTED);
            }
            fill(layout, origin.at(start, y + 19.0, 215.0, 1.0), GRID);
            fill(layout, origin.at(key_x, y, 1.0, 20.0), GRID);
            let Some(entry) = entries.get(index) else { continue };
            let row_area = origin.at(start, y, 215.0, 20.0);
            if row_area.check().run(layout) {
                layout.register_click_handler(MouseButton::Left, &self.picks[slot]);
            }
            let mut label = entry.label.clone();
            while text_width(&label, FONT) > 130.0 && label.pop().is_some() {}
            let label_x = start + ((135.0 - text_width(&label, FONT)) / 2.0).floor();
            text(layout, origin, label_x, y + 4.0, &label, Color::BLACK, FONT);
            let capturing = options.capture == Some((table, index));
            let key = key_of(settings, table, index);
            let key_text = match (capturing, key.0) {
                (true, _) => String::new(),
                (false, 0) => "Not Assigned".to_owned(),
                (false, _) => match data.key_text(key) {
                    text if text.is_empty() => "Unspecified value".to_owned(),
                    text => text,
                },
            };
            let key_left = key_x + ((80.0 - text_width(&key_text, FONT)) / 2.0).floor();
            text(layout, origin, key_left, y + 4.0, &key_text, Color::BLACK, FONT);
        }
        // Grid outline, the middle line and the ticks at the ends of the tab line.
        fill(layout, origin.at(3.0, 40.0, w - 6.0, 1.0), GRID);
        fill(layout, origin.at(3.0, 40.0, 1.0, 20.0 * ROWS as f32), GRID);
        fill(layout, origin.at(w - 4.0, 40.0, 1.0, 20.0 * ROWS as f32), GRID);
        fill(layout, origin.at((w / 2.0).floor(), 40.0, 1.0, 20.0 * ROWS as f32), GRID);
        fill(layout, origin.at(3.0, 37.0, 1.0, 3.0), LINE);

        button(layout, origin, "btn_reset", 5.0, h - 25.0, &self.reset);
        checkbox(layout, origin, 80.0, h - 22.0, settings.battle_mode, "Enable Battle mode", &self.battle);
        button(layout, origin, "btn_ok", w - 139.0, h - 25.0, &self.ok);
        button(layout, origin, "btn_cancel", w - 92.0, h - 25.0, &self.cancel);
        button(layout, origin, "btn_close", w - 46.0, h - 25.0, &self.close);
    }
}

#[derive(Default)]
pub struct ShortcutSettingsWindow;

impl CustomWindow<ClientState> for ShortcutSettingsWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::ShortcutSettings)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let body = Body {
            tabs: [SetTab(0), SetTab(1), SetTab(2), SetTab(3)],
            pages: [Page(-1), Page(1)],
            picks: (0..PER_PAGE).map(Pick).collect(),
            battle: Flip("battle_mode"),
            reset: Send::options(OptionsInput::ShortcutReset),
            ok: Send::options(OptionsInput::ShortcutOk),
            cancel: Send::options(OptionsInput::ShortcutCancel),
            close: Send::options(OptionsInput::ShortcutCancel),
        };
        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, body),),
        };

        window! {
            // msgstringtable 1494.
            title: String::from("Shortcut Settings"),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            frame: selectors::frame(recipe::HOTKEY),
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
