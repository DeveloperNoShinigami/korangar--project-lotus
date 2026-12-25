//! The text box of the quest windows (class 0xAF5FC0, vt 0xD79DCC): msg 0x1D adds a line and lays out all lines
//! again joined by "\n" (0xAF748D, 0xAF76C0); the tokenizer 0xAF39C0 / 0xAF48C0 makes segments, the wrap 0xAF1EE0 /
//! 0xAF1B00 / 0xAF1700 makes children on lines, and 0xAF4CC0 places them. The box's own scroll bar (0xAF6730 /
//! 0xAF6FC0) and wheel (0xAF6810) are drawn by the quest windows.

#[cfg(feature = "debug")]
use korangar_debug::logging::{Colorize, print_debug};

use super::{FONT, text_width};
use crate::graphics::Color;
use crate::interface::skin::bitmap_font::{color_code, glyph};

/// Margins: left [+0x98] 3, top [+0x9C] 4 (ctor 0xAF5FC0); the text width leaves 13 px for the bar (0xAF77F4:
/// w - [+0x98] - 13).
pub const BOX_LEFT: f32 = 3.0;
pub const BOX_TOP: f32 = 4.0;
pub const BOX_BAR: f32 = 13.0;
/// Heights of the children: a text segment is the GDI extent of the 12 px text (12), an outlined one h + 2 (0xA96890)
/// and a link 14 (0x54C6A0, Resize(text_w + 1, 14) at 0xAF33F6).
pub const TEXT_HEIGHT: f32 = 12.0;
pub const LINK_HEIGHT: f32 = 14.0;
/// The wheel moves the box by 10 px (0xAF6810: msg 0xA / 9 to itself, 0xAF759B: pos +- 10).
pub const BOX_WHEEL: isize = 10;

/// The style of a text box (ctor 0xAF5FC0 defaults: colour [+0xA0] 0, size 12, normal, no outline, gap [+0x94] 6;
/// alignment [+0xB4] 0 (left) and [+0xB5] 3 (top), which no quest box changes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxStyle {
    pub color: Color,
    pub bold: bool,
    pub outline: bool,
    pub gap: f32,
}

pub const PLAIN_BOX: BoxStyle = BoxStyle {
    color: Color::rgb_u8(0, 0, 0),
    bold: false,
    outline: false,
    gap: 6.0,
};

/// The tags of the tag matcher 0xAF41C0 in its order (ids URL 0x1AD, ITEM 0x1C8, ITEML 0x1ED, NAVI 0x1AE, NAVIL 0x22A,
/// MSG 0x22B, QUEST 0x213, TIPBOX 0x1FD; case-sensitive start compare 0xAF1540(.., 0, 1)).
const TAGS: [&str; 8] = ["URL", "ITEM", "ITEML", "NAVI", "NAVIL", "MSG", "QUEST", "TIPBOX"];

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Text,
    Tag(&'static str),
}

/// A segment of the tokenizer (0xAF3680: type 0x239 or a tag id, the current colour).
#[derive(Clone, Debug, PartialEq)]
struct Segment {
    kind: Kind,
    text: String,
    color: Color,
}

