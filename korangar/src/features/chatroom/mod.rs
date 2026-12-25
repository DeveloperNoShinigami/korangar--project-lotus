//! Chat room (R15/E-04, w3-r15-chatroom): create (Alt+C), the room signs over their owners, join (with the password
//! box for private rooms), the room window with its member list and lines, owner transfer, kick, room setup and
//! leave, after kro_c1.exe (`UIChatRoomMakeWnd` 0x1B, `UIChatRoomChangeWnd` 0x1E, `UIChatRoomWnd` 0x1C,
//! `UIPasswordWnd` 0x1D, the sign window vtable 0xD17E20). Traced facts: `work/phase2/exe-facts/chatroom.md`.
//!
//! - `state.rs`: [`ChatroomState`] (`ClientState::chatroom`).
//! - `network.rs`: `Client::handle_chatroom_event` (0x00D6 0x00D7 0x00D8 0x00DA 0x00DB 0x00DC 0x00DD 0x00DF 0x00E1)
//!   and the room lines of the chat packets (0x008D / 0x008E while in a room).
//! - `input.rs`: [`ChatroomInput`] (0x00D5 0x00D9 0x00DE 0x00E0 0x00E2 0x00E3).
//! - `sign.rs`: the signs over the room owners and their click test.
//! - `windows/`: the windows. MCP tool `kg_chat_room` in `mcp/tools/chatroom.rs`.

mod input;
mod network;
mod sign;
mod state;
pub mod windows;

use korangar_networking::ChatRoomInfo;

pub use self::input::ChatroomInput;
#[cfg(feature = "mcp")]
pub use self::input::RoomCommand;
pub use self::sign::{hit, render_signs};
#[allow(unused_imports)]
pub use self::state::{ChatroomState, ChatroomStatePathExt, RoomForm, RoomFormPathExt, RoomLine};
use crate::graphics::Color;

/// The limit list of the Create window (0x58153A: "2 ", "3 ", "5 ", "10 ", "15 ", "20 " + MSI 131).
pub const LIMITS: [u16; 6] = [2, 3, 5, 10, 15, 20];

/// A COLORREF (0x00BBGGRR) as a colour.
pub(crate) fn colorref(value: u32) -> Color {
    Color::rgb_u8(value as u8, (value >> 8) as u8, (value >> 16) as u8)
}

/// The room window title (msg 0x22, "%s%s (%d/%d)" 0xD6EC18): MSI 89 "Pri:" for a private room (type 0), else
/// MSI 90 "Pub:", the title cut at the first '\r'.
pub(crate) fn room_title(info: &ChatRoomInfo, private: &str, public: &str) -> String {
    let prefix = if info.kind == 0 { private } else { public };
    let title = info.title.split('\r').next().unwrap_or_default();
    format!("{prefix}{title} ({}/{})", info.users, info.limit)
}

/// The sign text (SendMsg 0x533810): "%s (%d/%d)" (0xD187EC), type 3 only the title.
pub(crate) fn sign_text(info: &ChatRoomInfo) -> String {
    match info.kind {
        3 => info.title.clone(),
        _ => format!("{} ({}/{})", info.title, info.users, info.limit),
    }
}

/// msgstringtable row of a failed join (0x00DA, jump table 0x7D0754); 3 prints nothing.
pub(crate) fn join_fail_message(result: u8) -> Option<u32> {
    match result {
        0 => Some(67),
        1 => Some(7),
        2 => Some(68),
        4 => Some(55),
        5 => Some(432),
        6 => Some(433),
        7 => Some(434),
        _ => None,
    }
}

/// msgstringtable row of a create result (0x00D6, 0x7A3A7F): 0 MSI 64, 1 MSI 65, 2 MSI 66.
pub(crate) fn create_message(result: u8) -> Option<u32> {
    match result {
        0 => Some(64),
        1 => Some(65),
        2 => Some(66),
        _ => None,
    }
}

