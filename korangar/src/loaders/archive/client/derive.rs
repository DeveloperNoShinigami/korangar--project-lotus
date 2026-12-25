//! Files that are not a plain file of the client: made from client files, or drawn like the exe draws them.

use std::fmt::Write;

use encoding_rs::EUC_KR;
use serde::Deserialize;

use crate::interface::skin::bitmap_font::glyph;

#[derive(Debug, Clone, Deserialize)]
pub(crate) enum Make {
    /// The source followed by Korangar's own lines.
    Appended(String),
    /// `data\iteminfo_en.txt` from `System\itemInfo_EN.lua`.
    ItemInfo,
    /// The ids with `costume = true` of `System\itemInfo_EN.lua`.
    CostumeIds,
    /// `data\skillname_en.txt` from `skillinfolist.lub`.
    SkillNames,
    /// An ESC menu button (`esc_01?.bmp`) without its label.
    BlankButton,
    /// The tab column of the inventory with this tab selected.
    InventoryTab(usize),
    /// The tab row of the equipment window with this tab selected.
    EquipTabs(usize),
    /// The footer of the equipment window with its two buttons (`btn_e_change_a.bmp`, `btn_e_off_a.bmp`).
    EquipFooter,
}

pub(crate) fn make(make: &Make, mut sources: Vec<Vec<u8>>) -> Option<Vec<u8>> {
    match make {
        Make::Appended(lines) => {
            let mut bytes = sources.pop()?;
            bytes.extend(lines.as_bytes());
            Some(bytes)
        }
        Make::ItemInfo => Some(item_info(&sources.pop()?)),
        Make::CostumeIds => Some(costume_ids(&sources.pop()?)),
        Make::SkillNames => Some(skill_names(&sources.pop()?)),
        Make::BlankButton => blank_button(sources.pop()?),
        Make::InventoryTab(selected) => Some(inventory_tab(*selected)),
        Make::EquipTabs(selected) => equip_tabs(*selected),
        Make::EquipFooter => equip_footer(&sources),
    }
}

/// CP949 text of a Lua string literal. A byte that starts no character becomes U+FFFD on its own (the client files
/// hold a few broken strings; `encoding_rs` would take the following byte with it).
fn text(raw: &[u8]) -> String {
    let mut result = String::with_capacity(raw.len() * 3 / 2);
    let mut rest = raw;
    while let Some(&lead) = rest.first() {
        let pair = rest
            .get(..2)
            .filter(|_| lead >= 0x81)
            .and_then(|pair| EUC_KR.decode_without_bom_handling_and_without_replacement(pair));
        match pair {
            Some(character) if character.chars().count() == 1 => {
                result.push_str(&character);
                rest = &rest[2..];
            }
            _ => {
                result.push(if lead < 0x80 { char::from(lead) } else { char::REPLACEMENT_CHARACTER });
                rest = &rest[1..];
            }
        }
    }
    result.replace("\\\"", "\"").replace("\\\\", "\\")
}

/// The source without its Lua comments (whole lines, and trailing ones after `,` `;` `{` without a quote).
fn without_comments(source: &[u8]) -> Vec<u8> {
    let mut result = Vec::with_capacity(source.len());
    for line in source.split_inclusive(|&byte| byte == b'\n') {
        let end = line.len() - line.iter().rev().take_while(|&&byte| byte == b'\r' || byte == b'\n').count();
        let (body, newline) = line.split_at(end);
        let start = body.iter().take_while(|&&byte| byte == b' ' || byte == b'\t').count();
        let comment = if body[start..].starts_with(b"--") {
            Some(0)
        } else if newline.ends_with(b"\n") {
            // The last `,;{` that is followed by blanks and `--` with no quote behind it.
            (0..body.len()).find_map(|at| {
                if !matches!(body[at], b',' | b';' | b'{') {
                    return None;
                }
                let rest = &body[at + 1..];
                let blanks = rest.iter().take_while(|&&byte| byte == b' ' || byte == b'\t').count();
                (rest[blanks..].starts_with(b"--") && !rest[blanks..].contains(&b'"')).then_some(at + 1)
            })
        } else {
            None
        };
        result.extend_from_slice(&body[..comment.unwrap_or(body.len())]);
        result.extend_from_slice(newline);
    }
    result
}