/// The segments of `text` (0xAF39C0 per position): `^RRGGBB` sets the colour and starts a new segment; a tag whose
/// closing tag follows anywhere in the rest of the text is one segment of the whole tag text (0xAF34F0), otherwise its
/// characters are text; per character (0xAF48C0) "\n" is a segment of its own, "\r" is dropped, a space goes to the
/// last segment (a new one after "\n") and the next character starts a new segment.
fn segments(text: &str, color: Color) -> Vec<Segment> {
    let mut list: Vec<Segment> = Vec::new();
    let mut color = color;
    // [+0x40]: the next character starts a new segment.
    let mut split = false;
    let mut index = 0;
    let new = |list: &mut Vec<Segment>, kind: Kind, color: Color| list.push(Segment { kind, text: String::new(), color });
    while let Some(character) = text[index..].chars().next() {
        let rest = &text[index..];
        if let Some(code) = color_code(rest) {
            color = code;
            split = true;
            index += 7;
            continue;
        }
        let tag = TAGS.iter().find_map(|tag| {
            let open = format!("<{tag}>");
            let close = format!("</{tag}>");
            rest.starts_with(&open)
                .then(|| rest.find(&close).map(|at| (*tag, at + close.len())))
                .flatten()
        });
        if let Some((tag, end)) = tag {
            list.push(Segment {
                kind: Kind::Tag(tag),
                text: rest[..end].to_owned(),
                color,
            });
            split = true;
            index += end;
            continue;
        }
        let previous = text[..index].chars().next_back();
        index += character.len_utf8();
        match character {
            '\r' => continue,
            '\n' => new(&mut list, Kind::Text, color),
            ' ' if previous == Some('\n') || list.is_empty() => new(&mut list, Kind::Text, color),
            ' ' => {}
            _ if split || list.is_empty() => new(&mut list, Kind::Text, color),
            _ => {}
        }
        // 0xAF1680 appends to the last segment, whatever its kind.
        list.last_mut().expect("a segment").text.push(character);
        split = matches!(character, '\n' | ' ');
    }
    list
}

/// A child window of a text box: a text segment (vt 0xD79C04, 0xAF37E0) or a link (class 0x53FD80, 0xAF32E0) with its
/// tag and INFO, at (x, y) of the box.
#[derive(Clone, Debug, PartialEq)]
pub struct Child {
    pub text: String,
    pub color: Color,
    pub link: Option<(String, String)>,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// A laid out text box: its children and the content height max(y + h) (0xAF66D0 / 0xAF6FC0; 0 without children).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laid {
    pub children: Vec<Child>,
    pub height: f32,
}

/// The byte length of the longest start of `text` whose character widths sum to at most `room` (0xAF2810).
fn fit(text: &str, room: f32, bold: bool) -> usize {
    let mut used = 0.0;
    for (index, character) in text.char_indices() {
        used += glyph(character, FONT, bold).map_or(0.0, |glyph| f32::from(glyph.advance));
        if used > room {
            return index;
        }
    }
    text.len()
}

/// `text` cut into pieces of at most `room` px (0xAF2430); a character wider than the room is a piece of its own.
fn pieces(text: &str, room: f32, bold: bool) -> Vec<&str> {
    let mut result = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let end = fit(rest, room, bold).max(rest.chars().next().map_or(0, char::len_utf8));
        result.push(&rest[..end]);
        rest = &rest[end..];
    }
    result
}

/// The lines of the wrap and the x of the next child.
struct Lines {
    lines: Vec<Vec<Child>>,
    x: f32,
}

impl Lines {
    /// A child on the last line (0xAF35F0 makes the first line).
    fn push(&mut self, child: Child) {
        if self.lines.is_empty() {
            self.lines.push(Vec::new());
        }
        self.lines.last_mut().expect("a line").push(child);
    }
}

/// `<TAG>text<INFO>info</INFO></TAG>` (0xAF4E90): the text between the opening tag and `<INFO>` without colour codes
/// (0xA90D40) and the INFO; none without INFO. Anything after the closing tag (spaces the tokenizer appended) is lost.
fn link_parts(tag: &str, raw: &str) -> Option<(String, String)> {
    let body = raw.strip_prefix(&format!("<{tag}>"))?;
    let at = body.find("<INFO>")?;
    let end = body[at + 6..].find("</INFO>")?;
    let mut text = String::new();
    let mut rest = &body[..at];
    while let Some(character) = rest.chars().next() {
        match color_code(rest) {
            Some(_) => rest = &rest[7..],
            None => {
                text.push(character);
                rest = &rest[character.len_utf8()..];
            }
        }
    }
    Some((text, body[at + 6..at + 6 + end].to_owned()))
}

