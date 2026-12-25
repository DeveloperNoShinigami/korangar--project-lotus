//! The byte text of the tipbox: line split 0xA84AA0, byte wrap 0xA84EC0, the
//! tag path of the text viewer (msg 0x1D, 0x566E7D) and the link children it
//! registers (0x548280 and siblings). Texts are CP949 bytes like the exe.

use std::ops::Range;

/// CharNext of [0x122694C] (vfunc +0x14): a CP949 lead byte moves two bytes
/// when one follows.
pub fn char_next(text: &[u8], at: usize) -> usize {
    match text.get(at) {
        Some(0x81..=0xFE) if at + 1 < text.len() => at + 2,
        _ => at + 1,
    }
}

/// The byte at `at`, NUL past the end (the exe reads C strings).
fn byte(text: &[u8], at: usize) -> u8 {
    text.get(at).copied().unwrap_or(0)
}

/// Hex digit table 0xE898E8.
fn is_hex(byte: u8) -> bool {
    byte.is_ascii_hexdigit()
}

/// 0xA84AA0(text, n): lines broken at LF (the next line starts with the LF) and
/// after `n` bytes at the last space run (spaces stay on the line; no space run
/// -> hard break). The first byte of each line is never tested.
pub fn split(text: &[u8], n: usize) -> Vec<Range<usize>> {
    split_from(text, n as isize, n)
}

/// [`split`] with the first limit `first` (the TIPBOX piece cut 0x548563 starts
/// at 32 - offset, then 32).
pub fn split_from(text: &[u8], first: isize, n: usize) -> Vec<Range<usize>> {
    let end = text.len();
    let mut lines = Vec::new();
    let (mut cur, mut start, mut space) = (0, 0, 0);
    let mut limit = first;
    while cur < end {
        cur = char_next(text, cur);
        while byte(text, cur) == b' ' {
            cur += 1;
            space = cur;
        }
        if (cur as isize) < limit && byte(text, cur) != b'\n' {
            continue;
        }
        let (line_end, next) = match byte(text, cur) == b'\n' {
            true => (cur, cur + 1),
            false => (space, cur),
        };
        let line_end = if line_end <= start { next } else { line_end };
        lines.push(start..line_end);
        start = line_end;
        limit = (line_end + n) as isize;
        cur = next;
    }
    if start < cur.min(end) {
        lines.push(start..cur.min(end));
    }
    lines
}

/// 0xA84EC0(text, out, n, crFlag 0): the byte wrap of the text viewer.
/// `^RRGGBB` is skipped (limit + 7) and leaves a break point after it;
/// "^nItemID^<digits>" ends the line, and a non-zero id adds `item_name(id)` as
/// its own line; break points follow space runs and "]" runs; a "[...]"
/// crossing the limit pulls the limit back; LF ends a line with the LF in it.
pub fn wrap(text: &[u8], n: usize, item_name: &dyn Fn(u32) -> Vec<u8>) -> Vec<Vec<u8>> {
    let end = text.len();
    let mut lines = Vec::new();
    let (mut cur, mut start, mut space) = (0usize, 0usize, 0usize);
    let mut limit = n as isize;
    while cur < end {
        if byte(text, cur) == b'^' && end - cur > 6 && (1..=6).all(|k| is_hex(byte(text, cur + k))) {
            cur += 7;
            limit += 7;
            space = cur;
        } else if text[cur..].starts_with(b"^nItemID^") && is_hex(byte(text, cur + 9)) {
            let digits = (cur + 9..).take_while(|at| is_hex(byte(text, *at))).count();
            let id = crate::features::quest::input::atoi(&String::from_utf8_lossy(&text[cur + 9..cur + 9 + digits]));
            lines.push(text[start..cur].to_vec());
            cur += 9 + digits;
            limit += 9 + digits as isize;
            start = cur;
            if id != 0 {
                lines.push(item_name(id));
            }
        } else {
            cur = char_next(text, cur);
        }
        if byte(text, cur) == b' ' {
            while byte(text, cur) == b' ' {
                cur += 1;
            }
            space = cur;
        }
        while byte(text, cur) == b']' {
            cur += 1;
            space = cur;
        }
        while byte(text, cur) == b'[' {
            // _mbsstr(cur, "]") (0xD2A3CC); none -> one byte on.
            match super::data::mbs_find(&text[cur..], b"]") {
                Some(offset) if (cur + offset + 1) as isize >= limit => {
                    if offset + 1 >= n || cur == 0 {
                        break;
                    }
                    limit -= offset as isize + 1;
                    cur -= 1;
                }
                _ => cur += 1,
            }
        }
        if (cur as isize) < limit && byte(text, cur) != b'\n' {
            continue;
        }
        if byte(text, cur) == b'\n' {
            cur += 1;
            space = cur;
        }
        if space > start {
            lines.push(text[start..space.min(end)].to_vec());
            start = space;
        } else {
            lines.push(text[start..cur.min(end)].to_vec());
            start = cur;
        }
        limit = (start + n) as isize;
    }
    if start < cur.min(end) {
        lines.push(text[start..cur.min(end)].to_vec());
    }
    lines
}

