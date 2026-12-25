//! The quest windows in the original look, drawn in the exe's window coordinates:
//!
//! - [`QuestWindow`]: `UIRenewQuestWnd` (0x141, 381x466, OnCreate 0xAC7620, OnDraw 0xAC7B00, scroll bar 0xAC79E0);
//! - [`QuestDetailWindow`]: `UIRenewDetailQuestInfoWnd` (0x142, 342x412, OnDraw 0xAC6CC0, contents 0xAC5570 /
//!   0xAC6610);
//! - [`QuestDisplayWindow`]: `UIQuestDisplay` (0xCC, 250x400, draw 0xA67620, RBtnUp 0xA696F0);
//! - [`QuestNotifyWindow`]: `UINotifyQuestWnd` (0x8F, 43x43, button 0xB8).
//!
//! Colours of the exe's text calls are COLORREFs (0x00BBGGRR), see [`bgr`]. A TextOut at window y is drawn with
//! [`text`] at y - 1 (size 12) or y - 3 (size 13): the bitmap rows start that far below the area top (gaps-09/10/11).

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::tooltip::TooltipExt;
use korangar_interface::layout::{Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::{HorizontalAlignment, current_fixed_scale};
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

mod text_box;

pub use text_box::{BoxStyle, Laid, PLAIN_BOX, box_range, box_thumb_moved, lay_out};
use text_box::{BOX_BAR, BOX_WHEEL};

use super::data;
use super::input::DETAIL_VIEW;
pub use super::state::Bar;
use super::state::{NpcView, QuestState};
use super::{QuestInput, ROWS, TABS, hunt_text, tab_lists, thumb, tracker_height, tracker_summary};
use crate::features::party::windows::Clicks;
use crate::graphics::{Color, CornerDiameter, ShadowPadding, Texture};
use crate::input::InputEvent;
use crate::interface::skin::bitmap_font::{color_code, colored_chars, glyph};
use crate::interface::skin::components::{self, ORIGIN, draw};
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors};
use crate::interface::windows::WindowClass;
use crate::loaders::Sprite;
use crate::renderer::LayoutExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};
use crate::world::Actions;

pub const QUEST_SIZE: Design = (381.0, 466.0);
pub const DETAIL_SIZE: Design = (342.0, 412.0);
pub const TRACKER_SIZE: Design = (250.0, 400.0);
const NOTIFY_SIZE: Design = (43.0, 43.0);
/// The quest list's scroll bar: x, y, width, height (7x422 at (374, 17)).
pub const LIST_BAR: (f32, f32, f32, f32) = (374.0, 17.0, 7.0, 422.0);
/// The detail content's bar: the renew bar 0xAC71D0 made at the end of the content (0xAC636D, 0x54BD70) at
/// (w - 9, 0) of the 342x322 view at (0, 62), 9 wide, the view's height (layout 0xA83E80 / 0xA84190).
const DETAIL_BAR: (f32, f32, f32, f32) = (333.0, 62.0, 9.0, DETAIL_VIEW);
/// `original.ron` frames: the title strip (17 px) drags the window, the element draws everything.
/// 123 / 124: renumbered at staging (120 / 121 are the chat room frames).
const QUEST_FRAME: u32 = 123;
const DETAIL_FRAME: u32 = 124;
/// Bitmap font heights of the exe's 12 px text (GDI lfHeight -9) and 13 px titles (lfHeight -11 normal, bitmap_font
/// height 13).
const FONT: u8 = 9;
const FONT13: u8 = 13;
/// The detail wheel: SendMsg(7, ±15) of the scroll view (0xAC4F50 / 0xAC6580), only while it scrolls ([+0xA5]).
const DETAIL_WHEEL: isize = 15;
/// [parent+0xC0] of the ongoing scroll view (0xAC4DE7): the description height without lines and the gap after it.
pub const DESCRIPTION_GAP: f32 = 18.0;
/// The description box style: colour 0x38302E (0xAC5570), the other defaults.
pub const DESCRIPTION_BOX: BoxStyle = BoxStyle {
    color: bgr(0x38302E),
    ..PLAIN_BOX
};

/// A COLORREF (0x00BBGGRR) of the exe as a colour.
pub const fn bgr(value: u32) -> Color {
    Color::rgb_u8(value as u8, (value >> 8) as u8, (value >> 16) as u8)
}

thread_local! {
    /// The mouse in window points of the quest window and the detail window (for a held thumb), written each frame.
    static LIST_Y: Cell<f32> = const { Cell::new(0.0) };
    static DETAIL_Y: Cell<f32> = const { Cell::new(0.0) };
    /// The quest of the small window's title band under the mouse and the mouse (screen), for a right release.
    static TRACKER: Cell<(Option<u32>, (f32, f32))> = const { Cell::new((None, (0.0, 0.0))) };
    /// The left button of the last frame (the pressed art of the release buttons).
    static LEFT_DOWN: Cell<bool> = const { Cell::new(false) };
    /// The release button under the mouse this frame (see [`release_button`]).
    static UNDER: RefCell<Option<QuestInput>> = const { RefCell::new(None) };
    /// The NPC view is under the mouse (its OnMouseShape 0xAC4B00 sets cursor 2).
    static NPC_HOVER: Cell<bool> = const { Cell::new(false) };
    static NPC_CURSOR: Cell<bool> = const { Cell::new(false) };
}

/// The NPC view of the detail was under the mouse in the last layout (read once per frame by the cursor, which then
/// shows `MouseCursorState::Click` = 2).
pub fn npc_hovered() -> bool {
    let hovered = NPC_HOVER.replace(false);
    NPC_CURSOR.set(hovered);
    hovered
}

#[cfg(feature = "mcp")]
/// The cursor id the NPC view set in the last frame (2, OnMouseShape 0xAC4B00), none when it was not under the mouse.
pub fn npc_cursor() -> Option<u8> {
    NPC_CURSOR.get().then_some(crate::interface::cursor::MouseCursorState::Click as u8)
}

/// The quest events of this frame's buttons, after the interface's clicks: a held thumb follows the mouse until the
/// left button is up (UIScrollBar 0x55FAB0), a pressed row goes back on release, a held release button fires when the
/// button goes up over it, and a right button release on a quest title of the small window opens its menu at the mouse
/// + 1 (RBtnUp 0xA696F0).
pub fn pointer_events(right_released: bool, left_down: bool, tracker_hovered: bool, quest: &QuestState) -> Vec<QuestInput> {
    let mut events = Vec::new();
    LEFT_DOWN.set(left_down);
    let under = UNDER.take();
    if let Some((bar, ..)) = quest.thumb {
        events.push(match left_down {
            true => QuestInput::ThumbMove {
                y: match bar {
                    Bar::List => LIST_Y.get(),
                    Bar::Detail | Bar::Box(_) => DETAIL_Y.get(),
                },
            },
            false => QuestInput::ThumbEnd,
        });
    }
    if quest.pressed.is_some() && !left_down {
        events.push(QuestInput::Release);
    }
    if let Some(held) = quest.held.as_ref()
        && !left_down
    {
        if under.as_ref() == Some(held) {
            events.push(held.clone());
        }
        events.push(QuestInput::Unhold);
    }
    if right_released
        && tracker_hovered
        && let (Some(quest_id), (left, top)) = TRACKER.get()
    {
        events.push(QuestInput::TrackerMenu {
            quest_id,
            left: left + 1.0,
            top: top + 1.0,
        });
    }
    // The tip window 0x13B (opened by TIPBOX links): its release buttons, links and thumb drag.
    events.extend(super::tipbox::window::pointer_events(left_down, &quest.tipbox));
    events
}

