//! Controls of the booking and agency windows, drawn by the window body like the exe's own classes:
//!
//! - text button (class 0x521400, OnDraw 0x52BDE0): basic_interface\btn_out / btn_over / btn_press _left / _mid /
//!   _right (6x20) under the label (out D7D7D7 with a shadow, press FFFFFF);
//! - combo box (class 0x53DCD0, OnDraw 0x558510): border in the text colour (646464), inside E8E8E8, the label at
//!   (2, 3) ("(NO SELECT)" without a choice), txtbox_btn_a / _b (18x18) at (w - 18, 0); its list (vt 0xD19F24, OnDraw
//!   0x5589B0) below it: white with the sysboxs corners, rows 16 high, text at x 3, the hovered / chosen row in
//!   colorchip (6, 2) 709FED;
//! - checkbox (0x521970): two bitmaps and a label.
//!
//! Every body owns one [`Clicks`]: the hovered control stores its event there during the layout (the first hover check
//! takes the mouse), so lists of any length need no handler per row.

use std::cell::RefCell;

use korangar_interface::event::{ClickHandler, EventQueue, ScrollHandler};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{MouseButton, WindowLayout};
use rust_state::State;

use super::{FONT, Origin, fill, text, text_width};
use crate::features::party::PartyInput;
use crate::features::party::state::Combo;
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::components::{ORIGIN, draw};
use crate::state::ClientState;

pub const BORDER: Color = Color::rgb_u8(0x64, 0x64, 0x64);
pub const FIELD: Color = Color::rgb_u8(0xE8, 0xE8, 0xE8);
pub const CHOSEN: Color = Color::rgb_u8(0x70, 0x9F, 0xED);
const BUTTON_TEXT: Color = Color::rgb_u8(0xD7, 0xD7, 0xD7);
const ROW: f32 = 16.0;

/// The click (left button) and wheel target of one window body.
#[derive(Default)]
pub struct Clicks {
    event: RefCell<Option<InputEvent>>,
    /// Wheel: event per notch up / down.
    wheel: RefCell<Option<(InputEvent, InputEvent)>>,
}

impl ClickHandler<ClientState> for Clicks {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        if let Some(event) = self.event.borrow().clone() {
            queue.queue(event);
        }
    }
}

impl ScrollHandler<ClientState> for Clicks {
    fn handle_scroll(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>, delta: f32) -> bool {
        let Some((up, down)) = self.wheel.borrow().clone() else { return false };
        queue.queue(if delta > 0.0 { up } else { down });
        true
    }
}

impl Clicks {
    /// Makes `area` clickable; true while the mouse is over it.
    pub fn area<'a>(&'a self, layout: &mut WindowLayout<'a, ClientState>, area: Area, event: InputEvent) -> bool {
        let hovered = area.check().run(layout);
        if hovered {
            *self.event.borrow_mut() = Some(event);
            layout.register_click_handler(MouseButton::Left, self);
        }
        hovered
    }

    /// Wheel over `area` queues `up` / `down`. It does not take the mouse, so
    /// register it before the areas it covers.
    pub fn wheel<'a>(&'a self, layout: &mut WindowLayout<'a, ClientState>, area: Area, up: InputEvent, down: InputEvent) {
        if area.check().dont_mark().run(layout) {
            *self.wheel.borrow_mut() = Some((up, down));
            layout.register_scroll_handler(self);
        }
    }
}

/// A texture button `name` (`name_hover` under the mouse) of `width` x `height`.
pub fn image_button<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    clicks: &'a Clicks,
    name: &str,
    (x, y, width, height): (f32, f32, f32, f32),
    event: InputEvent,
) -> bool {
    let area = origin.at(x, y, width, height);
    let hovered = clicks.area(layout, area, event);
    draw(layout, &if hovered { format!("{name}_hover") } else { name.to_owned() }, area, ORIGIN);
    hovered
}

/// The width of a text button with `label`: the label + 10 (0xA2FE0A), or `minimum` when the label fits in it
/// (0x5267E0 keeps a given width wider than the text).
pub fn text_button_width(label: &str, minimum: f32) -> f32 {
    (text_width(label, FONT) + 10.0).max(minimum)
}

/// A text button at (x, y), `width` wide.
pub fn text_button<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    clicks: &'a Clicks,
    (x, y, width): (f32, f32, f32),
    label: &str,
    event: InputEvent,
) {
    let hovered = clicks.area(layout, origin.at(x, y, width, 20.0), event);
    let art = if hovered { "btn_over" } else { "btn_out" };
    draw(layout, &format!("{art}_left"), origin.at(x, y, 6.0, 20.0), ORIGIN);
    let mut middle = x + 6.0;
    while middle < x + width - 6.0 {
        draw(layout, &format!("{art}_mid"), origin.at(middle, y, 6.0f32.min(x + width - 6.0 - middle), 20.0), ORIGIN);
        middle += 6.0;
    }
    draw(layout, &format!("{art}_right"), origin.at(x + width - 6.0, y, 6.0, 20.0), ORIGIN);
    let left = x + (width - text_width(label, FONT)) / 2.0;
    text(layout, origin, left + 1.0, y + 5.0, label, Color::BLACK, FONT);
    text(layout, origin, left, y + 4.0, label, if hovered { Color::WHITE } else { BUTTON_TEXT }, FONT);
}