fn skip_blanks(data: &[u8], mut at: usize) -> usize {
    while data.get(at).is_some_and(|byte| byte.is_ascii_whitespace()) {
        at += 1;
    }
    at
}

/// The offsets behind `key =` for every whole-word `key` of `body`.
fn assignments<'a>(body: &'a [u8], key: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
    let word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    body.windows(key.len()).enumerate().filter_map(move |(start, window)| {
        if window != key || (start > 0 && word(body[start - 1])) {
            return None;
        }
        let equals = skip_blanks(body, start + key.len());
        (body.get(equals) == Some(&b'=')).then(|| skip_blanks(body, equals + 1))
    })
}

/// The content of the string literal at `at` and the offset behind it; a line break ends no literal when `multiline`.
fn literal(body: &[u8], at: usize, multiline: bool) -> Option<(&[u8], usize)> {
    if body.get(at) != Some(&b'"') {
        return None;
    }
    let line_break = |byte: u8| byte == b'\r' || byte == b'\n';
    let mut end = at + 1;
    loop {
        match *body.get(end)? {
            b'"' => return Some((&body[at + 1..end], end + 1)),
            b'\\' if *body.get(end + 1)? != b'\n' => end += 2,
            b'\\' => return None,
            byte if !multiline && line_break(byte) => return None,
            _ => end += 1,
        }
    }
}

fn field(body: &[u8], key: &[u8]) -> String {
    assignments(body, key)
        .find_map(|at| literal(body, at, false))
        .map(|(raw, _)| text(raw))
        .unwrap_or_default()
}

/// The strings of the first `key = { "..", ".." }`.
fn lines(body: &[u8], key: &[u8]) -> Vec<String> {
    let table = |at: usize| -> Option<Vec<String>> {
        if body.get(at) != Some(&b'{') {
            return None;
        }
        let mut at = skip_blanks(body, at + 1);
        let mut result = Vec::new();
        while let Some((raw, end)) = literal(body, at, true) {
            if !raw.contains(&b'\r') && !raw.contains(&b'\n') {
                result.push(text(raw));
            }
            at = skip_blanks(body, end);
            if matches!(body.get(at), Some(b',' | b';')) {
                at = skip_blanks(body, at + 1);
            }
        }
        (body.get(at) == Some(&b'}')).then_some(result)
    };
    assignments(body, key).find_map(table).unwrap_or_default()
}

fn number(body: &[u8], key: &[u8]) -> String {
    assignments(body, key)
        .find_map(|at| {
            let digits: String = body[at..]
                .iter()
                .take_while(|byte| byte.is_ascii_digit())
                .map(|&byte| char::from(byte))
                .collect();
            (!digits.is_empty()).then_some(digits)
        })
        .unwrap_or_else(|| "0".to_owned())
}

/// Every `[id] = {` at the start of a line with the bytes up to the next one.
fn item_rows(data: &[u8]) -> Vec<(u32, &[u8])> {
    let mut heads = Vec::new();
    for (newline, _) in data.iter().enumerate().filter(|&(_, &byte)| byte == b'\n') {
        let mut at = newline + 1;
        while matches!(data.get(at), Some(b' ' | b'\t')) {
            at += 1;
        }
        if data.get(at) != Some(&b'[') {
            continue;
        }
        let digits = data[at + 1..].iter().take_while(|byte| byte.is_ascii_digit()).count();
        let close = at + 1 + digits;
        if digits == 0 || !data[close..].starts_with(b"] = {") {
            continue;
        }
        if let Some(id) = std::str::from_utf8(&data[at + 1..close]).ok().and_then(|id| id.parse().ok()) {
            heads.push((id, newline, close + 5));
        }
    }
    heads
        .iter()
        .enumerate()
        .map(|(index, &(id, _, body))| (id, &data[body..heads.get(index + 1).map_or(data.len(), |next| next.1)]))
        .collect()
}

