//! The chat room windows in the original look, drawn in the exe's window coordinates:
//!
//! - [`MakeWindow`]: `UIChatRoomMakeWnd` (0x1B) / `UIChatRoomChangeWnd` (0x1E), 280x120, OnCreate 0x5814D0, OnDraw
//!   0x5901C0 (titlebar_fix + chatwin0_bg, the controls of OnCreate), the drop-down list (MakeWindow 0x1A) drawn over
//!   the window.
//! - [`RoomWindow`]: `UIChatRoomWnd` (0x1C), 280x120 resizable to 512x384 in 32 px steps, OnCreate 0xA4E900, OnDraw
//!   0xA55B90.
//!
//! The password box is the shared `interface::windows::PasswordBox`, the member menu the shared UIMenuWnd
//! (`party::windows::MenuWindow`).

use std::cell::Cell;

use korangar_components::skin_button;
use korangar_interface::components::text_box::DefaultHandler;
use korangar_interface::element::id::FocusIdExt;
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::event::{ClickHandler, EventQueue, ScrollHandler};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::tooltip::TooltipExt;
use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::{HorizontalAlignment, current_fixed_scale};
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::input::{ChatroomInput, RoomList};
use super::state::{ChatroomStatePathExt, RoomFormPathExt, scrolled};
use super::LIMITS;
use crate::graphics::{Color, CornerDiameter, ShadowPadding};
use crate::input::InputEvent;
use crate::interface::skin::bitmap_font::glyph;
use crate::interface::skin::components::{ORIGIN, combo_rows, draw, radio, scroll_bar, thumb_length, thumb_target, thumb_top};
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors};
use crate::interface::windows::WindowClass;
use crate::loaders::OverflowBehavior;
use crate::renderer::{LayoutExt, TextureRegion};
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

/// Create(280, 120) of MakeWindow 0x1B / 0x1E / 0x1C.
const DESIGN: Design = (280.0, 120.0);
/// The room window's resize limits (msg 0xE of button 7).
const MAXIMUM: Design = (512.0, 384.0);
/// Bitmap font of the exe's height 12 text.
const FONT: u8 = 9;
/// Edit backgrounds 0xF2F2F2 (title, password, room input).
const FIELD: Color = Color::rgb_u8(0xF2, 0xF2, 0xF2);
/// List box rows (pitch 14, first glyph row at y 20 like UIWhisperWnd).
const LINE_PITCH: f32 = 14.0;
const FIRST_LINE: f32 = 20.0;
/// The member list's selected row: COLORREF 0xC8C832 (0x55A523). The captures were taken at 15-bit colour, so they
/// show it as (49, 206, 206), the owner 0x808000 as (0, 132, 132) and these greys as 214 / 206.
const SELECTION: Color = Color::rgb_u8(50, 200, 200);
/// Owner rows 0x808000.
const OWNER: Color = Color::rgb_u8(0, 128, 128);
/// Item link text: COLORREF 0x82F2E1 (0x5524C5, SetTextColor 0x4D9C00).
const LINK: Color = Color::rgb_u8(225, 242, 130);
/// Divider: colorchip.bmp (20, 6) (0xA55BCC); the side edges: colorchip.bmp (14, 6) (frame 0x5793C0 at 0x57942C).
const DIVIDER: Color = Color::rgb_u8(212, 212, 212);
const EDGE: Color = Color::rgb_u8(200, 200, 200);
/// Drop-down rows (MakeWindow 0x1A: 16 px rows, at most 48 high, 74 wide).
const DROP_ROW: f32 = 16.0;
pub(super) const DROP_ROWS: usize = 3;
const DROP_WIDTH: f32 = 74.0;
/// Edit limits in CP949 bytes (the shared `DefaultHandler`, 0x537CC0): the title [+0x88] = 0x24 (0x582503), the
/// password 8 (0x5825B0), the room edit 0xFF (0xA4EA39; the 0x1E6 at 0xA4EA76 is its control id).
const TITLE_LENGTH: usize = 36;
const PASSWORD_LENGTH: usize = 8;
const INPUT_LENGTH: usize = 255;

fn fill(layout: &mut WindowLayout<'_, ClientState>, area: Area, color: Color) {
    layout.add_rectangle(area, CornerDiameter::uniform(0.0), color, Color::TRANSPARENT, ShadowPadding::default());
}

fn text(layout: &mut WindowLayout<'_, ClientState>, area: Area, text: &str, color: Color, scale: f32) {
    layout.add_bitmap_text(area, text, color, HorizontalAlignment::Left { offset: 0.0, border: 0.0 }, FONT, false, scale);
}

/// Window coordinates of the exe to screen pixels.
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
}

/// Queues one event.
struct Queue(InputEvent);

impl ClickHandler<ClientState> for Queue {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(self.0.clone());
    }
}

fn layout_info(resolvers: &mut dyn Resolvers<ClientState>) -> BaseLayoutInfo {
    with_single_resolver(resolvers, |resolver| BaseLayoutInfo {
        area: crate::interface::skin::components::whole_area(resolver),
    })
}

/// A texture button with its `_hover` art; true while the mouse is over it.
fn texture_button<'a>(layout: &mut WindowLayout<'a, ClientState>, area: Area, name: &str, handler: &'a dyn ClickHandler<ClientState>) -> bool {
    let hovered = area.check().run(layout);
    if hovered {
        layout.register_click_handler(MouseButton::Left, handler);
    }
    draw(layout, &if hovered { format!("{name}_hover") } else { name.to_owned() }, area, ORIGIN);
    hovered
}