/// The tags of the has-tag test 0xA932B0.
const HAS_TAG: [&[u8]; 6] = [b"<URL>", b"<ITEM>", b"<TIPBOX>", b"<NAVI>", b"<ITEML>", b"<QUEST>"];
/// The tags the strip helpers remove keeping their text: URL 0xA91DA0, NAVI
/// 0xA91470, TIPBOX 0xA91CE0, ITEM 0xA913B0, QUEST 0xA91530, NAVIL 0xAEE4E0.
const STRIPPED: [&str; 6] = ["URL", "NAVI", "TIPBOX", "ITEM", "QUEST", "NAVIL"];
/// The link registrars (type [+0x2C]): ITEM 0x1C8, NAVI 0x1AE, TIPBOX 0x1FD,
/// URL 0x1AD, QUEST 0x213.
const LINKED: [&str; 5] = ["URL", "NAVI", "TIPBOX", "ITEM", "QUEST"];

/// One link of a text: its tag, the offset of its label in the stripped text,
/// the label and the INFO text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextLink {
    pub tag: &'static str,
    pub offset: usize,
    pub label: Vec<u8>,
    pub info: Vec<u8>,
}

/// The tag path of msg 0x1D (0x566E7D), taken when the has-tag test holds:
/// literal `\n` / `\r` to LF / CR, the stripped tags removed keeping their
/// text, `<INFO>...</INFO>` removed with its content; the links of the text.
///
/// 0xA915F0(text, open, close) per tag: before an open tag the text is kept,
/// the text up to the next close tag is kept raw (a repeated open tag inside
/// stays literal), a close tag without an open one before it stays literal.
/// An open tag with no close tag after it makes 0xA915F0 append the same
/// prefix again and again until `substr` throws std::out_of_range (0x49F600
/// from 0xA91CD6); no function up to WinMain 0x8A7C20 has a try block, so the
/// exe ends in its crash handler (0x8A79F0). That text gives `None` here, and so
/// does a text with an INFO that has no close tag (0xA90EC0, see below). The
/// shipped pages that did this are fixed in the data (`fixes.lua`), so the game
/// never reaches `None` with shipped data.
pub fn transform(text: &[u8]) -> Option<(Vec<u8>, Vec<TextLink>)> {
    if !HAS_TAG.iter().any(|tag| super::data::mbs_find(text, tag).is_some()) {
        return Some((text.to_vec(), Vec::new()));
    }
    let text = super::data::replace(&super::data::replace(text, b"\\n", b"\n"), b"\\r", b"\r");
    let mut result = Vec::with_capacity(text.len());
    let mut links = Vec::new();
    let mut open: [Option<usize>; STRIPPED.len()] = [None; STRIPPED.len()];
    let mut info = Vec::new();
    let mut at = 0;
    'scan: while at < text.len() {
        let rest = &text[at..];
        if rest.starts_with(b"<INFO>") {
            let body = at + 6;
            // 0xA90EC0 (after URL / NAVI / TIPBOX / ITEM): an INFO with no close tag after it
            // re-appends the text before it forever (0xA91135 -> 0xA90FA0), so the exe never
            // returns (memory runs out); the same crash path as an open tag.
            let close = body + super::data::mbs_find(&text[body..], b"</INFO>")?;
            info = text[body..close].to_vec();
            at = (close + 7).min(text.len());
            continue;
        }
        for (index, tag) in STRIPPED.into_iter().enumerate() {
            let (opening, closing) = (format!("<{tag}>"), format!("</{tag}>"));
            if rest.starts_with(opening.as_bytes()) && open[index].is_none() {
                open[index] = Some(result.len());
                info.clear();
                at += opening.len();
                continue 'scan;
            }
            if rest.starts_with(closing.as_bytes())
                && let Some(offset) = open[index].take()
            {
                if LINKED.contains(&tag) {
                    links.push(TextLink {
                        tag,
                        offset,
                        label: result[offset..].to_vec(),
                        info: std::mem::take(&mut info),
                    });
                }
                at += closing.len();
                continue 'scan;
            }
        }
        let next = char_next(&text, at).min(text.len());
        result.extend_from_slice(&text[at..next]);
        at = next;
    }
    // NAVIL (0xAEE4E0, its own find / erase loop) is not 0xA915F0.
    let unclosed = STRIPPED.iter().zip(&open).any(|(tag, open)| *tag != "NAVIL" && open.is_some());
    (!unclosed).then_some((result, links))
}