/// Per item (file order): `#id`, `n=`/`N=` unidentified/identified display name, `r=`/`R=` resource name, `S=` slot
/// count, `C=` class number, `d=`/`D=` description lines (read by `ItemInfo`, library/item_info.rs).
fn item_info(source: &[u8]) -> Vec<u8> {
    let data = without_comments(source);
    let mut result = String::new();
    for (id, body) in item_rows(&data) {
        let _ = writeln!(result, "#{id}\nn={}", field(body, b"unidentifiedDisplayName"));
        for line in lines(body, b"unidentifiedDescriptionName") {
            let _ = writeln!(result, "d={line}");
        }
        let _ = writeln!(result, "N={}", field(body, b"identifiedDisplayName"));
        for line in lines(body, b"identifiedDescriptionName") {
            let _ = writeln!(result, "D={line}");
        }
        let _ = writeln!(
            result,
            "r={}\nR={}\nS={}\nC={}",
            field(body, b"unidentifiedResourceName"),
            field(body, b"identifiedResourceName"),
            number(body, b"slotCount"),
            number(body, b"ClassNum")
        );
    }
    result.into_bytes()
}

fn costume_ids(source: &[u8]) -> Vec<u8> {
    let data = without_comments(source);
    let mut ids: Vec<u32> = item_rows(&data)
        .into_iter()
        .filter(|(_, body)| assignments(body, b"costume").any(|at| body[at..].starts_with(b"true")))
        .map(|(id, _)| id)
        .collect();
    ids.sort_unstable();
    ids.dedup();

    let mut result = "# Item ids with `costume = true` in System/itemInfo_EN.lua (kro_c1.exe AddItemIsCostume 0x66B0C0, \
                      read by 0x669E00).\r\n"
        .to_owned();
    for id in ids {
        let _ = write!(result, "{id}\r\n");
    }
    result.into_bytes()
}

/// `SKID=SkillName` for every `[SKID.x] = {` of `SKILL_INFO_LIST`, in file order.
fn skill_names(source: &[u8]) -> Vec<u8> {
    const HEAD: &[u8] = b"[SKID.";
    let mut result = "# English skill names of the 2022 client: SkillName of data\\luafiles514\\lua files\\skillinfoz\\skillinfolist.lub\r\n\
                      # (client data folder), one SKID=name per line. Read by SkillListInformation over the Korean GRF names.\r\n"
        .to_owned();
    let heads: Vec<usize> = (0..source.len()).filter(|&at| source[at..].starts_with(HEAD)).collect();
    for (index, &head) in heads.iter().enumerate() {
        let entry = &source[head + HEAD.len()..heads.get(index + 1).copied().unwrap_or(source.len())];
        let Some(end) = entry.iter().position(|&byte| byte == b']') else {
            continue;
        };
        // Only the table keys: `[SKID.x] = {`, not the `[SKID.x] = 1` rows of requirement lists.
        let equals = skip_blanks(entry, end + 1);
        if entry.get(equals) != Some(&b'=') || entry.get(skip_blanks(entry, equals + 1)) != Some(&b'{') {
            continue;
        }
        if let Some((name, _)) = assignments(entry, b"SkillName").find_map(|at| literal(entry, at, false)) {
            let _ = write!(result, "{}={}\r\n", String::from_utf8_lossy(&entry[..end]), text(name));
        }
    }
    result.into_bytes()
}