/// The tooltip of a hovered close button (UIWindow +0x50 text, shown by the window manager).
struct CloseTooltip;

/// Everything of the Create / Room Setup window but the edits and the OK / cancel buttons.
struct MakeView {
    /// Room Setup (0x1E) instead of Create (0x1B).
    change: bool,
    title: String,
    limit_unit: String,
    kinds: Vec<String>,
    labels: (String, String),
    close: Queue,
    radios: [Queue; 2],
    dropdowns: [Queue; 2],
    /// The open drop-down list's scroll bar and left button.
    bar: ListBar,
    hold: DropHold,
}

/// A left press on the open drop-down list: the press does nothing (0x55DF80), the release over a row picks it.
struct DropHold {
    held: Cell<bool>,
}

impl ClickHandler<ClientState> for DropHold {
    fn handle_click(&self, _: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        self.held.set(true);
    }
}

impl MakeView {
    fn limit_text(&self, limit: u16) -> String {
        format!("{limit} {}", self.limit_unit)
    }

    /// The open list (MakeWindow 0x1A: UIComboBoxWnd 0x5718D0 holding a UIComboBox) at (44 + 137 i + 1, 64), 74 x
    /// min(16 n, 48) (0x59BB0C, 0x59BB27), drawn by 0x5580B0 with its scroll bar. Laid out before the controls under
    /// it, so it takes the mouse from them, on a layer above them.
    fn lay_out_list<'a>(&'a self, state: &'a State<ClientState>, layout: &mut WindowLayout<'a, ClientState>, origin: Origin, mouse_y: f32) {
        let form_path = client_state().chatroom().form();
        let form = state.get(&form_path);
        form.drop_hovered.set(false);
        let Some(list) = form.dropdown else {
            self.hold.held.set(false);
            return;
        };
        let list = list.min(1);
        let rows: Vec<String> = match list {
            0 => LIMITS.iter().map(|limit| self.limit_text(*limit)).collect(),
            _ => self.kinds.clone(),
        };
        let shown = rows.len().min(DROP_ROWS);
        let height = DROP_ROW * shown as f32;
        let left = 45.0 + 137.0 * f32::from(list);
        let first = form.drop_first.min(rows.len() - shown);
        let mouse_y = mouse_y - 64.0;
        let range = rows.len() > shown;
        layout.with_layer(|layout| {
            let area = origin.at(left, 64.0, DROP_WIDTH, height);
            if area.check().dont_mark().run(layout) {
                form.drop_hovered.set(true);
                layout.register_scroll_handler(&self.bar);
            }
            // Mouse moves over the rows (not the bar) highlight the row under the mouse (0x55F940); the release of a
            // press on the list picks it (0x55E5C0: msg 0x27 to the Create window, 0x59B6FF, then the list closes).
            let rows_width = DROP_WIDTH - if range { 13.0 } else { 0.0 };
            let hovered = match origin.at(left, 64.0, rows_width, height).check().dont_mark().run(layout) {
                true => list_row(mouse_y, DROP_ROW, first, rows.len()),
                false => None,
            };
            if hovered.is_some() && hovered != form.drop_row {
                state.update_value(form_path.drop_row(), hovered);
            }
            if self.hold.held.get() && !crate::interface::skin::mouse_down() {
                self.hold.held.set(false);
                if let Some(row) = hovered {
                    state.update_value_with(form_path, move |form| {
                        form.drop_row = Some(row);
                        form.dropdown = None;
                        match list {
                            0 => form.limit = LIMITS.get(row).copied().unwrap_or(form.limit),
                            _ => form.kind_index = row as u8,
                        }
                    });
                }
            }
            let highlighted = hovered.or(form.drop_row);
            let at = |x: f32, y: f32, width: f32, height: f32| origin.at(left + x, 64.0 + y, width, height);
            combo_rows(layout, at, (DROP_WIDTH, height), &rows, first, |row| Some(row) == highlighted, FONT);
            self.bar.lay_out(state, layout, origin, (left, 64.0, DROP_WIDTH, height), (rows.len(), shown, first), mouse_y);
            if area.check().run(layout) {
                layout.register_click_handler(MouseButton::Left, &self.hold);
            }
        });
    }
}

impl Element<ClientState> for MakeView {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        layout_info(resolvers)
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let scale = current_fixed_scale();
        let origin = Origin { area: info.area, scale };
        let form_path = client_state().chatroom().form();
        let form = state.get(&form_path);
        let mouse_y = (layout.get_mouse_position().top - info.area.top) / scale;
        self.lay_out_list(state, layout, origin, mouse_y);

        // 0x5901C0: titlebar_fix, chatwin0_bg, the title white at (9, 4) then black at (8, 3).
        draw(layout, "titlebar_fix", origin.at(0.0, 0.0, 280.0, 17.0), ORIGIN);
        draw(layout, "chatwin0_bg", origin.at(0.0, 17.0, 280.0, 103.0), ORIGIN);
        text(layout, origin.at(9.0, 4.0, 250.0, 12.0), &self.title, Color::WHITE, scale);
        text(layout, origin.at(8.0, 3.0, 250.0, 12.0), &self.title, Color::BLACK, scale);
        // The close button's tooltip: "Alt+C" (0xD2179C, set at 0x581DAE) on Create; Room Setup sets "" (0xD01882 at
        // 0x5814B8), so none.
        if texture_button(layout, origin.at(266.0, 3.0, 11.0, 11.0), "sys_close", &self.close) && !self.change {
            layout.add_tooltip("Alt+C", CloseTooltip.tooltip_id());
        }