/// Whether a page reaches the crash path of [`transform`]: the viewer takes the page
/// one piece at a time (0xA84AA0 at LF and 1000 bytes, 0x598900), so a tag must be
/// closed within its own piece.
#[cfg(test)]
pub fn page_crashes(page: &[u8]) -> bool {
    split(page, 1000).into_iter().any(|range| transform(&page[range]).is_none())
}

/// 0x5ABC80: the text up to the first `delimiter`.
pub fn cut_at(text: &[u8], delimiter: u8) -> &[u8] {
    &text[..text.iter().position(|byte| *byte == delimiter).unwrap_or(text.len())]
}

/// A link child of the viewer: its tag and INFO, the label piece, its line and
/// x in the viewer, its width.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub tag: &'static str,
    pub info: String,
    pub label: Vec<u8>,
    pub line: usize,
    pub x: f32,
    pub width: f32,
}

/// Msg 0x1D of one text: the tag path, the 32-byte wrap and the link children
/// (0x548B77, TIPBOX pieces 0x548563 for the tipbox viewer, byte [+0xE4] == 1).
/// `first_line` is the viewer line of the first wrapped line, `width` the pixel
/// width of drawn bytes (size 12). `None`: the exe's crash path of
/// [`transform`].
pub fn viewer_text(
    text: &[u8],
    first_line: usize,
    item_name: &dyn Fn(u32) -> Vec<u8>,
    width: &dyn Fn(&[u8]) -> f32,
) -> Option<(Vec<Vec<u8>>, Vec<Link>)> {
    let (stripped, text_links) = transform(text)?;
    let lines = wrap(&stripped, 32, item_name);
    // 0x5693A0(offset, count): the wrapped line holding `offset` and the width of
    // the line before it + 2.
    let place = |offset: usize| -> (usize, f32) {
        let mut line_start = 0;
        for (index, line) in lines.iter().enumerate() {
            let line_end = line_start + line.len();
            if offset < line_end || index + 1 == lines.len() {
                let prefix = &line[..offset.saturating_sub(line_start).min(line.len())];
                return (first_line + index, width(prefix) + 2.0);
            }
            line_start = line_end;
        }
        (first_line, 2.0)
    };
    let mut links = Vec::new();
    for link in text_links {
        let info = encoding_rs::EUC_KR.decode(&link.info).0.into_owned();
        let pieces: Vec<Vec<u8>> = match link.tag {
            "TIPBOX" => split_from(&link.label, 32 - link.offset as isize, 32)
                .into_iter()
                .map(|range| link.label[range].to_vec())
                .collect(),
            _ => vec![link.label.clone()],
        };
        for (index, label) in pieces.into_iter().enumerate() {
            let (line, x) = match index {
                0 => place(link.offset),
                _ => (first_line + index, 2.0),
            };
            links.push(Link {
                tag: link.tag,
                info: info.clone(),
                width: width(&label) + 1.0,
                label,
                line,
                x,
            });
        }
    }
    Some((lines, links))
}

