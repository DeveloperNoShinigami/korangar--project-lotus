//! Item names (shared slice, kro_c1.exe): 0x5802B0 composes the name a row draws (refine, card prefixes and postfixes,
//! named / forged creator, slot count), 0x92D4A0 picks its colour, the card map 0x115C604 and the name cache 0x8F1BE0
//! feed them. Used by the trade rows (0x579D00, [`row_pieces`]); the storage rows (0x579EF0 / 0x5AC240,
//! [`name_pieces`] + [`with_shadow`]) take the same composer.
//!
//! - `state.rs`: [`ItemNameState`] (`ClientState::item_name`): the msgstringtable lines and the creator names.
//! - `network.rs`: 0x0194 into the creator cache, 0x0369 for an unknown creator (once per id).

mod network;
mod state;

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, OnceLock};

use korangar_networking::{InventoryItem, InventoryItemDetails};
use ragnarok_packets::EquippableItemFlags;

#[allow(unused_imports)]
pub use self::state::{ItemNameState, ItemNameStatePathExt};
use crate::graphics::Color;
use crate::world::ResourceMetadata;

/// The card map 0x115C604 (filled by 0x92F0F0): every id of CardItemNameTable.txt (0x92F902),
/// Num2CardIllustNameTable.txt (0x92F98E), CardPrefixNameTable.txt (0x92FA29) and CardPostfixNameTable.txt (0x92FACA)
/// with its prefix (`+4`) and postfix (`+8`).
#[derive(Default)]
pub(crate) struct CardTable(HashMap<u32, (String, String)>);

static CARDS: OnceLock<CardTable> = OnceLock::new();

/// The fields of a table file as 0x508F90 (mode 0) cuts them: every `#` ends a field, empty ones included; `\r` and
/// `\n` start a new field and drop the text after the last `#`; a field that starts with `//` swallows the rest of
/// its line (0x50907F strncmp "//").
fn fields(text: &str) -> Vec<&str> {
    let mut fields = Vec::new();
    for line in text.split(['\r', '\n']) {
        let mut parts: Vec<&str> = line.split('#').collect();
        parts.pop();
        fields.extend(parts.into_iter().take_while(|part| !part.starts_with("//")));
    }
    fields
}

/// `atoi`: leading blanks, then the digits (0 when there are none).
fn atoi(field: &str) -> u32 {
    let field = field.trim_start();
    let end = field.find(|c: char| !c.is_ascii_digit()).unwrap_or(field.len());
    field[..end].parse().unwrap_or(0)
}

impl CardTable {
    /// 0x92F0F0: the card item table adds every field as an id (stride 4 at 0x92F984), the illustration table adds
    /// `id#file#` entries, the prefix table sets `+4` from `id#name#`, the postfix table (`id#`) moves that name to
    /// `+8` and leaves "" (0xD01882) as the prefix.
    pub(crate) fn parse(item: &str, illust: &str, prefix: &str, postfix: &str) -> Self {
        let mut map: HashMap<u32, (String, String)> = HashMap::new();
        let id = atoi;
        for field in fields(item) {
            map.entry(id(field)).or_default();
        }
        for pair in fields(illust).chunks(2) {
            map.entry(id(pair[0])).or_default();
        }
        for pair in fields(prefix).chunks_exact(2) {
            map.entry(id(pair[0])).or_default().0 = pair[1].to_owned();
        }
        for field in fields(postfix) {
            let entry = map.entry(id(field)).or_default();
            entry.1 = std::mem::take(&mut entry.0);
        }
        Self(map)
    }

    /// The store search lookup 0x930130 (called with the text, kind 0 item / 1 card and the partial check [+0xCD]):
    /// walks `names` (the item map, ascending ids); kind 1 skips ids outside the card map; an empty identified name is
    /// skipped; the candidates are the identified name, then for a card its prefix (`+4`) and postfix (`+8`). 0x930380
    /// matches a case-sensitive substring with `partial` (else, or when not found, the exact text) and pushes the id
    /// once, so the ids stay ascending without repeats.
    pub(crate) fn lookup(&self, names: &[(u32, String)], text: &str, kind: u8, partial: bool) -> Vec<u32> {
        let matches = |word: &str| (partial && word.contains(text)) || word == text;
        names
            .iter()
            .filter(|(id, name)| {
                let card = self.0.get(id);
                if (kind == 1 && card.is_none()) || name.is_empty() {
                    return false;
                }
                matches(name) || card.is_some_and(|(prefix, postfix)| matches(prefix) || matches(postfix))
            })
            .map(|(id, _)| *id)
            .collect()
    }

    fn contains(&self, card: u32) -> bool {
        self.0.contains_key(&card)
    }

    fn prefix(&self, card: u32) -> &str {
        self.0.get(&card).map_or("", |entry| entry.0.as_str())
    }

    fn postfix(&self, card: u32) -> &str {
        self.0.get(&card).map_or("", |entry| entry.1.as_str())
    }
}

