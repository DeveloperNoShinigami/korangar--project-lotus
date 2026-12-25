//! The RODEX windows of kro_c1.exe. They draw themselves in window coordinates through the party window toolkit
//! (`Body`, `Origin`, `Clicks`, text buttons); the frames are `original.ron` Strip recipes (dragged by the top 17 px).
//!
//! - 0x106 UIOpenMailBoxWnd (43x43 at (W - 234, 16)): [`RodexIconWindow`];
//! - 0x107 UIRodexInboxWnd (309x416 at Exe640 (100, 100)): [`RodexInboxWindow`];
//! - 0x108 UIRodexComposeWnd and 0x109 UIRodexContentsWnd (300x400 at Exe640 (120, 120)): [`RodexComposeWindow`],
//!   [`RodexContentsWindow`].

mod compose;
mod contents;
mod inbox;

use std::cell::RefCell;
use std::collections::HashMap;

use korangar_interface::MouseMode;
use korangar_interface::event::{ClickHandler, Event, EventQueue};
use korangar_interface::layout::{MouseButton, WindowLayout};
use korangar_interface::prelude::HorizontalAlignment;
use korangar_interface::window::{CustomWindow, Window};
use korangar_networking::InventoryItem;
use rust_state::State;

pub use self::compose::RodexComposeWindow;
pub(crate) use self::compose::{BODY_FOCUSED, BodyField, EDIT_FOCUSED, TEXT_IDS as COMPOSE_TEXT_IDS};
pub use self::contents::RodexContentsWindow;
pub(crate) use self::contents::TEXT_IDS as CONTENTS_TEXT_IDS;
pub use self::inbox::RodexInboxWindow;
pub(crate) use self::inbox::TEXT_IDS as INBOX_TEXT_IDS;
use super::RodexInput;
use super::state::RodexStatePathExt;
use crate::features::party::windows::widgets::{Clicks, text_button};
use crate::features::party::windows::{FONT, Origin, text_width};
use crate::features::trade::TradeItem;
use crate::graphics::Color;
use crate::input::{InputEvent, MouseInputMode};
use crate::interface::resource::ItemSource;
use crate::interface::skin::components::{ORIGIN, draw};
use crate::interface::skin::mouse_down;
use crate::interface::skin::selectors::Design;
use crate::interface::windows::WindowClass;
use crate::renderer::LayoutExt;
use crate::state::{ClientState, ClientStatePathExt, client_state};
use crate::world::ResourceMetadata;

/// `original.ron` frames: inbox (309 wide), compose and contents (300), the icon (43, no drag strip).
const INBOX_FRAME: u32 = 161;
const READ_FRAME: u32 = 162;
const ICON_FRAME: u32 = 163;

/// msgstringtable rows of a window, read once when it opens.
pub struct Texts(HashMap<u32, String>);

impl Texts {
    pub fn of(ids: &[u32], message: impl Fn(u32) -> String) -> Self {
        Self(ids.iter().map(|id| (*id, message(*id))).collect())
    }

    fn get(&self, id: u32) -> &str {
        self.0.get(&id).map_or("", String::as_str)
    }
}

fn ev(input: RodexInput) -> InputEvent {
    InputEvent::Rodex(input)
}

/// A bitmap button of the exe's out / over / press art (`rodex_<name>`, `_hover`, `_press`); `None` draws the
/// `_disable` art and takes no click.
fn button<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    clicks: &'a Clicks,
    name: &str,
    (x, y, width, height): (f32, f32, f32, f32),
    event: Option<InputEvent>,
) -> bool {
    let area = origin.at(x, y, width, height);
    let Some(event) = event else {
        draw(layout, &format!("{name}_disable"), area, ORIGIN);
        return false;
    };
    let hovered = clicks.area(layout, area, event);
    let state = match (hovered, mouse_down()) {
        (true, true) => "_press",
        (true, false) => "_hover",
        (false, _) => "",
    };
    draw(layout, &format!("{name}{state}"), area, ORIGIN);
    hovered
}