/// The page number and total statics of 0x5992D0 from their widths: (x of the
/// number, x of the total), y 320.
pub fn page_positions(number_width: i32, total_width: i32) -> (i32, i32) {
    let x0 = (36 - number_width - total_width) / 2;
    (426 + x0, 426 + x0 + number_width)
}

/// Where 0x51B780 puts the tip image (mgr+0x70..+0x88).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageLayout {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub clip: (i32, i32),
    pub scale: f32,
}

/// 0x51B780 for an image of `size` pixels: the cell of `position` (3 columns of
/// 80, rows of 106.6667 from (40, 70.33333)), scaled by `percent` / 100 and
/// centred; a bitmap is clamped to x >= 1 / y >= 17 with clip offsets, a sprite
/// pushed back inside 240 x 320.
pub fn image_layout(position: i32, percent: i32, (width, height): (f32, f32), sprite: bool) -> ImageLayout {
    let (column, row) = ((position - 1) % 3, (position - 1) / 3);
    let center = (column as f32 * 80.0 + 40.0, row as f32 * 106.6667 + 70.33333);
    let scale = percent as f32 * 0.01;
    let mut x = center.0 - width * 0.5 * scale;
    let mut y = center.1 - height * 0.5 * scale;
    let mut clip = (0, 0);
    if sprite {
        let factor = percent as f32 / 100.0;
        x -= (x + width * factor - 240.0).max(0.0);
        y -= (y + height * factor - 320.0).max(0.0);
    } else {
        if 1.0 > x {
            clip.0 = (1.0 - x) as i32;
            x = 1.0;
        }
        if 17.0 > y {
            clip.1 = (17.0 - y) as i32;
            y = 17.0;
        }
    }
    ImageLayout {
        x,
        y,
        width: width * scale,
        height: height * scale,
        clip,
        scale,
    }
}

/// The effect timers of OnProcess 0x598940 at `elapsed` ms since 0x57B490 built
/// them: a Twinkle effect shows for the first second, then the second half of
/// every second (0x57B280); a moving one goes from Start toward Dist in
/// MoveTime seconds and starts over (MoveTime 0: always at Start).
pub fn effect_state(effect: &super::data::PageEffect, elapsed: u64) -> (bool, (f32, f32)) {
    let visible = effect.twinkle == 0 || elapsed < 1000 || elapsed % 1000 >= 500;
    let period = (effect.move_time * 1000.0) as u64;
    let start = (effect.start.0 as f32, effect.start.1 as f32);
    if effect.start == effect.dist || period == 0 {
        return (visible, start);
    }
    let progress = (elapsed % period) as f32 / period as f32;
    let at = (
        start.0 + (effect.dist.0 - effect.start.0) as f32 * progress,
        start.1 + (effect.dist.1 - effect.start.1) as f32 * progress,
    );
    (visible, at)
}

/// The path points of an EffectNum 6 record (0x57B490: N = MoveTime or 5, point
/// i = Start + i (Dist - Start) / N).
pub fn path_points(effect: &super::data::PageEffect) -> Vec<(i32, i32)> {
    let count = if effect.move_time != 0.0 { effect.move_time as i32 } else { 5 };
    (0..count.max(0))
        .map(|index| {
            (
                effect.start.0 + index * (effect.dist.0 - effect.start.0) / count,
                effect.start.1 + index * (effect.dist.1 - effect.start.1) / count,
            )
        })
        .collect()
}