        // Edit backgrounds (0x5824BB / 0x582568).
        fill(layout, origin.at(45.0, 24.0, 228.0, 16.0), FIELD);
        fill(layout, origin.at(182.0, 70.0, 90.0, 16.0), FIELD);

        // Combo texts 68x14 at (48, 49) and (187, 49); the glyphs sit one row higher than the static's top (social-58).
        text(layout, origin.at(48.0, 48.0, 68.0, 14.0), &self.limit_text(form.limit), Color::BLACK, scale);
        let kind = self.kinds.get(usize::from(form.kind_index)).map(String::as_str).unwrap_or_default();
        text(layout, origin.at(187.0, 48.0, 68.0, 14.0), kind, Color::BLACK, scale);
        texture_button(layout, origin.at(119.0, 46.0, 18.0, 18.0), "txtbox_btn_a", &self.dropdowns[0]);
        texture_button(layout, origin.at(256.0, 46.0, 18.0, 18.0), "txtbox_btn_a", &self.dropdowns[1]);

        // Radios (0x582654): MSI 201 Public 40x12 at (44, 70), MSI 200 Private 52x12 at (96, 70).
        for (index, (x, width, label, checked)) in [
            (44.0, 40.0, &self.labels.0, !form.private),
            (96.0, 52.0, &self.labels.1, form.private),
        ]
        .into_iter()
        .enumerate()
        {
            // Radio OnDraw 0x52DDD0: the bitmap at (0, 0), the label at (13, 0), the whole control clickable.
            let areas = (
                origin.at(x, 70.0, width, 12.0),
                origin.at(x, 70.0, 12.0, 12.0),
                origin.at(x + 13.0, 70.0, width - 13.0, 12.0),
            );
            radio(layout, areas, checked, label, FONT, &self.radios[index]);
        }
    }
}

/// The focus ids of the edits: the title (focused by OnCreate at 0x582543), the password and the room edit (focused by
/// OnCreate at 0xA4EA66).
pub(super) struct TitleField;
pub(super) struct PasswordField;
pub(super) struct RoomInput;

/// CP949 bytes of `text` (one per ASCII character, two otherwise).
fn cp949_bytes(text: &str) -> usize {
    text.chars().map(|character| if character.is_ascii() { 1 } else { 2 }).sum()
}

/// Width of `text` in the bitmap font.
pub(super) fn text_width(text: &[char]) -> f32 {
    text.iter().filter_map(|character| glyph(*character, FONT, false)).map(|glyph| f32::from(glyph.advance)).sum()
}

/// Width of the whole characters in the first `bytes` CP949 bytes of `text` (0xA92350 with a byte count).
fn prefix_width(text: &[char], bytes: usize) -> f32 {
    let mut used = 0;
    let count = text.iter().take_while(|character| {
        used += cp949_bytes(&character.to_string());
        used <= bytes
    });
    text_width(&count.copied().collect::<Vec<char>>())
}

/// UIEditCtrl 0x533080 after the text changed from a cursor at byte `old_cursor` to the end of `text` (the shared
/// text box only appends and erases at the end, so the cursor is the byte length): the new scroll [+0xB0] in bytes
/// from the old `scroll`, for an edit `width` px wide.
/// - cursor 0: scroll 0 (0x533132);
/// - cursor moved left (0x533198-0x5331EE): only while 3 + W(text to the cursor) < w - 7 and scroll > cursor, the
///   scroll moves left by as much, not below 0; so erasing at the end keeps the text scrolled;
/// - cursor moved right (0x5331F9-0x533314): when 3 - W(scrolled bytes) + W(text to the cursor) > w - 7, p is the first
///   character boundary from the second character on where 3 + W(p to the end) <= w - 7 (or the end), and the scroll
///   becomes min(scroll + cursor moved, cursor - strlen(p)).
fn edit_scroll(text: &[char], scroll: usize, old_cursor: usize, width: f32) -> usize {
    let cursor = cp949_bytes(&text.iter().collect::<String>());
    let limit = width - 7.0;
    if cursor == 0 {
        return 0;
    }
    if cursor <= old_cursor {
        if cursor < old_cursor && 3.0 + prefix_width(text, cursor) < limit && scroll > cursor {
            return (scroll + cursor).saturating_sub(old_cursor);
        }
        return scroll;
    }
    if 3.0 - prefix_width(text, scroll) + prefix_width(text, cursor) <= limit {
        return scroll;
    }
    let mut p = 1;
    while p < text.len() && 3.0 + text_width(&text[p..]) > limit {
        p += 1;
    }
    let rest = cp949_bytes(&text[p..].iter().collect::<String>());
    (scroll + cursor - old_cursor).min(cursor - rest)
}

/// The caret blink of 0x528CE2: drawn while (timeGetTime() / 500) is even, 500 ms on, 500 ms off.
fn caret_on() -> bool {
    let millis = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_millis());
    (millis / 500) % 2 == 0
}

/// How an edit of the exe draws over its text box (which draws nothing visible): the text black in font 12 from
/// (3 - W(scrolled bytes), 2) inside the edit (0x5289E3, 0x528A14, 0x52D07D), one '*' per CP949 byte when masked
/// ([+0x84] 0x2A, 0x53A560 at 0x528A6A / 0x528D46), and while it has the focus (0x528A45) the caret "|" (0xD18544)
/// at that x + W(text to the cursor) - 2 (0x528D19 / 0x528D22; the cursor is the end), blinking (0x528CE2). The text
/// box only appends and erases at the end, so typing mid-text (0x537CC0 then drops the last character) cannot happen.
struct EditLook<P, F> {
    text: P,
    focus: F,
    masked: bool,
    /// [+0xB0] and the cursor of the last layout, in CP949 bytes (0x533080).
    scroll: Cell<usize>,
    cursor: Cell<usize>,
}