/// Reads the card tables once. The loose `archive\data\` copies (the English tables of the original client's `data`
/// folder, like msgstringtable.txt) win over the Korean ones in data.grf.
pub fn install_card_tables(game_file_loader: &crate::loaders::GameFileLoader) {
    use korangar_loaders::FileLoader;

    CARDS.get_or_init(|| {
        let read = |path: &str| {
            game_file_loader
                .get(path)
                .map(|bytes| encoding_rs::EUC_KR.decode(&bytes).0.into_owned())
                .unwrap_or_default()
        };
        CardTable::parse(
            &read("data\\carditemnametable.txt"),
            &read("data\\num2cardillustnametable.txt"),
            &read("data\\cardprefixnametable.txt"),
            &read("data\\cardpostfixnametable.txt"),
        )
    });
}

pub(crate) fn card_table() -> &'static CardTable {
    static EMPTY: LazyLock<CardTable> = LazyLock::new(CardTable::default);
    CARDS.get().unwrap_or(&EMPTY)
}

/// The msgstringtable lines the names use: 446..448 Double / Triple / Quadruple, 450..454 the "'s" element words,
/// 459..461 the star crumb words, 581 "Nameless", 756 "Beloved ", 2976 the wedding ring word.
pub(crate) const NAME_TEXTS: [u32; 14] = [446, 447, 448, 450, 451, 452, 453, 454, 459, 460, 461, 581, 756, 2976];

/// What the names need besides the item: the msgstringtable lines of [`NAME_TEXTS`] and the character names of
/// ZC_ACK_REQNAME_BYGID (0x0194), asked for once by CZ_REQNAME_BYGID (0x0369).
#[derive(Default)]
pub struct NameSources {
    pub texts: HashMap<u32, String>,
    pub creators: HashMap<u32, String>,
    pub requested: HashSet<u32>,
}

/// Creator colour of 0x5802B0 (COLORREF 0xE04040, blue). 0x8F1BE0 returns MSI 0x245 "Nameless" for an unknown id
/// (0x8F1D4E) and 0x92E370 puts it in for an empty name (0x92E3BA), so the found path is the only one reached: its
/// 0x4040E0 / uncoloured "Nameless" paths (0x58049C, 0x58068F, 0x580815) are dead.
pub(crate) const CREATOR_FOUND: Color = Color::rgb_u8(0x40, 0x40, 0xE0);

/// The fields of an item the name reads (the item struct of 0x0B42 at 0x7F8F05: type `+0`, cards `+0x1C`, identified
/// `+0x5C`, damaged `+0x5D`, refine `+0x60`).
#[derive(Clone, Debug, PartialEq)]
pub struct NameItem {
    pub item_id: u32,
    pub item_type: u8,
    pub identified: bool,
    /// `+0x5D` (packet byte "damaged"): 0x579D00 draws the name in the caller's colour over a 0x5050FA copy.
    pub damaged: bool,
    pub refine: u8,
    pub cards: [u32; 4],
    /// The item table name (identified or unidentified, 0x92D5C0 / 0x92EFD0).
    pub name: String,
    /// `slotCount` of the item table (`+0x30`).
    pub slots: u8,
}

impl NameItem {
    pub(crate) fn of(item: &InventoryItem<ResourceMetadata>) -> Self {
        let (refine, damaged) = match &item.details {
            InventoryItemDetails::Equippable {
                refinement_level, flags, ..
            } => (*refinement_level, flags.contains(EquippableItemFlags::IS_BROKEN)),
            InventoryItemDetails::Regular { .. } => (0, false),
        };
        Self {
            item_id: item.item_id.0,
            item_type: item.item_type,
            identified: item.is_identified(),
            damaged,
            refine,
            cards: item.slot,
            name: item.metadata.name.clone(),
            slots: item.metadata.slot_count,
        }
    }

    /// The character id of a named or forged item (`card3 << 16 + card2`, 0x92E370).
    fn creator(&self) -> u32 {
        self.cards[2].wrapping_add(self.cards[3] << 16)
    }
}

/// A composed name: its parts in order (0x5093C0 segments) and the colour of the creator part, if it has one (the
/// segment that starts at the creator pointer).
#[derive(Debug)]
pub(crate) struct ItemName {
    pub parts: Vec<String>,
    /// Index into `parts` and its colour.
    pub creator: Option<(usize, Color)>,
    /// The character id whose name the item shows (asked for while it is unknown).
    pub creator_id: Option<u32>,
}

impl ItemName {
    pub(crate) fn text(&self) -> String {
        self.parts.concat()
    }
}

/// 0x92FE60 (table 0x92FE88): the item types that compose like equipment.
fn is_equipment(item_type: u8) -> bool {
    matches!(item_type, 4 | 5 | 8 | 9 | 11..=15 | 21)
}

/// 0x92FFC0: the pet egg and pet accessory ids.
fn is_pet_item(item_id: u32) -> bool {
    (9001..=9499).contains(&item_id) || (10000..=10999).contains(&item_id)
}

