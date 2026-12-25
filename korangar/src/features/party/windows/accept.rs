//! The two question boxes of the exe (both 280x120):
//!
//! * `request_box`: UIJoinPartyAcceptWnd (MakeWindow 0x23, text built at 0x5A1200) and UIJoinFriendAcceptWnd (0x6D, text
//!   built at 0x5A0C7A). Both derive from UIExchangeAcceptWnd and share the OnDraw 0x590270 (vtable slot +0x54 of
//!   0xD1EA28 and 0xD1FED4), which draws only `win_msgbox.bmp` at (0, 0): the title "message", the corners and the
//!   button band are baked into the bitmap (capture social-31). The text goes through UITextViewer message 0x1D with the
//!   byte limit 0x26 (0x5A1312 / 0x5A0C7A), lines 19 px apart from (13, 32); OK / cancel at (189, 96) / (234, 96) (table
//!   0xD220C0 of UIJoinFriendAcceptWnd OnCreate 0x585540, x as drawn in Move 0x5859E7).
//! * `message_box`: UIMessageBox (OnDraw 0xA56B40: the title bar 0x57AF70(1, title), a white body with the 206 grey
//!   border, no button band; Move 0xA4A1D6). The text box passes the limit (int)(280 / 7.5) = 37 (0xA4A369-0xA4A385).

use korangar_components::{skin_button, skin_image};
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::layout::{Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::current_fixed_scale;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::{FONT, Origin, TITLE, party_window, text};
use crate::features::party::PartyInput;
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors};
use crate::interface::windows::WindowClass;
use crate::state::ClientState;
use crate::state::theme::InterfaceThemeType;

const DESIGN: Design = (280.0, 120.0);

/// UIMessageBox: (int)(280 / 7.5) (0xA4A369-0xA4A385).
pub(crate) const MESSAGE_BOX_BYTES: usize = 37;
/// UIJoinFriendAcceptWnd (0x5A0C7A) and UIJoinPartyAcceptWnd (0x5A1312): 0x26.
pub(crate) const REQUEST_BOX_BYTES: usize = 0x26;

/// 0xA84EC0 (UITextViewer byte wrap) for text without `^` colour codes, `[` / `]` tokens and line feeds. One loop
/// step moves the cursor over one CP949 character (0xA85156), then skips a run of spaces and marks the break after it
/// (0xA85173-0xA85188), then breaks when the cursor has reached `line start + limit` (0xA851E6): at the mark when it is
/// past the line start (0xA85220), otherwise at the cursor, which cuts a word longer than the limit.
pub(crate) fn wrap_bytes(text: &str, limit: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    // The CP949 byte offset of every character; a double byte character is never split.
    let mut offset = Vec::with_capacity(chars.len() + 1);
    let mut total = 0;
    for ch in &chars {
        offset.push(total);
        total += if ch.is_ascii() { 1 } else { 2 };
    }
    offset.push(total);

    let mut lines: Vec<String> = Vec::new();
    let (mut start, mut mark, mut cursor) = (0, 0, 0);
    while cursor < chars.len() {
        cursor += 1;
        if chars.get(cursor) == Some(&' ') {
            while chars.get(cursor) == Some(&' ') {
                cursor += 1;
            }
            mark = cursor;
        }
        if offset[cursor] >= offset[start] + limit {
            let end = if mark > start { mark } else { cursor };
            lines.push(chars[start..end].iter().collect());
            start = end;
        }
    }
    if start < cursor {
        lines.push(chars[start..cursor].iter().collect());
    }
    // The trailing spaces of a line stay in the exe's string and draw as nothing.
    lines.into_iter().map(|line| line.trim_end().to_owned()).collect()
}

/// The text lines of a box. `shift` is the height of the title strip above the element: 17 for the windows whose element
/// starts below it (UIMessageBox), 0 for the window drawn over its whole area by `win_msgbox.bmp`.
struct Message {
    lines: Vec<String>,
    shift: f32,
}

impl Element<ClientState> for Message {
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
        // The text box at (10, 22) draws its lines at (3, 4 + 18 i) (UITextViewer OnDraw 0x55D700, 0x55D891); the party
        // text() helper puts a 12 px glyph row one pixel below its y (captures social-31 / social-30: first row at y 26).
        for (index, line) in self.lines.iter().enumerate() {
            text(layout, origin, 13.0, 25.0 + self.shift + 18.0 * index as f32, line, Color::BLACK, FONT);
        }
    }
}

/// UIMessageBox: `text` wrapped at 37 bytes, OK / cancel queue `ok` / `cancel`.
pub(crate) fn message_box<'a>(
    text: String,
    class: Option<WindowClass>,
    title: &'static str,
    ok: InputEvent,
    cancel: InputEvent,
) -> impl Window<ClientState> + 'a {
    use korangar_interface::prelude::*;

    let lines = wrap_bytes(&text, MESSAGE_BOX_BYTES);
    let ok = move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(ok.clone());
    let cancel = move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(cancel.clone());
    let elements = fixed_layout! {
        width: DESIGN.0,
        height: DESIGN.1 - TITLE,
        scale: selectors::scale_selector(DESIGN),
        children: (
            at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, Message { lines, shift: 0.0 }),
            at(189.0, 96.0 - TITLE, 42.0, 20.0, skin_button! { recipe: "ok", event: ok }),
            at(234.0, 96.0 - TITLE, 42.0, 20.0, skin_button! { recipe: "cancel", event: cancel }),
        ),
    };

    party_window!(title, class, recipe::MESSAGE_BOX, DESIGN, false, (elements,))
}