impl<P, F> EditLook<P, F> {
    fn new(text: P, focus: F, masked: bool) -> Self {
        Self {
            text,
            focus,
            masked,
            scroll: Cell::new(0),
            cursor: Cell::new(0),
        }
    }
}

impl<P, F> Element<ClientState> for EditLook<P, F>
where
    P: rust_state::Path<ClientState, String>,
    F: std::any::Any,
{
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        layout_info(resolvers)
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let scale = current_fixed_scale();
        let origin = Origin { area: info.area, scale };
        let width = (info.area.width / scale).round();
        let text = state.get(&self.text);
        let shown: Vec<char> = match self.masked {
            true => vec!['*'; cp949_bytes(text)],
            false => text.chars().collect(),
        };
        let cursor = cp949_bytes(&shown.iter().collect::<String>());
        let scroll = edit_scroll(&shown, self.scroll.get(), self.cursor.replace(cursor), width);
        self.scroll.set(scroll);
        let x = 3.0 - prefix_width(&shown, scroll);
        let string: String = shown.iter().collect();
        let focused = layout
            .try_resolve_focus_id(self.focus.focus_id())
            .is_some_and(|element| layout.is_element_focused(element));
        // The edit draws into its own buffer, so the shifted text is cut at its edges.
        layout.with_clip(origin.at(0.0, 0.0, width, (info.area.height / scale).round()), |layout| {
            self::text(layout, origin.at(x, 2.0, (text_width(&shown) + 1.0).max(width - x), 12.0), &string, Color::BLACK, scale);
            if focused && caret_on() {
                self::text(layout, origin.at(x + text_width(&shown) - 2.0, 2.0, 4.0, 12.0), "|", Color::BLACK, scale);
            }
        });
    }
}

/// An edit over a drawn background: the text box takes the keys and the focus, [`EditLook`] draws it.
macro_rules! edit_field {
    ($state:expr, $length:expr, $focus:expr) => {
        edit_field!($state, $length, $focus, |_: &State<ClientState>, _: &mut EventQueue<ClientState>| {})
    };
    ($state:expr, $length:expr, $focus:expr, $action:expr) => {
        text_box! {
            ghost_text: "",
            state: $state,
            input_handler: DefaultHandler::<_, _, $length>::new($state, $action),
            focus_id: $focus,
            hidable: false,
            foreground_color: Color::TRANSPARENT,
            hovered_foreground_color: Color::TRANSPARENT,
            focused_foreground_color: Color::TRANSPARENT,
            background_color: Color::TRANSPARENT,
            hovered_background_color: Color::TRANSPARENT,
            focused_background_color: Color::TRANSPARENT,
            hide_icon_color: Color::TRANSPARENT,
            hovered_hide_icon_color: Color::TRANSPARENT,
            shadow_color: Color::TRANSPARENT,
            shadow_padding: ShadowPadding::default(),
            height: selectors::scaled(16.0),
            font_size: selectors::scaled_font(12.0),
            corner_diameter: CornerDiameter::uniform(0.0),
            horizontal_alignment: HorizontalAlignment::Left { offset: 2.0, border: 2.0 },
            overflow_behavior: OverflowBehavior::Shrink,
        }
    };
}

/// The Create (`change == false`) or Room Setup window.
pub struct MakeWindow {
    pub change: bool,
    /// MSI 125 / MSI 126.
    pub title: String,
    /// MSI 131.
    pub limit_unit: String,
    /// The type list (MSI 130).
    pub kinds: Vec<String>,
    /// MSI 201 / MSI 200.
    pub labels: (String, String),
}

impl CustomWindow<ClientState> for MakeWindow {
    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;


        let change = self.change;
        let class = if change { WindowClass::ChatRoomChange } else { WindowClass::ChatRoomMake };
        let event = |input: ChatroomInput| Queue(InputEvent::Chatroom(input));
        let view = MakeView {
            change,
            close: event(ChatroomInput::FormClose { change }),
            radios: [event(ChatroomInput::SetPrivate { private: false }), event(ChatroomInput::SetPrivate { private: true })],
            dropdowns: [event(ChatroomInput::Dropdown { list: 0 }), event(ChatroomInput::Dropdown { list: 1 })],
            bar: ListBar::new(RoomList::Drop),
            hold: DropHold { held: Cell::new(false) },
            title: self.title.clone(),
            limit_unit: self.limit_unit,
            kinds: self.kinds,
            labels: self.labels,
        };
        let title_path = client_state().chatroom().form().title();
        let password_path = client_state().chatroom().form().password();
        let ok = InputEvent::Chatroom(ChatroomInput::FormOk { change });
        let cancel = InputEvent::Chatroom(ChatroomInput::FormClose { change });