/// 0x92F030: the item shows card prefixes and postfixes (card0 in the card map, or for equipment that is not a pet
/// item nor named / forged any card in it, 0x92FED0).
fn shows_cards(item: &NameItem, cards: &CardTable) -> bool {
    let first = cards.contains(item.cards[0]);
    if is_pet_item(item.item_id) || matches!(item.cards[0], 0xFE | 0xFF) || !is_equipment(item.item_type) {
        return first;
    }
    item.cards.iter().any(|card| cards.contains(*card))
}

/// 0x92E580 (prefixes, "Double Lucky ") and 0x92E460 (postfixes, " of Champion Double"): one word per distinct card,
/// later copies of a card counted and dropped (msgstringtable 446..448 for 2..4 copies).
fn card_words(item: &NameItem, cards: &CardTable, msg: &impl Fn(u32) -> String, prefix: bool) -> String {
    let mut slots = item.cards;
    let mut words = String::new();
    for index in 0..4 {
        let card = slots[index];
        if card as i32 <= 0 {
            continue;
        }
        let word = match prefix {
            true => cards.prefix(card),
            false => cards.postfix(card),
        };
        if word.is_empty() {
            continue;
        }
        let mut copies = 1;
        for later in slots.iter_mut().skip(index + 1) {
            if *later == card {
                *later = 0;
                copies += 1;
            }
        }
        let multiplier = match copies {
            2 => Some(msg(446)),
            3 => Some(msg(447)),
            4 => Some(msg(448)),
            _ => None,
        };
        match prefix {
            true => {
                if let Some(multiplier) = multiplier {
                    words += &format!("{multiplier} ");
                }
                words += &format!("{word} ");
            }
            false => {
                words += &format!(" {word}");
                if let Some(multiplier) = multiplier {
                    words += &format!(" {multiplier}");
                }
            }
        }
    }
    words
}

/// 0x92E170: the element word of `card1 & 0xFF` (0 "'s ", or 2976 for the wedding rings 2634 / 2635; 1 water 452,
/// 2 earth 454, 3 fire 451, 4 wind 453).
fn element_word(item: &NameItem, msg: &impl Fn(u32) -> String) -> String {
    match item.cards[1] & 0xFF {
        0 if matches!(item.item_id, 2634 | 2635) => msg(2976),
        0 => msg(450),
        1 => msg(452),
        2 => msg(454),
        3 => msg(451),
        4 => msg(453),
        _ => String::new(),
    }
}

/// 0x92E2D0: the star crumb word of `(card1 >> 8) & 0xFF` (5, 10, 15: msgstringtable 459, 460, 461).
fn star_word(item: &NameItem, msg: &impl Fn(u32) -> String) -> String {
    match (item.cards[1] >> 8) & 0xFF {
        5 => msg(459),
        10 => msg(460),
        15 => msg(461),
        _ => String::new(),
    }
}

/// 0x5802B0 with the default service type ([0x1226950] not 0xC / 0xE): an unidentified item is its unidentified name
/// (0x92EFD0); otherwise "Beloved " (756) for a type 4 pet item with card3 1, then
/// - a named item (card0 0xFE, card1 0): "+N ", the creator (blue, "Nameless" while unknown), the element word, the
///   name;
/// - equipment (0x92FE60): "+N ", then the prefixes, the name and the postfixes when it shows cards (0x92F030), else
///   for a forged item (card0 0xFE / 0xFF, 0x92FF00) the star word, the creator (blue, "Nameless" while unknown), the
///   element word and the name, else the name;
/// - anything else: the name.
///
/// `slot_suffix` is the last argument of 0x5802B0 (0x579D00 passes 1, 0x579EF0 and 0x6226E0 pass 0): the card, plain
/// equipment and other branches then end in " [N]" (0x92EF30, " [%d]" 0xD4AEA8) when the item table has N > 0 slots;
/// named, forged and unidentified names never do. The other flag (0x579EF0 passes 1) only splits an empty segment
/// after the creator (0x580871), which draws nothing.
pub(crate) fn item_name(item: &NameItem, cards: &CardTable, sources: &NameSources, slot_suffix: bool) -> ItemName {
    let msg = |id: u32| sources.texts.get(&id).cloned().unwrap_or_default();
    let mut name = ItemName {
        parts: Vec::new(),
        creator: None,
        creator_id: None,
    };
    if !item.identified {
        name.parts.push(item.name.clone());
        return name;
    }
    if item.item_type == 4 && is_pet_item(item.item_id) && item.cards[3] == 1 {
        name.parts.push(msg(756));
    }
    let refine = match item.refine {
        0 => String::new(),
        refine => format!("+{refine} "),
    };
    // 0x92E370: never empty, an unknown or empty name is MSI 0x245 "Nameless".
    let creator = sources
        .creators
        .get(&item.creator())
        .filter(|creator| !creator.is_empty())
        .cloned()
        .unwrap_or_else(|| msg(581));
    let named = item.cards[0] == 0xFE && item.cards[1] == 0;
    if named || is_equipment(item.item_type) {
        name.parts.push(refine);
    }
    if named {
        name.creator_id = Some(item.creator());
        name.creator = Some((name.parts.len(), CREATOR_FOUND));
        name.parts.push(creator);
        name.parts.push(element_word(item, &msg));
        name.parts.push(item.name.clone());
        return name;
    }
    if is_equipment(item.item_type) && shows_cards(item, cards) {
        name.parts.push(card_words(item, cards, &msg, true));
        name.parts.push(item.name.clone());
        name.parts.push(card_words(item, cards, &msg, false));
    } else if is_equipment(item.item_type) && matches!(item.cards[0], 0xFE | 0xFF) {
        name.creator_id = Some(item.creator());
        name.parts.push(star_word(item, &msg));
        name.creator = Some((name.parts.len(), CREATOR_FOUND));
        name.parts.push(creator);
        name.parts.push(element_word(item, &msg));
        name.parts.push(item.name.clone());
        return name;
    } else {
        name.parts.push(item.name.clone());
    }
    if slot_suffix && item.slots > 0 {
        name.parts.push(format!(" [{}]", item.slots));
    }
    name
}