/// Runs `f` (the art under the close button) clipped to everything but the window pixel `(x, y)`. sys_close_off / on
/// (0x578590 at (w - 14, 3)) hold (255, 1, 255) at (9, 8): the child blit skips only exact FF00FF (0x4D2049), so the
/// pixel lands in the window buffer, and the ARGB1555 upload (0x4CF28E) turns 0xFC1F into a transparent pixel.
fn beside_hole<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    (width, height): (f32, f32),
    (x, y): (f32, f32),
    mut f: impl FnMut(&mut WindowLayout<'a, ClientState>),
) {
    let parts = [
        (0.0, 0.0, width, y),
        (0.0, y, x, 1.0),
        (x + 1.0, y, width - x - 1.0, 1.0),
        (0.0, y + 1.0, width, height - y - 1.0),
    ];
    for (left, top, part_width, part_height) in parts {
        layout.with_clip(origin.at(left, top, part_width, part_height), &mut f);
    }
}

/// The text button of the RODEX windows (class 0x521400, the `btn_*` 3-slice): unlike the party toolkit's light label
/// the label is black over a RGB(215, 215, 215) copy at (+1, +1) (captures social-51 / social-53).
fn label_button<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    clicks: &'a Clicks,
    (x, y, width): (f32, f32, f32),
    label: &str,
    event: InputEvent,
) {
    text_button(layout, origin, clicks, (x, y, width), "", event);
    // The exe centres with an integer division.
    let left = x + ((width - text_width(label, FONT)) / 2.0).floor();
    text(layout, origin, left + 1.0, y + 5.0, label, Color::rgb_u8(215, 215, 215), FONT);
    text(layout, origin, left, y + 4.0, label, Color::BLACK, FONT);
}

/// The y of the exe's text drawer at `y`: our FONT face sits 1 px lower than the exe's size-12 text at the same y
/// (captures social-49 to social-54); the SMALL face matches.
fn exe_y(y: f32, size: u8) -> f32 {
    if size == FONT { y - 1.0 } else { y }
}

/// The exe's regular text at (x, y).
fn text(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, x: f32, y: f32, text: &str, color: Color, size: u8) {
    styled(layout, origin, (x, y), text, color, size, false);
}

/// The exe's text at (x, y) with an explicit weight.
fn styled<'a>(layout: &mut WindowLayout<'a, ClientState>, origin: Origin, (x, y): (f32, f32), text: &str, color: Color, size: u8, bold: bool) {
    let area = origin.at(x, exe_y(y, size), text_width(text, size) + 4.0, f32::from(size) + 4.0);
    let left = HorizontalAlignment::Left { offset: 0.0, border: 0.0 };
    layout.add_bitmap_text(area, text, color, left, size, bold, origin.scale);
}

/// `text` right aligned so it ends at `right`.
fn right_aligned<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    (right, y): (f32, f32),
    text: &str,
    color: Color,
    size: u8,
    bold: bool,
) {
    let area = origin.at(right - 200.0, exe_y(y, size), 200.0, f32::from(size) + 4.0);
    let alignment = HorizontalAlignment::Right { offset: 0.0, border: 0.0 };
    layout.add_bitmap_text(area, text, color, alignment, size, bold, origin.scale);
}

/// `text` cut to `width` px.
fn clipped(text: &str, width: f32, size: u8) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        out.push(ch);
        if text_width(&out, size) > width {
            out.pop();
            break;
        }
    }
    out
}

