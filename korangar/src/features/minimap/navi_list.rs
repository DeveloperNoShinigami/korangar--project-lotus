//! The lists of window 0xCB (CNavigation 0x111DEF8): the search 0x688270 / 0x6776C0, the grouping 0x689AC0, the group
//! rows 0x5119D0, the entry rows 0x5116C0, the info rows 0x68BBE0 / 0x688510 and the share text 0x511DC0.

use super::data::NaviTables;

/// The object of a record (CNavi_Object pointer +4): a Navi_Map name, or an index into the npc / mob / link rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum NaviObject {
    #[default]
    None,
    Map(String),
    Npc(usize),
    Mob(usize),
    Link(usize),
}

/// A search record (0x10F0, stride 0x28): type 0 file cell / 1 map / 2 npc / 3 mob / 6 hop, object, x, y, name.
#[derive(Clone, Debug, PartialEq)]
pub struct NaviRecord {
    pub kind: i32,
    pub object: NaviObject,
    pub x: i32,
    pub y: i32,
    pub name: String,
}

impl NaviRecord {
    /// {-1, 0, -1, -1, ""} (0x683410 out of range, 0x683C00 / 0x683EE0 resets).
    pub fn empty() -> Self {
        Self {
            kind: -1,
            object: NaviObject::None,
            x: -1,
            y: -1,
            name: String::new(),
        }
    }

    /// The rsw name of the record's map (vfunc +0x20 -> 0x67CB10), "" without an object.
    pub fn map<'a>(&'a self, tables: &'a NaviTables) -> &'a str {
        match &self.object {
            NaviObject::None => "",
            NaviObject::Map(map) => map,
            NaviObject::Npc(index) => tables.npcs.get(*index).map_or("", |npc| &npc.map),
            NaviObject::Mob(index) => tables.mobs.get(*index).map_or("", |mob| &mob.map),
            NaviObject::Link(index) => tables.links.get(*index).map_or("", |link| &link.map),
        }
    }

    /// The object name (vfunc +0x14): the npc / mob / link name, the rsw name of a map.
    pub fn object_name<'a>(&'a self, tables: &'a NaviTables) -> &'a str {
        match &self.object {
            NaviObject::Npc(index) => tables.npcs.get(*index).map_or("", |npc| &npc.name),
            NaviObject::Mob(index) => tables.mobs.get(*index).map_or("", |mob| &mob.name),
            NaviObject::Link(index) => tables.links.get(*index).map_or("", |link| &link.name),
            _ => self.map(tables),
        }
    }
}

/// The search text strings: MSI 2322 "$$", 2323 "$$lv", 2324 "~", 2325 "$$all".
pub struct QueryWords<'a> {
    pub prefix: &'a str,
    pub level: &'a str,
    pub range: &'a str,
    pub all: &'a str,
}


/// 0x677C90: the query type from the first token: 1 a word search, 3 "$$lv a~b" (tokens become [a, b]), 2 "$$all",
/// 4 "$$DB", 0 any other "$$" word or a malformed level range.
// ponytail: "$$all" / "$$DB" are compared whole and "$$lv" as a prefix of the first token; the exact compare calls of
// 0x677C90 are not listed in the trace.
pub fn query_type(tokens: &mut Vec<String>, words: &QueryWords) -> u8 {
    let first = tokens[0].clone();
    if !first.starts_with(words.prefix) {
        return 1;
    }
    if let Some(rest) = first.strip_prefix(words.level) {
        let (low, high) = match rest.split_once(words.range) {
            Some((low, "")) => (atoi(low), 199),
            Some((low, high)) => (atoi(low), atoi(high)),
            None => (atoi(rest), atoi(rest)),
        };
        if 1 <= low && low <= high && high <= 200 {
            *tokens = vec![low.to_string(), high.to_string()];
            return 3;
        }
        return 0;
    }
    match first.as_str() {
        text if text == words.all => 2,
        "$$DB" => 4,
        _ => 0,
    }
}

