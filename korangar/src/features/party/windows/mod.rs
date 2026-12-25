//! The party windows. They draw themselves in window coordinates like the exe (the title strip is the first 17 px).
//! Frames are `original.ron` recipes 101 (party, 273 wide), 102 (setup, 130) and 103 (invitation, 150).

mod accept;
mod agency;
mod bars;
mod booking;
mod invite;
mod menu;
mod party;
mod setup;
pub(crate) mod widgets;

use korangar_interface::event::{ClickHandler, EventQueue};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{MouseButton, WindowLayout};
use korangar_interface::prelude::HorizontalAlignment;
use rust_state::State;

pub(crate) use self::accept::{message_box, request_box};
pub use self::accept::{PartyAcceptWindow, PartyConfirmWindow};
pub(crate) use self::agency::title;
pub use self::agency::{AgencyWindow, ApplyWindow, JoinRequestWindow, RegisterWindow};
pub use self::bars::render_party_bars;
pub use self::booking::{BookingEditWindow, BookingHelpWindow, BookingListWindow, BookingWindow, RecruitWindow};
pub use self::invite::PartyInviteWindow;
pub use self::menu::{MenuWindow, PartyMenuWindow};
pub use self::party::PartyWindow;
pub use self::setup::PartySetupWindow;
pub use self::widgets::Clicks;
use crate::graphics::{Color, CornerDiameter, ShadowPadding};
use crate::input::InputEvent;
use crate::interface::skin::bitmap_font::glyph;
use crate::interface::skin::components::{ORIGIN, draw};
use crate::renderer::LayoutExt;
use crate::state::ClientState;

pub(crate) const TITLE: f32 = 17.0;
/// Bitmap font height of the exe's 12 px text.
pub(crate) const FONT: u8 = 9;
/// The small digits of the HP bar.
pub(crate) const SMALL: u8 = 8;

const PARTY_FRAME: u32 = 101;
const SETUP_FRAME: u32 = 102;
const INVITE_FRAME: u32 = 103;
/// Booking list (550), recruitment (360), own recruitment and job list (152), help (320), agency board (480) and
/// the 220 wide agency windows.
const BOOKING_LIST_FRAME: u32 = 104;
const RECRUIT_FRAME: u32 = 105;
const BOOKING_FRAME: u32 = 106;
const BOOKING_HELP_FRAME: u32 = 107;
const AGENCY_FRAME: u32 = 108;
const AGENCY_SMALL_FRAME: u32 = 109;

/// Window coordinates of the exe to screen: the element starts below the title strip.
#[derive(Clone, Copy)]
pub(crate) struct Origin {
    pub(crate) area: Area,
    pub(crate) scale: f32,
}

impl Origin {
    pub(crate) fn at(&self, x: f32, y: f32, width: f32, height: f32) -> Area {
        Area {
            left: self.area.left + x * self.scale,
            top: self.area.top + (y - TITLE) * self.scale,
            width: width * self.scale,
            height: height * self.scale,
        }
    }
}

pub(crate) fn fill(layout: &mut WindowLayout<'_, ClientState>, area: Area, color: Color) {
    layout.add_rectangle(area, CornerDiameter::uniform(0.0), color, Color::TRANSPARENT, ShadowPadding::default());
}

pub(crate) fn text_width(text: &str, size: u8) -> f32 {
    text.chars().filter_map(|ch| glyph(ch, size, false)).map(|g| f32::from(g.advance)).sum()
}

pub(crate) fn text(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, x: f32, y: f32, text: &str, color: Color, size: u8) {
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

/// A texture button (`name`, hover `name_hover`) of `width` x `height` that queues `handler` when clicked.
pub(crate) fn texture_button<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    name: &str,
    (x, y, width, height): (f32, f32, f32, f32),
    handler: &'a dyn ClickHandler<ClientState>,
) {
    let area = origin.at(x, y, width, height);
    let texture = match area.check().run(layout) {
        true => {
            layout.register_click_handler(MouseButton::Left, handler);
            format!("{name}_hover")
        }
        false => name.to_owned(),
    };
    draw(layout, &texture, area, ORIGIN);
}