/// MsgStr 0x477530 over the msgstringtable of the quest texts: ids from 0xF91 give "NO MSG : id".
// ponytail: a negative id reads before the exe table (signed jl at 0x47755E); here it gives NO MSG too.
fn msg_string(id: i32) -> String {
    let table = super::super::data::loaded().map_or(&[][..], |texts| texts.messages);
    usize::try_from(id)
        .ok()
        .filter(|&index| index < 0xF91)
        .and_then(|index| table.get(index).cloned())
        .unwrap_or_else(|| format!("NO MSG : {id}"))
}

/// C atoi: leading white space, a sign, digits (MSVC clamps an overflow).
fn atoi(text: &str) -> i32 {
    let text = text.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    let (sign, digits) = match text.as_bytes().first() {
        Some(b'-') => (-1, &text[1..]),
        Some(b'+') => (1, &text[1..]),
        _ => (1, text),
    };
    let value = digits.bytes().take_while(u8::is_ascii_digit).fold(0i64, |value, digit| (value * 10 + i64::from(digit - b'0')).min(1 << 32));
    (sign * value).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// C atof: the longest number at the start (after white space), else 0.
fn atof(text: &str) -> f64 {
    let text = text.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    (1..=text.len()).rev().filter(|&end| text.is_char_boundary(end)).find_map(|end| text[..end].parse().ok()).unwrap_or(0.0)
}

/// One C printf conversion argument.
enum PrintArgument<'a> {
    Text(&'a str),
    Int(i32),
    Float(f64),
}

/// vsprintf 0x4BCF10 of a format with "%%" and one conversion `[-+ #0]*width(.precision)?` (s, d or f).
// ponytail: width and precision count chars, not CP949 bytes; '*' and other spec characters are copied as is; the exe
// buffer is 164 bytes (0xAEF818) and a longer result overruns it, here it is kept whole.
fn printf(format: &str, argument: &PrintArgument) -> String {
    let mut out = String::new();
    let mut rest = format;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        if let Some(after) = rest.strip_prefix('%') {
            out.push('%');
            rest = after;
            continue;
        }
        let flags = rest.len() - rest.trim_start_matches(['-', '+', ' ', '#', '0']).len();
        let (flag, spec) = rest.split_at(flags);
        let digits = |text: &str| text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let (width, spec) = spec.split_at(digits(spec));
        let (precision, spec) = match spec.strip_prefix('.') {
            Some(after) => {
                let (precision, after) = after.split_at(digits(after));
                (Some(precision.parse::<usize>().unwrap_or(0)), after)
            }
            None => (None, spec),
        };
        let Some(kind) = spec.chars().next().filter(|kind| matches!(kind, 's' | 'd' | 'f')) else {
            out.push('%');
            continue;
        };
        rest = &spec[1..];
        let body = match (kind, argument) {
            ('s', PrintArgument::Text(text)) => precision.map_or(text.to_string(), |precision| text.chars().take(precision).collect()),
            ('d', PrintArgument::Int(value)) => {
                let digits = value.unsigned_abs().to_string();
                let digits = match precision {
                    Some(0) if *value == 0 => String::new(),
                    Some(precision) => format!("{digits:0>precision$}"),
                    None => digits,
                };
                let sign = if *value < 0 { "-" } else if flag.contains('+') { "+" } else if flag.contains(' ') { " " } else { "" };
                format!("{sign}{digits}")
            }
            ('f', PrintArgument::Float(value)) => {
                let precision = precision.unwrap_or(6);
                let mut digits = format!("{:.precision$}", value.abs());
                if precision == 0 && flag.contains('#') {
                    digits.push('.');
                }
                let sign = if value.is_sign_negative() && !value.is_nan() { "-" } else if flag.contains('+') { "+" } else if flag.contains(' ') { " " } else { "" };
                format!("{sign}{digits}")
            }
            _ => String::new(),
        };
        let width = width.parse::<usize>().unwrap_or(0);
        let length = body.chars().count();
        if flag.contains('-') {
            out.push_str(&body);
            out.extend(std::iter::repeat_n(' ', width.saturating_sub(length)));
        } else if flag.contains('0') && kind != 's' && !(kind == 'd' && precision.is_some()) {
            let sign = body.len() - body.trim_start_matches(['-', '+', ' ']).len();
            out.push_str(&body[..sign]);
            out.extend(std::iter::repeat_n('0', width.saturating_sub(length)));
            out.push_str(&body[sign..]);
        } else {
            out.extend(std::iter::repeat_n(' ', width.saturating_sub(length)));
            out.push_str(&body);
        }
    }
    out.push_str(rest);
    out
}