/// StrStrIW for every token (AND), case-insensitive.
fn contains_all(haystack: &str, tokens: &[String]) -> bool {
    let haystack = haystack.to_lowercase();
    tokens.iter().all(|token| haystack.contains(&token.to_lowercase()))
}

/// 0x6776C0 with filter 0 and the sort 0x67BAE0: the records of `text`, None without a token (the old records stay).
pub fn search(tables: &NaviTables, text: &str, words: &QueryWords) -> Option<Vec<NaviRecord>> {
    let mut tokens: Vec<String> = text.split(' ').filter(|token| !token.is_empty()).map(str::to_owned).collect();
    if tokens.is_empty() {
        return None;
    }
    let kind = query_type(&mut tokens, words);
    let mut records = Vec::new();
    let mob = |index: usize, x: i32, y: i32| NaviRecord {
        kind: 3,
        object: NaviObject::Mob(index),
        x,
        y,
        name: tables.mobs[index].name.clone(),
    };
    let npc = |index: usize| NaviRecord {
        kind: 2,
        object: NaviObject::Npc(index),
        x: i32::from(tables.npcs[index].x),
        y: i32::from(tables.npcs[index].y),
        name: tables.npcs[index].name.clone(),
    };
    let map_record = |map: &str| NaviRecord {
        kind: 1,
        object: NaviObject::Map(map.to_owned()),
        x: -1,
        y: -1,
        name: map.to_owned(),
    };
    let mobs_of = |map: &str| (0..tables.mobs.len()).filter(|&index| tables.mobs[index].map == map).collect::<Vec<_>>().into_iter();
    let npcs_of = |map: &str| (0..tables.npcs.len()).filter(|&index| tables.npcs[index].map == map).collect::<Vec<_>>().into_iter();
    for map in &tables.map_rows {
        match kind {
            // 0x67CC70: the map (no "_in"), its npcs, its mobs.
            2 => {
                if !map.contains("_in") {
                    records.push(map_record(map));
                }
                records.extend(npcs_of(map).map(npc));
                records.extend(mobs_of(map).map(|index| mob(index, tables.mobs[index].level as i32, tables.mobs[index].info as i32)));
            }
            // 0x67CF20: mobs with a <= level <= b.
            3 => {
                let (low, high) = (atoi(&tokens[0]), atoi(&tokens[1]));
                records.extend(
                    mobs_of(map)
                        .filter(|&index| (low..=high).contains(&i64::from(tables.mobs[index].level)))
                        .map(|index| mob(index, tables.mobs[index].level as i32, tables.mobs[index].info as i32)),
                );
            }
            // 0x67DCF0: mobs whose column 6 equals the second token.
            4 if tokens.len() == 2 => records.extend(
                mobs_of(map)
                    .filter(|&index| tables.mobs[index].sprite == tokens[1])
                    .map(|index| mob(index, tables.mobs[index].level as i32, tables.mobs[index].info as i32)),
            ),
            4 => {}
            // 0x67CC20: the map (0x67D0B0, "_in" maps skipped except gl_in01) with all its mobs at (-1000, -1000), then
            // the mobs (0x67D6E0) and npcs (0x67DEB0) whose names hold every token.
            _ => {
                let display = tables.maps.get(map).map_or("", |entry| entry.display.as_str());
                if (!map.contains("_in") || map == "gl_in01") && contains_all(&format!("{map} {display} "), &tokens) {
                    records.push(map_record(map));
                    records.extend(mobs_of(map).map(|index| mob(index, -1000, -1000)));
                }
                records.extend(
                    mobs_of(map)
                        .filter(|&index| contains_all(&tables.mobs[index].name, &tokens))
                        .map(|index| mob(index, tables.mobs[index].level as i32, tables.mobs[index].info as i32)),
                );
                records.extend(npcs_of(map).filter(|&index| contains_all(&tables.npcs[index].name, &tokens)).map(npc));
            }
        }
    }
    // 0x67BAE0: strcmp(a, b) > 0 first (descending).
    // ponytail: a stable sort on UTF-8 bytes; the exe's std::sort is unstable and compares CP949 bytes.
    records.sort_by(|a, b| b.name.as_bytes().cmp(a.name.as_bytes()));
    Some(records)
}