/// UIJoinFriendAcceptWnd / UIJoinPartyAcceptWnd (OnDraw 0x590270): `win_msgbox.bmp` over the whole 280x120 window.
pub(crate) fn request_box<'a>(
    text: String,
    class: Option<WindowClass>,
    ok: InputEvent,
    cancel: InputEvent,
) -> impl Window<ClientState> + 'a {
    use korangar_interface::prelude::*;

    let lines = wrap_bytes(&text, REQUEST_BOX_BYTES);
    let ok = move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(ok.clone());
    let cancel = move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(cancel.clone());
    let elements = fixed_layout! {
        width: DESIGN.0,
        height: DESIGN.1,
        scale: selectors::scale_selector(DESIGN),
        children: (
            at(0.0, 0.0, DESIGN.0, DESIGN.1, skin_image! { texture: "win_msgbox".to_owned() }),
            at(0.0, 0.0, DESIGN.0, DESIGN.1, Message { lines, shift: TITLE }),
            at(189.0, 96.0, 42.0, 20.0, skin_button! { recipe: "ok", event: ok }),
            at(234.0, 96.0, 42.0, 20.0, skin_button! { recipe: "cancel", event: cancel }),
        ),
    };

    // No title strip of its own: the bitmap draws it (the frame draws nothing).
    window! {
        title: "message",
        class: class,
        theme: InterfaceThemeType::InGame,
        closable: false,
        frame: selectors::frame(recipe::LOADING),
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

pub struct PartyAcceptWindow {
    /// "(name)" followed by msgstringtable 94.
    pub text: String,
}

impl CustomWindow<ClientState> for PartyAcceptWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::PartyAccept)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        request_box(
            self.text,
            Self::window_class(),
            InputEvent::Party(PartyInput::Answer { accept: true }),
            InputEvent::Party(PartyInput::Answer { accept: false }),
        )
    }
}

/// The modal UIMessageBox of the party window's leave / expel / leader questions (title "Message", 0xCFD700).
pub struct PartyConfirmWindow {
    pub text: String,
}

impl CustomWindow<ClientState> for PartyConfirmWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::PartyConfirm)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        message_box(
            self.text,
            Self::window_class(),
            "Message",
            InputEvent::Party(PartyInput::Confirm { accept: true }),
            InputEvent::Party(PartyInput::Confirm { accept: false }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{MESSAGE_BOX_BYTES, REQUEST_BOX_BYTES, wrap_bytes};

    /// msgstringtable 818 with a name of `length` characters; the expected lines come from stepping 0xA84EC0 (limit 0x26)
    /// by hand (the exe's loop: advance, skip spaces, then the limit test).
    fn request(length: usize) -> Vec<String> {
        let name: String = (0..length).map(|index| (b'A' + (index % 26) as u8) as char).collect();
        wrap_bytes(&format!("({name}) wishes to be friends with you. Would you like to accept?"), REQUEST_BOX_BYTES)
    }

    #[test]
    fn msi_818_breaks_like_the_exe() {
        // The social-31 capture: (OkbotOne) / 9 characters.
        assert_eq!(wrap_bytes("(OkbotOne) wishes to be friends with you. Would you like to accept?", REQUEST_BOX_BYTES), [
            "(OkbotOne) wishes to be friends with",
            "you. Would you like to accept?"
        ]);
        // 5: "you." ends exactly at the limit (38 bytes), the next byte is a space, so it stays on the first line.
        assert_eq!(request(5), ["(ABCDE) wishes to be friends with you.", "Would you like to accept?"]);
        assert_eq!(request(10), ["(ABCDEFGHIJ) wishes to be friends with", "you. Would you like to accept?"]);
        assert_eq!(request(15), ["(ABCDEFGHIJKLMNO) wishes to be friends", "with you. Would you like to accept?"]);
        assert_eq!(request(23), [
            "(ABCDEFGHIJKLMNOPQRSTUVW) wishes to be",
            "friends with you. Would you like to",
            "accept?"
        ]);
        assert_eq!(request(24), [
            "(ABCDEFGHIJKLMNOPQRSTUVWX) wishes to",
            "be friends with you. Would you like to",
            "accept?"
        ]);
    }

    #[test]
    fn msi_356_breaks_like_the_exe() {
        // The social-30 capture.
        assert_eq!(wrap_bytes("Are you sure that you want to delete it?", MESSAGE_BOX_BYTES), [
            "Are you sure that you want to delete",
            "it?"
        ]);
    }

    #[test]
    fn long_word_is_cut_at_the_limit_and_double_bytes_stay_whole() {
        let word = "x".repeat(90);
        let lines = wrap_bytes(&word, REQUEST_BOX_BYTES);
        assert_eq!(lines.iter().map(String::len).collect::<Vec<_>>(), [38, 38, 14]);
        // 37 ASCII bytes, then a two byte character: the cursor passes the limit by one byte.
        let lines = wrap_bytes(&format!("{}한x", "a".repeat(36)), REQUEST_BOX_BYTES);
        assert_eq!(lines, [format!("{}한", "a".repeat(36)), "x".to_owned()]);
    }
}