/// The OK checks of the Create / Room Setup window (0x59B79E): an empty title is MSI 13, a bad word in it (0x66EBE0)
/// MSI 14; a private room needs a password of at least 4 characters (MSI 15 when empty, else MSI 16). MSI 190 can not
/// happen: its English-only check 0x868540 always answers true (the compare is replaced by NOPs at 0x868564).
pub(crate) fn form_error(title: &str, bad_word: bool, private: bool, password: &str) -> Option<u32> {
    if title.is_empty() {
        return Some(13);
    }
    if bad_word {
        return Some(14);
    }
    if private && password.len() < 4 {
        return Some(if password.is_empty() { 15 } else { 16 });
    }
    None
}

/// What Alt+C does (0xAFA3A2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MakeGate {
    /// The Create window is open: it closes (0x62B6C0(0x1B) answers true).
    Close,
    /// The room window is open ([0xEE8A28], 0xAFA3B6): nothing.
    Nothing,
    /// A vending or buying store window is open ([0xEE8AAC] 0xAFA3C3 / [0xEE8AB4] 0xAFA3CC): the 280x120 "Message"
    /// box (0xCFD700) with MSI 587 (0x477530(0x24B), 0x62E260), no Create window.
    Store,
    /// MakeWindow 0x1B (0x6349A0 at 0xAFA3DC).
    Open,
}

/// The checks of Alt+C in the exe's order.
pub(crate) fn make_gate(make_open: bool, room_open: bool, store_open: bool) -> MakeGate {
    match () {
        _ if make_open => MakeGate::Close,
        _ if room_open => MakeGate::Nothing,
        _ if store_open => MakeGate::Store,
        _ => MakeGate::Open,
    }
}

/// CP949 bytes of `character`.
fn cp949_len(character: char) -> usize {
    if character.is_ascii() { 1 } else { 2 }
}

/// The rows of msg 0x25 at `limit` CP949 bytes per row (w / 8, 0xA5A80D), cut by 0xA84AA0: it steps a character at a
/// time (the codepage's CharNext, so a double byte character is never split and may end a row one byte over); a run of
/// spaces sets the break after the spaces; when the next character starts at or past the limit, or is '\n', the row
/// ends at that break (the spaces stay on it), or at the character when the row has no break; a '\n' row ends before
/// the '\n', which starts the next row. An empty text gives no row.
pub(crate) fn wrap(text: &str, limit: usize) -> Vec<String> {
    let characters: Vec<char> = text.chars().collect();
    let mut offsets = vec![0];
    for character in &characters {
        offsets.push(offsets[offsets.len() - 1] + cp949_len(*character));
    }
    let at = |index: usize| characters.get(index).copied().unwrap_or('\0');
    let row = |from: usize, to: usize| characters[from..to].iter().collect::<String>();
    let mut rows = Vec::new();
    let (mut start, mut cursor, mut candidate, mut end) = (0, 0, 0, limit);
    while cursor < characters.len() {
        cursor += 1;
        while at(cursor) == ' ' {
            cursor += 1;
            candidate = cursor;
        }
        if offsets[cursor] < end && at(cursor) != '\n' {
            continue;
        }
        if at(cursor) == '\n' {
            candidate = cursor;
            cursor += 1;
        }
        let stop = if candidate <= start { cursor } else { candidate };
        rows.push(row(start, stop));
        start = stop;
        end = offsets[stop] + limit;
    }
    if start < cursor {
        rows.push(row(start, cursor));
    }
    rows
}

/// An `<ITEML>` link as 0x54F6F0 / 0x560C00 read it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LinkItem {
    pub item_id: u32,
    /// record[1] != 0: item type 4 (0x560D57), the equipment path of the name.
    pub equipment: bool,
    pub refine: u32,
    pub cards: [u32; 4],
}

/// 0x54ABF0: base 62, big-endian, alphabet 0xD18568; a byte outside it adds 0 but still counts as a digit.
fn base62(token: &[u8]) -> u32 {
    const ALPHABET: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    token.iter().fold(0u32, |value, byte| {
        let digit = ALPHABET.iter().position(|letter| letter == byte).unwrap_or(0) as u32;
        value.wrapping_mul(62).wrapping_add(digit)
    })
}