/// The wrap of the body edits (0xA93860): one character at a time, a line breaks before the character that makes its
/// width exceed `width` (`jg` at 0xA93A13), no word breaking; a line break ends the line (its CR is not drawn).
/// `^RRGGBB` colour codes take no width. Each line comes with the bytes of `text` it takes (its line break included).
fn char_wrapped(text: &str, width: f32, size: u8) -> Vec<(String, usize)> {
    let mut lines = Vec::new();
    let paragraphs = text.split('\n').count();
    for (index, paragraph) in text.split('\n').enumerate() {
        let full = paragraph.len() + usize::from(index + 1 < paragraphs);
        let paragraph = paragraph.strip_suffix('\r').unwrap_or(paragraph);
        let (mut line, mut sum, mut taken) = (String::new(), 0.0, 0);
        let mut chars = paragraph.chars();
        while let Some(ch) = chars.next() {
            if ch == '^' && chars.clone().take(6).filter(char::is_ascii_hexdigit).count() == 6 {
                line.push(ch);
                line.extend(chars.by_ref().take(6));
                continue;
            }
            let advance = text_width(ch.encode_utf8(&mut [0; 4]), size);
            if sum + advance > width && !line.is_empty() {
                let length = line.len();
                taken += length;
                lines.push((std::mem::take(&mut line), length));
                sum = 0.0;
            }
            line.push(ch);
            sum += advance;
        }
        lines.push((line, full - taken));
    }
    lines
}

/// Lines a body edit shows (h / 14 = 192 / 14, 0x527739).
const BODY_LINES: usize = 13;
/// The track of the body scroll bar: the edit height 192 minus the two 5 px arrows.
const BODY_TRACK: usize = 182;

/// The body edit UIRodexEditCtrl3 (vtable 0xD7698C) of the compose (id 0x1E3) and contents (id 0x1F0) windows: the
/// wrapped lines, the line count [+0x138], the first shown line and the scroll range (0x531DC0).
pub(crate) struct BodyView {
    pub lines: Vec<String>,
    /// The bytes of the text each line takes (its line break included).
    pub sizes: Vec<usize>,
    pub count: usize,
    pub first: usize,
    pub range: usize,
}

impl BodyView {
    /// `phantom`: the contents body counts one line more ([+0x181], 0x5276A8). `scrolled`: the first line a scroll
    /// set; `None` follows the end like a focused compose body (0x528139: lines > 13 ? lines - 13, + 1 after a
    /// trailing line break).
    pub fn new(text: &str, size: u8, phantom: bool, scrolled: Option<usize>) -> Self {
        let trailing = text.ends_with('\n');
        let wrap = |width: f32| {
            let mut lines = char_wrapped(text, width, size);
            if trailing {
                lines.pop();
            }
            let count = lines.len() + usize::from(phantom);
            (lines, count)
        };
        // Wrap width w - 6 = 261; w - 16 = 251 while the 13 px scroll bar is up (0x5275CB-0x5275EB).
        let (mut lines, mut count) = wrap(261.0);
        if count > BODY_LINES {
            (lines, count) = wrap(251.0);
        }
        let (lines, sizes): (Vec<String>, Vec<usize>) = lines.into_iter().unzip();
        let last = count.saturating_sub(BODY_LINES);
        let first = match scrolled {
            Some(first) => first.min(last),
            None if count > BODY_LINES => last + usize::from(trailing),
            None => 0,
        };
        // 0x531DC0: range = count - 13, and 0 when it is 1 with the view at the top.
        let range = match last {
            1 if first == 0 => 0,
            range => range,
        };
        Self {
            lines,
            sizes,
            count,
            first,
            range,
        }
    }

    /// The thumb's travel (0x5507D0): the track less the thumb.
    pub fn travel(&self) -> usize {
        BODY_TRACK - self.thumb().1
    }