        let skin = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(0.0, 0.0, DESIGN.0, DESIGN.1, view),
                at(45.0, 24.0, 228.0, 16.0, edit_field!(title_path, TITLE_LENGTH, TitleField)),
                at(45.0, 24.0, 228.0, 16.0, EditLook::new(title_path, TitleField, false)),
                // The password edit (0x5825B0, both windows): max 8, mask '*'.
                at(182.0, 70.0, 90.0, 16.0, edit_field!(password_path, PASSWORD_LENGTH, PasswordField)),
                at(182.0, 70.0, 90.0, 16.0, EditLook::new(password_path, PasswordField, true)),
                // Constant 0xD220C0: OK (0xB0) at (189, 96), cancel (0xB1) at (234, 96).
                at(189.0, 96.0, 42.0, 20.0, skin_button! { recipe: "ok", event: ok.clone() }),
                at(234.0, 96.0, 42.0, 20.0, skin_button! { recipe: "cancel", event: cancel.clone() }),
            ),
        };

        window! {
            title: self.title,
            class: Some(class),
            theme: InterfaceThemeType::InGame,
            closable: false,
            frame: selectors::frame(recipe::CHAT_ROOM_FORM),
            title_height: selectors::sized(theme().window().title_height(), 0.0, DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), DESIGN.0, DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), DESIGN.0, DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), 0.0, DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin,
                on_false: (
                    text_box! {
                        ghost_text: "Title",
                        state: title_path,
                        input_handler: DefaultHandler::<_, _, TITLE_LENGTH>::new(title_path, |_: &State<ClientState>, _: &mut EventQueue<ClientState>| {}),
                        focus_id: TitleField,
                        overflow_behavior: OverflowBehavior::Shrink,
                    },
                    text_box! {
                        ghost_text: "Password",
                        state: password_path,
                        input_handler: DefaultHandler::<_, _, PASSWORD_LENGTH>::new(password_path, |_: &State<ClientState>, _: &mut EventQueue<ClientState>| {}),
                        focus_id: PasswordField,
                        overflow_behavior: OverflowBehavior::Shrink,
                    },
                    split! {
                        gaps: theme().window().gaps(),
                        children: (
                            button! { text: "OK", event: ok },
                            button! { text: "Cancel", event: cancel },
                        ),
                    },
                ),
            },
        }
    }
}

/// A click on a member row (the row under the mouse during the last layout).
struct MemberClick {
    right: bool,
    row: Cell<Option<usize>>,
    mouse: Cell<(f32, f32)>,
}

impl ClickHandler<ClientState> for MemberClick {
    fn handle_click(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        let room_path = client_state().chatroom();
        let room = state.get(&room_path);
        let name = self.row.get().and_then(|row| room.members.get(row)).map(|(name, _)| name.clone());
        let (left, top) = self.mouse.get();
        match (self.right, name) {
            (true, name) => queue.queue(InputEvent::Chatroom(ChatroomInput::OpenMenu { name, left, top })),
            (false, Some(name)) => queue.queue(InputEvent::Chatroom(ChatroomInput::Select { name })),
            (false, None) => {}
        }
    }
}

/// Queues msg 7 of a list box by the rows the last layout set (a part of its scroll bar).
struct ListScroll {
    list: RoomList,
    rows: Cell<isize>,
}

impl ClickHandler<ClientState> for ListScroll {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        let (list, rows) = (self.list, self.rows.get());
        queue.queue(InputEvent::Chatroom(ChatroomInput::Scroll { list, rows }));
    }
}

/// The thumb of a list box's bar (UIScrollBar part 2, 0x55E220): pressed at window y `y` of the last layout, then held
/// (press y, rows applied) until the left button is up.
struct ThumbPress {
    y: Cell<f32>,
    held: Cell<Option<(f32, isize)>>,
}

impl ClickHandler<ClientState> for ThumbPress {
    fn handle_click(&self, _: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        self.held.set(Some((self.y.get(), 0)));
    }
}

/// The scroll bar of a list box (`UIChatHisBox2` 0x554030 makes it at (w - 13, 0), 13 x h, shown while there are more
/// rows than fit, 0x562FA0; its horizontal bar never shows; the drop-down list's UIScrollBar 0x53F4A0 is forced 13
/// wide at (w - 13, 0) by 0x564720).
struct ListBar {
    list: RoomList,
    /// Arrow up, arrow down, the track above and below the thumb: msg 7 by -1, 1 and -/+ (rows - 1).
    parts: [ListScroll; 4],
    thumb: ThumbPress,
    /// Rows and visible rows of the last layout (the wheel scrolls only with a range).
    rows: Cell<(usize, usize)>,
}

impl ListBar {
    fn new(list: RoomList) -> Self {
        Self {
            list,
            parts: std::array::from_fn(|_| ListScroll { list, rows: Cell::new(0) }),
            thumb: ThumbPress {
                y: Cell::new(0.0),
                held: Cell::new(None),
            },
            rows: Cell::new((0, 0)),
        }
    }