/// 0x54F6F0 on the CP949 bytes between the tags (at least 6): bytes 0..5 and 5 are record[0] / record[1], then tokens
/// of bytes >= 0x30 split by "!#$%&'()*+,-/" (0xD18548): the first token is record[2] (the item id), the one after
/// delimiter k record[k] ('%' 3 the refine); ')' reads the card group (record[6] the count, record[7..] the cards), '+'
/// an option group (',' / '-' separated, not used by the name). None for a short payload.
pub(crate) fn parse_link(payload: &str) -> Option<LinkItem> {
    const DELIMITERS: &[u8] = b"!#$%&'()*+,-/";
    let bytes = encoding_rs::EUC_KR.encode(payload).0;
    if bytes.len() < 6 {
        return None;
    }
    let mut record = [0u32; 16];
    record[0] = base62(&bytes[..5]);
    record[1] = base62(&bytes[5..6]);
    let (mut index, mut field, mut token, mut cards) = (6, 2, Vec::new(), 0usize);
    // 0x54F8E8 / 0x561198 compare signed (`jl`): only 0x30..=0x7F is token text, a byte >= 0x80 counts as below 0x30.
    let text = |byte: u8| (0x30..0x80).contains(&byte);
    loop {
        // The loop runs up to the terminating NUL (0x54FA34), which is delimiter 13.
        let byte = bytes.get(index).copied().unwrap_or(0);
        if text(byte) {
            token.push(byte);
            index += 1;
            continue;
        }
        // Any other byte that is not a delimiter is skipped (0x54F911 -> 0x54FA28).
        let Some(kind) = (byte == 0).then_some(13).or_else(|| DELIMITERS.iter().position(|delimiter| *delimiter == byte)) else {
            index += 1;
            continue;
        };
        // Every delimiter, '+' too (0x54F961), stores a non-empty pending token to the last delimiter's field.
        if !token.is_empty() {
            if let Some(slot) = record.get_mut(field) {
                *slot = base62(&token);
            }
            token.clear();
        }
        match kind {
            13 => break,
            // 0x5610F0: one card after each ')' (no cap; 0x930AF0 keeps the first 4); the first other byte that is not
            // text ends the group and the main loop reads it again.
            7 => {
                cards = 0;
                while bytes.get(index) == Some(&b')') {
                    let start = index + 1;
                    index = start;
                    while bytes.get(index).is_some_and(|byte| text(*byte)) {
                        index += 1;
                    }
                    if let Some(slot) = record.get_mut(7 + cards) {
                        *slot = base62(&bytes[start..index]);
                    }
                    cards += 1;
                }
            }
            // 0x560EB0: id, ',' and '-' values; then the last delimiter is '+' (0x54FA22).
            9 => {
                index += 1;
                while bytes.get(index).is_some_and(|byte| text(*byte) || matches!(byte, b',' | b'-')) {
                    index += 1;
                }
                field = 9;
            }
            kind => {
                field = kind;
                index += 1;
            }
        }
    }
    let mut item_cards = [0; 4];
    for (slot, card) in item_cards.iter_mut().zip(&record[7..]).take(cards) {
        *slot = *card;
    }
    Some(LinkItem {
        item_id: record[2],
        equipment: record[1] != 0,
        refine: record[3],
        cards: item_cards,
    })
}