/// A button that fires on the left button's release over it (UIButton): the press holds `event`. Returns (hovered,
/// pressed).
fn release_button<'a>(layout: &mut WindowLayout<'a, ClientState>, clicks: &'a Clicks, quest: &QuestState, area: Area, event: QuestInput) -> (bool, bool) {
    let pressed = quest.held.as_ref() == Some(&event) && LEFT_DOWN.get();
    let hovered = clicks.area(layout, area, InputEvent::Quest(QuestInput::Hold(Box::new(event.clone()))));
    if hovered {
        UNDER.set(Some(event));
    }
    (hovered, hovered && pressed)
}

/// Window coordinates of the exe to screen.
#[derive(Clone, Copy)]
struct Origin {
    area: Area,
    scale: f32,
}

impl Origin {
    fn at(&self, x: f32, y: f32, width: f32, height: f32) -> Area {
        Area {
            left: self.area.left + x * self.scale,
            top: self.area.top + y * self.scale,
            width: width * self.scale,
            height: height * self.scale,
        }
    }

    /// The mouse in window points.
    fn mouse(&self, layout: &WindowLayout<'_, ClientState>) -> (f32, f32) {
        let mouse = layout.get_mouse_position();
        ((mouse.left - self.area.left) / self.scale, (mouse.top - self.area.top) / self.scale)
    }
}

/// The width of the drawn characters (`^RRGGBB` codes have none, 0x4D99F0).
fn text_width(text: &str, size: u8, bold: bool) -> f32 {
    colored_chars(text, Color::BLACK)
        .into_iter()
        .filter_map(|(ch, _)| glyph(ch, size, bold))
        .map(|g| f32::from(g.advance))
        .sum()
}

/// The tags of the quest texts with a link body (TagText ids URL 0x1AD, NAVI 0x1AE, ITEM 0x1C8, ITEML 0x1ED, TIPBOX
/// 0x1FD, QUEST 0x213, NAVIL 0x22A, MSG 0x22B; table 0xAF4248..0xAF4444).
const LINK_TAGS: [&str; 8] = ["URL", "NAVI", "ITEM", "ITEML", "TIPBOX", "QUEST", "NAVIL", "MSG"];

/// One run of a text line: plain text, or a link `(tag, INFO)` showing `text` (TagText 0xAF0FD0).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub link: Option<(String, String)>,
}

/// `<TAG>text<INFO>info</INFO></TAG>` is a link showing `text` (the INFO part is never drawn); a tag without its
/// closing tag stays text.
pub fn runs(line: &str) -> Vec<Run> {
    let mut result = Vec::new();
    let plain = |result: &mut Vec<Run>, text: &str| {
        if !text.is_empty() {
            result.push(Run { text: text.to_owned(), link: None });
        }
    };
    let mut rest = line;
    loop {
        let next = LINK_TAGS
            .iter()
            .filter_map(|tag| {
                let open = format!("<{tag}>");
                let at = rest.find(&open)?;
                let body = at + open.len();
                let end = rest[body..].find(&format!("</{tag}>"))? + body;
                Some((at, body, end, *tag))
            })
            .min();
        let Some((at, body, end, tag)) = next else {
            plain(&mut result, rest);
            return result;
        };
        plain(&mut result, &rest[..at]);
        let inner = &rest[body..end];
        let (text, info) = match inner.split_once("<INFO>") {
            Some((text, info)) => (text, info.split("</INFO>").next().unwrap_or_default()),
            None => (inner, ""),
        };
        result.push(Run {
            text: text.to_owned(),
            link: Some((tag.to_owned(), info.to_owned())),
        });
        rest = &rest[end + tag.len() + 3..];
    }
}

/// The text without its tags: link texts kept, INFO parts dropped (the strip helpers of the row cut 0xA92650 and of
/// the small window 0xA67620: URL 0xA91DA0, NAVI 0xA91470, TIPBOX 0xA91CE0, ITEM 0xA913B0, INFO 0xA90EC0, QUEST
/// 0xA91530, NAVIL 0xA915F0).
pub fn strip_tags(text: &str) -> String {
    runs(text).into_iter().map(|run| run.text).collect()
}

/// 0xA92650: the text without tags, cut with "..." (0xD1220C) to the longest start that fits `width` px with the
/// dots when it is wider (compare 0xA92BD5).
pub fn cut(text: &str, width: f32, size: u8, bold: bool) -> String {
    let text = strip_tags(text);
    if text_width(&text, size, bold) <= width {
        return text;
    }
    let room = width - text_width("...", size, bold);
    let (mut used, mut end) = (0.0, 0);
    let mut rest = text.as_str();
    while let Some(character) = rest.chars().next() {
        let (step, advance) = match color_code(rest) {
            Some(_) => (7, 0.0),
            None => (character.len_utf8(), glyph(character, size, bold).map_or(0.0, |g| f32::from(g.advance))),
        };
        if used + advance > room {
            break;
        }
        used += advance;
        end += step;
        rest = &rest[step..];
    }
    format!("{}...", &text[..end])
}

#[allow(clippy::too_many_arguments)]
fn text(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, x: f32, y: f32, text: &str, color: Color, size: u8, bold: bool) {
    let area = origin.at(x, y, text_width(text, size, bold) + 2.0, f32::from(size) + 5.0);
    let left = HorizontalAlignment::Left { offset: 0.0, border: 0.0 };
    layout.add_bitmap_text(area, text, color, left, size, bold, origin.scale);
}

fn texture(layout: &mut WindowLayout<'_, ClientState>, art: Option<&Arc<Texture>>, area: Area, color: Color) {
    if let Some(art) = art {
        layout.add_texture(area, art.clone(), color, false);
    }
}

/// The children of a laid out text box at window (`x`, `y`), moved up by `scroll` (0xAF6FC0). A text child draws its
/// text at its top; a link (class 0x53FD80, OnDraw 0x55D340) draws its text at (1, 1) and a 1 px underline at h - 1 in
/// 0xF4934A, under the mouse 0xFF7864 (URL 0xE6A300 / 0xEFB700, 0xAF2BB0); LBtnDown 0x52F440 takes the mouse and the
/// release over it (0x55EBE0) sends msg 0x62 (tag [+0x2C], INFO [+0xD0]) to the box; an outlined child draws its text
/// at (1, 1) over white copies at (+-1, 0), (0, +-1) (0xA96890). Links take the mouse only when `hover`.
#[allow(clippy::too_many_arguments)]
fn draw_box<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    clicks: &'a Clicks,
    quest: &QuestState,
    laid: &Laid,
    (x, y): (f32, f32),
    style: BoxStyle,
    scroll: f32,
    hover: bool,
) {
    for child in &laid.children {
        let (left, top) = (x + child.x, y + child.y - scroll);
        match &child.link {
            Some((tag, info)) => {
                let event = QuestInput::Link { tag: tag.clone(), info: info.clone() };
                let area = origin.at(left, top, child.width, child.height);
                let hovered = hover && release_button(layout, clicks, quest, area, event).0;
                let (normal, over) = if tag == "URL" { (0xE6A300, 0xEFB700) } else { (0xF4934A, 0xFF7864) };
                let color = bgr(if hovered { over } else { normal });
                text(layout, origin, left + 1.0, top, &child.text, color, FONT, false);
                let underline = origin.at(left, top + child.height - 1.0, child.width, 1.0);
                layout.add_rectangle(underline, CornerDiameter::uniform(0.0), color, Color::TRANSPARENT, ShadowPadding::default());
            }
            None if style.outline => {
                for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                    text(layout, origin, left + 1.0 + dx, top + dy, &child.text, Color::WHITE, FONT, style.bold);
                }
                text(layout, origin, left + 1.0, top, &child.text, child.color, FONT, style.bold);
            }
            None => text(layout, origin, left, top - 1.0, &child.text, child.color, FONT, style.bold),
        }
    }
}