/// 0x92D720, the name as one string (the mail item tag of 0xACA0A0 / 0x569AA0): [`item_name`] with the slot suffix for
/// equipment only (the other types end at the name, 0x92DF77); a pet egg or accessory with card3 1 is "Beloved " (756)
/// and the name whatever its type (0x92D8C2-0x92D94D).
pub(crate) fn full_name(item: &NameItem, cards: &CardTable, sources: &NameSources) -> String {
    if item.identified && is_pet_item(item.item_id) && item.cards[3] == 1 {
        return sources.texts.get(&756).cloned().unwrap_or_default() + &item.name;
    }
    item_name(item, cards, sources, is_equipment(item.item_type)).text()
}

/// 0x92D4A0 with the caller's swap (0x579E2F / 0x579EF0: 0xADFF2F becomes 0x669900, then RGB to COLORREF): an item
/// that shows cards (0x92F030) is coloured by the number of slots i >= `slotCount` whose card is in the card map
/// (lookup 0x9316E0; 1 0x669900, 2 0x00BFFF, 3 0xFFA500, 4 0x9400D3); every other item is black.
pub(crate) fn name_color(item: &NameItem, cards: &CardTable) -> Color {
    if !shows_cards(item, cards) {
        return Color::BLACK;
    }
    let extra = (0..4)
        .filter(|index| *index >= usize::from(item.slots) && cards.contains(item.cards[*index]))
        .count();
    match extra {
        0 => Color::BLACK,
        1 => Color::rgb_u8(0x66, 0x99, 0x00),
        2 => Color::rgb_u8(0x00, 0xBF, 0xFF),
        3 => Color::rgb_u8(0xFF, 0xA5, 0x00),
        _ => Color::rgb_u8(0x94, 0x00, 0xD3),
    }
}

/// Shadow of the creator segment (0x579DF6) and of every piece 0x5AC240 draws.
pub(crate) const SHADOW_GREY: Color = Color::rgb_u8(0xE0, 0xE0, 0xE0);
/// Shadow of a damaged item's name (COLORREF 0x5050FA pushed at 0x579E1A).
pub(crate) const SHADOW_DAMAGED: Color = Color::rgb_u8(0xFA, 0x50, 0x50);

/// One segment draw of 0x579D00: 0xA975E0 draws `shadow` at (x + 1, y + 1), then `color` at (x, y).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RowPiece {
    pub x: f32,
    pub text: String,
    pub color: Color,
    pub shadow: Color,
}

/// 0x579D00 (the trade rows, 0x591509 with colour 0 and slot flag 1): the composed name segment by segment, x advanced
/// by each segment's width (0xA92350), empty segments skipped (0x579DE3). The segment that starts at the creator
/// pointer takes the creator colour over 0xE0E0E0 (0x579DDE); else a damaged item (`+0x5D`, 0x579E0B) takes `color`
/// over 0x5050FA; else the 0x92D4A0 colour over white (0x579E64).
pub(crate) fn row_pieces(item: &NameItem, cards: &CardTable, sources: &NameSources, color: Color, width: impl Fn(&str) -> f32) -> Vec<RowPiece> {
    let name = item_name(item, cards, sources, true);
    let normal = name_color(item, cards);
    let mut x = 0.0;
    let mut pieces = Vec::new();
    for (index, part) in name.parts.iter().enumerate().filter(|(_, part)| !part.is_empty()) {
        let (color, shadow) = match name.creator {
            Some((creator, creator_color)) if creator == index => (creator_color, SHADOW_GREY),
            _ if item.damaged => (color, SHADOW_DAMAGED),
            _ => (normal, Color::WHITE),
        };
        pieces.push(RowPiece {
            x,
            text: part.clone(),
            color,
            shadow,
        });
        x += width(part);
    }
    pieces
}

/// One text draw of a row name, relative to the name position.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NamePiece {
    pub x: f32,
    pub y: f32,
    pub text: String,
    pub color: Color,
}