    /// Draws the bar of the list at window (`left`, `top`), `width` x `height` with `count` rows of which `visible`
    /// show from `first`, registers its parts (which then hide the list under them from later hover checks) and moves
    /// the held thumb (0x55FAB0) to the mouse at list y `mouse_y`.
    #[allow(clippy::too_many_arguments)]
    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        layout: &mut WindowLayout<'a, ClientState>,
        origin: Origin,
        (left, top, width, height): (f32, f32, f32, f32),
        (count, visible, first): (usize, usize, usize),
        mouse_y: f32,
    ) {
        let x = left + width - 13.0;
        self.rows.set((count, visible));
        scroll_bar(layout, |y, h| origin.at(x, top + y, 13.0, h), height, count, visible, first);
        if count <= visible {
            self.thumb.held.set(None);
            return;
        }
        let track = height - 26.0;
        if let Some((grab, applied)) = self.thumb.held.get() {
            match crate::interface::skin::mouse_down() {
                false => self.thumb.held.set(None),
                true => {
                    if let Some(target) = thumb_target(mouse_y.floor() as i32 - grab.floor() as i32, track, count, visible)
                        && target != applied
                    {
                        let new = scrolled(first, target - applied, count, visible);
                        self.thumb.held.set(Some((grab, applied + new as isize - first as isize)));
                        let room = client_state().chatroom();
                        match self.list {
                            RoomList::Members => state.update_value(room.member_first(), new),
                            RoomList::Lines => state.update_value(room.first(), new),
                            RoomList::Drop => state.update_value(room.form().drop_first(), new),
                        }
                    }
                }
            }
        }
        let length = thumb_length(track, count, visible);
        let thumb = thumb_top(track, count, visible, first);
        let page = visible as isize - 1;
        let parts = [
            (1.0, 13.0, -1),
            (height - 14.0, 13.0, 1),
            (13.0, thumb - 13.0, -page),
            (thumb + length, height - 13.0 - thumb - length, page),
        ];
        for ((part_top, h, rows), handler) in parts.into_iter().zip(&self.parts) {
            if h > 0.0 && origin.at(x, top + part_top, 13.0, h).check().run(layout) {
                handler.rows.set(rows);
                layout.register_click_handler(MouseButton::Left, handler);
            }
        }
        self.thumb.y.set(mouse_y);
        if origin.at(x, top + thumb, 13.0, length).check().run(layout) {
            layout.register_click_handler(MouseButton::Left, &self.thumb);
        }
    }
}

impl ScrollHandler<ClientState> for ListBar {
    fn handle_scroll(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>, delta: f32) -> bool {
        // The wheel (0x560740) moves 3 rows a notch, only with a scroll range.
        let (count, visible) = self.rows.get();
        if count > visible {
            let rows = if delta > 0.0 { -3 } else { 3 };
            queue.queue(InputEvent::Chatroom(ChatroomInput::Scroll { list: self.list, rows }));
        }
        true
    }
}

/// A click on the line list: OnLBtnDown (0x55DF60) selects the row under the mouse of the last layout, the double
/// click (0x55DC10) whispers to the selected row's speaker.
struct LineClick {
    row: Cell<Option<usize>>,
}

impl ClickHandler<ClientState> for LineClick {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(InputEvent::Chatroom(ChatroomInput::LineSelect { row: self.row.get() }));
    }
}

/// A click on an item link of the last layout (UIItemTagButton -> list msg 0x62 -> MakeWindow 0xC msg 0x18,
/// 0x55DFF0 / 0x565DD7): the item info window.
struct LinkClick {
    item: std::cell::RefCell<Option<crate::features::item_name::NameItem>>,
}

impl ClickHandler<ClientState> for LinkClick {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        if let Some(item) = self.item.borrow().clone() {
            queue.queue(InputEvent::Chatroom(ChatroomInput::LinkInfo { item }));
        }
    }
}

/// The line list's double click.
struct LineDouble;

impl ClickHandler<ClientState> for LineDouble {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(InputEvent::Chatroom(ChatroomInput::LineWhisper));
    }
}

/// UIChatRoomWnd drawn at its current size.
struct RoomView {
    close: Queue,
    left_click: MemberClick,
    right_click: MemberClick,
    line_click: LineClick,
    line_double: LineDouble,
    link_click: LinkClick,
    /// The bars of the line list and the member list.
    bars: [ListBar; 2],
    /// The window height of the last layout (a change resizes the list boxes, 0x5645D0).
    height: Cell<f32>,
}

/// List box rows at window height `h` (h - 38 high, 14 px per row, [+0xB8] 0x53DABE).
fn visible_lines(h: f32) -> usize {
    ((h - 38.0) / LINE_PITCH).floor().max(1.0) as usize
}

/// The x of the member list at window width `w` (w - w / 5 - 1, integer division as in 0xA4E900).
fn member_left(w: f32) -> f32 {
    let w = w as i32;
    (w - w / 5 - 1) as f32
}

/// The list box row at y `y` in the list (0x550320: y / item height + first; 14 for the room lists, 16 for the drop-down
/// list), None past the last row.
fn list_row(y: f32, pitch: f32, first: usize, count: usize) -> Option<usize> {
    let row = (y / pitch).floor();
    (row >= 0.0).then(|| row as usize + first).filter(|row| *row < count)
}

impl Element<ClientState> for RoomView {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        layout_info(resolvers)
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let scale = current_fixed_scale();
        let origin = Origin { area: info.area, scale };
        let (w, h) = ((info.area.width / scale).round(), (info.area.height / scale).round());
        let room_path = client_state().chatroom();
        let room = state.get(&room_path);

        // Title strip (titlebar_left / mid / right), the white body with its edges, the bottom bar (0x579790:
        // btnbar_left / mid / right at h - 21) and the edit background (3, h - 18, w - 30, 16).
        // 0x57AF70: left at 0, right at w - 12, then ceil((w - 24) / 12) whole mid tiles from x 12, drawn over the right
        // piece (at w 280 the last tile covers 264..275, capture social-59).
        draw(layout, "titlebar_left", origin.at(0.0, 0.0, 12.0, 17.0), ORIGIN);
        draw(layout, "titlebar_right", origin.at(w - 12.0, 0.0, 12.0, 17.0), ORIGIN);
        for tile in 0..((w - 24.0) / 12.0).ceil().max(0.0) as usize {
            draw(layout, "titlebar_mid", origin.at(12.0 + 12.0 * tile as f32, 0.0, 12.0, 17.0), ORIGIN);
        }
        fill(layout, origin.at(0.0, 17.0, w, h - 38.0), Color::WHITE);
        fill(layout, origin.at(0.0, 17.0, 1.0, h - 38.0), EDGE);
        fill(layout, origin.at(w - 1.0, 17.0, 1.0, h - 38.0), EDGE);
        draw(layout, "btnbar_left", origin.at(0.0, h - 21.0, 21.0, 21.0), ORIGIN);
        draw(layout, "btnbar_mid", origin.at(21.0, h - 21.0, w - 42.0, 21.0), TextureRegion::Repeat);
        draw(layout, "btnbar_right", origin.at(w - 21.0, h - 21.0, 21.0, 21.0), ORIGIN);
        fill(layout, origin.at(3.0, h - 18.0, w - 30.0, 16.0), FIELD);