/// The mouse is inside the window rectangle (`x`, `y`, `width`, `height`).
fn inside(origin: Origin, layout: &WindowLayout<'_, ClientState>, (x, y, width, height): (f32, f32, f32, f32)) -> bool {
    let (mouse_x, mouse_y) = origin.mouse(layout);
    (x..x + width).contains(&mouse_x) && (y..y + height).contains(&mouse_y)
}

thread_local! {
    /// (content height, box height) of the text boxes of the detail in the last layout: 0..3 the New Quest boxes, 3 the
    /// description (the ranges of [`Bar::Box`]).
    static BOXES: Cell<[(f32, f32); 4]> = const { Cell::new([(0.0, 0.0); 4]) };
}

/// (content height, box height) of text box `index` in the last layout.
pub fn box_extent(index: usize) -> (f32, f32) {
    BOXES.get().get(index).copied().unwrap_or_default()
}

fn set_box(index: usize, extent: (f32, f32)) {
    let mut boxes = BOXES.get();
    boxes[index] = extent;
    BOXES.set(boxes);
}

/// A child that takes the wheel and does nothing with it (the detail view below does not scroll): the description box
/// (sized to its content, so its bar never shows) and the NPC view. Box 3 has no range.
fn swallow_wheel<'a>(layout: &mut WindowLayout<'a, ClientState>, clicks: &'a Clicks, area: Area) {
    let nothing = || InputEvent::Quest(QuestInput::Scroll { bar: Bar::Box(3), delta: 0 });
    clicks.wheel(layout, area, nothing(), nothing());
}

/// The scroll bar of a text box (0xAF6730: UIScrollBar 0x53F4A0 at (w - 13, 0), h high; 0xAF6FC0 shows it only when
/// the content is taller, range content - h): the arrows move 1 px (msg 7 +-1), the track 10 (msg 9 / 0xA, 0xAF759B),
/// the thumb drags (0x55FAB0). Hit areas only; [`components::scroll_bar`] draws it.
#[allow(clippy::too_many_arguments)]
fn box_bar<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    clicks: &'a Clicks,
    index: usize,
    (x, y, width, height): (f32, f32, f32, f32),
    content: f32,
    position: usize,
    mouse_y: f32,
) {
    let Some((length, top)) = text_box::box_thumb(height, content, position) else { return };
    let bar = Bar::Box(index);
    let left = x + width - BOX_BAR;
    let scroll = |delta| InputEvent::Quest(QuestInput::Scroll { bar, delta });
    clicks.area(layout, origin.at(left, y, BOX_BAR, 13.0), scroll(-1));
    clicks.area(layout, origin.at(left, y + height - 13.0, BOX_BAR, 13.0), scroll(1));
    clicks.area(layout, origin.at(left, y + top, BOX_BAR, length), InputEvent::Quest(QuestInput::Thumb { bar, y: mouse_y }));
    clicks.area(layout, origin.at(left, y + 13.0, BOX_BAR, top - 13.0), scroll(-BOX_WHEEL));
    clicks.area(layout, origin.at(left, y + top + length, BOX_BAR, height - 13.0 - top - length), scroll(BOX_WHEEL));
}

struct Tip;

/// The custom scroll bar look of the quest windows (0xAC79E0, only with a range): arrows at (1, 0) / (1, h - 4), the
/// thumb from y0 = pos + 3: bt_scrollBar_up at y0 and every 4 px below it, bt_scrollBar_down at y0 + len - 4. The
/// arrows scroll by one, the track by a page, the thumb drags (UIScrollBar).
#[allow(clippy::too_many_arguments)]
fn scroll_bar<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    clicks: &'a Clicks,
    bar: Bar,
    (x, y, width, height): (f32, f32, f32, f32),
    (visible, total, position, page): (usize, usize, usize, isize),
    mouse_y: f32,
) {
    let Some((length, top)) = thumb(height, visible, total, position) else { return };
    let y0 = y + 3.0 + top;
    let scroll = |delta| InputEvent::Quest(QuestInput::Scroll { bar, delta });
    clicks.area(layout, origin.at(x, y, width, 3.0), scroll(-1));
    clicks.area(layout, origin.at(x, y + height - 3.0, width, 3.0), scroll(1));
    clicks.area(layout, origin.at(x, y0, width, length), InputEvent::Quest(QuestInput::Thumb { bar, y: mouse_y }));
    clicks.area(layout, origin.at(x, y + 3.0, width, y0 - y - 3.0), scroll(-page));
    clicks.area(layout, origin.at(x, y0 + length, width, y + height - 3.0 - y0 - length), scroll(page));
}

/// The art of a scroll bar (drawn after the background; the hit areas come first).
fn bar_art(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, quest: &QuestState, (x, y, _, height): (f32, f32, f32, f32), (visible, total, position): (usize, usize, usize)) {
    let Some((length, top)) = thumb(height, visible, total, position) else { return };
    let art = |name: &str| quest.art.get(name);
    let y0 = y + 3.0 + top;
    texture(layout, art("bt_scrollbar_arrow_upper"), origin.at(x + 1.0, y, 5.0, 3.0), Color::WHITE);
    texture(layout, art("bt_scrollbar_arrow_down"), origin.at(x + 1.0, y + height - 4.0, 5.0, 3.0), Color::WHITE);
    let mut tile = y0;
    while tile < y0 + length - 4.0 {
        texture(layout, art("bt_scrollbar_up"), origin.at(x, tile, 7.0, 4.0), Color::WHITE);
        tile += 4.0;
    }
    texture(layout, art("bt_scrollbar_down"), origin.at(x, y0 + length - 4.0, 7.0, 4.0), Color::WHITE);
}

/// What a window body draws.
trait Draw {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>);
}

/// A window body: the whole window, drawn by `T`, with one click / wheel target.
struct Body<T> {
    inner: T,
    clicks: Clicks,
}

impl<T: Draw> Element<ClientState> for Body<T> {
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
        self.inner.draw(&self.clicks, state, origin, layout);
    }
}