/// The label area (x 8..=212) of every row takes the colour left of it. The 221 x 20 button is an 8 bit BMP.
fn blank_button(mut bytes: Vec<u8>) -> Option<Vec<u8>> {
    const PIXELS: usize = 54 + 256 * 4;
    const STRIDE: usize = 224;
    if bytes.len() != PIXELS + 20 * STRIDE || u16::from_le_bytes([bytes[28], bytes[29]]) != 8 {
        return None;
    }
    // The resolution and colour counts of the file Korangar has always loaded.
    for (at, value) in [(38, 3780u32), (42, 3780), (46, 256), (50, 256)] {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    for row in bytes[PIXELS..].chunks_exact_mut(STRIDE) {
        let colour = row[7];
        row[8..213].fill(colour);
    }
    Some(bytes)
}

/// A 24 bit drawing surface.
struct Surface {
    width: usize,
    height: usize,
    pixels: Vec<[u8; 3]>,
}

const BLACK: [u8; 3] = [0; 3];
const WHITE: [u8; 3] = [255; 3];
const STRIPE: [u8; 3] = [247; 3];
const GRAY: [u8; 3] = [198; 3];
const EDGE: [u8; 3] = [206; 3];

impl Surface {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![WHITE; width * height],
        }
    }

    fn put(&mut self, x: usize, y: usize, colour: [u8; 3]) {
        if x < self.width && y < self.height {
            self.pixels[y * self.width + x] = colour;
        }
    }

    /// Black text of the UI font (the cell starts at `x`, `y`).
    fn text(&mut self, mut x: usize, y: usize, text: &str) {
        for glyph in text.chars().filter_map(|character| glyph(character, 9, false)) {
            for (row, bits) in glyph.rows.iter().enumerate() {
                for column in (0..16).filter(|column| bits >> column & 1 != 0) {
                    self.put(x + column, y + row, BLACK);
                }
            }
            x += usize::from(glyph.advance);
        }
    }

    fn bmp(&self) -> Vec<u8> {
        let stride = (self.width * 3).div_ceil(4) * 4;
        let size = stride * self.height;
        let mut bytes = b"BM".to_vec();
        for value in [54 + size, 0, 54, 40, self.width, self.height] {
            bytes.extend((value as u32).to_le_bytes());
        }
        bytes.extend([1, 0, 24, 0]);
        for value in [0, size, 3780, 3780, 0, 0] {
            bytes.extend((value as u32).to_le_bytes());
        }
        for row in self.pixels.chunks_exact(self.width).rev() {
            let start = bytes.len();
            bytes.extend(row.iter().flat_map(|[red, green, blue]| [*blue, *green, *red]));
            bytes.resize(start + stride, 0);
        }
        bytes
    }
}

/// The Use / Eqp / Etc / Fav column at the left of the inventory: striped, one white (Fav: blue) tab per 45 rows.
fn inventory_tab(selected: usize) -> Vec<u8> {
    const BLUE: [u8; 3] = [206, 222, 255];
    const TABS: [(usize, usize); 4] = [(1, 45), (46, 90), (91, 135), (136, 180)];
    /// Tab, letter, cell position when the tab is not selected.
    const LETTERS: [(usize, &str, usize, usize); 12] = [
        (0, "U", 6, 6),
        (0, "s", 7, 18),
        (0, "e", 6, 30),
        (1, "E", 6, 51),
        (1, "q", 6, 63),
        (1, "p", 6, 75),
        (2, "E", 6, 96),
        (2, "t", 7, 108),
        (2, "c", 6, 120),
        (3, "F", 6, 141),
        (3, "a", 6, 153),
        (3, "v", 6, 165),
    ];
    let stripe = |y: usize| if y % 4 < 2 { STRIPE } else { WHITE };

    let mut surface = Surface::new(20, 181);
    for y in 0..surface.height {
        for x in 0..surface.width {
            surface.put(x, y, if x < 19 { stripe(y) } else { GRAY });
        }
    }
    for (tab, &(top, bottom)) in TABS.iter().enumerate() {
        let fill = if tab == 3 { BLUE } else { WHITE };
        let is_selected = tab == selected;
        let left = if is_selected { 2 } else { 3 };
        for y in top..=bottom {
            for x in left..surface.width {
                surface.put(x, y, fill);
            }
            if y == top {
                (4..surface.width).for_each(|x| surface.put(x, y, GRAY));
            } else if y == top + 1 || y == bottom {
                surface.put(left + 1, y, GRAY);
                (1..=left).for_each(|x| surface.put(x, y, stripe(y)));
            } else {
                surface.put(left, y, GRAY);
            }
            if y > top {
                surface.put(19, y, if is_selected { fill } else { GRAY });
            }
        }
    }
    for (tab, letter, x, y) in LETTERS {
        surface.text(x - usize::from(tab == selected), y, letter);
    }
    surface.bmp()
}