/// 0x54FAC0 / 0x549950: `text` with each link replaced by "<" + `name` + ">" (`name` is None for an item that fails,
/// which keeps the raw tag text), and the character range and item id of each replaced link in the result. The first
/// "</ITEML>" closes a link opened by the last "<ITEML>" before it; text without a link stays.
pub(crate) fn convert_links(text: &str, mut name: impl FnMut(&LinkItem) -> Option<String>) -> (String, Vec<(std::ops::Range<usize>, u32)>) {
    const OPEN: &str = "<ITEML>";
    const CLOSE: &str = "</ITEML>";
    let (mut converted, mut links, mut rest) = (String::new(), Vec::new(), text);
    while let Some(close) = rest.find(CLOSE) {
        let shown = rest[..close].rfind(OPEN).and_then(|open| {
            let item = parse_link(&rest[open + OPEN.len()..close])?;
            Some((open, name(&item)?, item.item_id))
        });
        match shown {
            Some((open, name, item_id)) => {
                converted += &rest[..open];
                let start = converted.chars().count();
                converted += &format!("<{name}>");
                links.push((start..converted.chars().count(), item_id));
            }
            None => converted += &rest[..close + CLOSE.len()],
        }
        rest = &rest[close + CLOSE.len()..];
    }
    converted += rest;
    (converted, links)
}

/// 0xA94DF0: `name` cut to `max` px: the last character (two when both of the last two have bit 7 set) dropped and
/// "..." appended until it fits; one character left gives it + "...".
pub(crate) fn fit(name: &str, max: f32, width: impl Fn(&[char]) -> f32) -> String {
    let mut characters: Vec<char> = name.chars().collect();
    if width(&characters) <= max {
        return name.to_owned();
    }
    let with_dots = |characters: &[char]| characters.iter().chain(&['.', '.', '.']).copied().collect::<Vec<char>>();
    loop {
        if characters.len() <= 1 {
            return with_dots(&characters).into_iter().collect();
        }
        let high = |character: &char| (*character as u32) & 0x80 != 0;
        let drop = if characters[characters.len() - 2..].iter().all(high) { 2 } else { 1 };
        characters.truncate(characters.len() - drop);
        let fitted = with_dots(&characters);
        if width(&fitted) <= max {
            return fitted.into_iter().collect();
        }
    }
}

/// 0xA93C00: the rows (character ranges) of `text` at `limit` px: a row is cut before the first character that makes
/// it wider than the limit; a "[...]" span that fits a row moves whole to the next row; "^RRGGBB" (non-zero or
/// "^000000") counts the width of "^000000" once less; '\r' / '\n' end the row (kept on it) and the character after it
/// is skipped; a first character wider than the limit ends the wrap; at most 1001 rows of 1001 characters.
pub(crate) fn wrap_pixels(text: &[char], limit: f32, width: impl Fn(&[char]) -> f32) -> Vec<std::ops::Range<usize>> {
    let mut rows = Vec::new();
    if text.is_empty() || width(text) <= 0.0 {
        return rows;
    }
    let code = width(&['^', '0', '0', '0', '0', '0', '0']);
    let (mut start, mut cursor, mut row_width) = (0, 0, 0.0);
    while rows.len() <= 1000 {
        let Some(&character) = text.get(cursor) else {
            if start < text.len() {
                rows.push(start..text.len());
            }
            break;
        };
        if matches!(character, '\r' | '\n') {
            rows.push(start..cursor + 1);
            cursor = (cursor + 2).min(text.len());
            (start, row_width) = (cursor, 0.0);
            continue;
        }
        let mut next = row_width + width(&[character]);
        if character == '^' && cursor + 7 <= text.len() {
            let digits: String = text[cursor + 1..cursor + 7].iter().collect();
            if digits == "000000" || u32::from_str_radix(&digits, 16).is_ok_and(|color| color != 0) {
                next -= code;
            }
        }
        let span_moves = character == '['
            && text[cursor..].iter().position(|character| *character == ']').is_some_and(|end| {
                let span = width(&text[cursor..=cursor + end]);
                row_width + span > limit && span <= limit
            });
        if span_moves || next > limit || cursor - start > 1000 {
            if cursor == start {
                break;
            }
            rows.push(start..cursor);
            (start, row_width) = (cursor, 0.0);
            continue;
        }
        row_width = next;
        cursor += 1;
    }
    rows
}