/// The window of a body of fixed `design` size in `frame`.
fn quest_window<'a, T: Draw + 'a>(class: WindowClass, frame: u32, design: Design, inner: T) -> impl Window<ClientState> + 'a {
    use korangar_interface::prelude::*;

    let elements = fixed_layout! {
        width: design.0,
        height: design.1,
        scale: selectors::scale_selector(design),
        children: (at(0.0, 0.0, design.0, design.1, Body { inner, clicks: Clicks::default() }),),
    };

    window! {
        title: "",
        class: Some(class),
        theme: InterfaceThemeType::InGame,
        closable: false,
        frame: selectors::frame(frame),
        title_height: selectors::sized(theme().window().title_height(), 0.0, design),
        title_gap: selectors::sized(theme().window().title_gap(), 0.0, design),
        gaps: selectors::sized(theme().window().gaps(), 0.0, design),
        border: selectors::sized(theme().window().border(), 0.0, design),
        minimum_width: selectors::sized(theme().window().minimum_width(), design.0, design),
        maximum_width: selectors::sized(theme().window().maximum_width(), design.0, design),
        minimum_height: selectors::sized(theme().window().minimum_height(), design.1, design),
        maximum_height: selectors::sized(theme().window().maximum_height(), design.1, design),
        elements: (elements,),
    }
}

/// `UIRenewQuestWnd`.
pub struct QuestWindow {
    /// MSI 3400 "Quest information".
    pub title: String,
    /// MSI 2019 "Show Quest".
    pub show_quest: String,
    /// MSI 3407 (eye of a quest), 3408 (eye of a New Quest), 3409 (check).
    pub tooltips: [String; 3],
}

struct QuestBody(QuestWindow);

impl Draw for QuestBody {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let texts = &self.0;
        let quest = state.follow(client_state().quest());
        let infos = data::loaded();
        let lists = tab_lists(quest, |id| infos.is_some_and(|infos| infos.ongoing.get(&id).is_some_and(|info| info.cool_time)));
        let list = &lists[quest.tab.min(TABS - 1)];
        let (mouse_x, mouse_y) = origin.mouse(layout);
        LIST_Y.set(mouse_y);
        let art = |name: &str| quest.art.get(name);
        let quest_event = |event| InputEvent::Quest(event);

        // The wheel does not take the mouse; then controls: the first hover check takes it.
        if list.len() > ROWS {
            clicks.wheel(
                layout,
                origin.at(0.0, 0.0, QUEST_SIZE.0, QUEST_SIZE.1),
                quest_event(QuestInput::Scroll { bar: Bar::List, delta: -3 }),
                quest_event(QuestInput::Scroll { bar: Bar::List, delta: 3 }),
            );
        }
        clicks.area(layout, origin.at(327.0, 442.0, 42.0, 20.0), quest_event(QuestInput::Close));
        let close_hovered = (327.0..369.0).contains(&mouse_x) && (442.0..462.0).contains(&mouse_y);
        let show_width = 13.0 + text_width(&texts.show_quest, FONT, false);
        clicks.area(layout, origin.at(38.0, 446.0, show_width, 12.0), quest_event(QuestInput::ShowTracker));
        for tab in 0..TABS {
            clicks.area(layout, origin.at(0.0, 17.0 + 101.0 * tab as f32, 29.0, 101.0), quest_event(QuestInput::Tab(tab)));
        }
        let rows: Vec<(usize, u32, bool)> = (0..ROWS)
            .filter_map(|row| list.get(quest.scroll + row).map(|(id, recommended)| (row, *id, *recommended)))
            .collect();
        for &(row, ..) in &rows {
            let top = 46.0 * row as f32;
            if quest.tab == 0 || quest.tab == 2 {
                if clicks.area(layout, origin.at(350.0, 27.0 + top, 14.0, 14.0), quest_event(QuestInput::Check(row))) {
                    layout.add_tooltip(&texts.tooltips[2], Tip.tooltip_id());
                }
            }
            if quest.tab != 3 && clicks.area(layout, origin.at(344.0, 46.0 + top, 20.0, 17.0), quest_event(QuestInput::Lock(row))) {
                let tip = if quest.tab == 1 { &texts.tooltips[1] } else { &texts.tooltips[0] };
                layout.add_tooltip(tip, Tip.tooltip_id());
            }
            clicks.area(layout, origin.at(38.0, 24.0 + top, 330.0, 46.0), quest_event(QuestInput::Press(row)));
        }
        scroll_bar(layout, origin, clicks, Bar::List, LIST_BAR, (ROWS, list.len(), quest.scroll, ROWS as isize - 1), mouse_y);

        // OnDraw 0xAC7B00.
        texture(layout, art(&format!("bg_quest{}", quest.tab + 1)), origin.at(0.0, 0.0, QUEST_SIZE.0, QUEST_SIZE.1), Color::WHITE);
        // TextOut (45, 2), 13 px.
        text(layout, origin, 45.0, -1.0, &texts.title, Color::BLACK, FONT13, false);
        for &(row, quest_id, recommended) in &rows {
            let top = 46.0 * row as f32;
            let index = quest.scroll + row;
            let pressed = quest.pressed == Some(row);
            let background = match (pressed, index == quest.selected) {
                (true, _) => "bg_questlist_press",
                (false, true) => "bg_questlist_check",
                (false, false) => "bg_questlist",
            };
            let offset = if pressed { 1.0 } else { 0.0 };
            texture(layout, art(background), origin.at(38.0, 24.0 + top + offset, 330.0, 46.0), Color::WHITE);
            let (title, summary, icon) = match (recommended, infos) {
                (true, Some(infos)) => infos.recommended.get(&quest_id).map(|info| (info.title.as_str(), info.summary.as_str(), info.icon.as_str())),
                (false, Some(infos)) => infos.ongoing.get(&quest_id).map(|info| (info.title.as_str(), info.summary.as_str(), info.icon.as_str())),
                _ => None,
            }
            .unwrap_or(("", "", ""));
            let icon = if icon.is_empty() { "ico_nq".to_owned() } else { icon.to_lowercase() };
            texture(layout, art(&icon).or(art("ico_nq")), origin.at(46.0, 31.0 + top, 26.0, 29.0), Color::WHITE);
            let title_color = if index == quest.selected { bgr(0xE47B2E) } else { bgr(0x955322) };
            // TextOut (80, 30) / (80, 48); gaps-10 matches with 0 px differing.
            text(layout, origin, 80.0, 29.0 + top, &cut(title, 250.0, FONT, true), title_color, FONT, true);
            text(layout, origin, 80.0, 47.0 + top, &cut(summary, 250.0, FONT, false), bgr(0x38302E), FONT, false);
            // 0xAC7F20: tab 1 eye = the New Quests byte, tabs 0 / 2 eye = active and check = simple view, tab 3 none.
            let record = quest.quests.get(&quest_id);
            if quest.tab == 0 || quest.tab == 2 {
                let check = if record.is_some_and(|record| record.simple_view) { "bt_check_on" } else { "bt_check_off" };
                texture(layout, art(check), origin.at(350.0, 27.0 + top, 14.0, 14.0), Color::WHITE);
            }
            if quest.tab != 3 {
                let open = match recommended {
                    true => quest.recommended.get(&quest_id).copied().unwrap_or(true),
                    false => record.is_some_and(|record| record.active),
                };
                texture(layout, art(if open { "bt_lock_open" } else { "bt_lock" }), origin.at(344.0, 46.0 + top, 20.0, 17.0), Color::WHITE);
            }
        }
        bar_art(layout, origin, quest, LIST_BAR, (ROWS, list.len(), quest.scroll));
        let checkbox = if quest.tracker_hidden { "checkbox_off" } else { "checkbox_on" };
        // gaps-09: the box sits at (38, 448), one row under the label top.
        texture(layout, art(checkbox), origin.at(38.0, 448.0, 10.0, 10.0), Color::WHITE);
        text(layout, origin, 51.0, 446.0, &texts.show_quest, bgr(0x212121), FONT, false);
        draw(layout, if close_hovered { "btn_close_hover" } else { "btn_close" }, origin.at(327.0, 442.0, 42.0, 20.0), ORIGIN);
    }
}

