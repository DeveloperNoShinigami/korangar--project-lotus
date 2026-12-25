//! The chat block list: UIProhibitListWnd (window 0x67, ctor 0x572A40, OnCreate 0x58AFB0, OnDraw 0x593350, SendMsg
//! 0x5A33C0), opened by the GM row "Chat block record %d times" (cmd 0x23, 0x78BFF3). A fixed 500 x 400 window listing
//! every record of the chat-prohibit store for one account on the selected server; the arrow (and an invisible button)
//! open a three row command popup (window 0x1A, 130 x 48 at (160, 44)). Exe facts: work/phase2/exe-facts/player-menu.md.
//!
//! The window draws everything itself in window coordinates (y 0 is the top of the title strip, the element starts at
//! y 17). The popup is drawn inside the window body: the exe's separate top-level window never leaves the 500 x 400
//! window, only the click-outside dismissal outside of it is not reproduced.

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering};

use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::event::{ClickHandler, EventQueue};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::{HorizontalAlignment, current_fixed_scale};
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use crate::features::party::windows::{FONT, fill, text_width};
use crate::features::player_menu::exe_table::{PlayerMenuExe, sprintf};
use crate::features::player_menu::input::PlayerMenuInput;
use crate::features::player_menu::prohibit::ProhibitRecord;
use crate::features::player_menu::state::PlayerMenuStatePathExt;
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::components::{ORIGIN, draw};
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{mouse_down, recipe, selectors};
use crate::interface::windows::WindowClass;
use crate::renderer::LayoutExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

/// Create(0x1F4, 0x190) at 0x638D53.
pub const DESIGN: Design = (500.0, 400.0);
/// The standard title strip (0x57AF70): the element starts below it.
const TITLE: f32 = 17.0;

/// The popup (MakeWindow 0x1A, Resize(0x82, 0x30) at 0x5A37DF, Move(0xA0, 0x2C) at 0x5A3803): 3 rows of 16 px.
const POPUP: (f32, f32, f32, f32) = (160.0, 44.0, 130.0, 48.0);
const POPUP_ROW: f32 = 16.0;
/// The arrow (UIBitmapButton at (0x10E - 18, 0x2C)) and the invisible button (UINoneVisibleButton 120 x 18 at (350, 59)),
/// both control id 0x104.
const ARROW: (f32, f32, f32, f32) = (252.0, 44.0, 18.0, 18.0);
const HIDDEN: (f32, f32, f32, f32) = (350.0, 59.0, 120.0, 18.0);
/// colorchip (6, 2) = 709FED as the client shows it (the 555 rule: 739CEF), like the player menu's hover bar.
const HIGHLIGHT: Color = Color::rgb_u8(115, 156, 239);

/// The popup row under the mouse (-1 = none), published by the layout for the release (the combo acts on the button up).
static POPUP_HOVER: AtomicIsize = AtomicIsize::new(-1);
/// The last row the highlight sat on (row 0 when the popup opens, SendMsg 0x28 at 0x5A37C9).
static POPUP_LAST: AtomicUsize = AtomicUsize::new(0);
/// The mouse is over the arrow or the invisible button / it went down on one (the button acts on the release inside).
static BUTTON_HOVER: AtomicBool = AtomicBool::new(false);
static BUTTON_PRESSED: AtomicBool = AtomicBool::new(false);

/// The popup row released on, if any (consumes the hover).
pub fn take_popup_hover() -> Option<usize> {
    usize::try_from(POPUP_HOVER.swap(-1, Ordering::Relaxed)).ok()
}

/// A press that started on the arrow / invisible button ends on one (LBtnUp 0x52F7B0: inside and the captured button).
pub fn take_button_release() -> bool {
    BUTTON_PRESSED.swap(false, Ordering::Relaxed) && BUTTON_HOVER.load(Ordering::Relaxed)
}

/// A new popup starts with the first row highlighted.
pub fn reset_popup() {
    POPUP_LAST.store(0, Ordering::Relaxed);
}