/// 0xAEF520: MsgStr(id) with the arguments after the first ',' of `inner` filled into its '%' specs; `None` where the
/// exe throws (a '%' without a type character: substr past the end at 0xAEF72D).
fn msg_arguments(inner: &str, id: i32, lookup: &dyn Fn(i32) -> String) -> Option<String> {
    let mut message = lookup(id);
    let Some(comma) = inner.find(',') else { return Some(message) };
    // 0xAEEE60: split at ',', empty pieces kept, the last piece only when not empty.
    let mut arguments: Vec<&str> = inner[comma + 1..].split(',').collect();
    if arguments.last() == Some(&"") {
        arguments.pop();
    }
    for argument in arguments {
        let Some(percent) = message.find('%') else { break };
        // The type is the first byte after '%' that is >= 'A' as a signed char (0xAEF7D3), so bytes from 0x80 are skipped.
        let kind = message.bytes().enumerate().skip(percent + 1).find(|&(_, byte)| byte as i8 >= b'A' as i8)?.0;
        let (prefix, suffix) = message.split_at(kind + 1);
        let buffer = match &prefix[kind..] {
            "s" => match argument.contains("MsgStr(") {
                // 0xAEF86A: from byte 7 wherever "MsgStr(" is, without the last character.
                true => {
                    let rest = argument.get(7..).unwrap_or("");
                    let rest = &rest[..rest.char_indices().last().map_or(0, |(at, _)| at)];
                    printf(prefix, &PrintArgument::Text(&lookup(atoi(rest))))
                }
                false => printf(prefix, &PrintArgument::Text(argument)),
            },
            "d" => printf(prefix, &PrintArgument::Int(atoi(argument))),
            "f" => printf(prefix, &PrintArgument::Float(atof(argument))),
            _ => String::new(),
        };
        message = buffer + suffix;
    }
    Some(message)
}

/// 0xAEDAB0: each `<MSG>inner</MSG>` replaced by 0xAEF520(inner, atoi(inner)) until none is left; the text as given
/// when an opening tag has no closing tag after it (0xAEE226).
// ponytail: a message that brings its own "<MSG>" loops forever like the exe; no msgstringtable line has one.
fn msg_tag(text: &str, lookup: &dyn Fn(i32) -> String) -> Option<String> {
    let mut work = text.to_owned();
    loop {
        let Some(open) = work.find("<MSG>") else { return Some(text.to_owned()) };
        let Some(close) = work[open + 5..].find("</MSG>") else { return Some(text.to_owned()) };
        let inner = &work[open + 5..open + 5 + close];
        let replacement = msg_arguments(inner, atoi(inner), lookup)?;
        // The rest starts after the first "</MSG>" of the whole text.
        let end = work.find("</MSG>").expect("a closing tag") + 6;
        work = format!("{}{replacement}{}", &work[..open], &work[end..]);
        if !work.contains("<MSG>") {
            return Some(work);
        }
    }
}