impl CustomWindow<ClientState> for QuestWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Quest)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        quest_window(WindowClass::Quest, QUEST_FRAME, QUEST_SIZE, QuestBody(self))
    }
}

/// `UIRenewDetailQuestInfoWnd`.
pub struct QuestDetailWindow {
    /// MSI 3400..3406: Quest information, Description, Monster, Reward, Base Exp, Job Exp, Item.
    pub labels: Vec<String>,
    /// MSI 2195 "Deadline", 2030 "Complete", 182 "%d ea.".
    pub deadline: String,
    pub complete: String,
    pub each: String,
}

struct DetailBody(QuestDetailWindow);

/// The layers of action 0 frame 0 the NPC view shows, by their image sizes (`None`: sprite -1 or no image), and the
/// view sizes at Create and after OnDraw. Create 0xAC4660 sizes the view to the first layer image (75x145 without
/// one). OnDraw 0xAC48F0 (layers 0x9F1140(0, 0) / 0x9F1020(i)) skips sprite -1 and resizes the view (vt+4 at
/// 0xAC4A11, which makes a new surface) whenever a layer image differs from the view size, then draws the image at
/// (0, 0) at its own size: only the layers after the last resize stay, all of the last layer's size.
pub fn npc_layers(sizes: &[Option<(u32, u32)>]) -> (Vec<usize>, (u32, u32), (u32, u32)) {
    let valid: Vec<(usize, (u32, u32))> = sizes.iter().enumerate().filter_map(|(index, size)| size.map(|size| (index, size))).collect();
    let (Some(&(_, create)), Some(&(_, last))) = (valid.first(), valid.last()) else {
        return (Vec::new(), (75, 145), (75, 145));
    };
    let start = valid.iter().rposition(|(_, size)| *size != last).map_or(0, |at| at + 1);
    (valid[start..].iter().map(|(index, _)| *index).collect(), create, last)
}

/// The NPC view of `sprite` / `actions` ([`npc_layers`]): the kept layers at position 0 with absolute image numbers
/// (sprite type 1 images follow the palette ones), so the cell draw puts each at the view origin at its own size with
/// its mirror.
pub fn npc_view_of(sprite: Arc<Sprite>, actions: &Actions) -> NpcView {
    let clips = actions.actions.first().and_then(|action| action.motions.first()).map(|motion| motion.sprite_clips.as_slice()).unwrap_or_default();
    let number = |clip: &ragnarok_formats::action::SpriteClip| {
        let base = if clip.sprite_type == Some(1) { sprite.palette_size } else { 0 };
        usize::try_from(clip.sprite_number).ok().map(|number| base + number)
    };
    let sizes: Vec<Option<(u32, u32)>> = clips
        .iter()
        .map(|clip| number(clip).and_then(|number| sprite.textures.get(number)).map(|texture| (texture.get_size().width, texture.get_size().height)))
        .collect();
    let (kept, create, size) = npc_layers(&sizes);
    let sprite_clips: Vec<_> = kept
        .into_iter()
        .map(|index| {
            let mut clip = clips[index].clone();
            clip.position = cgmath::Vector2::new(0, 0);
            clip.sprite_number = number(&clip).unwrap_or_default() as i32;
            clip
        })
        .collect();
    let motion = ragnarok_formats::action::Motion {
        range1: [0; 4],
        range2: [0; 4],
        sprite_clip_count: sprite_clips.len() as u32,
        sprite_clips,
        event_id: None,
        attach_point_count: None,
        attach_points: Vec::new(),
    };
    let actions = Actions {
        actions: vec![ragnarok_formats::action::Action { motion_count: 1, motions: vec![motion] }],
        delays: vec![1.0],
        events: Vec::new(),
        #[cfg(feature = "debug")]
        actions_data: actions.actions_data.clone(),
    };
    let float = |(width, height): (u32, u32)| (width as f32, height as f32);
    NpcView {
        sprite,
        actions,
        create: float(create),
        size: float(size),
    }
}

/// The NPC view placed by its Create size at content (`x`, `y`), drawn and hit at its OnDraw size; not animated. With
/// NpcNavi (SetNavi 0xAC4B30) its release (+0x70, 0xAC4A80) asks the navigation for the NPC, and it shows cursor 2
/// (0xAC4B00). It takes the wheel and does nothing (OnWheel 0x50F730 `ret 4`).
#[allow(clippy::too_many_arguments)]
fn npc_view<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    clicks: &'a Clicks,
    quest: &'a QuestState,
    (x, y): (f32, f32),
    clickable: bool,
) {
    let Some(npc) = quest.npc.as_ref() else { return };
    let area = origin.at(x, y, npc.size.0, npc.size.1);
    if clickable {
        swallow_wheel(layout, clicks, area);
        if release_button(layout, clicks, quest, area, QuestInput::NpcNavi).0 {
            NPC_HOVER.set(true);
        }
    }
    layout.add_sprite_cell_frame(area, &npc.actions, &npc.sprite, 0, 0, Color::WHITE, origin.scale);
}