    /// 0x553BD0 for a tag button whose prefix is `prefix`: whole lines are taken off the prefix while it is at least
    /// as long as the line; the button goes to x 2 + the prefix width less the taken lines' widths, y 14 * (lines
    /// taken - first), or `None` (Move(1000, 1000)) off the shown lines.
    // ponytail: line breaks are given no width (the exe measures the prefix with its CR LF through 0xA92350).
    pub fn place(&self, prefix: &str, size: u8) -> Option<(f32, f32)> {
        let (mut rest, mut row, mut taken) = (prefix.len(), 0, 0.0);
        while row < self.sizes.len() && rest >= self.sizes[row] {
            rest -= self.sizes[row];
            taken += text_width(&self.lines[row], size);
            row += 1;
        }
        let shown = row.checked_sub(self.first).filter(|shown| *shown < BODY_LINES)?;
        let flat: String = prefix.chars().filter(|ch| !matches!(ch, '\r' | '\n')).collect();
        Some((2.0 + text_width(&flat, size) - taken, 14.0 * shown as f32))
    }

    /// The first line after scrolling by `delta` lines, clamped to 0..=count - 13 (0x533C71-0x533CE2).
    pub fn scrolled(&self, delta: isize) -> usize {
        self.first.saturating_add_signed(delta).min(self.count.saturating_sub(BODY_LINES))
    }

    /// The thumb (y, length) in the bar: length (h - 10) * 13 / count (0x550950), y 5 + first * (travel) / range
    /// (0x5508F0).
    pub fn thumb(&self) -> (usize, usize) {
        let mut length = BODY_TRACK * BODY_LINES / self.count.max(1);
        if length > BODY_TRACK {
            length = 1;
        }
        let y = 5 + self.first * (BODY_TRACK - length) / self.range.max(1);
        (y, length)
    }
}

thread_local! {
    /// The mouse y in window points over the compose and the contents body, written by their layout every frame.
    static MOUSE_Y: std::cell::Cell<[f32; 2]> = const { std::cell::Cell::new([0.0; 2]) };
}

/// The held body thumb's event of this frame (`contents` of `RodexState::body_thumb`): UIScrollBar 0x55FAB0 while the
/// left button is down (the bar has the mouse capture, so anywhere on screen), the release once it is up.
pub fn thumb_event(contents: Option<bool>, left_down: bool) -> Option<RodexInput> {
    let contents = contents?;
    Some(match left_down {
        true => RodexInput::BodyThumbMove {
            y: MOUSE_Y.with(|cell| cell.get()[usize::from(contents)]),
        },
        false => RodexInput::BodyThumbEnd,
    })
}

/// The lines and the scroll bar UIRodexScrollBar (OnDraw 0xACB340) of a body edit at (x, y): text 3 px in, line i at
/// (i - first) * 14 + 1 (0x527A55-0x527A6D); the 5 px bar at x + w - 5 with its 13 px hit width: arrows one line
/// (msg 7), the track above / below the thumb a page (msg 9 / 0xA: 13 - 1 lines), the wheel 3 lines (0x5307F0).
#[allow(clippy::too_many_arguments)]
fn body_lines<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    clicks: &'a Clicks,
    view: &BodyView,
    (x, y): (f32, f32),
    color: Color,
    contents: bool,
) {
    let (width, height) = (267.0, 192.0);
    for (row, line) in view.lines.iter().skip(view.first).take(BODY_LINES).enumerate() {
        text(layout, origin, x + 3.0, y + 1.0 + 14.0 * row as f32, line, color, FONT);
    }
    let mouse = layout.get_mouse_position();
    let mouse_y = (mouse.top - origin.area.top) / origin.scale;
    MOUSE_Y.with(|cell| {
        let mut both = cell.get();
        both[usize::from(contents)] = mouse_y;
        cell.set(both);
    });
    if view.range == 0 {
        return;
    }
    let to = |first: usize| ev(RodexInput::BodyScroll { contents, first });
    let bar = x + width - 5.0;
    crate::features::party::windows::fill(layout, origin.at(bar, y, 5.0, height), Color::WHITE);
    draw(layout, "rodex_scrollbar_arrow_upper", origin.at(bar, y, 5.0, 5.0), ORIGIN);
    let (thumb_y, thumb) = view.thumb();
    crate::features::party::windows::fill(layout, origin.at(bar, y + thumb_y as f32, 5.0, thumb as f32), Color::rgb_u8(233, 233, 233));
    draw(layout, "rodex_scrollbar_arrow_down", origin.at(bar, y + height - 5.0, 5.0, 5.0), ORIGIN);
    let page = (BODY_LINES - 1) as isize;
    let thumb_top = y + thumb_y as f32;
    let thumb_bottom = thumb_top + thumb as f32;
    clicks.area(layout, origin.at(bar, y, 13.0, 5.0), to(view.scrolled(-1)));
    clicks.area(layout, origin.at(bar, y + height - 5.0, 13.0, 5.0), to(view.scrolled(1)));
    clicks.area(layout, origin.at(bar, y + 5.0, 13.0, thumb_top - y - 5.0), to(view.scrolled(-page)));
    clicks.area(layout, origin.at(bar, thumb_bottom, 13.0, y + height - 5.0 - thumb_bottom), to(view.scrolled(page)));
    // The thumb (0x550410 part 2): a press holds it at the mouse y; [`thumb_event`] moves it.
    clicks.area(layout, origin.at(bar, thumb_top, 13.0, thumb as f32), ev(RodexInput::BodyThumb { contents, y: mouse_y }));
    clicks.wheel(layout, origin.at(x, y, width, height), to(view.scrolled(-3)), to(view.scrolled(3)));
}