/// 0x689AC0 with 0x682F80: the record groups of combo `combo` (0 All, 1 Map, 2 Npc, 3 Mob).
pub fn group(tables: &NaviTables, records: &[NaviRecord], combo: usize) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    if combo <= 1 {
        groups.extend(records.iter().enumerate().filter(|(_, record)| record.kind == 1).map(|(index, _)| vec![index]));
    }
    for (index, record) in records.iter().enumerate() {
        if record.kind == 1 || (combo != 0 && record.kind != combo as i32) {
            continue;
        }
        let key = groups.iter().position(|group| {
            let first = &records[group[0]];
            match (record.x, record.y) {
                (-1000, -1000) if record.kind == 3 => first.kind == 1 && first.map(tables) == record.map(tables),
                _ => first.kind == record.kind && first.object_name(tables) == record.object_name(tables),
            }
        });
        match key {
            Some(key) => groups[key].push(index),
            None => groups.push(vec![index]),
        }
    }
    groups
}

/// 0x688270 after the grouping: with two groups or more, the first group whose first record is named exactly `text`
/// becomes group 0.
pub fn promote_exact(records: &[NaviRecord], groups: &mut [Vec<usize>], text: &str) {
    if groups.len() >= 2
        && let Some(index) = groups.iter().position(|group| records[group[0]].name == text)
    {
        groups.swap(0, index);
    }
}

/// 0x5119D0 / 0x50F740: one row "[%d]%s" per group (size, name of its first record) and its icon type.
pub fn group_rows(tables: &NaviTables, records: &[NaviRecord], groups: &[Vec<usize>]) -> Vec<(String, i32)> {
    groups
        .iter()
        .map(|group| {
            let first = &records[group[0]];
            let name = match first.kind {
                2 | 3 => first.object_name(tables),
                0 if !first.name.is_empty() => &first.name,
                _ => first.map(tables),
            };
            (format!("[{}]{}", group.len(), name), first.kind)
        })
        .collect()
}

/// 0x50FAE0: the density MSI of a map's mob count (column 4 >> 16), None for 0.
pub fn density(count: u32) -> Option<u32> {
    match count {
        0 => None,
        1..=4 => Some(2453),
        5..=19 => Some(2452),
        20..=49 => Some(2451),
        50..=99 => Some(2450),
        _ => Some(2449),
    }
}

/// 0x5116C0: the entry rows of a group (the mob name or the map with its density, the npc map and cell, the map display
/// name, a file cell " [x,y]") and their icon types.
pub fn entry_rows(tables: &NaviTables, records: &[NaviRecord], group: &[usize], text: impl Fn(u32) -> String) -> Vec<(String, i32)> {
    let suffix = |index: usize| {
        density(tables.mobs[index].packed >> 16).map_or_else(String::new, |message| format!(" ({})", text(message)))
    };
    group
        .iter()
        .map(|&index| {
            let record = &records[index];
            let row = match (&record.object, record.x, record.y) {
                (NaviObject::Mob(mob), -1000, -1000) => format!("{}{}", tables.mobs[*mob].name, suffix(*mob)),
                (NaviObject::Npc(npc), ..) => {
                    let npc = &tables.npcs[*npc];
                    format!("{} [{},{}]", npc.map, npc.x, npc.y)
                }
                (NaviObject::Mob(mob), ..) => format!("{}{}", tables.mobs[*mob].map, suffix(*mob)),
                _ => {
                    let map = record.map(tables);
                    let display = tables.maps.get(map).map_or_else(String::new, |entry| entry.display.clone());
                    match record.kind {
                        0 => format!("{display} [{},{}]", record.x, record.y),
                        _ => display,
                    }
                }
            };
            (row, record.kind)
        })
        .collect()
}