        // Title static (9, 2) (w - 30) x 15, height 12 (msg 0x22).
        text(layout, origin.at(9.0, 2.0, w - 30.0, 12.0), &room.title, Color::BLACK, scale);

        // Divider at x = w - w / 5 - 2 (colorchip (20, 6)).
        let members_x = member_left(w);
        fill(layout, origin.at(members_x - 1.0, 17.0, 1.0, h - 38.0), DIVIDER);

        // Both list boxes are h - 38 high and show (h - 38) / 14 rows; a new height shows their bottom (0x5645D0).
        room.window_width.set(w as usize);
        let visible = visible_lines(h);
        room.rows.set(visible);
        if self.height.replace(h) != h {
            state.update_value_with(room_path, move |room| room.resized(visible));
        }
        let mouse = layout.get_mouse_position();
        let mouse_y = (mouse.top - info.area.top) / scale - 17.0;
        let list_height = h - 38.0;

        // Lines: the list box (1, 17, w - w / 5 - 3, h - 38), OnDraw 0x557C70: white, rows `first`.. at (2, 14 i + 3)
        // in their own colour, no selection drawn. Rows were cut at w / 8 bytes when they arrived (msg 0x25).
        let list_width = ((w as i32) - (w as i32) / 5 - 3) as f32;
        // Rows [+0x98] .. min([+0x98] + h / 14, count), unclamped: after AddItem dropped 120 rows (0x5464E2) a view
        // that was not at the bottom keeps its index and may show fewer rows (none) until it scrolls.
        let first = room.first;
        // The rows' item link buttons (UIItemTagButton, placed by 0x54EE30 at list (left + 1, 14 i + 2), text width
        // + 1 x 14): their text at (1, 1) in 0x82F2E1 over the row's own "<name>".
        let mut buttons = Vec::new();
        for (index, line) in room.lines.iter().skip(first).take(visible).enumerate() {
            let top = FIRST_LINE + LINE_PITCH * index as f32;
            text(layout, origin.at(3.0, top, list_width - 2.0, 12.0), &line.text, line.color, scale);
            for link in &line.links {
                let link_width = text_width(&link.text.chars().collect::<Vec<char>>()) + 1.0;
                text(layout, origin.at(3.0 + link.left, top, link_width, 12.0), &link.text, LINK, scale);
                buttons.push((origin.at(2.0 + link.left, top - 1.0, link_width, LINE_PITCH), &link.item));
            }
        }
        let line_area = origin.at(1.0, 17.0, list_width, list_height);
        if line_area.check().dont_mark().run(layout) {
            layout.register_scroll_handler(&self.bars[0]);
        }
        let lines = (room.lines.len(), visible, first);
        self.bars[0].lay_out(state, layout, origin, (1.0, 17.0, list_width, list_height), lines, mouse_y);
        // A link takes the click (and cursor action 2, 0x5301F0) before the list under it.
        let hovered_link = buttons.into_iter().find(|(area, _)| area.check().run(layout));
        room.link_hovered.set(hovered_link.is_some());
        if let Some((_, item)) = hovered_link {
            *self.link_click.item.borrow_mut() = Some(item.clone());
            layout.register_click_handler(MouseButton::Left, &self.link_click);
        }
        if line_area.check().run(layout) {
            self.line_click.row.set(list_row(mouse_y, LINE_PITCH, first, room.lines.len()));
            layout.register_click_handler(MouseButton::Left, &self.line_click);
            layout.register_click_handler(MouseButton::DoubleLeft, &self.line_double);
        }

        // Members (UIMemberListBox OnDraw 0x55A490, vtable 0xD1AB3C +0x44): rows `member_first`.. from y 18, 14 apart;
        // the selected row filled at (0, 14 i + 1) list width x item height 14 (social-57: y 32..45) with black text,
        // owners 0x808000.
        let member_width = ((w as i32) / 5) as f32;
        let member_first = room.member_first;
        for (index, (name, role)) in room.members.iter().skip(member_first).take(visible).enumerate() {
            let top = 18.0 + LINE_PITCH * index as f32;
            let selected = room.selected.as_deref() == Some(name.as_str());
            if selected {
                fill(layout, origin.at(members_x, top, member_width, LINE_PITCH), SELECTION);
            }
            // 0x55A557: the row's own colour (msg 0x2C), selected or not.
            let color = if *role == 0 { OWNER } else { Color::BLACK };
            text(layout, origin.at(members_x + 2.0, top + 2.0, member_width - 2.0, 12.0), name, color, scale);
        }
        let member_area = origin.at(members_x, 17.0, member_width, list_height);
        if member_area.check().dont_mark().run(layout) {
            layout.register_scroll_handler(&self.bars[1]);
        }
        let members = (room.members.len(), visible, member_first);
        self.bars[1].lay_out(state, layout, origin, (members_x, 17.0, member_width, list_height), members, mouse_y);
        let member_row = list_row(mouse_y, LINE_PITCH, member_first, room.members.len());
        self.left_click.row.set(member_row);
        self.right_click.row.set(member_row);
        if member_area.check().run(layout) {
            // The menu opens at the mouse + 1 in interface pixels (the units of `open_window_at`).
            let menu = layout.to_interface_position(mouse);
            self.right_click.mouse.set((menu.left, menu.top));
            layout.register_click_handler(MouseButton::Left, &self.left_click);
            layout.register_click_handler(MouseButton::Right, &self.right_click);
        }