/// `text` broken into lines of at most `width` px at spaces (a word wider than a line is cut), "\n" breaks too.
/// `^RRGGBB` colour codes take no width.
fn wrapped(text: &str, width: f32, size: u8) -> Vec<String> {
    let visible = |line: &str| {
        let mut plain = String::new();
        let mut chars = line.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '^' && chars.clone().take(6).filter(char::is_ascii_hexdigit).count() == 6 {
                chars.nth(5);
                continue;
            }
            plain.push(ch);
        }
        text_width(&plain, size)
    };
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split(' ') {
            let candidate = match line.is_empty() {
                true => word.to_owned(),
                false => format!("{line} {word}"),
            };
            if visible(&candidate) <= width || line.is_empty() {
                line = candidate;
            } else {
                lines.push(std::mem::take(&mut line));
                line = word.to_owned();
            }
        }
        lines.push(line);
    }
    lines
}

/// The right click of a slot: the item info window.
#[derive(Default)]
struct RightClicks(RefCell<Option<InputEvent>>);

impl ClickHandler<ClientState> for RightClicks {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        if let Some(event) = self.0.borrow().clone() {
            queue.queue(event);
        }
    }
}

/// One attachment of the contents / compose window.
pub(crate) struct Slot<'a> {
    pub row: &'a TradeItem,
    pub grade: u8,
    /// The hover text (the composed name).
    pub tooltip: &'a str,
    /// Compose: a press picks the item up (drag type 0xF, the whole amount, 0x795300).
    pub drag: Option<&'a InventoryItem<ResourceMetadata>>,
}

/// The press on a compose slot: the item follows the mouse as `ItemSource::Rodex`; dropped on the inventory it goes
/// back (0x0A06).
#[derive(Default)]
struct SlotDrag(RefCell<Option<InventoryItem<ResourceMetadata>>>);

impl ClickHandler<ClientState> for SlotDrag {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        if let Some(item) = self.0.borrow().clone() {
            queue.queue(Event::SetMouseMode {
                mouse_mode: MouseMode::Custom {
                    mode: MouseInputMode::MoveItem {
                        source: ItemSource::Rodex,
                        item,
                    },
                },
            });
        }
    }
}

struct SlotTip;