/// The detail content of an ongoing quest (0xAC5570); returns its height. `y0` is the content top in the window.
#[allow(clippy::too_many_arguments)]
fn ongoing_content<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    clicks: &'a Clicks,
    quest: &'a QuestState,
    texts: &QuestDetailWindow,
    quest_id: u32,
    y0: f32,
    clickable: bool,
) -> f32 {
    let info = data::loaded().and_then(|infos| infos.ongoing.get(&quest_id));
    let record = quest.quests.get(&quest_id);
    let art = |name: &str| quest.art.get(name);
    let label = |index: usize| texts.labels.get(index).map(String::as_str).unwrap_or_default();
    let body = bgr(0x38302E);
    // Children of the view: img_poring (9, 9), the label (static text 0x5228B0, 12 high) at (24, 9).
    texture(layout, art("img_poring"), origin.at(9.0, y0 + 9.0, 10.0, 9.0), Color::WHITE);
    text(layout, origin, 24.0, y0 + 8.0, label(1), Color::BLACK, FONT, false);
    // The description box 290 wide at (32, 30), colour 0x38302E, one msg 0x1D per line (0xAC57C5); then sized to its
    // content (0xAF66D0, [+0xC0] without lines) and [+0xC0] to the line (0xAC577F..0xAC581F). OnDraw 0xAF67E0 fills it
    // with [+0x8C] 0xFFFFFF.
    let lines = info.map(|info| info.description.as_slice()).unwrap_or_default();
    let description = DESCRIPTION_BOX;
    let laid = lay_out(lines, 290.0, description);
    let height = if lines.is_empty() { DESCRIPTION_GAP } else { laid.height };
    let area = origin.at(32.0, y0 + 30.0, 290.0, height);
    layout.add_rectangle(area, CornerDiameter::uniform(0.0), Color::WHITE, Color::TRANSPARENT, ShadowPadding::default());
    if clickable {
        swallow_wheel(layout, clicks, area);
    }
    let hover = clickable && inside(origin, layout, (32.0, y0 + 30.0, 290.0, height));
    draw_box(layout, origin, clicks, quest, &laid, (32.0, y0 + 30.0), description, 0.0, hover);
    set_box(3, (laid.height, height));
    let mut y = 30.0 + height + DESCRIPTION_GAP;
    texture(layout, art("img_line"), origin.at(-1.0, y0 + y, 334.0, 1.0), Color::WHITE);
    y += 9.0;
    texture(layout, art("img_poring"), origin.at(9.0, y0 + y, 10.0, 9.0), Color::WHITE);
    text(layout, origin, 24.0, y0 + y - 1.0, label(2), Color::BLACK, FONT, false);
    y += 22.0;
    for objective in record.map(|record| record.objectives.as_slice()).unwrap_or_default() {
        text(layout, origin, 32.0, y0 + y - 1.0, &strip_tags(&hunt_text(objective, &texts.complete)), body, FONT, false);
        y += 17.0;
    }
    texture(layout, art("img_line"), origin.at(-1.0, y0 + y, 334.0, 1.0), Color::WHITE);
    y += 9.0;
    // The NPC view at (W - w - 30, y) when NpcSpr is set; it does not move y.
    let npc_width = quest.npc.as_ref().map_or(75.0, |npc| npc.create.0);
    npc_view(layout, origin, clicks, quest, (DETAIL_SIZE.0 - npc_width - 30.0, y0 + y), clickable);
    texture(layout, art("img_poring"), origin.at(9.0, y0 + y, 10.0, 9.0), Color::WHITE);
    text(layout, origin, 24.0, y0 + y - 1.0, label(3), Color::BLACK, FONT, false);
    y += 22.0;
    let reward = Color::rgb_u8(0x1D, 0x55, 0xA0);
    text(layout, origin, 32.0, y0 + y - 1.0, label(4), Color::BLACK, FONT, false);
    text(layout, origin, 109.0, y0 + y - 1.0, info.map(|info| info.reward_exp.as_str()).unwrap_or_default(), reward, FONT, false);
    y += 20.0;
    text(layout, origin, 32.0, y0 + y - 1.0, label(5), Color::BLACK, FONT, false);
    text(layout, origin, 109.0, y0 + y - 1.0, info.map(|info| info.reward_job_exp.as_str()).unwrap_or_default(), reward, FONT, false);
    y += 20.0;
    text(layout, origin, 32.0, y0 + y - 1.0, label(6), Color::BLACK, FONT, false);
    // Item rows: img_questIocn (38x38) at (109, y), the icon at (116, y + 7), the name at (154, y + 5) and the amount at
    // (154, y + 20); the next row 38 + 3 lower (0xAC623D).
    for (index, (item_id, amount)) in info.map(|info| info.reward_items.as_slice()).unwrap_or_default().iter().enumerate() {
        texture(layout, art("img_questiocn"), origin.at(109.0, y0 + y, 38.0, 38.0), Color::WHITE);
        texture(layout, art(&format!("item:{item_id}")), origin.at(116.0, y0 + y + 7.0, 24.0, 24.0), Color::WHITE);
        let name = quest.reward_names.get(index).map(String::as_str).unwrap_or_default();
        text(layout, origin, 154.0, y0 + y + 4.0, name, Color::BLACK, FONT, false);
        text(layout, origin, 154.0, y0 + y + 19.0, &texts.each.replacen("%d", &amount.to_string(), 1), reward, FONT, false);
        y += 41.0;
    }
    y
}

/// The three text boxes of a New Quest (0xAC6610): (18, 12) 306x121 and (18, 225) 199x83 with the defaults (black,
/// gap 6), (16, 157) 213x60 in 0x2A2A2A bold with a white outline and gap 4 (0xAC673E..0xAC677C); all three clear
/// with 0xFFFF00FF, the colour key (0xAC66C4 / 0xAC672E / 0xAC67DD), so they have no fill.
pub const RECOMMENDED_BOXES: [((f32, f32, f32, f32), BoxStyle); 3] = [
    ((18.0, 12.0, 306.0, 121.0), PLAIN_BOX),
    ((16.0, 157.0, 213.0, 60.0), BoxStyle {
        color: bgr(0x2A2A2A),
        bold: true,
        outline: true,
        gap: 4.0,
    }),
    ((18.0, 225.0, 199.0, 83.0), PLAIN_BOX),
];

/// The detail content of a New Quest (0xAC6610): the three text boxes and the NPC view at (W - w - 40, H - h - 10).
fn recommended_content<'a>(layout: &mut WindowLayout<'a, ClientState>, origin: Origin, clicks: &'a Clicks, quest: &'a QuestState, quest_id: u32, y0: f32, clickable: bool) -> f32 {
    let Some(info) = data::loaded().and_then(|infos| infos.recommended.get(&quest_id)) else { return DETAIL_VIEW };
    let mouse_y = origin.mouse(layout).1;
    for (index, (((x, y, width, height), style), lines)) in RECOMMENDED_BOXES.into_iter().zip(info.info.iter()).enumerate() {
        let laid = lay_out(lines, width, style);
        set_box(index, (laid.height, height));
        let scroll = quest.box_scroll[index].min(box_range(laid.height, height));
        let hover = clickable && inside(origin, layout, (x, y0 + y, width, height));
        if hover {
            let wheel = |delta| InputEvent::Quest(QuestInput::Scroll { bar: Bar::Box(index), delta });
            clicks.wheel(layout, origin.at(x, y0 + y, width, height), wheel(-BOX_WHEEL), wheel(BOX_WHEEL));
            box_bar(layout, origin, clicks, index, (x, y0 + y, width, height), laid.height, scroll, mouse_y);
        }
        layout.with_clip(origin.at(x, y0 + y, width, height), |layout| {
            draw_box(layout, origin, clicks, quest, &laid, (x, y0 + y), style, scroll as f32, hover);
        });
        if box_range(laid.height, height) > 0 {
            let at = |top: f32, length: f32| origin.at(x + width - BOX_BAR, y0 + y + top, BOX_BAR, length);
            components::scroll_bar(layout, at, height, laid.height.ceil() as usize, height as usize, scroll);
        }
    }
    let (width, height) = quest.npc.as_ref().map_or((75.0, 145.0), |npc| npc.create);
    npc_view(layout, origin, clicks, quest, (DETAIL_SIZE.0 - width - 40.0, y0 + DETAIL_VIEW - height - 10.0), clickable);
    DETAIL_VIEW
}

impl Draw for DetailBody {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let texts = &self.0;
        let quest = state.follow(client_state().quest());
        let Some((quest_id, recommended)) = quest.detail else { return };
        let (mouse_x, mouse_y) = origin.mouse(layout);
        DETAIL_Y.set(mouse_y);
        let art = |name: &str| quest.art.get(name);
        let quest_event = |event| InputEvent::Quest(event);