/// Visible path points at `elapsed` ms: one more every 300 ms, all hidden after
/// the last (0x598A9A).
pub fn path_visible(count: usize, elapsed: u64) -> usize {
    (elapsed / 300) as usize % (count + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::quest::tipbox::data::{Tip, test_tips};

    fn texts(text: &[u8], ranges: Vec<Range<usize>>) -> Vec<&[u8]> {
        ranges.into_iter().map(|range| &text[range]).collect()
    }

    /// One pixel per byte (widths are not under test here).
    fn bytes_wide(text: &[u8]) -> f32 {
        text.len() as f32
    }

    #[test]
    fn tipbox_split_0xa84aa0() {
        let text = b"ab\ncd";
        assert_eq!(texts(text, split(text, 30)), vec![&b"ab"[..], b"\ncd"]);
        // Breaks after the last space run within n bytes, spaces stay on the line.
        let text = b"one two three";
        assert_eq!(texts(text, split(text, 8)), vec![&b"one two "[..], b"three"]);
        // No space: hard break at the limit.
        let text = b"abcdefghij";
        assert_eq!(texts(text, split(text, 4)), vec![&b"abcd"[..], b"efgh", b"ij"]);
        // A second LF right after the first is never tested (the first byte of a line).
        let text = b"P\n\nQ";
        assert_eq!(texts(text, split(text, 1000)), vec![&b"P"[..], b"\n\nQ"]);
        assert!(split(b"", 30).is_empty());
    }

    #[test]
    fn tipbox_wrap_32_bytes() {
        let none = |_: u32| Vec::new();
        let wrapped = wrap(
            b"You can open the tip box by clicking /tip, Alt+D, or the Tipbox icon.",
            32,
            &none,
        );
        assert_eq!(wrapped, vec![
            b"You can open the tip box by ".to_vec(),
            b"clicking /tip, Alt+D, or the ".to_vec(),
            b"Tipbox icon.".to_vec()
        ]);
        // Colour codes do not count.
        let wrapped = wrap(b"^3b488cSearch window^000000 and more words here to wrap", 32, &none);
        assert_eq!(wrapped[0], b"^3b488cSearch window^000000 and more words ".to_vec());
        // LF ends a line and stays in it; the leading LF of a split line is never
        // tested.
        assert_eq!(wrap(b"\n\n\xA4 View Tip List", 32, &none), vec![
            b"\n\n".to_vec(),
            b"\xA4 View Tip List".to_vec()
        ]);
        // ^nItemID^ ends the line and adds the item name.
        let named = |id: u32| format!("item {id}").into_bytes();
        assert_eq!(wrap(b"Get ^nItemID^512 now", 32, &named), vec![
            b"Get ".to_vec(),
            b"item 512".to_vec(),
            b" now".to_vec()
        ]);
        // A "[...]" crossing the limit moves the limit back before it.
        let wrapped = wrap(b"aaaaaaaaaaaaaaaaaaaaaaaaaaaa [bracket]", 32, &none);
        assert_eq!(wrapped[0], b"aaaaaaaaaaaaaaaaaaaaaaaaaaaa ".to_vec());
    }

    #[test]
    fn tipbox_tag_transform() {
        let (text, links) = transform(b"\n\n\xA4 <TIPBOX>View Tip List<INFO>1000</INFO></TIPBOX>").unwrap();
        assert_eq!(text, b"\n\n\xA4 View Tip List");
        assert_eq!(links, vec![TextLink {
            tag: "TIPBOX",
            offset: 4,
            label: b"View Tip List".to_vec(),
            info: b"1000".to_vec()
        }]);
        // No tag: unchanged, even literal "\n".
        assert_eq!(transform(b"a\\nb").unwrap().0, b"a\\nb");
        let (text, links) = transform(b"<URL>site<INFO>http://x</INFO></URL> and <NAVI>prontera<INFO>prontera,150,150</INFO></NAVI>\\n").unwrap();
        assert_eq!(text, b"site and prontera\n");
        assert_eq!(links.iter().map(|link| (link.tag, link.offset)).collect::<Vec<_>>(), vec![
            ("URL", 0),
            ("NAVI", 9)
        ]);
        // 0xA915F0: a close tag without an open one and a repeated open tag stay literal;
        // other tags may cross; an open tag with no close after it is the crash path.
        assert_eq!(transform(b"</URL><URL>a</URL>").unwrap().0, b"</URL>a");
        assert_eq!(transform(b"<URL>a<URL>b</URL>c</URL>").unwrap().0, b"a<URL>bc</URL>");
        assert_eq!(transform(b"<URL>a<NAVI>b</URL>c</NAVI>").unwrap().0, b"abc");
        assert_eq!(transform(b"<QUEST>open"), None);
        assert_eq!(transform(b"<URL>a</URL><URL>b"), None);
        // 0xA90EC0: an INFO with no close tag never returns either.
        assert_eq!(transform(b"<ITEM>a<INFO>1</ITEM>"), None);
        assert!(transform(b"<ITEM>a<INFO>1</INFO></ITEM>").is_some());
    }

    /// User ruling 2026-10-13 (D32): the shipped tips with an open tag are fixed in the
    /// data (`fixes.lua`). This lists every shipped page that reaches the crash path (a
    /// new one in the data fails here) and proves each renders whole after the fixes.
    #[test]
    fn tipbox_shipped_pages_with_open_tags_are_fixed() {
        let Some(shipped) = crate::features::quest::tipbox::data::test_tips_shipped() else {
            return;
        };
        let Some(fixed) = test_tips() else {
            return;
        };
        let crashing = |tips: &std::collections::BTreeMap<u32, Tip>| -> Vec<(u32, usize)> {
            let mut found = Vec::new();
            for (id, tip) in tips {
                for (index, page) in tip.pages.iter().enumerate() {
                    if page_crashes(page) {
                        found.push((*id, index + 1));
                    }
                }
            }
            found
        };
        let listed = vec![(4331, 1), (7084, 1), (7136, 1), (9077, 1)];
        // What each fix inserts into the shipped page, and nothing else.
        let inserts: [&[u8]; 4] = [b">", b"</TIPBOX>", b">", b"<"];
        assert_eq!(crashing(&shipped), listed);
        assert_eq!(crashing(&fixed), vec![]);
        let none = |_: u32| Vec::new();
        for (&(id, number), insert) in listed.iter().zip(inserts) {
            let (before, after) = (&shipped[&id].pages[number - 1], &fixed[&id].pages[number - 1]);
            assert!(
                (0..=before.len()).any(|at| [&before[..at], insert, &before[at..]].concat() == *after),
                "{id}: the fix is not the shipped page plus {:?}",
                String::from_utf8_lossy(insert)
            );
            assert_eq!(fixed[&id].pages.len(), shipped[&id].pages.len());
            let (mut count, mut tags, mut links) = (0, 0, 0);
            for range in split(after, 1000) {
                let piece = &after[range];
                tags += ["<URL>", "<NAVI>", "<TIPBOX>", "<ITEM>", "<QUEST>"]
                    .iter()
                    .map(|tag| piece.windows(tag.len()).filter(|part| part == &tag.as_bytes()).count())
                    .sum::<usize>();
                let (stripped, _) = transform(piece).unwrap();
                // Every tag is gone from the text and nothing of the page is cut.
                for tag in ["<INFO", "</INFO", "<NAVI", "</NAVI", "<TIPBOX", "</TIPBOX", "<ITEM", "</ITEM"] {
                    assert!(
                        !stripped.windows(tag.len()).any(|part| part == tag.as_bytes()),
                        "{id} {tag}: {}",
                        String::from_utf8_lossy(&stripped)
                    );
                }
                let (lines, placed) = viewer_text(piece, count, &none, &bytes_wide).unwrap();
                count += lines.len();
                links += placed.iter().filter(|link| link.info.len() > 0).count();
            }
            // One link per open tag (a long label is cut into pieces, so at least).
            assert!(links >= tags, "{id}: {links} links for {tags} tags");
            assert!(count > 0);
        }
    }

    #[test]
    fn tipbox_link_placement_and_pieces() {
        let none = |_: u32| Vec::new();
        // Tip 1: the link is on the second wrapped line of its text, after the 2-byte
        // bullet.
        let (lines, links) = viewer_text(
            b"\n\n\xA4 <TIPBOX>View Tip List<INFO>1000</INFO></TIPBOX>",
            5,
            &none,
            &bytes_wide,
        )
        .unwrap();
        assert_eq!(lines.len(), 2);
        assert_eq!(links.len(), 1);
        assert_eq!(
            (links[0].line, links[0].x, links[0].width, links[0].info.as_str()),
            (6, 4.0, 14.0, "1000")
        );
        // A long TIPBOX label is cut in pieces: the first within 32 - offset bytes, the
        // next at x 2 of the following lines.
        let text = b"See <TIPBOX>the long list of every tip in the box<INFO>1000</INFO></TIPBOX>";
        let (_, links) = viewer_text(text, 0, &none, &bytes_wide).unwrap();
        let pieces: Vec<(&[u8], usize, f32)> = links.iter().map(|link| (link.label.as_slice(), link.line, link.x)).collect();
        assert_eq!(pieces, vec![
            (&b"the long list of every tip "[..], 0, 6.0),
            (&b"in the box"[..], 1, 2.0)
        ]);
        // Real tips: every page of tips 1, 2, 29 and 8048 lays out, and every TIPBOX
        // link keeps its INFO.
        let Some(tips) = test_tips() else {
            return;
        };
        for id in [1, 2, 29, 8048] {
            for page in &tips[&id].pages {
                let mut count = 0;
                for range in split(page, 1000) {
                    let (lines, links) = viewer_text(&page[range], count, &none, &bytes_wide).unwrap();
                    assert!(!lines.is_empty(), "{id}");
                    assert!(links.iter().all(|link| link.line >= count));
                    count += lines.len();
                }
            }
        }
        let (_, links) = viewer_text(&tips[&2].pages[0], 0, &none, &bytes_wide).unwrap();
        let infos: Vec<&str> = links
            .iter()
            .filter(|link| link.tag == "TIPBOX")
            .map(|link| link.info.as_str())
            .collect();
        assert!(infos.contains(&"83") && infos.contains(&"1000"), "{infos:?}");
    }

    #[test]
    fn tipbox_page_positions_0x5992d0() {
        // C int division truncates toward zero.
        assert_eq!(page_positions(6, 12), (435, 441));
        assert_eq!(page_positions(20, 21), (424, 444));
    }

    #[test]
    fn tipbox_image_layout_0x51b780() {
        // Position 5 (centre cell 120, 176.99) at 100 %.
        let layout = image_layout(5, 100, (240.0, 320.0), false);
        assert_eq!((layout.x, layout.clip), (1.0, (1, 0)));
        assert!((layout.y - 17.0).abs() < 0.01);
        assert_eq!((layout.width, layout.height), (240.0, 320.0));
        // Tip 8048: Size 200.
        let layout = image_layout(5, 200, (75.0, 100.0), false);
        assert_eq!(
            (layout.x, layout.width, layout.height, layout.clip),
            (45.0, 150.0, 200.0, (0, 0))
        );
        assert!((layout.y - 77.0).abs() < 0.01);
        // Position 1 at 70 %: the cell (40, 70.33).
        let layout = image_layout(1, 70, (100.0, 100.0), false);
        assert_eq!((layout.x, layout.clip.0), (5.0, 0));
        assert!((layout.y - 35.33333).abs() < 0.01);
        // A sprite is pushed back inside 240 x 320.
        let layout = image_layout(9, 100, (100.0, 100.0), true);
        assert_eq!(layout.x, 140.0);
        assert!((layout.y - 220.0).abs() < 0.01);
        let Some(tips) = test_tips() else {
            return;
        };
        assert_eq!((tips[&1].position, tips[&1].size), (5, 100));
    }

    #[test]
    fn tipbox_effect_timers() {
        let twinkle = crate::features::quest::tipbox::data::PageEffect {
            number: 3,
            twinkle: 1,
            start: (100, 60),
            dist: (0, 0),
            move_time: 0.0,
        };
        assert_eq!(effect_state(&twinkle, 900), (true, (100.0, 60.0)));
        assert!(!effect_state(&twinkle, 1200).0);
        assert!(effect_state(&twinkle, 1600).0);
        let path = crate::features::quest::tipbox::data::PageEffect {
            number: 6,
            twinkle: 0,
            start: (0, 0),
            dist: (50, 100),
            move_time: 0.0,
        };
        assert_eq!(path_points(&path), vec![(0, 0), (10, 20), (20, 40), (30, 60), (40, 80)]);
        assert_eq!(
            (
                path_visible(5, 0),
                path_visible(5, 650),
                path_visible(5, 1500),
                path_visible(5, 1800)
            ),
            (0, 2, 5, 0)
        );
    }
}