/// 0x5AC240 with the row arguments of 0x579EF0 (`max_width` 180, line height 12, size 12). A name narrower than
/// `max_width` is drawn part after part. A wider one moves up 6 px and is drawn character by character: past
/// `max_width` the next character goes to a new line 13 px lower; on the second line a character that reaches
/// `max_width - 15` while the rest of the name does not fit draws "..." (one character width further right) instead
/// and the next part continues from that character; that "..." is 1 px higher unless its part is the creator part
/// (0x5AC455..0x5AC47F: `dec eax` on y). A part is drawn in the creator colour when it starts at the creator part,
/// else in `color`. In the wrapped form every character is its own draw.
pub(crate) fn name_pieces(name: &ItemName, color: Color, max_width: f32, width: impl Fn(&str) -> f32) -> Vec<NamePiece> {
    let text = name.text();
    let ends: Vec<usize> = name
        .parts
        .iter()
        .scan(0, |position, part| {
            *position += part.len();
            Some(*position)
        })
        .collect();
    // The part pointer against the creator part (`cmp eax, [ebp+0x1C]`).
    let part_style = |index: usize| match name.creator {
        Some((creator_index, creator_color)) if creator_index == index => (true, creator_color),
        _ => (false, color),
    };

    let mut pieces: Vec<NamePiece> = Vec::new();
    if width(&text) < max_width {
        let mut x = 0.0;
        for (index, part) in name.parts.iter().enumerate().filter(|(_, part)| !part.is_empty()) {
            pieces.push(NamePiece {
                x,
                y: 0.0,
                text: part.clone(),
                color: part_style(index).1,
            });
            x += width(part);
        }
        return pieces;
    }

    let (mut x, mut y, mut line, mut current) = (0.0, -6.0, 1, 0);
    for (index, end) in ends.into_iter().enumerate() {
        let (is_creator, part_color) = part_style(index);
        while current < end {
            let character = text[current..].chars().next().unwrap_or(' ');
            let next = current + character.len_utf8();
            let character_width = width(&text[current..next]);
            let rest_width = width(&text[next..]);
            if line == 2 && x + character_width >= max_width - 15.0 && x + character_width + rest_width > max_width {
                // `lea ecx, [ebx + edx]`: the character's byte length (CP949: 1 or 2) is added to the x.
                let bytes = if character.is_ascii() { 1.0 } else { 2.0 };
                pieces.push(NamePiece {
                    x: x + bytes,
                    y: if is_creator { y } else { y - 1.0 },
                    text: "...".to_owned(),
                    color: part_color,
                });
                break;
            }
            pieces.push(NamePiece {
                x,
                y,
                text: character.to_string(),
                color: part_color,
            });
            x += character_width;
            if x > max_width {
                y += 13.0;
                x = 0.0;
                line += 1;
            }
            current = next;
        }
    }
    pieces
}