/// A checkbox (`on` / `off` bitmaps of `size`) with its label at `label_x` from the box.
#[allow(clippy::too_many_arguments)]
pub fn checkbox<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    clicks: &'a Clicks,
    (x, y, width, height): (f32, f32, f32, f32),
    (on, off, size): (&str, &str, f32),
    checked: bool,
    label: &str,
    event: InputEvent,
) {
    clicks.area(layout, origin.at(x, y, width, height), event);
    draw(layout, if checked { on } else { off }, origin.at(x, y, size, size), ORIGIN);
    text(layout, origin, x + size + 3.0, y + (size - 12.0) / 2.0, label, Color::BLACK, FONT);
}

/// A combo box: `items[chosen]` in the box, the list below it while `open` (`visible` rows from `scroll`).
#[allow(clippy::too_many_arguments)]
pub fn combo<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    clicks: &'a Clicks,
    (x, y, width): (f32, f32, f32),
    combo: Combo,
    items: &[(String, Color)],
    chosen: usize,
    open: bool,
) {
    combo_box(layout, origin, clicks, (x, y, width), InputEvent::Party(PartyInput::ToggleCombo(combo)), items, chosen, open);
}

/// [`combo`] with any toggle event.
#[allow(clippy::too_many_arguments)]
pub fn combo_box<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    clicks: &'a Clicks,
    (x, y, width): (f32, f32, f32),
    toggle: InputEvent,
    items: &[(String, Color)],
    chosen: usize,
    open: bool,
) {
    let hovered = clicks.area(layout, origin.at(x, y, width, 18.0), toggle);
    fill(layout, origin.at(x, y, width, 18.0), BORDER);
    fill(layout, origin.at(x + 1.0, y + 1.0, width - 2.0, 16.0), FIELD);
    let (label, color) = items.get(chosen).cloned().unwrap_or_else(|| (String::from("(NO SELECT)"), BORDER));
    text(layout, origin, x + 2.0, y + 3.0, &label, if color == Color::BLACK { BORDER } else { color }, FONT);
    draw(layout, if hovered || open { "txtbox_btn_b" } else { "txtbox_btn_a" }, origin.at(x + width - 18.0, y, 18.0, 18.0), ORIGIN);
}

/// The open list of a combo box (drawn last so it covers the window); clicking a row queues `PickCombo`.
#[allow(clippy::too_many_arguments)]
pub fn combo_list<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    clicks: &'a Clicks,
    (x, y, width, height): (f32, f32, f32, f32),
    combo: Combo,
    items: &[(String, Color)],
    chosen: usize,
    scroll: usize,
) {
    combo_rows(
        layout,
        origin,
        clicks,
        (x, y, width, height),
        items,
        chosen,
        scroll,
        |index| InputEvent::Party(PartyInput::PickCombo(combo, index)),
        Some(&|scroll| InputEvent::Party(PartyInput::ScrollCombo(scroll))),
    );
}

/// [`combo_list`] with any pick (`pick(index)`) and wheel (`scroll_to(first row)`, none: no wheel) events.
#[allow(clippy::too_many_arguments)]
pub fn combo_rows<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    clicks: &'a Clicks,
    (x, y, width, height): (f32, f32, f32, f32),
    items: &[(String, Color)],
    chosen: usize,
    scroll: usize,
    pick: impl Fn(usize) -> InputEvent,
    scroll_to: Option<&dyn Fn(usize) -> InputEvent>,
) {
    let top = y + 18.0;
    let visible = (height / ROW) as usize;
    let list = origin.at(x, top, width, height);
    // Rows first: the first hover check takes the mouse.
    let mut hovered_row = None;
    for (row, index) in (scroll..items.len()).take(visible).enumerate() {
        let area = origin.at(x, top + ROW * row as f32, width, ROW);
        if clicks.area(layout, area, pick(index)) {
            hovered_row = Some(index);
        }
    }
    let maximum = items.len().saturating_sub(visible);
    if let Some(scroll_to) = scroll_to {
        clicks.wheel(layout, list, scroll_to(scroll.saturating_sub(1)), scroll_to((scroll + 1).min(maximum)));
    }
    fill(layout, list, Color::WHITE);
    for (corner, cx, cy) in [
        ("sysboxs_lu", x, top),
        ("sysboxs_ru", x + width - 7.0, top),
        ("sysboxs_ld", x, top + height - 7.0),
        ("sysboxs_rd", x + width - 7.0, top + height - 7.0),
    ] {
        draw(layout, corner, origin.at(cx, cy, 7.0, 7.0), ORIGIN);
    }
    for (row, index) in (scroll..items.len()).take(visible).enumerate() {
        let row_top = top + ROW * row as f32;
        if hovered_row.map_or(index == chosen, |hovered| hovered == index) {
            fill(layout, origin.at(x + 1.0, row_top, width - 2.0, ROW), CHOSEN);
        }
        let (label, color) = &items[index];
        text(layout, origin, x + 3.0, row_top + 2.0, label, *color, FONT);
    }
}