/// Lays out the lines of a text box `width` wide.
pub fn lay_out(lines: &[String], width: f32, style: BoxStyle) -> Laid {
    let max = width - BOX_LEFT - BOX_BAR;
    let outline = if style.outline { 2.0 } else { 0.0 };
    let plain = |text: &str, color: Color| Child {
        text: text.to_owned(),
        color,
        link: None,
        x: 0.0,
        y: 0.0,
        width: text_width(text, FONT, style.bold) + outline,
        height: TEXT_HEIGHT + outline,
    };
    let mut wrap = Lines { lines: Vec::new(), x: 0.0 };
    // 0xAF1B00: a text that fits the line goes on it, or on a new line when it does not fit the rest; a text wider than
    // the box fills the rest of the line, then whole lines.
    let place_text = |wrap: &mut Lines, text: &str, color: Color| {
        let measured = text_width(text, FONT, style.bold);
        if measured > max {
            let head = fit(text, max - wrap.x, style.bold);
            if head > 0 {
                let child = plain(&text[..head], color);
                wrap.x += child.width;
                wrap.push(child);
            }
            for piece in pieces(&text[head..], max, style.bold) {
                let child = plain(piece, color);
                wrap.x = child.width;
                wrap.lines.push(vec![child]);
            }
            return;
        }
        if wrap.x + measured > max {
            wrap.lines.push(Vec::new());
            wrap.x = 0.0;
        }
        let child = plain(text, color);
        wrap.x += child.width;
        wrap.push(child);
    };
    for segment in segments(&lines.join("\n"), style.color) {
        match segment.kind {
            // 0xAF1EE0: a "\n" segment always starts a line.
            Kind::Text if segment.text == "\n" => {
                wrap.lines.push(Vec::new());
                wrap.x = 0.0;
            }
            Kind::Text => place_text(&mut wrap, &segment.text, segment.color),
            Kind::Tag("ITEML" | "NAVIL") => {}
            // 0xAF207D: the segment text through 0xAEDAB0, then placed like text (0xAF1B00).
            Kind::Tag("MSG") => match msg_tag(&segment.text, &msg_string) {
                Some(text) => place_text(&mut wrap, &text, segment.color),
                None => {
                    #[cfg(feature = "debug")]
                    print_debug!("[{}] MSG tag with a '%' and no type: the exe crashes here", "error".red());
                }
            },
            // 0xAF1700: like text, but a link wider than the box starts on a new line (no head).
            Kind::Tag(tag) => {
                let Some((text, info)) = link_parts(tag, &segment.text) else { continue };
                let measured = text_width(&text, FONT, style.bold);
                let link = |text: &str| Child {
                    text: text.to_owned(),
                    color: style.color,
                    link: Some((tag.to_owned(), info.clone())),
                    x: 0.0,
                    y: 0.0,
                    width: text_width(text, FONT, false) + 1.0,
                    height: LINK_HEIGHT,
                };
                if measured > max {
                    for piece in pieces(&text, max, style.bold) {
                        let child = link(piece);
                        wrap.x = child.width;
                        wrap.lines.push(vec![child]);
                    }
                    continue;
                }
                if wrap.x + measured > max {
                    wrap.lines.push(Vec::new());
                    wrap.x = 0.0;
                }
                let child = link(&text);
                wrap.x += child.width;
                wrap.push(child);
            }
        }
    }
    // 0xAF4CC0: a line is as high as its highest child (0 when empty), each child sits at the line bottom, the next
    // line follows after the gap.
    let mut children = Vec::new();
    let mut y = 0.0;
    for line in wrap.lines {
        let height = line.iter().map(|child| child.height).fold(0.0, f32::max);
        let mut x = 0.0;
        for mut child in line {
            child.x = BOX_LEFT + x;
            child.y = BOX_TOP + y + height - child.height;
            x += child.width;
            children.push(child);
        }
        y += height + style.gap;
    }
    let height = children.iter().map(|child| child.y + child.height).fold(0.0, f32::max);
    Laid { children, height }
}

/// The scroll range of a box `height` high (0xAF6FC0): the bar shows only when the content is taller.
pub fn box_range(content: f32, height: f32) -> usize {
    (content.ceil() - height).max(0.0) as usize
}

/// The thumb of the box bar (UIScrollBar 0x53F4A0, 13 px arrows, length 0x550950): length and top in the bar.
pub fn box_thumb(height: f32, content: f32, position: usize) -> Option<(f32, f32)> {
    let range = box_range(content, height);
    if range == 0 {
        return None;
    }
    let track = height - 26.0;
    let length = ((track as usize * height as usize / content.ceil() as usize) as f32).max(8.0);
    let top = 13.0 + (position.min(range) * (track - length).max(0.0) as usize / range) as f32;
    Some((length, top))
}