/// The shared radio button (`interface::skin::components::radio`) at (x, y) in party window coordinates; the button
/// and the label are clickable.
pub(crate) fn radio<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    (x, y): (f32, f32),
    checked: bool,
    label: &str,
    handler: &'a dyn ClickHandler<ClientState>,
) {
    let width = text_width(label, FONT);
    let areas = (
        origin.at(x, y, 14.0 + width, 12.0),
        origin.at(x, y, 12.0, 12.0),
        origin.at(x + 14.0, y - 1.0, width + 2.0, f32::from(FONT) + 4.0),
    );
    crate::interface::skin::components::radio(layout, areas, checked, label, FONT, handler);
}

/// Queues one event.
pub(crate) struct Send(pub(crate) InputEvent);

impl ClickHandler<ClientState> for Send {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(self.0.clone());
    }
}

/// The drawing of a booking / agency window body (window coordinates through `origin`).
pub(crate) trait Draw {
    fn draw<'a>(&'a self, clicks: &'a widgets::Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>);
}

/// A window body: the whole element area, drawn by `T`, with one click / wheel target.
pub(crate) struct Body<T> {
    inner: T,
    clicks: widgets::Clicks,
}

impl<T> Body<T> {
    pub(crate) fn new(inner: T) -> Self {
        Self {
            inner,
            clicks: widgets::Clicks::default(),
        }
    }
}

impl<T: Draw> korangar_interface::element::Element<ClientState> for Body<T> {
    type LayoutInfo = korangar_interface::element::BaseLayoutInfo;

    fn create_layout_info(
        &mut self,
        _: &State<ClientState>,
        _: korangar_interface::element::store::ElementStoreMut,
        resolvers: &mut dyn korangar_interface::layout::Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        korangar_interface::layout::with_single_resolver(resolvers, |resolver| korangar_interface::element::BaseLayoutInfo {
            area: crate::interface::skin::components::whole_area(resolver),
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: korangar_interface::element::store::ElementStore<'a>,
        info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let origin = Origin {
            area: info.area,
            scale: korangar_interface::prelude::current_fixed_scale(),
        };
        self.inner.draw(&self.clicks, state, origin, layout);
    }
}

/// A text box of the booking / agency windows (text 646464 like the exe's edits; the body draws the background).
macro_rules! edit_box {
    ($state:expr, $length:literal, $focus:expr, $ghost:expr) => {
        text_box! {
            ghost_text: $ghost,
            state: $state,
            input_handler: korangar_interface::components::text_box::DefaultHandler::<_, _, $length>::new(
                $state,
                |_: &State<ClientState>, _: &mut EventQueue<ClientState>| {},
            ),
            focus_id: $focus,
            hidable: false,
            foreground_color: crate::features::party::windows::widgets::BORDER,
            hovered_foreground_color: crate::features::party::windows::widgets::BORDER,
            focused_foreground_color: crate::features::party::windows::widgets::BORDER,
            background_color: crate::graphics::Color::TRANSPARENT,
            hovered_background_color: crate::graphics::Color::TRANSPARENT,
            focused_background_color: crate::graphics::Color::TRANSPARENT,
            hide_icon_color: crate::graphics::Color::TRANSPARENT,
            hovered_hide_icon_color: crate::graphics::Color::TRANSPARENT,
            shadow_color: crate::graphics::Color::TRANSPARENT,
            shadow_padding: crate::graphics::ShadowPadding::default(),
            height: crate::interface::skin::selectors::scaled(14.0),
            font_size: crate::interface::skin::selectors::scaled_font(12.0),
            corner_diameter: crate::graphics::CornerDiameter::uniform(0.0),
            horizontal_alignment: korangar_interface::prelude::HorizontalAlignment::Left { offset: 1.0, border: 1.0 },
            overflow_behavior: crate::loaders::OverflowBehavior::Shrink,
        }
    };
}
pub(crate) use edit_box;

/// Window frame and fixed size of a party window (`window!` arguments shared by the four windows).
macro_rules! party_window {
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
pub(crate) use party_window;