/// The five item slots (OnDraw 0xACCA1A / 0xACAEE3): `shadow_item_off` at (26 + 34 i, 319); a filled slot draws
/// `shadow_item_on` there, the icon with its count (0xA4B750) at (30 + 34 i, 309) and the grade icon at
/// (30 + 34 i, 321). Hover shows the name, a right click the item info.
fn slots<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    right: &'a RightClicks,
    drag: &'a SlotDrag,
    slots: Vec<Slot<'a>>,
    tinted: bool,
) {
    use korangar_interface::layout::tooltip::TooltipExt;

    use crate::features::trade::windows::{AMOUNT_FONT, amount_offset, shows_amount};

    for index in 0..super::MAX_ATTACHMENTS {
        let x = 26.0 + 34.0 * index as f32;
        let filled = slots.get(index);
        let shadow = if filled.is_some() { "rodex_shadow_item_on" } else { "rodex_shadow_item_off" };
        draw(layout, shadow, origin.at(x, 319.0, 32.0, 18.0), ORIGIN);
        let Some(slot) = filled else { continue };
        let icon = origin.at(x + 4.0, 309.0, 24.0, 24.0);
        let hovered = icon.check().run(layout);
        if hovered {
            if let Some(item) = slot.drag {
                *drag.0.borrow_mut() = Some(item.clone());
                layout.register_click_handler(MouseButton::Left, drag);
            }
            layout.add_tooltip(slot.tooltip, SlotTip.tooltip_id());
            *right.0.borrow_mut() = Some(InputEvent::Items(crate::features::items::ItemsInput::ShowInfo {
                item_id: slot.row.item_id,
                identified: slot.row.item.identified,
            }));
            layout.register_click_handler(MouseButton::Right, right);
        }
        match (&slot.row.texture, tinted) {
            (Some(texture), true) => layout.add_texture_mode(icon, texture.clone(), 1),
            (Some(texture), false) => layout.add_texture(icon, texture.clone(), Color::WHITE, false),
            (None, _) => {}
        }
        if shows_amount(slot.row.amount) {
            let amount = slot.row.amount.to_string();
            let (ax, ay) = (x + 4.0 + amount_offset(slot.row.amount), 309.0 + 15.0);
            for (dx, dy, color) in [(1.0, 0.0, Color::WHITE), (-1.0, 0.0, Color::WHITE), (0.0, 1.0, Color::WHITE), (0.0, -1.0, Color::WHITE), (0.0, 0.0, Color::BLACK)] {
                let area = origin.at(ax + dx, ay + dy, 40.0, 12.0);
                let left = HorizontalAlignment::Left { offset: 0.0, border: 0.0 };
                layout.add_bitmap_text(area, &amount, color, left, AMOUNT_FONT, false, origin.scale);
            }
        }
        if slot.grade > 0 {
            draw(layout, &format!("grade_icon{}", slot.grade), origin.at(x + 4.0, 321.0, 12.0, 12.0), ORIGIN);
        }
    }
}

/// "%s Zeny" with the thousands separators, size 11 RGB(115, 115, 115).
fn zeny_text(zeny: u64) -> String {
    format!("{} Zeny", crate::features::items::windows::thousands(zeny))
}

const ZENY_COLOR: Color = Color::rgb_u8(115, 115, 115);

/// Window 0x106: `icon_noti_gotmail` (43x43, one bitmap for every state, no tooltip); a click toggles the inbox.
pub struct RodexIconWindow;