/// One info row of the list mode (0x111F1A0, stride 0x2C): drawn while `mode` equals [0x111F17C]; shadow at (x + 1,
/// y + 1), then the text, size 12. Colours are the exe's 0xRRGGBB values.
#[derive(Clone, Debug, PartialEq)]
pub struct InfoRow {
    pub mode: u8,
    pub x: f32,
    pub y: f32,
    pub text: String,
    pub shadow: u32,
    pub color: u32,
}

const SHADOW: u32 = 0xDCDCDC;
const TEXT: u32 = 0xCB6B54;

/// 0x688510: "[" + name in rows of 11 wide characters at (141, 46 + 14 i), n / 12 + 1 rows (the rest is dropped), "]"
/// after the last row.
pub fn title_rows(mode: u8, name: &str) -> Vec<InfoRow> {
    let text: Vec<char> = std::iter::once('[').chain(name.chars()).collect();
    let rows = text.len() / 12 + 1;
    (0..rows)
        .map(|row| {
            let mut line: String = text.iter().skip(11 * row).take(11).collect();
            if row + 1 == rows {
                line.push(']');
            }
            InfoRow {
                mode,
                x: 141.0,
                y: 46.0 + 14.0 * row as f32,
                text: line,
                shadow: SHADOW,
                color: TEXT,
            }
        })
        .collect()
}

/// 0x68BBE0: the info rows of the selection.
pub fn info_rows(tables: &NaviTables, record: &NaviRecord, text: impl Fn(u32) -> String) -> Vec<InfoRow> {
    let row = |mode: u8, y: f32, line: String| InfoRow {
        mode,
        x: 142.0,
        y,
        text: line,
        shadow: SHADOW,
        color: TEXT,
    };
    match (&record.object, record.kind) {
        (NaviObject::Map(map), 1) => title_rows(1, tables.maps.get(map).map_or("", |entry| entry.display.as_str())),
        (NaviObject::Npc(index), 2) => {
            let npc = &tables.npcs[*index];
            let mut rows = title_rows(2, &npc.name);
            rows.push(row(2, 149.0, format!("( {} {} )", npc.x, npc.y)));
            rows
        }
        (NaviObject::Mob(index), 3) => {
            let mob = &tables.mobs[*index];
            let mut rows = title_rows(2, &mob.name);
            rows.push(row(2, 77.0, format!("Lv. {}", mob.level)));
            let element = (mob.info >> 16) & 0xFF;
            let element_text = match element % 10 {
                kind @ 1..=9 => text(2262 + kind),
                _ => text(2272),
            };
            rows.push(row(2, 93.0, element_text.replacen("%d", &(element / 20).to_string(), 1)));
            let race = match mob.info & 0xFF {
                race @ 1..=9 => 2275 + race,
                _ => 2285,
            };
            rows.push(row(2, 109.0, text(race)));
            let size = match mob.info & 0xFF00 {
                0x100 => 2273,
                0x200 => 2274,
                _ => 2275,
            };
            rows.push(row(2, 125.0, text(size)));
            if mob.kind == 301 {
                rows.push(InfoRow {
                    shadow: 0xC8C8C8,
                    color: 0xFF,
                    ..row(2, 149.0, text(2230))
                });
            }
            rows
        }
        (_, 0) => {
            let mut rows = title_rows(1, record.map(tables));
            rows.push(row(1, 149.0, format!("( {} {} )", record.x, record.y)));
            rows
        }
        _ => Vec::new(),
    }
}