/// The two header lines (of the first matching record) and one line per matching record, in vector order
/// (OnDraw 0x593440-0x593582): the records of the selected server whose account id is `target`. `row` of 0x593520 prints
/// the minutes as a signed int and the date / time bytes of the packed clock.
pub fn list_text(records: &[ProhibitRecord], server_name: &str, target: u32, exe: &PlayerMenuExe) -> (Vec<String>, Vec<String>) {
    let mut matching = records.iter().filter(|record| record.server_name == server_name && record.gid == target).peekable();
    let header = match matching.peek() {
        Some(first) => vec![
            sprintf(&exe.prohibit_header.text, &[&first.gid, &first.target_name]),
            sprintf(&exe.prohibit_server.text, &[&first.server_name]),
        ],
        None => Vec::new(),
    };
    let rows = matching
        .map(|record| {
            sprintf(&exe.prohibit_row.text, &[
                &(record.value as i32),
                &(record.date >> 16),
                &((record.date >> 8) & 0xFF),
                &(record.date & 0xFF),
                &((record.time >> 16) & 0xFF),
                &((record.time >> 8) & 0xFF),
                &(record.time & 0xFF),
            ])
        })
        .collect();
    (header, rows)
}

/// The press on the arrow or the invisible button: the release opens the popup.
struct ButtonPress;

impl ClickHandler<ClientState> for ButtonPress {
    fn handle_click(&self, _: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        BUTTON_PRESSED.store(true, Ordering::Relaxed);
    }
}

/// A press on the popup: taken (no window drag), the release picks the row.
struct Swallow;

impl ClickHandler<ClientState> for Swallow {
    fn handle_click(&self, _: &State<ClientState>, _: &mut EventQueue<ClientState>) {}
}

/// A press elsewhere in the window closes the open popup (the manager closes 0x1A on a mouse down outside it).
struct Dismiss;

impl ClickHandler<ClientState> for Dismiss {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(InputEvent::PlayerMenu(PlayerMenuInput::ProhibitDismiss));
    }
}

struct ListBody {
    exe: &'static PlayerMenuExe,
    server_name: String,
    /// msgstringtable 719, 720, 721.
    labels: [String; 3],
}

impl Element<ClientState> for ListBody {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| BaseLayoutInfo {
            area: crate::interface::skin::components::whole_area(resolver),
        })
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let scale = current_fixed_scale();
        let at = |x: f32, y: f32, width: f32, height: f32| Area {
            left: info.area.left + x * scale,
            top: info.area.top + (y - TITLE) * scale,
            width: width * scale,
            height: height * scale,
        };
        let rect = |(x, y, width, height): (f32, f32, f32, f32)| at(x, y, width, height);
        let left_edge = HorizontalAlignment::Left { offset: 0.0, border: 0.0 };
        let text = |layout: &mut WindowLayout<'a, ClientState>, x: f32, y: f32, text: &str| {
            layout.add_bitmap_text(at(x, y, text_width(text, FONT) + 2.0, 12.0), text, Color::BLACK, left_edge, FONT, false, scale);
        };
        let popup_open = *state.get(&client_state().player_menu().prohibit_popup());

        // Hover checks first: the first one takes the mouse (the popup covers the arrow).
        let mut hovered_row = -1;
        if popup_open {
            for row in 0..3 {
                let area = at(POPUP.0, POPUP.1 + POPUP_ROW * row as f32, POPUP.2, POPUP_ROW);
                if area.check().run(layout) {
                    hovered_row = row as isize;
                    layout.register_click_handler(MouseButton::Left, &Swallow);
                }
            }
        }
        POPUP_HOVER.store(hovered_row, Ordering::Relaxed);
        if hovered_row >= 0 {
            POPUP_LAST.store(hovered_row as usize, Ordering::Relaxed);
        }
        let arrow_hovered = rect(ARROW).check().run(layout);
        let hidden_hovered = rect(HIDDEN).check().run(layout);
        let button_hovered = arrow_hovered || hidden_hovered;
        if button_hovered {
            layout.register_click_handler(MouseButton::Left, &ButtonPress);
        }
        BUTTON_HOVER.store(button_hovered, Ordering::Relaxed);
        if popup_open && at(0.0, TITLE, DESIGN.0, DESIGN.1 - TITLE).check().run(layout) {
            layout.register_click_handler(MouseButton::Left, &Dismiss);
        }

        // Text of the body (OnDraw 0x593350 draws it over the frame): clipped to the 500 x 400 window.
        let records_path = client_state().player_menu().prohibit();
        let records = state.get(&records_path);
        let target = *state.get(&client_state().player_menu().prohibit_target());
        let (header, rows) = list_text(records, &self.server_name, target, self.exe);
        layout.with_clip(at(0.0, TITLE, DESIGN.0, DESIGN.1 - TITLE), |layout| {
            for (line, y) in header.iter().zip([25.0, 41.0]) {
                text(layout, 10.0, y, line);
            }
            for (k, line) in rows.iter().enumerate() {
                text(layout, 10.0, 65.0 + 18.0 * k as f32, line);
            }
        });

        // The arrow: txtbox_btn_a normal, _b under the mouse, _c pressed (UIBitmapButton states 0 / 1 / 2).
        let art = match (button_hovered, mouse_down()) {
            (true, true) => "txtbox_btn_c",
            (true, false) => "txtbox_btn_b",
            _ => "txtbox_btn_a",
        };
        draw(layout, art, rect(ARROW), ORIGIN);

        if popup_open {
            // UIComboBoxWnd OnDraw 0x5580B0: white, the four sysboxs corners (their colour-keyed parts show the window
            // behind), the highlighted row at (3, 16 i + 1) (w - 6) x 14 and the rows' text at (3, 16 i + 2).
            let (x, y, width, height) = POPUP;
            fill(layout, at(x + 7.0, y, width - 14.0, height), Color::WHITE);
            fill(layout, at(x, y + 7.0, 7.0, height - 14.0), Color::WHITE);
            fill(layout, at(x + width - 7.0, y + 7.0, 7.0, height - 14.0), Color::WHITE);
            for (corner, cx, cy) in [
                ("sysboxs_lu", x, y),
                ("sysboxs_ru", x + width - 7.0, y),
                ("sysboxs_ld", x, y + height - 7.0),
                ("sysboxs_rd", x + width - 7.0, y + height - 7.0),
            ] {
                draw(layout, corner, at(cx, cy, 7.0, 7.0), ORIGIN);
            }
            let highlighted = POPUP_LAST.load(Ordering::Relaxed);
            fill(layout, at(x + 3.0, y + POPUP_ROW * highlighted as f32 + 1.0, width - 6.0, 14.0), HIGHLIGHT);
            for (row, label) in self.labels.iter().enumerate() {
                text(layout, x + 3.0, y + POPUP_ROW * row as f32 + 2.0, label);
            }
        }
    }
}