        // Close "/q" (sys_close_off / on) at (w - 14, 3) and btn_resize (id 7) at (w - 15, h - 15).
        if texture_button(layout, origin.at(w - 14.0, 3.0, 11.0, 11.0), "sys_close", &self.close) {
            // Tooltip "/q" (0xD21894, set at 0xA4EBDD).
            layout.add_tooltip("/q", CloseTooltip.tooltip_id());
        }
        draw(layout, "grip", origin.at(w - 15.0, h - 15.0, 13.0, 13.0), ORIGIN);
    }
}

/// UIChatRoomWnd for `ClientState::chatroom`.
pub struct RoomWindow;

impl CustomWindow<ClientState> for RoomWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::ChatRoom)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let input_path = client_state().chatroom().input();
        let send = |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(InputEvent::Chatroom(ChatroomInput::Send));
        let click = |right| MemberClick {
            right,
            row: Cell::new(None),
            mouse: Cell::new((0.0, 0.0)),
        };

        // Width and height 0: the layout fills the (resized) window.
        let body = fixed_layout! {
            width: 0.0,
            height: 0.0,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at_relative(0.0, 0.0, 0.0, 0.0, [0.0, 0.0, 1.0, 1.0], RoomView {
                    close: Queue(InputEvent::Chatroom(ChatroomInput::Leave)),
                    left_click: click(false),
                    right_click: click(true),
                    line_click: LineClick { row: Cell::new(None) },
                    line_double: LineDouble,
                    link_click: LinkClick { item: Default::default() },
                    bars: [ListBar::new(RoomList::Lines), ListBar::new(RoomList::Members)],
                    height: Cell::new(0.0),
                }),
                // Edit (3, h - 18), (w - 30) x 16, black text, Enter sends (msg 6 id 0xB0).
                at_relative(3.0, -18.0, -30.0, 16.0, [0.0, 1.0, 1.0, 0.0], edit_field!(input_path, INPUT_LENGTH, RoomInput, send)),
                at_relative(3.0, -18.0, -30.0, 16.0, [0.0, 1.0, 1.0, 0.0], EditLook::new(input_path, RoomInput, false)),
            ),
        };

        window! {
            title: "Chat Room",
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: false,
            frame: selectors::frame(recipe::CHAT_ROOM),
            title_height: selectors::sized(theme().window().title_height(), 0.0, DESIGN),
            title_gap: 0.0,
            gaps: selectors::sized(theme().window().gaps(), 0.0, DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), DESIGN.0, DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), MAXIMUM.0, DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), DESIGN.1, DESIGN),
            maximum_height: selectors::sized(theme().window().maximum_height(), MAXIMUM.1, DESIGN),
            resizable: true,
            elements: body,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_geometry() {
        // 280 wide: divider at x 222, member list from 223, 56 wide (capture social-59 / 57).
        assert_eq!(member_left(280.0), 223.0);
        assert_eq!(member_left(312.0), 312.0 - 62.0 - 1.0);
        assert_eq!(visible_lines(120.0), 5);
        // 0x550320: y / 14 + first, nothing past the last row.
        assert_eq!(list_row(13.9, LINE_PITCH, 2, 10), Some(2));
        assert_eq!(list_row(14.0, LINE_PITCH, 2, 10), Some(3));
        assert_eq!(list_row(70.0, LINE_PITCH, 0, 4), None);
        // The drop-down list: 16 px rows, the limit list's 6 rows scrolled by 3.
        assert_eq!(list_row(47.0, DROP_ROW, 3, 6), Some(5));
        assert_eq!(list_row(16.0, DROP_ROW, 0, 1), None);
    }

    #[test]
    fn edit_scroll_follows_0x533080() {
        // Type 'm' into a 60 px edit one at a time: no scroll while 3 + W <= 53, then one byte per character.
        let width = 60.0;
        let fit = (0..).find(|n| 3.0 + text_width(&vec!['m'; n + 1]) > width - 7.0).unwrap();
        let mut text = Vec::new();
        let mut scroll = 0;
        for typed in 1..=fit + 3 {
            text.push('m');
            scroll = edit_scroll(&text, scroll, typed - 1, width);
            assert_eq!(scroll, typed.saturating_sub(fit), "after {typed}");
        }
        // Erasing at the end keeps the scroll (0x5331C6: only when the text fits and scroll > cursor).
        text.pop();
        assert_eq!(edit_scroll(&text, scroll, fit + 3, width), scroll);
        // A cleared edit (Enter) starts over.
        assert_eq!(edit_scroll(&[], scroll, fit + 2, width), 0);
        // Scroll past the cursor and the text fits: it moves left by the erased bytes.
        assert_eq!(edit_scroll(&['m'], 3, 2, width), 2);
        assert_eq!(prefix_width(&['m', '\u{AC00}'], 2), text_width(&['m']));
    }
}
