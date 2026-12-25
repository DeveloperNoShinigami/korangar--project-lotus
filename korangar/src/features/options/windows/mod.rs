//! The option windows. They draw themselves like the exe (window coordinates, the title strip is the first 17 px).

mod command_list;
mod game_settings;
mod shortcut_list;
mod shortcut_settings;

use korangar_interface::event::{ClickHandler, EventQueue};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{MouseButton, WindowLayout};
use korangar_interface::prelude::HorizontalAlignment;
use rust_state::State;

pub use self::command_list::CommandListWindow;
pub use self::game_settings::OriginalGameSettingsWindow;
pub use self::shortcut_list::ShortcutListWindow;
pub use self::shortcut_settings::ShortcutSettingsWindow;
use super::OptionsInput;
use crate::graphics::{Color, CornerDiameter, ShadowPadding};
use crate::input::InputEvent;
use crate::interface::skin::bitmap_font::glyph;
use crate::interface::skin::components::{ORIGIN, draw};
use crate::renderer::LayoutExt;
use crate::settings::GameSettings;
use crate::state::ClientState;

pub(super) const TITLE: f32 = 17.0;
/// Bitmap font height of the exe's 12 px text (as the chat window).
pub(super) const FONT: u8 = 9;
/// colorchip.bmp grey of the lines and outlines (C6C6C6, captures social-92 / social-93).
pub(super) const LINE: Color = Color::rgb_u8(198, 198, 198);

/// Window coordinates of the exe to screen: the element starts below the title strip.
#[derive(Clone, Copy)]
pub(super) struct Origin {
    pub area: Area,
    pub scale: f32,
}

impl Origin {
    pub fn at(&self, x: f32, y: f32, width: f32, height: f32) -> Area {
        Area {
            left: self.area.left + x * self.scale,
            top: self.area.top + (y - TITLE) * self.scale,
            width: width * self.scale,
            height: height * self.scale,
        }
    }
}

pub(super) fn fill(layout: &mut WindowLayout<'_, ClientState>, area: Area, color: Color) {
    layout.add_rectangle(area, CornerDiameter::uniform(0.0), color, Color::TRANSPARENT, ShadowPadding::default());
}

pub(super) fn text_width(text: &str, size: u8) -> f32 {
    text.chars().filter_map(|ch| glyph(ch, size, false)).map(|g| f32::from(g.advance)).sum()
}

pub(super) fn text(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, x: f32, y: f32, text: &str, color: Color, size: u8) {
    let area = origin.at(x, y, text_width(text, size) + 2.0, f32::from(size) + 4.0);
    layout.add_bitmap_text(
        area,
        text,
        color,
        HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
        size,
        false,
        origin.scale,
    );
}

/// A skin button (`name`, `name_hover`, 42x20) that queues `handler` when clicked.
pub(super) fn button<'a>(layout: &mut WindowLayout<'a, ClientState>, origin: Origin, name: &str, x: f32, y: f32, handler: &'a Send) {
    let area = origin.at(x, y, 42.0, 20.0);
    let texture = match area.check().run(layout) {
        true => {
            layout.register_click_handler(MouseButton::Left, handler);
            format!("{name}_hover")
        }
        false => name.to_owned(),
    };
    draw(layout, &texture, area, ORIGIN);
}

/// A 10x10 checkbox at (x, y) with its label 4 px right of it; the box and the label are clickable.
pub(super) fn checkbox<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    x: f32,
    y: f32,
    checked: bool,
    label: &str,
    handler: &'a dyn ClickHandler<ClientState>,
) {
    let click = origin.at(x, y, 14.0 + text_width(label, FONT), 12.0);
    if click.check().run(layout) {
        layout.register_click_handler(MouseButton::Left, handler);
    }
    draw(layout, if checked { "checkbox_1" } else { "checkbox_0" }, origin.at(x, y, 10.0, 10.0), ORIGIN);
    text(layout, origin, x + 14.0, y - 1.0, label, Color::BLACK, FONT);
}

/// Queues one event.
pub(super) struct Send(pub InputEvent);

impl Send {
    pub fn options(event: OptionsInput) -> Self {
        Self(InputEvent::Options(event))
    }
}

impl ClickHandler<ClientState> for Send {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(self.0.clone());
    }
}

/// Flips a flag of the settings that only the window reads.
pub(super) struct Flip(pub &'static str);


impl ClickHandler<ClientState> for Flip {
    fn handle_click(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        use crate::state::{ClientStatePathExt, client_state};
        let name = self.0;
        state.update_value_with(client_state().game_settings(), move |settings: &mut GameSettings| {
            if let Some(value) = settings.flag_mut(name) {
                *value = !*value;
            }
        });
        queue.queue(InputEvent::Options(OptionsInput::Apply));
    }
}