/// The two msg 0x25 patterns of a member entering (0xD6EC28) and leaving (0xD6EC40), in CP949.
const ENTERED: &[u8] = b")\xB4\xD4\xC0\xCC \xC0\xD4\xC0\xE5 \xC7\xCF\xBF\xB4\xBD\xC0\xB4\xCF\xB4\xD9.";
const LEFT: &[u8] = b")\xB4\xD4\xC0\xCC \xC5\xF0\xC0\xE5 \xC7\xCF\xBF\xB4\xBD\xC0\xB4\xCF\xB4\xD9.";

/// The speaker msg 0x25 keeps for each row of `text` (0xA5A84F-0xA5A9BC, on the CP949 bytes): an entering or leaving
/// line (the pattern found past byte 0) names the bytes from 1 up to the pattern, otherwise " :" (0xD6EC58) found
/// before byte 24 names the bytes before it; none of the own name `own` (0x875550), so own lines have no speaker.
pub(crate) fn speaker(text: &str, own: &str) -> String {
    let bytes = encoding_rs::EUC_KR.encode(text).0;
    let find = |pattern: &[u8]| bytes.windows(pattern.len()).position(|window| window == pattern);
    let inside = |position: Option<usize>| position.filter(|position| *position > 0 && *position < bytes.len());
    let name = match inside(find(ENTERED)).or_else(|| inside(find(LEFT))) {
        Some(position) => &bytes[1..position],
        None => match find(b" :") {
            Some(position) if position < 24 => &bytes[..position],
            _ => &[],
        },
    };
    let name = encoding_rs::EUC_KR.decode(name).0.into_owned();
    if name == own { String::new() } else { name }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(kind: u8, title: &str) -> ChatRoomInfo {
        ChatRoomInfo {
            owner_id: 1,
            room_id: 2,
            limit: 20,
            users: 1,
            kind,
            title: title.to_owned(),
        }
    }

    #[test]
    fn texts_and_messages() {
        assert_eq!(room_title(&info(1, "ClientRoom"), "Pri:", "Pub:"), "Pub:ClientRoom (1/20)");
        assert_eq!(room_title(&info(0, "Secret\rx"), "Pri:", "Pub:"), "Pri:Secret (1/20)");
        assert_eq!(sign_text(&info(1, "Bot Room")), "Bot Room (1/20)");
        assert_eq!(sign_text(&info(3, "Bot Room")), "Bot Room");
        assert_eq!(join_fail_message(1), Some(7));
        assert_eq!(join_fail_message(3), None);
        assert_eq!(join_fail_message(7), Some(434));
        assert_eq!(create_message(2), Some(66));
        assert_eq!(form_error("", false, false, ""), Some(13));
        assert_eq!(form_error("a", false, true, ""), Some(15));
        assert_eq!(form_error("a", false, true, "123"), Some(16));
        assert_eq!(form_error("a", false, true, "1234"), None);
        assert_eq!(form_error("a", false, false, ""), None);
        assert_eq!(form_error("a", true, true, ""), Some(14));
        assert_eq!(colorref(0x808000), Color::rgb_u8(0, 128, 128));
    }

    #[test]
    fn rows_and_speakers() {
        let rows = |text: &str, limit: usize| wrap(text, limit);
        assert_eq!(rows("abcdef", 4), ["abcd", "ef"]);
        assert!(rows("", 4).is_empty());
        // The break goes after a run of spaces, which stays on the row.
        assert_eq!(rows("aaa bbb ccc", 8), ["aaa bbb ", "ccc"]);
        assert_eq!(rows("aaa   bbbbbb", 5), ["aaa   ", "bbbbb", "b"]);
        // Limits count CP949 bytes; a double byte character may end a row one byte over.
        assert_eq!(rows("a\u{AC00}\u{AC00}\u{AC00}", 4), ["a\u{AC00}\u{AC00}", "\u{AC00}"]);
        // A '\n' ends the row and starts the next one.
        assert_eq!(rows("ab\ncd", 35), ["ab", "\ncd"]);

        let entered = encoding_rs::EUC_KR.decode(ENTERED).0.into_owned();
        assert_eq!(speaker(&format!("(KroCliA{entered}"), "me"), "KroCliA");
        assert_eq!(speaker("KroCliA : hello", "me"), "KroCliA");
        assert_eq!(speaker("me : hello", "me"), "");
        assert_eq!(speaker("no speaker here", "me"), "");
        // " :" at byte 24 or later names nobody.
        assert_eq!(speaker("abcdefghijklmnopqrstuvwx : hi", "me"), "");
    }

    #[test]
    fn item_links() {
        // Knife 1201 = "jn", refine 7, the equipment flag; rAthena's full form with the look, grade and four cards.
        let knife = LinkItem {
            item_id: 1201,
            equipment: true,
            refine: 7,
            cards: [0; 4],
        };
        assert_eq!(parse_link("000021jn%07"), Some(knife.clone()));
        assert_eq!(parse_link("000021jn%07&00'00)00)00)00)00"), Some(knife));
        let card = parse_link("000021hS%0a&00'00)18X)00)00)00").map(|item| (item.item_id, item.refine, item.cards));
        assert_eq!(card, Some((1108, 10, [4399, 0, 0, 0])));
        assert_eq!(parse_link("00000085").map(|item| (item.item_id, item.equipment)), Some((501, false)));
        assert_eq!(parse_link("00085"), None);
        // '+' stores the pending refine and becomes the last delimiter; bytes >= 0x80 and other bytes below 0x30 are
        // skipped; a fifth card is dropped (0x930AF0).
        let parts = |payload: &str| parse_link(payload).map(|item| (item.refine, item.cards));
        assert_eq!(parts("000021jn%07+1 5"), Some((7, [0; 4])));
        assert_eq!(parts("000021jn%0\u{AC00}7"), Some((7, [0; 4])));
        assert_eq!(parts("000021jn%0 7"), Some((7, [0; 4])));
        assert_eq!(parts("000021jn)1)2)3)4)5"), Some((0, [1, 2, 3, 4])));

        let name = |item: &LinkItem| (item.item_id == 501).then(|| "Red Potion".to_owned());
        let (text, links) = convert_links("a <ITEML>00000085</ITEML> b", name);
        assert_eq!((text.as_str(), links), ("a <Red Potion> b", vec![(2..14, 501)]));
        // A failed link keeps its raw text; the last "<ITEML>" before the first "</ITEML>" opens the link.
        assert_eq!(convert_links("<ITEML>000000zz</ITEML>", name).0, "<ITEML>000000zz</ITEML>");
        assert_eq!(convert_links("<ITEML>x<ITEML>00000085</ITEML>", name).0, "<ITEML>x<Red Potion>");

        // Four pixels a character.
        let width = |text: &[char]| 4.0 * text.len() as f32;
        assert_eq!(fit("Red Potion", 40.0, width), "Red Potion");
        assert_eq!(fit("Red Potion", 30.0, width), "Red ...");
        let chars = |text: &str| text.chars().collect::<Vec<char>>();
        assert_eq!(wrap_pixels(&chars("abcdef"), 16.0, width), [0..4, 4..6]);
        // No space logic; a "[...]" that fits moves whole; '\n' stays on its row and the next character is skipped.
        assert_eq!(wrap_pixels(&chars("ab cd"), 12.0, width), [0..3, 3..5]);
        assert_eq!(wrap_pixels(&chars("ab[cd]"), 16.0, width), [0..2, 2..6]);
        assert_eq!(wrap_pixels(&chars("ab\nxcd"), 40.0, width), [0..3, 4..6]);
        assert!(wrap_pixels(&chars(""), 16.0, width).is_empty());
    }

    #[test]
    fn alt_c_gate() {
        assert_eq!(make_gate(true, true, true), MakeGate::Close);
        assert_eq!(make_gate(false, true, true), MakeGate::Nothing);
        // A vending or buying store window open: the MSI 587 box instead of the Create window.
        assert_eq!(make_gate(false, false, true), MakeGate::Store);
        assert_eq!(make_gate(false, false, false), MakeGate::Open);
    }
}