/// The held thumb of a box bar (0x55FAB0): (y - press y) * (range + 1) / travel px, travel = h - 26 - length.
pub fn box_thumb_moved(moved: i32, height: f32, content: f32) -> isize {
    let Some((length, _)) = box_thumb(height, content, 0) else { return 0 };
    let travel = (height - 26.0 - length) as i32;
    let range = box_range(content, height) as i32;
    if travel <= 0 { 0 } else { (moved * (range + 1) / travel) as isize }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::quest::data;

    fn texts_of(laid: &Laid) -> Vec<(&str, f32, f32)> {
        laid.children.iter().map(|child| (child.text.as_str(), child.x, child.y)).collect()
    }

    #[test]
    fn tokenizer() {
        let words = |text: &str| segments(text, Color::BLACK).into_iter().map(|segment| segment.text).collect::<Vec<_>>();
        // Spaces stay with the word before them; "\n" is its own segment; a space after "\n" starts a segment.
        assert_eq!(words("You can  get\n  it"), ["You ", "can  ", "get", "\n", "  ", "it"]);
        assert_eq!(words(" a\r\nb"), [" ", "a", "\n", "b"]);
        // The space after a closing tag goes into the tag's segment (and is lost with it, 0xAF4E90).
        let line = "from <NAVI>Willow<INFO>WILOW,0,0,3,-222,0</INFO></NAVI> monster";
        let list = segments(line, Color::BLACK);
        assert_eq!(list[1].kind, Kind::Tag("NAVI"));
        assert_eq!(list[1].text, "<NAVI>Willow<INFO>WILOW,0,0,3,-222,0</INFO></NAVI> ");
        assert_eq!(list[2].text, "monster");
        // A colour code starts a segment in its colour and carries on (also over "\n").
        let list = segments("a ^FF0000red\nstill", Color::BLACK);
        assert_eq!((list[1].text.as_str(), list[1].color), ("red", Color::rgb_u8(255, 0, 0)));
        assert_eq!((list[3].text.as_str(), list[3].color), ("still", Color::rgb_u8(255, 0, 0)));
        // No closing tag anywhere after it: the tag is text (the space joins the last segment); a closing tag on a
        // later line closes it.
        assert_eq!(words("<NAVI>a<INFO>x</INFO></ NAVI>."), ["<NAVI>a<INFO>x</INFO></ ", "NAVI>."]);
        let list = segments("<NAVI>a\nb</NAVI>", Color::BLACK);
        assert_eq!((list.len(), &list[0].kind), (1, &Kind::Tag("NAVI")));
    }

    #[test]
    fn lines_and_wrap() {
        let room = 290.0 - BOX_LEFT - BOX_BAR;
        // An empty line is 0 high but keeps its gap; a trailing empty line adds nothing to the content height.
        let laid = lay_out(&["a".to_owned(), String::new(), "b".to_owned(), String::new()], 290.0, PLAIN_BOX);
        assert_eq!(texts_of(&laid), [("a", 3.0, 4.0), ("b", 3.0, 4.0 + 12.0 + 6.0 + 0.0 + 6.0)]);
        assert_eq!(laid.height, 4.0 + 36.0);
        // A link line is 14 high and the text beside it sits on the line bottom (2 px lower).
        let line = "You can get Trunk from <NAVI>Willow<INFO>WILOW,0,0,3,-222,0</INFO></NAVI> monster".to_owned();
        let laid = lay_out(&[line], 290.0, PLAIN_BOX);
        let link = laid.children.iter().find(|child| child.link.is_some()).unwrap();
        assert_eq!((link.text.as_str(), link.y, link.height), ("Willow", 4.0, 14.0));
        assert_eq!(link.link, Some(("NAVI".to_owned(), "WILOW,0,0,3,-222,0".to_owned())));
        assert!(laid.children.iter().filter(|child| child.link.is_none()).all(|child| child.y == 6.0));
        // No space between the link and the next word (the space went into the tag segment).
        let next = &laid.children[laid.children.iter().position(|child| child.link.is_some()).unwrap() + 1];
        assert_eq!((next.text.as_str(), next.x), ("monster", link.x + link.width));
        // Words wrap whole (with their trailing spaces) at the text width w - 3 - 13.
        let laid = lay_out(&[["word"; 40].join(" ")], 290.0, PLAIN_BOX);
        assert!(laid.children.iter().all(|child| child.x - BOX_LEFT + text_width(child.text.trim_end(), FONT, false) <= room));
        assert!(laid.children.iter().any(|child| child.y > 4.0) && laid.children.iter().all(|child| child.text.starts_with('w')));
        // A word wider than the box fills the line, then whole lines.
        let laid = lay_out(&["ab ".to_owned() + &"x".repeat(200)], 290.0, PLAIN_BOX);
        assert_eq!(laid.children[0].text, "ab ");
        assert_eq!(laid.children[1].y, 4.0);
        assert!(laid.children[1..].iter().all(|child| child.x + child.width <= BOX_LEFT + room + 0.5));
        // Outlined bold box: children w + 2, h 14.
        let style = BoxStyle { bold: true, outline: true, gap: 4.0, ..PLAIN_BOX };
        let laid = lay_out(&["a".to_owned(), "b".to_owned()], 213.0, style);
        assert_eq!(laid.children[0].width, text_width("a", FONT, true) + 2.0);
        assert_eq!((laid.children[1].y, laid.height), (4.0 + 14.0 + 4.0, 4.0 + 32.0));
    }

    /// 0xAEDAB0 / 0xAEF520 over a synthetic table.
    #[test]
    fn msg_tag_0xaedab0() {
        let lookup = |id: i32| match id {
            1 => "Kill %d of %s.".to_owned(),
            2 => "Poring".to_owned(),
            3 => "[%5.1f] %-4s|".to_owned(),
            5 => "%d%% done".to_owned(),
            4 => "50% off".to_owned(),
            _ => format!("NO MSG : {id}"),
        };
        let tag = |text: &str| msg_tag(text, &lookup);
        assert_eq!(tag("<MSG>2</MSG> ").as_deref(), Some("Poring "));
        assert_eq!(tag("<MSG>1,3,MsgStr(2)</MSG>").as_deref(), Some("Kill 3 of Poring."));
        assert_eq!(tag("<MSG>1,x,y,</MSG>").as_deref(), Some("Kill 0 of y."));
        // Two tags in one text; an unknown id.
        assert_eq!(tag("<MSG>2</MSG> and <MSG>9999</MSG>").as_deref(), Some("Poring and NO MSG : 9999"));
        // Specs: width, precision and flags; the text after the type is not formatted ("%%" stays).
        assert_eq!(tag("<MSG>3,2.26,ab</MSG>").as_deref(), Some("[  2.3] ab  |"));
        assert_eq!(tag("<MSG>5,7</MSG>").as_deref(), Some("7%% done"));
        // A type that is not s, d or f empties the text before it ("% o" -> 'o').
        assert_eq!(tag("<MSG>4,1</MSG>").as_deref(), Some("ff"));
        // No closing tag after the opening one: the text as given.
        assert_eq!(tag("<MSG>2</MSG><MSG>2").as_deref(), Some("<MSG>2</MSG><MSG>2"));
        // A '%' with no type character after it: the exe throws.
        assert_eq!(msg_tag("<MSG>5,1</MSG>", &|_| "100%".to_owned()), None);
        // A line of a box: the MSG segment is placed as text.
        let laid = lay_out(&["a <MSG>9999</MSG> b".to_owned()], 290.0, PLAIN_BOX);
        let shown: String = laid.children.iter().map(|child| child.text.as_str()).collect();
        assert_eq!(shown, "a NO MSG : 9999 b");
    }

    #[test]
    fn box_bar() {
        assert_eq!(box_range(121.0, 121.0), 0);
        assert!(box_thumb(121.0, 100.0, 0).is_none());
        assert_eq!(box_range(150.0, 121.0), 29);
        // Thumb (121 - 26) * 121 / 150 = 76, top 13 + pos * (95 - 76) / 29.
        assert_eq!(box_thumb(121.0, 150.0, 29), Some((76.0, 13.0 + 19.0)));
        assert_eq!(box_thumb_moved(19, 121.0, 150.0), 19 * 30 / 19);
    }

    /// Real data lines (archive lists): an empty-line block, an unclosed NAVI, a colour carry and a leading-space line.
    #[test]
    fn quest_data_lines() {
        let Some(texts) = data::archive_texts() else {
            return;
        };
        let description = |id: u32| texts.ongoing[&id].description.clone();
        // The empty lines of the data (105 descriptions) all end the description: a 0 high line adds nothing to the
        // content height (0xAF4CC0 / 0xAF66D0), where a 12 px line + gap would add 18 each.
        let blanks: Vec<(&u32, &Vec<String>)> =
            texts.ongoing.iter().filter(|(_, info)| info.description.iter().any(String::is_empty)).map(|(id, info)| (id, &info.description)).collect();
        assert!(blanks.len() > 100);
        for (id, lines) in blanks {
            let kept = lines.len() - lines.iter().rev().take_while(|line| line.is_empty()).count();
            assert!(lines[..kept].iter().all(|line| !line.is_empty()), "{id}: an empty line inside");
            assert_eq!(lay_out(lines, 290.0, PLAIN_BOX).height, lay_out(&lines[..kept], 290.0, PLAIN_BOX).height, "{id}");
        }
        // An opening NAVI without a closing tag after it ('</ NAVI>' in the data) stays text.
        let (id, unclosed) = texts
            .ongoing
            .iter()
            .find(|(_, info)| {
                let joined = info.description.join("\n");
                joined.contains("</ NAVI>") && joined.match_indices("<NAVI>").any(|(at, _)| !joined[at..].contains("</NAVI>"))
            })
            .expect("an unclosed NAVI");
        let shown: String = lay_out(&unclosed.description, 290.0, PLAIN_BOX).children.iter().map(|child| child.text.as_str()).collect();
        assert!(shown.contains("<NAVI>") && shown.contains("</"), "{id}");
        // 12508: a colour code carries over the line end: a coloured child on a later line.
        let laid = lay_out(&description(12508), 290.0, PLAIN_BOX);
        let coloured: Vec<&Child> = laid.children.iter().filter(|child| child.color != Color::BLACK && child.link.is_none()).collect();
        assert!(coloured.len() > 1 && coloured.last().unwrap().y > coloured[0].y, "{:?}", texts_of(&laid));
        // The New Quest boxes whose content is taller than the box (the bar of 0xAF6FC0 shows).
        let overflow: Vec<(u32, usize, f32, f32)> = texts
            .recommended
            .iter()
            .flat_map(|(id, info)| {
                super::super::RECOMMENDED_BOXES.iter().zip(info.info.iter()).enumerate().filter_map(move |(index, (((_, _, width, height), style), lines))| {
                    let laid = lay_out(lines, *width, *style);
                    (box_range(laid.height, *height) > 0).then_some((*id, index, laid.height, *height))
                })
            })
            .collect();
        let tipbox: Vec<u32> = texts.ongoing.iter().filter(|(_, info)| info.description.iter().any(|line| line.contains("<TIPBOX>"))).map(|(id, _)| *id).collect();
        println!("overflowing New Quest boxes: {overflow:?}; ongoing quests with a TIPBOX link: {tipbox:?}");
        // No New Quest box of the data is taller than its box: the bar stays hidden for all of them (0xAF6FC0).
        assert!(overflow.is_empty(), "{overflow:?}");
        assert!(tipbox.contains(&18171), "{tipbox:?}");
        // 3085: a line of spaces is one segment of spaces (a child of its own).
        let laid = lay_out(&description(3085), 290.0, PLAIN_BOX);
        assert!(laid.children.iter().any(|child| !child.text.is_empty() && child.text.trim().is_empty()));
    }
}