/// 0xA975E0 as 0x5AC240 calls it for every piece: a 0xE0E0E0 copy at (+1, +1), then the piece.
pub(crate) fn with_shadow(pieces: Vec<NamePiece>) -> Vec<NamePiece> {
    pieces
        .into_iter()
        .flat_map(|piece| {
            [
                NamePiece {
                    x: piece.x + 1.0,
                    y: piece.y + 1.0,
                    text: piece.text.clone(),
                    color: SHADOW_GREY,
                },
                piece,
            ]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sources() -> NameSources {
        let texts = [
            (446, "Double"),
            (447, "Triple"),
            (448, "Quadruple"),
            (450, "'s "),
            (451, "'s Fire "),
            (452, "'s Ice "),
            (453, "'s Wind "),
            (454, "'s Earth "),
            (459, "Very Strong "),
            (460, "Very Very Strong "),
            (461, "Very Very Very Strong "),
            (581, "Nameless"),
            (756, "Beloved "),
            (2976, "With Mr/Miss"),
        ];
        NameSources {
            texts: texts.into_iter().map(|(id, text)| (id, text.to_owned())).collect(),
            ..Default::default()
        }
    }

    fn cards() -> CardTable {
        // Lines as in the client data: comments, a blank line, a postfix card, an id only in CardItemNameTable.
        CardTable::parse(
            "4001#\n29363#\n",
            "4001#lucky#\n4999#other#\n",
            "//--- comment # with a hash\r\n4001#Lucky#\r\n\r\n4551##\r\n4002#Vital# trailing\r\n4014#of Champion#\r\n",
            "//--- comment\n4014#\n",
        )
    }

    fn item(name: &str, item_type: u8, refine: u8, cards: [u32; 4]) -> NameItem {
        NameItem {
            item_id: 1201,
            item_type,
            identified: true,
            damaged: false,
            refine,
            cards,
            name: name.to_owned(),
            slots: 4,
        }
    }

    #[test]
    fn card_table_parse() {
        let table = cards();
        assert!(table.contains(4001) && table.contains(4999) && table.contains(4014) && !table.contains(501));
        assert_eq!((table.prefix(4001), table.postfix(4001)), ("Lucky", ""));
        assert_eq!((table.prefix(4014), table.postfix(4014)), ("", "of Champion"));
        assert_eq!((table.prefix(4999), table.postfix(4999)), ("", ""));
        // CardItemNameTable.txt (0x92F902) ids are in the map without words.
        assert!(table.contains(29363));
        assert_eq!((table.prefix(29363), table.postfix(29363)), ("", ""));
        // 0x508F90 keeps empty fields ("4551##" of the English table), so the pairs stay aligned and no 0 id appears.
        assert!(table.contains(4551) && !table.contains(0));
        assert_eq!((table.prefix(4551), table.prefix(4002)), ("", "Vital"));
    }

    #[test]
    fn store_search_lookup() {
        let table = cards();
        let names: Vec<(u32, String)> = [(501, "Red Potion"), (4001, "Poring Card"), (4014, "Orc Hero Card"), (4999, "")]
            .into_iter()
            .map(|(id, name)| (id, name.to_owned()))
            .collect();
        // Kind 0: the identified name, and for a card its prefix / postfix too; case-sensitive.
        assert_eq!(table.lookup(&names, "Card", 0, true), vec![4001, 4014]);
        assert_eq!(table.lookup(&names, "Lucky", 0, false), vec![4001]);
        assert_eq!(table.lookup(&names, "red", 0, true), Vec::<u32>::new());
        assert_eq!(table.lookup(&names, "Red Potion", 0, false), vec![501]);
        assert_eq!(table.lookup(&names, "Red", 0, false), Vec::<u32>::new());
        // Kind 1: only card map ids; the identified name counts; an empty name is skipped; one push per id.
        assert_eq!(table.lookup(&names, "Potion", 1, true), Vec::<u32>::new());
        assert_eq!(table.lookup(&names, "Poring Card", 1, false), vec![4001]);
        assert_eq!(table.lookup(&names, "Champion", 1, true), vec![4014]);
        assert_eq!(table.lookup(&names, "o", 1, true), vec![4001, 4014]);
    }

    #[test]
    fn composed_names() {
        let (table, sources) = (cards(), sources());
        let name = |item: NameItem| item_name(&item, &table, &sources, false).text();
        assert_eq!(name(item("Knife", 5, 0, [0; 4])), "Knife");
        assert_eq!(name(item("Knife", 5, 7, [0; 4])), "+7 Knife");
        assert_eq!(name(item("Red Potion", 0, 0, [0; 4])), "Red Potion");
        // Unidentified: the unidentified name only.
        assert_eq!(name(NameItem { identified: false, ..item("Dagger", 5, 7, [4001, 0, 0, 0]) }), "Dagger");
        // Prefixes counted per card, the postfix after the name.
        assert_eq!(name(item("Knife", 5, 4, [4001, 4001, 4002, 4014])), "+4 Double Lucky Vital Knife of Champion");
        assert_eq!(name(item("Knife", 5, 0, [4014, 4014, 4014, 0])), "Knife of Champion Triple");
        assert_eq!(name(item("Knife", 5, 0, [4001, 4001, 4001, 4001])), "Quadruple Lucky Knife");
        // A card id outside the table: no words (0x92F030 false).
        assert_eq!(name(item("Knife", 5, 0, [501, 0, 0, 0])), "Knife");
        // Forged: stars, creator, element, name; "Nameless" while the name is unknown (0x8F1BE0 / 0x92E370 return MSI
        // 0x245, so 0x5802B0 takes the found path: blue 0xE04040).
        let forged = item("Knife", 5, 0, [0xFF, 3 | (10 << 8), 150_001 & 0xFFFF, 150_001 >> 16]);
        let composed = item_name(&forged, &table, &sources, false);
        assert_eq!(composed.text(), "Very Very Strong Nameless's Fire Knife");
        assert_eq!(composed.creator_id, Some(150_001));
        assert_eq!(composed.creator.map(|(index, color)| (composed.parts[index].as_str(), color)), Some(("Nameless", CREATOR_FOUND)));
        let mut known = sources;
        known.creators.insert(150_001, "Smith".to_owned());
        let composed = item_name(&forged, &table, &known, false);
        assert_eq!(composed.text(), "Very Very Strong Smith's Fire Knife");
        assert_eq!(composed.creator.map(|(_, color)| color), Some(CREATOR_FOUND));
        // Named (card0 0xFE, card1 0): refine first, an unknown creator is a blue "Nameless" too.
        let named = NameItem { item_id: 2634, ..item("Wedding Ring", 4, 0, [0xFE, 0, 7, 0]) };
        let composed = item_name(&named, &table, &known, false);
        assert_eq!(composed.text(), "NamelessWith Mr/MissWedding Ring");
        assert_eq!(composed.creator.map(|(index, color)| (composed.parts[index].as_str(), color)), Some(("Nameless", CREATOR_FOUND)));
        let named = item("Apple", 0, 0, [0xFE, 0, 150_001 & 0xFFFF, 150_001 >> 16]);
        assert_eq!(item_name(&named, &table, &known, false).text(), "Smith's Apple");
        // Pet egg with card3 1.
        let egg = NameItem { item_id: 9001, ..item("Poring Egg", 4, 0, [0, 0, 0, 1]) };
        assert_eq!(item_name(&egg, &table, &known, false).text(), "Beloved Poring Egg");
    }

    #[test]
    fn slot_suffix() {
        // 0x92EF30 " [%d]" with the slot flag of 0x579D00: card, plain equipment and other branches, only when the
        // item table has slots; never for unidentified, named or forged names.
        let (table, sources) = (cards(), sources());
        let name = |item: NameItem| item_name(&item, &table, &sources, true).text();
        assert_eq!(name(NameItem { slots: 3, ..item("Knife", 5, 7, [4001, 0, 0, 0]) }), "+7 Lucky Knife [3]");
        assert_eq!(name(NameItem { slots: 3, ..item("Knife", 5, 0, [0; 4]) }), "Knife [3]");
        assert_eq!(name(NameItem { slots: 0, ..item("Cotton Shirt", 4, 5, [4001, 0, 0, 0]) }), "+5 Lucky Cotton Shirt");
        assert_eq!(name(NameItem { slots: 1, ..item("Apple", 0, 0, [0; 4]) }), "Apple [1]");
        assert_eq!(name(NameItem { slots: 0, ..item("Red Potion", 0, 0, [0; 4]) }), "Red Potion");
        assert_eq!(name(NameItem { identified: false, slots: 3, ..item("Dagger", 5, 0, [0; 4]) }), "Dagger");
        assert_eq!(name(NameItem { slots: 3, ..item("Knife", 5, 0, [0xFF, 0, 7, 0]) }), "Nameless's Knife");
        assert_eq!(name(NameItem { slots: 3, ..item("Apple", 0, 0, [0xFE, 0, 7, 0]) }), "Nameless's Apple");
        // 0x92D720: the suffix for equipment only; "Beloved " pets of any type stop at the name.
        let full = |item: NameItem| full_name(&item, &table, &sources);
        assert_eq!(full(NameItem { slots: 4, ..item("Knife", 5, 7, [4001, 0, 0, 0]) }), "+7 Lucky Knife [4]");
        assert_eq!(full(NameItem { slots: 1, ..item("Apple", 0, 0, [0; 4]) }), "Apple");
        assert_eq!(full(NameItem { item_id: 10001, slots: 1, ..item("Skull Helm", 8, 4, [0, 0, 0, 1]) }), "Beloved Skull Helm");
    }

    #[test]
    fn grade_colours() {
        let table = cards();
        let knife = |slots: u8, cards: [u32; 4]| name_color(&NameItem { slots, ..item("Knife", 5, 0, cards) }, &table);
        assert_eq!(knife(4, [4001, 4002, 0, 0]), Color::BLACK);
        assert_eq!(knife(3, [4001, 0, 0, 4002]), Color::rgb_u8(0x66, 0x99, 0x00));
        assert_eq!(knife(2, [0, 0, 4001, 4002]), Color::rgb_u8(0x00, 0xBF, 0xFF));
        assert_eq!(knife(1, [4001, 4001, 4002, 4014]), Color::rgb_u8(0xFF, 0xA5, 0x00));
        assert_eq!(knife(0, [4001, 4001, 4002, 4014]), Color::rgb_u8(0x94, 0x00, 0xD3));
        assert_eq!(knife(0, [501, 0, 0, 0]), Color::BLACK);
        // Not equipment: only card0 decides 0x92F030.
        let apple = |cards: [u32; 4]| name_color(&NameItem { slots: 0, ..item("Apple", 0, 0, cards) }, &table);
        assert_eq!(apple([4001, 0, 0, 0]), Color::rgb_u8(0x66, 0x99, 0x00));
        assert_eq!(apple([0, 4001, 0, 0]), Color::BLACK);
    }

    #[test]
    fn trade_row_pieces() {
        let (table, mut sources) = (cards(), sources());
        let width = |text: &str| 5.0 * text.chars().count() as f32;
        let piece = |x: f32, text: &str, color: Color, shadow: Color| RowPiece { x, text: text.to_owned(), color, shadow };
        let green = Color::rgb_u8(0x66, 0x99, 0x00);
        // Normal: the 0x92D4A0 colour over white, one draw per non-empty segment.
        let shirt = NameItem { slots: 0, ..item("Cotton Shirt", 4, 5, [4001, 0, 0, 0]) };
        assert_eq!(row_pieces(&shirt, &table, &sources, Color::BLACK, width), vec![
            piece(0.0, "+5 ", green, Color::WHITE),
            piece(15.0, "Lucky ", green, Color::WHITE),
            piece(45.0, "Cotton Shirt", green, Color::WHITE),
        ]);
        // Damaged (`+0x5D`): the caller's colour over 0x5050FA, whatever 0x92D4A0 says.
        let damaged = NameItem { damaged: true, ..shirt.clone() };
        assert!(row_pieces(&damaged, &table, &sources, Color::BLACK, width).iter().all(|piece| piece.color == Color::BLACK && piece.shadow == SHADOW_DAMAGED));
        // The creator segment: creator colour over 0xE0E0E0, the rest stays black over white.
        sources.creators.insert(7, "Smith".to_owned());
        let forged = NameItem { slots: 3, ..item("Knife", 5, 0, [0xFF, 0, 7, 0]) };
        assert_eq!(row_pieces(&forged, &table, &sources, Color::BLACK, width), vec![
            piece(0.0, "Smith", CREATOR_FOUND, SHADOW_GREY),
            piece(25.0, "'s ", Color::BLACK, Color::WHITE),
            piece(40.0, "Knife", Color::BLACK, Color::WHITE),
        ]);
        // The creator segment wins over the damaged branch (0x579DE9 is tested first).
        let damaged = NameItem { damaged: true, ..forged };
        assert_eq!(row_pieces(&damaged, &table, &sources, Color::BLACK, width)[0], piece(0.0, "Smith", CREATOR_FOUND, SHADOW_GREY));
        assert_eq!(row_pieces(&damaged, &table, &sources, Color::BLACK, width)[1].shadow, SHADOW_DAMAGED);
        // Unknown creator, forged and named alike: "Nameless" in blue 0xE04040 over 0xE0E0E0.
        let forged = NameItem { slots: 3, ..item("Knife", 5, 0, [0xFF, 0, 8, 0]) };
        let named = NameItem { slots: 0, ..item("Apple", 0, 0, [0xFE, 0, 8, 0]) };
        for unknown in [forged, named] {
            assert_eq!(row_pieces(&unknown, &table, &sources, Color::BLACK, width)[0], piece(0.0, "Nameless", CREATOR_FOUND, SHADOW_GREY));
        }
    }

    #[test]
    fn pieces() {
        let width = |text: &str| 6.0 * text.chars().count() as f32;
        let parts = |parts: &[&str], creator: Option<(usize, Color)>| ItemName {
            parts: parts.iter().map(|part| (*part).to_owned()).collect(),
            creator,
            creator_id: None,
        };
        // Narrow: one draw per non-empty part, the creator part in its colour.
        let name = parts(&["", "Smith", "'s ", "Knife"], Some((1, CREATOR_FOUND)));
        assert_eq!(name_pieces(&name, Color::BLACK, 180.0, width), vec![
            NamePiece { x: 0.0, y: 0.0, text: "Smith".to_owned(), color: CREATOR_FOUND },
            NamePiece { x: 30.0, y: 0.0, text: "'s ".to_owned(), color: Color::BLACK },
            NamePiece { x: 48.0, y: 0.0, text: "Knife".to_owned(), color: Color::BLACK },
        ]);
        // Wide (width 60 >= 50): 6 px up, one draw per character, a new line once x passes 50 (after the 9th
        // character, x 54).
        let line = |text: &str, y: f32, color: Color| -> Vec<NamePiece> {
            text.chars()
                .enumerate()
                .map(|(index, character)| NamePiece { x: 6.0 * index as f32, y, text: character.to_string(), color })
                .collect()
        };
        let name = parts(&["abcdefghij"], None);
        assert_eq!(name_pieces(&name, Color::BLACK, 50.0, width), [line("abcdefghi", -6.0, Color::BLACK), line("j", 7.0, Color::BLACK)].concat());
        // A second line that does not fit ends in "..." at x + 1 where x + 6 reaches 35, 1 px higher (0x5AC47F)...
        let name = parts(&["abcdefghijklmnopqrstu"], None);
        assert_eq!(name_pieces(&name, Color::BLACK, 50.0, width), [
            line("abcdefghi", -6.0, Color::BLACK),
            line("jklmn", 7.0, Color::BLACK),
            vec![NamePiece { x: 31.0, y: 6.0, text: "...".to_owned(), color: Color::BLACK }],
        ]
        .concat());
        // ... but at the line's y when it falls in the creator part (0x5AC45A).
        let name = parts(&["abcdefghijklmnopqrstu"], Some((0, CREATOR_FOUND)));
        assert_eq!(name_pieces(&name, Color::BLACK, 50.0, width), [
            line("abcdefghi", -6.0, CREATOR_FOUND),
            line("jklmn", 7.0, CREATOR_FOUND),
            vec![NamePiece { x: 31.0, y: 7.0, text: "...".to_owned(), color: CREATOR_FOUND }],
        ]
        .concat());
    }

    #[test]
    fn shadow() {
        // 0xA975E0: the 0xE0E0E0 copy at (+1, +1) under every piece.
        let piece = |x: f32, y: f32, text: &str, color: Color| NamePiece { x, y, text: text.to_owned(), color };
        assert_eq!(with_shadow(vec![piece(0.0, 0.0, "Smith", CREATOR_FOUND), piece(30.0, 6.0, "...", Color::BLACK)]), vec![
            piece(1.0, 1.0, "Smith", SHADOW_GREY),
            piece(0.0, 0.0, "Smith", CREATOR_FOUND),
            piece(31.0, 7.0, "...", SHADOW_GREY),
            piece(30.0, 6.0, "...", Color::BLACK),
        ]);
    }
}