/// 0x511270 / 0x6813F0: a Navigationdata file, per line (fgets) the strtok tokens ("\t ,\t\n", so a '\r' stays in the
/// last token): the map (exact, case-sensitive, 0x677400), "x/y" (0x681800: atoi of both halves of the first '/',
/// each 0 ..= 500, else the line is skipped) and the name built from " " + each further token (a leading space). A line
/// needs two tokens; each line is a type 0 record.
pub fn parse_navidata(tables: &NaviTables, text: &str) -> Vec<NaviRecord> {
    text.split('\n')
        .filter_map(|line| {
            let mut tokens = line.split(['\t', ' ', ',']).filter(|token| !token.is_empty());
            let map = tokens.next()?;
            let (x, y) = tokens.next()?.split_once('/')?;
            let cell = |value: &str| u32::try_from(atoi(value)).ok().filter(|&value| value <= 500).map(|value| value as i32);
            let (x, y) = (cell(x)?, cell(y)?);
            let name: String = tokens.map(|token| format!(" {token}")).collect();
            tables.maps.contains_key(map).then(|| NaviRecord {
                kind: 0,
                object: NaviObject::Map(map.to_owned()),
                x,
                y,
                name,
            })
        })
        .collect()
}

/// C atoi: leading blanks, a sign and the digits up to the first other character (0 without digits).
pub(crate) fn atoi(text: &str) -> i64 {
    let text = text.trim_start();
    let (sign, digits) = match text.as_bytes().first() {
        Some(b'-') => (-1, &text[1..]),
        Some(b'+') => (1, &text[1..]),
        _ => (1, text),
    };
    let digits: String = digits.chars().take_while(char::is_ascii_digit).take(18).collect();
    sign * digits.parse::<i64>().unwrap_or(0)
}

/// 0xAEE3A0: base 62 (0-9 a-z A-Z), most significant digit first, at least two digits.
pub fn base62(value: u32) -> String {
    const DIGITS: &[u8; 62] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let mut value = value;
    let mut digits = vec![DIGITS[(value % 62) as usize]];
    value /= 62;
    while value >= 62 {
        digits.push(DIGITS[(value % 62) as usize]);
        value /= 62;
    }
    digits.push(DIGITS[value as usize]);
    digits.reverse();
    String::from_utf8(digits).unwrap_or_default()
}

/// 0x511DC0: "<NAVIL>" + rsw + b62(x) + b62(y) + "</NAVIL>", a negative coordinate as 1000.
pub fn share_text(map: &str, x: i32, y: i32) -> String {
    let coordinate = |value: i32| base62(if value < 0 { 1000 } else { value as u32 });
    format!("<NAVIL>{map}{}{}</NAVIL>", coordinate(x), coordinate(y))
}