        let total = DETAIL_HEIGHT.get().ceil() as usize;
        let visible = DETAIL_VIEW as usize;
        if total > visible {
            clicks.wheel(
                layout,
                origin.at(0.0, 62.0, DETAIL_SIZE.0, DETAIL_VIEW),
                quest_event(QuestInput::Scroll { bar: Bar::Detail, delta: -DETAIL_WHEEL }),
                quest_event(QuestInput::Scroll { bar: Bar::Detail, delta: DETAIL_WHEEL }),
            );
        }
        clicks.area(layout, origin.at(288.0, 388.0, 42.0, 20.0), quest_event(QuestInput::DetailClose));
        let close_hovered = (288.0..330.0).contains(&mouse_x) && (388.0..408.0).contains(&mouse_y);
        scroll_bar(layout, origin, clicks, Bar::Detail, DETAIL_BAR, (visible, total, quest.detail_scroll, visible as isize), mouse_y);

        // OnDraw 0xAC6CC0.
        let info_title = data::loaded().and_then(|infos| match recommended {
            true => infos.recommended.get(&quest_id).map(|info| info.title.clone()),
            false => infos.ongoing.get(&quest_id).map(|info| info.title.clone()),
        });
        let background = if recommended { "bg_questsub2" } else { "bg_questsub" };
        texture(layout, art(background), origin.at(0.0, 0.0, DETAIL_SIZE.0, DETAIL_SIZE.1), Color::WHITE);
        let title = strip_tags(&info_title.unwrap_or_default());
        let title_x = ((DETAIL_SIZE.0 - text_width(&title, FONT, true)) / 2.0).floor();
        text(layout, origin, title_x, 38.0, &title, bgr(0x55321D), FONT, true);
        if recommended {
            if let Some(name) = data::loaded().and_then(|infos| infos.recommended.get(&quest_id)).map(|info| info.background.to_lowercase()) {
                texture(layout, art(&name), origin.at(3.0, 64.0, 336.0, 318.0), Color::WHITE);
            }
            let half = Color::rgba_u8(255, 255, 255, 0x80);
            texture(layout, art("bg_quest01"), origin.at(9.0, 70.0, 324.0, 138.0), half);
            texture(layout, art("bg_quest02"), origin.at(9.0, 283.0, 208.0, 92.0), half);
        } else if let Some(deadline) = super::deadline_text(quest.quests.get(&quest_id).and_then(|record| record.deadline), &texts.deadline) {
            text(layout, origin, 12.0, 392.0, &deadline, bgr(0x161BD2), FONT, false);
        }
        // TextOut (16, 2), 13 px.
        text(layout, origin, 16.0, -1.0, texts.labels.first().map(String::as_str).unwrap_or_default(), Color::BLACK, FONT13, false);

        // The scroll content (342x322 at (0, 62)); its links and NPC view take the mouse only inside the view.
        let view = origin.at(0.0, 62.0, DETAIL_SIZE.0, DETAIL_VIEW);
        let clickable = (0.0..DETAIL_BAR.0).contains(&mouse_x) && (62.0..62.0 + DETAIL_VIEW).contains(&mouse_y);
        let y0 = 62.0 - quest.detail_scroll as f32;
        let mut height = 0.0;
        layout.with_clip(view, |layout| {
            height = match recommended {
                true => recommended_content(layout, origin, clicks, quest, quest_id, y0, clickable),
                false => ongoing_content(layout, origin, clicks, quest, texts, quest_id, y0, clickable),
            };
        });
        DETAIL_HEIGHT.set(height);
        bar_art(layout, origin, quest, DETAIL_BAR, (visible, total, quest.detail_scroll));
        draw(layout, if close_hovered { "btn_close_hover" } else { "btn_close" }, origin.at(288.0, 388.0, 42.0, 20.0), ORIGIN);
    }
}

thread_local! {
    /// The detail content height of the last layout (the scroll range of the detail bar).
    static DETAIL_HEIGHT: Cell<f32> = const { Cell::new(0.0) };
}

/// The detail content height the last layout measured (the client stores it for the scroll range).
pub fn detail_height() -> f32 {
    DETAIL_HEIGHT.get()
}

impl CustomWindow<ClientState> for QuestDetailWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::QuestDetail)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        quest_window(WindowClass::QuestDetail, DETAIL_FRAME, DETAIL_SIZE, DetailBody(self))
    }
}

/// `UIQuestDisplay`: the shown quests (active and simple view) with their objectives. No highlight: the bar of
/// 0xA67800 needs [+0x7C] == the quest, and nothing writes +0x7C; LBtnDown (0x52F7A0) does nothing.
pub struct QuestDisplayWindow {
    /// MSI 2030 "Complete" (0xAC4F90 rules, 0xA68E36 / 0xA68E4F).
    pub complete: String,
}

struct DisplayBody(QuestDisplayWindow);

impl Draw for DisplayBody {
    fn draw<'a>(&'a self, _: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let quest = state.follow(client_state().quest());
        let infos = data::loaded();
        let (_, mouse_y) = origin.mouse(layout);
        let mouse = layout.get_mouse_position();
        let mut target = None;
        let mut y = 0.0;
        for record in quest.quests.values().filter(|record| record.active && record.simple_view) {
            let info = infos.and_then(|infos| infos.ongoing.get(&record.quest_id));
            let title = match info.map(|info| info.title.as_str()).filter(|title| !title.is_empty()) {
                Some(title) => title.to_owned(),
                None => format!("Unknown Quest, ID = {}", record.quest_id),
            };
            if (y..=y + 10.0).contains(&mouse_y) {
                target = Some(record.quest_id);
            }
            // TextOut (0, y), (0, y + 15), objectives (11, y + 29 + 13i) black then (10, y + 28 + 13i) white.
            text(layout, origin, 0.0, y - 1.0, &title, bgr(0x00D6E1), FONT, false);
            let summary = tracker_summary(&strip_tags(info.map(|info| info.summary.as_str()).unwrap_or_default()));
            text(layout, origin, 0.0, y + 14.0, &summary, Color::WHITE, FONT, false);
            for (index, objective) in record.objectives.iter().take(3).enumerate() {
                let line = strip_tags(&hunt_text(objective, &self.0.complete));
                let row = y + 13.0 * index as f32;
                text(layout, origin, 11.0, row + 28.0, &line, Color::BLACK, FONT, false);
                text(layout, origin, 10.0, row + 27.0, &line, Color::WHITE, FONT, false);
            }
            y += tracker_height(record.objectives.len());
        }
        // The menu opens at the mouse in interface pixels (the units of `open_window_at`).
        let menu = layout.to_interface_position(mouse);
        TRACKER.set((target, (menu.left, menu.top)));
    }
}

impl CustomWindow<ClientState> for QuestDisplayWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::QuestDisplay)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        quest_window(WindowClass::QuestDisplay, recipe::LOADING, TRACKER_SIZE, DisplayBody(self))
    }
}

/// `UINotifyQuestWnd`: the new quest button 0xB8 (OnCreate 0x588EB0: quest_off for normal and hover, quest_on while
/// pressed); its release opens the quest window (0x5A24A0).
pub struct QuestNotifyWindow;

struct NotifyBody;

impl Draw for NotifyBody {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let quest = state.follow(client_state().quest());
        let area = origin.at(0.0, 0.0, NOTIFY_SIZE.0, NOTIFY_SIZE.1);
        let (_, pressed) = release_button(layout, clicks, quest, area, QuestInput::Open);
        texture(layout, quest.art.get(if pressed { "quest_on" } else { "quest_off" }), area, Color::WHITE);
    }
}

