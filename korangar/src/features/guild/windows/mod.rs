//! The guild windows. They draw themselves in window coordinates like the exe (the title strip is the first 17 px).
//! Frame `original.ron` recipe 111 is UIGuildTotalInfoWnd (400 wide, close only); the accept dialogs use the dialog
//! recipe.

mod accept;
mod guild;
mod helper;
mod message;
mod skill_info;

use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::event::{ClickHandler, EventQueue};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::{HorizontalAlignment, current_fixed_scale};
use rust_state::State;

pub use self::accept::GuildAcceptWindow;
pub use self::guild::{GuildWindow, guild_texts, pointer_events};
pub use self::helper::{GuildHelperWindow, GuildNameWindow, GuildTipWindow};
pub use self::message::GuildMessageWindow;
pub(crate) use self::skill_info::skill_descript;
pub use self::skill_info::GuildSkillInfoWindow;
use crate::graphics::{Color, CornerDiameter, ShadowPadding};
use crate::input::InputEvent;
use crate::interface::skin::bitmap_font::glyph;
use crate::interface::skin::components::{ORIGIN, draw};
use crate::renderer::LayoutExt;
use crate::state::ClientState;

const TITLE: f32 = 17.0;
/// Bitmap font height of the exe's 12 px text.
const FONT: u8 = 9;

const GUILD_FRAME: u32 = 111;

/// Window coordinates of the exe to screen: the element starts below the title strip.
#[derive(Clone, Copy)]
struct Origin {
    area: Area,
    scale: f32,
}

impl Origin {
    fn at(&self, x: f32, y: f32, width: f32, height: f32) -> Area {
        Area {
            left: self.area.left + x * self.scale,
            top: self.area.top + (y - TITLE) * self.scale,
            width: width * self.scale,
            height: height * self.scale,
        }
    }
}

fn fill(layout: &mut WindowLayout<'_, ClientState>, area: Area, color: Color) {
    layout.add_rectangle(area, CornerDiameter::uniform(0.0), color, Color::TRANSPARENT, ShadowPadding::default());
}

fn text_width(text: &str, size: u8) -> f32 {
    text.chars().filter_map(|ch| glyph(ch, size, false)).map(|g| f32::from(g.advance)).sum()
}

fn text(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, x: f32, y: f32, text: &str, color: Color, size: u8) {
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

/// A texture button (`name`, hover `name_hover`) that queues `handler` when clicked; without a handler it only draws.
fn texture_button<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    name: &str,
    (x, y, width, height): (f32, f32, f32, f32),
    handler: Option<&'a dyn ClickHandler<ClientState>>,
) {
    let area = origin.at(x, y, width, height);
    let texture = match handler.filter(|_| area.check().run(layout)) {
        Some(handler) => {
            layout.register_click_handler(MouseButton::Left, handler);
            format!("{name}_hover")
        }
        None => name.to_owned(),
    };
    draw(layout, &texture, area, ORIGIN);
}

/// Splits `text` into lines of at most `width` px at spaces.
fn wrap(text: &str, width: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split(' ').filter(|word| !word.is_empty()) {
        let candidate = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if !line.is_empty() && text_width(&candidate, FONT) > width {
            lines.push(std::mem::replace(&mut line, word.to_owned()));
        } else {
            line = candidate;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// Static fills and texts in window coordinates (the small guild windows).
#[derive(Default)]
struct Paint {
    fills: Vec<(f32, f32, f32, f32, Color)>,
    texts: Vec<(f32, f32, String, Color)>,
}

impl Element<ClientState> for Paint {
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
        for (x, y, width, height, color) in &self.fills {
            fill(layout, origin.at(*x, *y, *width, *height), *color);
        }
        for (x, y, value, color) in &self.texts {
            text(layout, origin, *x, *y, value, *color, FONT);
        }
    }
}

/// Queues one event.
struct Send(InputEvent);

impl ClickHandler<ClientState> for Send {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(self.0.clone());
    }
}

/// Window frame and fixed size of a guild window (`window!` arguments shared by the windows).
macro_rules! guild_window {
    ($title:expr, $class:expr, $frame:expr, $design:expr, $closable:expr, $elements:expr) => {
        window! {
            title: $title,
            class: $class,
            theme: InterfaceThemeType::InGame,
            closable: $closable,
            frame: selectors::frame($frame),
            title_height: selectors::sized(theme().window().title_height(), TITLE, $design),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, $design),
            gaps: selectors::sized(theme().window().gaps(), 0.0, $design),
            border: selectors::sized(theme().window().border(), 0.0, $design),
            minimum_width: selectors::sized(theme().window().minimum_width(), $design.0, $design),
            maximum_width: selectors::sized(theme().window().maximum_width(), $design.0, $design),
            minimum_height: selectors::sized(theme().window().minimum_height(), $design.1, $design),
            maximum_height: selectors::sized(theme().window().maximum_height(), $design.1, $design),
            elements: $elements,
        }
    };
}
use guild_window;