impl CustomWindow<ClientState> for RodexIconWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::RodexIcon)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_components::skin_button;
        use korangar_interface::prelude::*;

        use crate::interface::skin::selectors;
        use crate::state::theme::InterfaceThemeType;

        const DESIGN: Design = (43.0, 43.0);
        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(0.0, 0.0, 43.0, 43.0, skin_button! { recipe: "rodex_gotmail", event: ev(RodexInput::ToggleInbox) }),
            ),
        };

        window! {
            title: String::new(),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: false,
            frame: selectors::frame(ICON_FRAME),
            title_height: selectors::sized(theme().window().title_height(), 0.0, DESIGN),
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

/// The mail icon of the Basic Info menu tray while mail is unread (UIMenuIconWnd msg 0x116 id 0x1D4): `bt_mail_new`
/// (35x40, `_press` held) replaces `bt_mail`, bottom aligned (5 px higher, capture social-50); the click still toggles the inbox.
pub struct MailBadge;

impl korangar_interface::element::Element<ClientState> for MailBadge {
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
        if !*state.get(&client_state().rodex().unread_notice()) {
            return;
        }
        // The tray button under it takes the click (the same toggle); this only draws.
        let pressed = info.area.check().dont_mark().run(layout) && mouse_down();
        draw(layout, if pressed { "mi_mail_new_press" } else { "mi_mail_new" }, info.area, ORIGIN);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapping_and_clipping() {
        assert_eq!(wrapped("", 100.0, 9), vec![String::new()]);
        assert_eq!(wrapped("a\nb", 100.0, 9), vec!["a".to_owned(), "b".to_owned()]);
        let text = "Loading mailbox, Please don't delete the^c92114 message^000000~!!";
        // The colour codes take no width: the whole message fits 248 px, half of it does not.
        assert_eq!(wrapped(text, 248.0, 9), vec![text.to_owned()]);
        let lines = wrapped(text, 124.0, 9);
        assert!(lines.len() >= 2, "{lines:?}");
        assert!(lines.iter().all(|line| !line.is_empty()));
        assert_eq!(lines.join(" "), text);
        assert_eq!(clipped("abc", 0.0, 9), "");
        assert_eq!(clipped("abc", 1000.0, 9), "abc");
        assert_eq!(zeny_text(1_234_567), "1,234,567 Zeny");
    }

    #[test]
    fn body_view() {
        // Per character wrap, colour codes take no width, CR dropped.
        let long = "W".repeat(200);
        let lines = char_wrapped(&long, 261.0, 9);
        assert!(lines.len() > 1 && lines.iter().all(|(line, size)| text_width(line, 9) <= 261.0 && *size == line.len()), "{lines:?}");
        assert_eq!(lines.iter().map(|(_, size)| size).sum::<usize>(), 200);
        assert_eq!(char_wrapped("a\r\nb", 261.0, 9), vec![("a".to_owned(), 3), ("b".to_owned(), 1)]);
        assert_eq!(char_wrapped("^ff0000ab", 261.0, 9), vec![("^ff0000ab".to_owned(), 9)]);
        // 13 lines fit; a trailing break is not a line of its own.
        let thirteen = "x\n".repeat(13);
        let view = BodyView::new(&thirteen, 9, false, None);
        assert_eq!((view.count, view.first, view.range), (13, 0, 0));
        // The contents body counts one phantom line: 14 lines, range 1 with the view at the top reads as 0.
        let view = BodyView::new(&thirteen, 9, true, Some(0));
        assert_eq!((view.count, view.range), (14, 0));
        // 20 lines follow the end (+1 after the trailing break) unless scrolled; scrolling clamps to 0..=7.
        let twenty = "x\n".repeat(20);
        let view = BodyView::new(&twenty, 9, false, None);
        assert_eq!((view.count, view.first, view.range), (20, 8, 7));
        let view = BodyView::new(&twenty, 9, false, Some(3));
        assert_eq!((view.first, view.scrolled(-10), view.scrolled(10)), (3, 0, 7));
        assert_eq!(view.thumb(), (5 + 3 * (182 - 118) / 7, 182 * 13 / 20));
        assert_eq!(view.travel(), 182 - 118);
        // 0x553BD0: lines taken while the prefix is at least as long; off the shown lines no place.
        let x = text_width("x", 9);
        assert_eq!(view.place("x\nx\nx\n", 9), Some((2.0, 0.0)));
        assert_eq!(view.place("x\nx\nx\nx\nx", 9), Some((2.0 + x, 14.0)));
        assert_eq!(view.place("x\n", 9), None);
    }
}