/// Window 0x67.
pub struct ProhibitListWindow {
    /// msgstringtable 714.
    pub title: String,
    /// msgstringtable 719 .. 721: the popup rows.
    pub labels: [String; 3],
    /// The selected character server's name ([0x1138DAC]): the records of other servers are not listed.
    pub server_name: String,
    pub exe: &'static PlayerMenuExe,
}

impl CustomWindow<ClientState> for ProhibitListWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::ProhibitList)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let body_height = DESIGN.1 - TITLE;
        let elements = fixed_layout! {
            width: DESIGN.0,
            height: body_height,
            scale: selectors::scale_selector(DESIGN),
            children: (at(0.0, 0.0, DESIGN.0, body_height, ListBody {
                exe: self.exe,
                server_name: self.server_name,
                labels: self.labels,
            }),),
        };

        window! {
            title: self.title,
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            frame: selectors::frame(recipe::PROHIBIT_LIST),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::player_menu::exe_table;

    fn exe() -> &'static PlayerMenuExe {
        // The original values (no archive loaded in a unit test).
        exe_table::original_static()
    }

    fn record(gid: u32, server: &str, value: u32) -> ProhibitRecord {
        ProhibitRecord {
            gid,
            actor_id: gid,
            value,
            date: (2026 << 16) | (10 << 8) | 14,
            time: (13 << 16) | (5 << 8) | 9,
            target_name: format!("name{gid}"),
            server_name: server.to_owned(),
        }
    }

    #[test]
    fn lists_the_target_on_the_selected_server_only() {
        // OnDraw 0x593440-0x59348E: server name and account id must both match; the header comes from the first match.
        let records = [record(7, "Other", 1), record(7, "Own", 60), record(8, "Own", 5), record(7, "Own", 5)];
        let (header, rows) = list_text(&records, "Own", 7, exe());
        assert_eq!(header, ["AID : 7        CharacterName : name7", "ServerName : Own"]);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0], "ProhibitTime : 60분   LogTime : 2026년 10월 14일   13시 5분 9초");
        assert_eq!(rows[1], "ProhibitTime : 5분   LogTime : 2026년 10월 14일   13시 5분 9초");
    }

    #[test]
    fn nothing_is_listed_without_a_match() {
        // 0x593401: no record, no "empty" text.
        let records = [record(7, "Own", 1)];
        assert_eq!(list_text(&records, "Own", 9, exe()), (Vec::new(), Vec::new()));
        assert_eq!(list_text(&[], "Own", 7, exe()), (Vec::new(), Vec::new()));
    }

    #[test]
    fn the_minutes_print_as_a_signed_int() {
        // %d of the dword at +8 (0x59354C).
        let (_, rows) = list_text(&[record(7, "Own", u32::MAX)], "Own", 7, exe());
        assert!(rows[0].starts_with("ProhibitTime : -1분"));
    }
}