impl CustomWindow<ClientState> for QuestNotifyWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::QuestNotify)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        quest_window(WindowClass::QuestNotify, recipe::LOADING, NOTIFY_SIZE, NotifyBody)
    }
}

#[cfg(test)]
mod tests {
    use super::{Run, bgr, cut, npc_layers, runs, strip_tags, text_width};
    use crate::graphics::Color;

    fn link(text: &str, tag: &str, info: &str) -> Run {
        Run {
            text: text.to_owned(),
            link: Some((tag.to_owned(), info.to_owned())),
        }
    }

    fn plain(text: &str) -> Run {
        Run { text: text.to_owned(), link: None }
    }

    #[test]
    fn colours_and_cut() {
        // Capture gaps-10: the row titles are blue, i.e. COLORREF 0x955322 = RGB(0x22, 0x53, 0x95).
        assert_eq!(bgr(0x955322), Color::rgb_u8(0x22, 0x53, 0x95));
        assert_eq!(bgr(0x00D6E1), Color::rgb_u8(225, 214, 0));
        // The link colours of 0xAF2BB0.
        assert_eq!(bgr(0xF4934A), Color::rgb_u8(0x4A, 0x93, 0xF4));
        assert_eq!(cut("abc", 1000.0, 9, false), "abc");
        // Colour codes have no width: a text that fits stays whole with its codes.
        let coloured = format!("^ff0000{}^000000", "x".repeat(20));
        assert_eq!(text_width(&coloured, 9, false), text_width(&"x".repeat(20), 9, false));
        assert_eq!(cut(&coloured, text_width(&"x".repeat(20), 9, false), 9, false), coloured);
        // Too wide: the longest start that fits with "...".
        let long = "W".repeat(100);
        let result = cut(&long, 250.0, 9, true);
        assert!(result.ends_with("...") && text_width(&result, 9, true) <= 250.0, "{result}");
        let one_more = format!("{}W...", result.trim_end_matches("..."));
        assert!(text_width(&one_more, 9, true) > 250.0);
        // The tags go, the link text stays.
        assert_eq!(cut("Go to <NAVI>Willow<INFO>WILOW,0,0,3,-222,0</INFO></NAVI> now", 1000.0, 9, false), "Go to Willow now");
    }

    #[test]
    fn tag_runs() {
        let line = "You can get Trunk from <NAVI>Willow<INFO>WILOW,0,0,3,-222,0</INFO></NAVI> monster";
        assert_eq!(runs(line), vec![plain("You can get Trunk from "), link("Willow", "NAVI", "WILOW,0,0,3,-222,0"), plain(" monster")]);
        assert_eq!(runs("<ITEM>Poor Can<INFO>6426</INFO></ITEM>"), vec![link("Poor Can", "ITEM", "6426")]);
        assert_eq!(runs("<URL>site</URL>"), vec![link("site", "URL", "")]);
        // A tag without its closing tag stays text (data has '</ NAVI>').
        let broken = "<NAVI>Chocolat<INFO>prontera,163,98,0,101,0</INFO></ NAVI>.";
        assert_eq!(runs(broken), vec![plain(broken)]);
        assert_eq!(strip_tags("a <TIPBOX>b<INFO>7138</INFO></TIPBOX> c"), "a b c");
    }

    #[test]
    fn npc_view_layers() {
        // No layer with an image: 75x145 (0xAC4660).
        assert_eq!(npc_layers(&[None]), (vec![], (75, 145), (75, 145)));
        // Create takes the first image, OnDraw ends at the last; a resize drops the layers drawn before it.
        let a = Some((42, 88));
        let b = Some((20, 30));
        assert_eq!(npc_layers(&[a, None, a]), (vec![0, 2], (42, 88), (42, 88)));
        assert_eq!(npc_layers(&[a, b, None, b]), (vec![1, 3], (42, 88), (20, 30)));
        assert_eq!(npc_layers(&[b, a, b]), (vec![2], (20, 30), (20, 30)));
    }

    /// The NPC sprites of every quest (data.grf): action 0 frame 0 through [`npc_layers`]; prints the ones with two or
    /// more image layers.
    #[test]
    fn quest_npc_sprites() {
        use korangar_loaders::FileLoader;
        use ragnarok_bytes::{ByteReader, FromBytes};
        use ragnarok_formats::action::ActionsData;
        use ragnarok_formats::sprite::SpriteData;
        use ragnarok_formats::version::GenericFormatMetadata;

        let loader = crate::loaders::GameFileLoader::default();
        loader.load_archives_from_settings();
        let Some(texts) = crate::features::quest::data::archive_texts() else {
            return;
        };
        let names: std::collections::BTreeSet<String> = texts
            .ongoing
            .values()
            .map(|info| info.npc_sprite.clone())
            .chain(texts.recommended.values().map(|info| info.npc_sprite.clone()))
            .filter(|name| !name.is_empty())
            .collect();
        let (mut read, mut multi) = (0, Vec::new());
        for name in &names {
            let (Ok(act), Ok(spr)) = (loader.get(&format!("data\\sprite\\npc\\{name}.act")), loader.get(&format!("data\\sprite\\npc\\{name}.spr"))) else {
                continue;
            };
            let actions = ActionsData::from_bytes(&mut ByteReader::with_default_metadata::<GenericFormatMetadata>(&act)).expect("act");
            let sprite = SpriteData::from_bytes(&mut ByteReader::with_default_metadata::<GenericFormatMetadata>(&spr)).expect("spr");
            let clips = &actions.actions[0].motions[0].sprite_clips;
            let sizes: Vec<Option<(u32, u32)>> = clips
                .iter()
                .map(|clip| {
                    let number = usize::try_from(clip.sprite_number).ok()?;
                    match clip.sprite_type == Some(1) {
                        true => sprite.rgba_image_data.get(number).map(|image| (u32::from(image.width), u32::from(image.height))),
                        false => sprite.palette_image_data.get(number).map(|image| (u32::from(image.width), u32::from(image.height))),
                    }
                })
                .collect();
            read += 1;
            if sizes.iter().flatten().count() >= 2 {
                multi.push((name.clone(), sizes.clone(), npc_layers(&sizes)));
            }
        }
        println!("quest NPC sprites read {read} of {}; with 2+ layers: {multi:?}", names.len());
        assert!(read > 80);
        // 4_VR_BOOK_BLUE: three layers 200x160, 128x128, 40x55: placed by 200x160, only the last layer stays (40x55).
        let book = multi.iter().find(|(name, ..)| name == "4_VR_BOOK_BLUE").expect("4_VR_BOOK_BLUE");
        assert_eq!(book.2, (vec![2], (200, 160), (40, 55)));
        let users: Vec<(u32, bool)> = texts.ongoing.iter().filter(|(_, info)| info.npc_sprite == "4_VR_BOOK_BLUE").map(|(id, _)| (*id, false)).chain(texts.recommended.iter().filter(|(_, info)| info.npc_sprite == "4_VR_BOOK_BLUE").map(|(id, _)| (*id, true))).collect();
        println!("4_VR_BOOK_BLUE quests: {users:?}");
    }
}