/// 0x50F320 in mode 2: the cell under (x, y) of the 266 px thumbnail at (3, 46) for a W x H map, None outside it.
pub fn share_cell((width, height): (u16, u16), (x, y): (f32, f32)) -> Option<(i32, i32)> {
    if !(3.0..=269.0).contains(&x) || !(46.0..=312.0).contains(&y) {
        return None;
    }
    let (width, height) = (i32::from(width), i32::from(height));
    let size = width.max(height) as f32;
    let scale = size / 265.0;
    let x_offset = if width < height { ((width - height).abs() as f32 * 0.5) as i32 } else { 0 };
    let y_offset = if width > height { ((width - height) as f32 * 0.5) as i32 } else { 0 };
    let cell_x = ((x - 3.0) * scale - x_offset as f32) as i32;
    let cell_y = (size - (y - 46.0) * scale - y_offset as f32) as i32;
    (cell_x >= 0 && cell_y >= 0 && cell_x <= width && cell_y <= height).then_some((cell_x, cell_y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::minimap::data::{NaviMap, NaviMob, NaviNpc};

    const WORDS: QueryWords = QueryWords {
        prefix: "$$",
        level: "$$lv",
        range: "~",
        all: "$$all",
    };

    fn tables() -> NaviTables {
        let mut tables = NaviTables::default();
        for (name, display) in [("prt_fild08", "Prontera Field"), ("prontera", "Prontera"), ("prt_in", "Inn")] {
            tables.map_rows.push(name.into());
            tables.maps.insert(name.into(), NaviMap {
                display: display.into(),
                kind: 5001,
                width: 400,
                height: 300,
            });
        }
        let mob = |map: &str, name: &str, level: u32, packed: u32, kind: u32| NaviMob {
            map: map.into(),
            id: 1,
            class: packed & 0xFFFF,
            kind,
            packed,
            name: name.into(),
            sprite: name.to_uppercase(),
            level,
            info: 0x0002_0107,
        };
        tables.mobs = vec![
            mob("prt_fild08", "Poring", 1, (60 << 16) | 1002, 300),
            mob("prt_fild08", "Lunatic", 3, (3 << 16) | 1063, 300),
            mob("prontera", "Poring", 1, 1002, 301),
        ];
        tables.npcs = vec![NaviNpc {
            map: "prontera".into(),
            id: 7,
            job: 117,
            name: "Kafra Poring".into(),
            x: 146,
            y: 89,
        }];
        tables
    }

    #[test]
    fn query_types() {
        let mut tokens = vec!["$$lv10~20".to_owned()];
        assert_eq!(query_type(&mut tokens, &WORDS), 3);
        assert_eq!(tokens, ["10", "20"]);
        let mut tokens = vec!["$$lv5".to_owned()];
        assert_eq!(query_type(&mut tokens, &WORDS), 3);
        assert_eq!(tokens, ["5", "5"]);
        let mut tokens = vec!["$$lv5~".to_owned()];
        assert_eq!(query_type(&mut tokens, &WORDS), 3);
        assert_eq!(tokens, ["5", "199"]);
        assert_eq!(query_type(&mut vec!["$$lv30~20".to_owned()], &WORDS), 0);
        assert_eq!(query_type(&mut vec!["$$all".to_owned()], &WORDS), 2);
        assert_eq!(query_type(&mut vec!["$$DB".to_owned(), "PORING".to_owned()], &WORDS), 4);
        assert_eq!(query_type(&mut vec!["$$x".to_owned()], &WORDS), 0);
        assert_eq!(query_type(&mut vec!["poring".to_owned()], &WORDS), 1);
    }

    #[test]
    fn word_search_groups_by_name() {
        let tables = tables();
        assert_eq!(search(&tables, "   ", &WORDS), None);
        let records = search(&tables, "PORING", &WORDS).unwrap();
        // two mobs and the npc, sorted by name descending
        let names: Vec<&str> = records.iter().map(|record| record.name.as_str()).collect();
        assert_eq!(names, ["Poring", "Poring", "Kafra Poring"]);
        let groups = group(&tables, &records, 0);
        assert_eq!(groups, vec![vec![0, 1], vec![2]]);
        assert_eq!(group_rows(&tables, &records, &groups), vec![("[2]Poring".to_owned(), 3), ("[1]Kafra Poring".to_owned(), 2)]);
        // combo Npc keeps the npc only
        assert_eq!(group(&tables, &records, 2), vec![vec![2]]);
        let text = |message: u32| format!("M{message}");
        assert_eq!(entry_rows(&tables, &records, &groups[0], text), vec![
            ("prt_fild08 (M2450)".to_owned(), 3),
            ("prontera".to_owned(), 3)
        ]);
        assert_eq!(entry_rows(&tables, &records, &groups[1], text), vec![("prontera [146,89]".to_owned(), 2)]);
    }

    #[test]
    fn map_search_takes_its_mobs() {
        let tables = tables();
        let records = search(&tables, "field prt", &WORDS).unwrap();
        assert_eq!(records[0].kind, 1);
        assert_eq!((records[1].x, records[1].y), (-1000, -1000));
        let groups = group(&tables, &records, 0);
        // the map group takes its (-1000, -1000) mobs
        assert_eq!(groups, vec![vec![0, 1, 2]]);
        let text = |message: u32| format!("M{message}");
        assert_eq!(entry_rows(&tables, &records, &groups[0], text)[1].0, "Poring (M2450)");
        // "_in" maps are skipped
        assert!(search(&tables, "inn", &WORDS).unwrap().is_empty());
        // level and $$all
        assert_eq!(search(&tables, "$$lv2~3", &WORDS).unwrap().len(), 1);
        assert_eq!(search(&tables, "$$all", &WORDS).unwrap().len(), 2 + 1 + 3);
        assert_eq!(search(&tables, "$$DB LUNATIC", &WORDS).unwrap().len(), 1);
    }

    #[test]
    fn exact_name_group_first() {
        let tables = tables();
        let records = search(&tables, "Poring", &WORDS).unwrap();
        let mut groups = vec![vec![2], vec![0, 1]];
        promote_exact(&records, &mut groups, "Kafra Poring");
        assert_eq!(groups, vec![vec![2], vec![0, 1]]);
        promote_exact(&records, &mut groups, "Poring");
        assert_eq!(groups, vec![vec![0, 1], vec![2]]);
    }

    #[test]
    fn info_rows_of_a_mob() {
        let tables = tables();
        let text = |message: u32| match message {
            2263 => "Water %d".to_owned(),
            other => format!("M{other}"),
        };
        let record = NaviRecord {
            kind: 3,
            object: NaviObject::Mob(2),
            x: 1,
            y: 0,
            name: "Poring".into(),
        };
        let rows = info_rows(&tables, &record, text);
        let lines: Vec<(f32, &str)> = rows.iter().map(|row| (row.y, row.text.as_str())).collect();
        // info 0x0002_0107: element 2 % 10 = earth (M2264), race 7 (M2282), size 0x100 medium (M2273), boss (301)
        assert_eq!(lines, [(46.0, "[Poring]"), (77.0, "Lv. 1"), (93.0, "M2264"), (109.0, "M2282"), (125.0, "M2273"), (149.0, "M2230")]);
        assert_eq!((rows[5].shadow, rows[5].color), (0xC8C8C8, 0xFF));
        // 0x688510: rows of 11, n / 12 + 1 rows
        let long = title_rows(1, "abcdefghijklmnopqrstu");
        assert_eq!(long.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(), ["[abcdefghij", "klmnopqrstu]"]);
        // 23 characters with "[": two rows, the 23rd is dropped
        assert_eq!(title_rows(1, "abcdefghijklmnopqrstuv").len(), 2);
        assert_eq!(title_rows(1, "abcdefghijklmnopqrstuv")[1].text, "klmnopqrstu]");
    }

    #[test]
    fn share_text_and_cell() {
        assert_eq!(base62(5), "05");
        assert_eq!(base62(500), "84");
        assert_eq!(base62(1000), "g8");
        assert_eq!(base62(3844), "100");
        assert_eq!(share_text("prontera", 150, -1), "<NAVIL>prontera2qg8</NAVIL>");
        // a 530 x 265 map: s = 2, the shorter axis offset (530 - 265) * 0.5 = 132
        // a 530 x 265 map: s = 2, yoff = int(265 * 0.5) = 132, cy = int(530 - (y - 46) s - 132)
        assert_eq!(share_cell((530, 265), (3.0, 146.0)), Some((0, 198)));
        assert_eq!(share_cell((530, 265), (3.0, 312.0)), None);
        assert_eq!(share_cell((530, 265), (269.0, 146.0)), None);
        assert_eq!(share_cell((530, 265), (2.0, 100.0)), None);
    }

    #[test]
    fn navidata_lines() {
        let tables = tables();
        let text = "prontera 150/180 Kafra\tShop\r\nPRONTERA 1/1 x\nprt_fild08,501/2\nprt_fild08 7/8\nprontera 3\nprontera 4/x9\n";
        let records = parse_navidata(&tables, text);
        let cells: Vec<(i32, i32, &str)> = records.iter().map(|record| (record.x, record.y, record.name.as_str())).collect();
        // the '\r' stays in the last token, the name starts with a space; case-sensitive maps, x / y <= 500, "x/y"
        // needed, atoi("x9") = 0
        assert_eq!(cells, [(150, 180, " Kafra Shop\r"), (7, 8, ""), (4, 0, "")]);
        assert!(records.iter().all(|record| record.kind == 0));
    }
}