/// The General / Costume / Title row of the equipment window. Rows are runs of `G` (line), `.` (white) and `g` (window
/// edge); only the rows 0, 1, 2 and 17 depend on the selected tab.
fn equip_tabs(selected: usize) -> Option<Vec<u8>> {
    const ROWS: [[&str; 4]; 3] = [
        [
            "g1 .1 G52 .225 g1",
            "g1 G1 .52 G1 .2 G52 .3 G52 .115 g1",
            "G1 .54 G2 .52 G1 .1 G1 .52 G1 .114 g1",
            "G1 .54 G225",
        ],
        [
            "g1 .56 G52 .170 g1",
            "g1 .1 G52 .2 G1 .52 G1 .2 G52 .115 g1",
            "G2 .52 G2 .54 G2 .52 G1 .114 g1",
            "G56 .54 G170",
        ],
        [
            "g1 .111 G52 .115 g1",
            "g1 .1 G52 .3 G52 .2 G1 .52 G1 .114 g1",
            "G2 .52 G1 .1 G1 .52 G2 .54 G1 .113 g1",
            "G111 .54 G115",
        ],
    ];
    let [first, second, third, base] = ROWS.get(selected)?;

    let mut surface = Surface::new(280, 20);
    for y in 0..surface.height {
        let row = match y {
            0 => first,
            1 => second,
            2 => third,
            17 => base,
            18 | 19 => "g1 .278 g1",
            _ => "G1 .54 G1 .54 G1 .54 G1 .113 g1",
        };
        let mut x = 0;
        for run in row.split(' ') {
            let colour = match &run[..1] {
                "G" => GRAY,
                "g" => EDGE,
                _ => WHITE,
            };
            for _ in 0..run[1..].parse().unwrap_or(0) {
                surface.put(x, y, colour);
                x += 1;
            }
        }
    }
    surface.text(13, 3, "General");
    surface.text(65, 4, "Costume");
    surface.text(130, 4, "Title");
    Some(surface.bmp())
}

/// The striped footer with the swap and take-off buttons, in the 5 bits per channel of the original's surfaces.
fn equip_footer(sources: &[Vec<u8>]) -> Option<Vec<u8>> {
    let mut surface = Surface::new(280, 21);
    for y in 0..surface.height {
        for x in 0..surface.width {
            let colour = if y == 0 || x == 0 || x == 279 {
                GRAY
            } else if (y - 1) % 4 < 2 {
                WHITE
            } else {
                STRIPE
            };
            surface.put(x, y, colour);
        }
    }
    for (source, left) in sources.iter().zip([193, 235]) {
        let button = image::load_from_memory(source).ok()?.to_rgb8();
        for (x, y, pixel) in button.enumerate_pixels() {
            if pixel.0 != [255, 0, 255] {
                surface.put(left + x as usize, 1 + y as usize, pixel.0.map(|channel| (channel & 0xF8) | (channel >> 5)));
            }
        }
    }
    Some(surface.bmp())
}

#[cfg(test)]
mod tests {
    /// The bytes `gen-iteminfo-en.py` (Python's CP949 codec) makes of a broken string.
    #[test]
    fn a_broken_byte_takes_no_neighbour_with_it() {
        assert_eq!(super::text(b"a\xff\xb0\xa1\\\"b\xb0"), "a\u{FFFD}\u{AC00}\"b\u{FFFD}");
    }
}
