//! The merchant store web calls (`AssistAddr` + "/MerchantStore/save" 0xD43094 and "/MerchantStore/load" 0xD430A8):
//! the stall saved when the own shop closes (0x8EE7E0, JSON 0x8EEB40) and Import (0x228) of the setup window (load
//! 0x8EE710, parse 0x8EDB30, match 0x8EE4D0 / 0x850140, apply 0x5FF3D0).

use std::sync::Mutex;

use korangar_networking::{InventoryItem, InventoryItemDetails};

use super::network::vending_event;
use super::process::{BLACK_TEXT, YELLOW, price_colors};
use super::state::{VendRow, VendingStatePathExt};
use crate::Client;
use crate::features::cart::CartStatePathExt;
use crate::features::chat::ChatChannel;
use crate::features::items::windows::thousands;
use crate::features::party::agency::{Json, request};
use crate::features::storage::amount_of;
use crate::interface::windows::WindowClass;
use crate::state::inventory::InventoryPathExt;
use crate::state::{ClientStatePathExt, client_state};
use crate::world::ResourceMetadata;

/// One saved row (0x8EEB40 / 0x8EDB30).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct StoreEntry {
    pub id: u32,
    pub count: u32,
    pub identified: bool,
    pub refine: u32,
    pub slots: [u32; 4],
    /// (OptIndex, Value, Parm1).
    pub options: Vec<(i64, i64, i64)>,
    pub price: u64,
}

enum StoreReply {
    /// 0x8EF0B0: root["Type"] == 1 posts MSI 3685 / 3686.
    Saved { buying: bool, typed: bool },
    /// 0x8ED990: root["Type"] == 1 hands root["data"] to 0x8EDB30.
    Loaded { buying: bool, data: Option<(String, Vec<StoreEntry>)> },
}

static REPLIES: Mutex<Vec<StoreReply>> = Mutex::new(Vec::new());

fn push(reply: StoreReply) {
    if let Ok(mut replies) = REPLIES.lock() {
        replies.push(reply);
    }
}

/// jsoncpp's StyledWriter (0x93C350): three space indent, " : ", one member per line, object keys in strcmp order.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    Null,
    Bool(bool),
    Number(u64),
    Text(String),
    Array(Vec<Value>),
    Object(Vec<(&'static str, Value)>),
}

fn escape(text: &str) -> String {
    let mut out = String::from("\"");
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            character if (character as u32) < 0x20 => out.push_str(&format!("\\u{:04X}", character as u32)),
            character => out.push(character),
        }
    }
    out.push('"');
    out
}

pub(crate) fn styled(value: &Value) -> String {
    fn write(value: &Value, indent: usize, out: &mut String) {
        let pad = |level: usize| " ".repeat(3 * level);
        match value {
            Value::Null => out.push_str("null"),
            Value::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
            Value::Number(value) => out.push_str(&value.to_string()),
            Value::Text(text) => out.push_str(&escape(text)),
            Value::Array(items) if items.is_empty() => out.push_str("[]"),
            Value::Array(items) => {
                out.push_str("[\n");
                for (index, item) in items.iter().enumerate() {
                    out.push_str(&pad(indent + 1));
                    write(item, indent + 1, out);
                    out.push_str(if index + 1 < items.len() { ",\n" } else { "\n" });
                }
                out.push_str(&pad(indent));
                out.push(']');
            }
            Value::Object(fields) if fields.is_empty() => out.push_str("{}"),
            Value::Object(fields) => {
                let mut fields: Vec<_> = fields.iter().collect();
                fields.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
                out.push_str("{\n");
                for (index, (key, item)) in fields.iter().enumerate() {
                    out.push_str(&pad(indent + 1));
                    out.push_str(&escape(key));
                    out.push_str(" : ");
                    write(item, indent + 1, out);
                    out.push_str(if index + 1 < fields.len() { ",\n" } else { "\n" });
                }
                out.push_str(&pad(indent));
                out.push('}');
            }
        }
    }
    let mut out = String::new();
    write(value, 0, &mut out);
    out.push('\n');
    out
}

/// 0x855190 / 0x854750: the fields of one own shop row.
fn entry_of(item: &InventoryItem<ResourceMetadata>, count: u32, price: u32) -> StoreEntry {
    let (refine, options) = match &item.details {
        InventoryItemDetails::Equippable {
            refinement_level,
            option_count,
            option_data,
            ..
        } => (
            u32::from(*refinement_level),
            option_data
                .iter()
                .take(usize::from(*option_count).min(5))
                .map(|option| (i64::from(option.index), i64::from(option.value), i64::from(option.parameter)))
                .collect(),
        ),
        InventoryItemDetails::Regular { .. } => (0, Vec::new()),
    };
    StoreEntry {
        id: item.item_id.0,
        count,
        identified: item.is_identified(),
        refine,
        slots: item.slot,
        options,
        price: u64::from(price),
    }
}

/// The posted `data` of 0x8EEB40: {"data": {"Item": [..] or null, "Title": ..}}.
pub(crate) fn save_json(title: &str, entries: &[StoreEntry]) -> String {
    let items = match entries.is_empty() {
        true => Value::Null,
        false => Value::Array(
            entries
                .iter()
                .map(|entry| {
                    let options = match entry.options.is_empty() {
                        true => Value::Null,
                        false => Value::Array(
                            entry
                                .options
                                .iter()
                                .map(|&(index, value, parameter)| {
                                    Value::Object(vec![
                                        ("OptIndex", Value::Number(index as u64)),
                                        ("Parm1", Value::Number(parameter as u64)),
                                        ("Value", Value::Number(value as u64)),
                                    ])
                                })
                                .collect(),
                        ),
                    };
                    Value::Object(vec![
                        ("Count", Value::Number(u64::from(entry.count))),
                        ("ID", Value::Number(u64::from(entry.id))),
                        ("Identified", Value::Bool(entry.identified)),
                        ("Price", Value::Number(entry.price)),
                        ("RandomOptionCount", Value::Number(entry.options.len() as u64)),
                        ("RandomOptionList", options),
                        ("RefiningLevel", Value::Number(u64::from(entry.refine))),
                        ("Slot_1", Value::Number(u64::from(entry.slots[0]))),
                        ("Slot_2", Value::Number(u64::from(entry.slots[1]))),
                        ("Slot_3", Value::Number(u64::from(entry.slots[2]))),
                        ("Slot_4", Value::Number(u64::from(entry.slots[3]))),
                    ])
                })
                .collect(),
        ),
    };
    styled(&Value::Object(vec![(
        "data",
        Value::Object(vec![("Item", items), ("Title", Value::Text(title.to_owned()))]),
    )]))
}

/// 0x8EDB30 over root["data"] of a load answer whose root["Type"] is 1: the title and the rows; `None` when "Item" is
/// null and the title empty (nothing is applied).
pub(crate) fn parse_load(body: &str) -> Option<Option<(String, Vec<StoreEntry>)>> {
    let root = Json::parse(body)?;
    if root.get("Type").and_then(Json::number) != Some(1.0) {
        return None;
    }
    let data = root.get("data");
    let title = data.and_then(|data| data.get("Title")).and_then(Json::text).unwrap_or_default().to_owned();
    let items = data.and_then(|data| data.get("Item"));
    if matches!(items, None | Some(Json::Null)) && title.is_empty() {
        return Some(None);
    }
    let number = |value: &Json, key: &str| value.get(key).and_then(Json::number).unwrap_or(0.0);
    let entries = match items {
        Some(Json::Array(items)) => items
            .iter()
            .map(|item| StoreEntry {
                id: number(item, "ID") as u32,
                count: number(item, "Count") as u32,
                identified: number(item, "Identified") != 0.0,
                refine: number(item, "RefiningLevel") as u32,
                slots: [
                    number(item, "Slot_1") as u32,
                    number(item, "Slot_2") as u32,
                    number(item, "Slot_3") as u32,
                    number(item, "Slot_4") as u32,
                ],
                options: match item.get("RandomOptionList") {
                    Some(Json::Array(options)) => options
                        .iter()
                        .map(|option| {
                            (
                                number(option, "OptIndex") as i64,
                                number(option, "Value") as i64,
                                number(option, "Parm1") as i64,
                            )
                        })
                        .take(number(item, "RandomOptionCount") as usize)
                        .collect(),
                    _ => Vec::new(),
                },
                price: number(item, "Price") as u64,
            })
            .collect(),
        _ => Vec::new(),
    };
    Some(Some((title, entries)))
}

/// 0x850140: the first source item with the saved id, cards, identified flag and refine, the same option count (under
/// 5) and, with options, one option equal to one saved option. The amount and the index are not compared.
pub(crate) fn matches(entry: &StoreEntry, candidate: &StoreEntry) -> bool {
    entry.id == candidate.id
        && entry.slots == candidate.slots
        && entry.identified == candidate.identified
        && entry.refine == candidate.refine
        && entry.options.len() == candidate.options.len()
        && entry.options.len() < 5
        && (entry.options.is_empty() || entry.options.iter().any(|option| candidate.options.contains(option)))
}

impl Client {
    /// 0x8EE7E0([+0xE0]) from the own shop's close (0x61C02E): Type 0 vending, 1 buying store; AID %lu, GID %lu,
    /// AuthToken, WorldName, Type %d and the JSON (0x8F0430).
    pub(crate) fn vending_save_stall(&mut self, buying: bool) {
        let vending = self.client_state.follow(client_state().vending());
        let entries: Vec<StoreEntry> = vending.my_rows.iter().map(|row| entry_of(&row.item, row.amount, row.price)).collect();
        let data = save_json(&vending.saved_title, &entries);
        let character_id = self.guild_character_id();
        let Some((base, token, account_id, world)) = self.agency_identity() else {
            return;
        };
        vending_event!(self, "merchant_store_save", ({ "buying": buying, "count": entries.len(), "data": data }));
        let fields = vec![
            ("AID", account_id.to_string()),
            ("GID", character_id.to_string()),
            ("AuthToken", token),
            ("WorldName", world),
            ("Type", u8::from(buying).to_string()),
            ("data", data),
        ];
        std::thread::spawn(move || {
            let typed = request(&base, "/MerchantStore/save", &fields)
                .and_then(|body| Json::parse(&body))
                .is_some_and(|root| root.get("Type").and_then(Json::number) == Some(1.0));
            push(StoreReply::Saved { buying, typed });
        });
    }

    /// Import (0x61F197): the button is disabled ([+0xAC] = 1) and 0x8EE710 loads the saved stall (AID or GID 0: no
    /// request, the button stays disabled).
    pub(crate) fn vending_import(&mut self) {
        let buying = *self.client_state.follow(client_state().vending().make_buying());
        self.client_state.follow_mut(client_state().vending()).import_busy = true;
        let character_id = self.guild_character_id();
        let Some((base, token, account_id, world)) = self.agency_identity() else {
            return;
        };
        if account_id == 0 || character_id == 0 {
            return;
        }
        vending_event!(self, "merchant_store_load", ({ "buying": buying }));
        let fields = vec![
            ("AID", account_id.to_string()),
            ("GID", character_id.to_string()),
            ("AuthToken", token),
            ("Type", u8::from(buying).to_string()),
            ("WorldName", world),
        ];
        std::thread::spawn(move || {
            let Some(data) = request(&base, "/MerchantStore/load", &fields).and_then(|body| parse_load(&body)) else {
                return;
            };
            push(StoreReply::Loaded { buying, data });
        });
    }

    /// The finished web calls (the network thread's completion 0x8F0370 / 0x8EF7E0), every frame.
    pub(crate) fn vending_store_poll(&mut self) {
        let replies = REPLIES.lock().map(|mut replies| std::mem::take(&mut *replies)).unwrap_or_default();
        for reply in replies {
            match reply {
                StoreReply::Saved { buying, typed } => {
                    vending_event!(self, "merchant_store_saved", ({ "buying": buying, "typed": typed }));
                    if typed {
                        let text = self.msg_text(if buying { 3686 } else { 3685 });
                        self.talk_line(text, YELLOW, ChatChannel::System, 0);
                    }
                }
                StoreReply::Loaded { buying, data } => {
                    vending_event!(self, "merchant_store_loaded", ({ "buying": buying, "title": data.as_ref().map(|(title, _)| title.clone()) }));
                    // 0x8EE342..0x8EE356: the window of the type ([0xEE8AAC] / [0xEE8B98]) must be open.
                    let vending = self.client_state.follow(client_state().vending());
                    let open = self.interface.is_window_with_class_open(WindowClass::VendShopMake) && vending.make_buying == buying;
                    if let (Some((title, entries)), true) = (data, open) {
                        self.vending_apply_import(title, entries);
                    }
                }
            }
        }
    }

    /// The items an import may take: the mirror list (vending the cart, the buying store the listed inventory items).
    fn vending_import_source(&self) -> Vec<InventoryItem<ResourceMetadata>> {
        let vending = self.client_state.follow(client_state().vending());
        match vending.make_buying {
            true => self
                .client_state
                .follow(client_state().inventory().items())
                .iter()
                .filter(|item| vending.buying_items.as_ref().is_some_and(|items| items.contains(&item.item_id.0)))
                .cloned()
                .collect(),
            false => self.client_state.follow(client_state().cart().items()).to_vec(),
        }
    }

    /// 0x5FF3D0: an empty title only enables Import again; else the name edit gets the title, the pending rows go back
    /// (0x84FCA0), 0x8EE4D0 matches every saved row against the source (an unmatched row is dropped but still counts
    /// against the slots; vending takes min(held, saved), the buying store the held amount), and per row the price edit
    /// (enabled, E8E8E8) gets the price, the buying store's quantity edit the saved count, the vending price its colour
    /// and commas.
    pub(crate) fn vending_apply_import(&mut self, title: String, entries: Vec<StoreEntry>) {
        if title.is_empty() {
            self.client_state.follow_mut(client_state().vending()).import_busy = false;
            return;
        }
        let source = self.vending_import_source();
        let vending = self.client_state.follow(client_state().vending());
        let (buying, slots) = (vending.make_buying, vending.make_slots);
        let mut kept = Vec::new();
        let mut rows = Vec::new();
        for (counter, entry) in entries.into_iter().enumerate() {
            if counter >= slots {
                break;
            }
            let Some(item) = source.iter().find(|item| matches(&entry, &entry_of(item, 0, 0))) else {
                continue;
            };
            let held = amount_of(item);
            let amount = if buying { held } else { held.min(entry.count) };
            if rows.iter().any(|row: &VendRow| row.item.index == item.index) {
                continue;
            }
            rows.push(VendRow {
                item: item.clone(),
                amount,
                price: 0,
            });
            kept.push(entry);
        }
        let vending = self.client_state.follow_mut(client_state().vending());
        vending.make_name = title.clone();
        vending.make_rows = rows;
        for slot in 0..vending.make_prices.len() {
            vending.make_prices[slot] = "0".to_owned();
            vending.make_colors[slot] = BLACK_TEXT;
        }
        for (slot, entry) in kept.iter().enumerate() {
            match buying {
                true => {
                    vending.make_prices[slot] = entry.price.to_string();
                    vending.make_amounts[slot] = entry.count.to_string();
                }
                false => {
                    vending.make_prices[slot] = thousands(entry.price);
                    vending.make_colors[slot] = price_colors(entry.price as i64);
                }
            }
        }
        vending.import_busy = false;
        vending_event!(self, "merchant_store_applied", ({ "title": title, "count": kept.len() }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_round_trip() {
        let entry = StoreEntry {
            id: 501,
            count: 3,
            identified: true,
            refine: 0,
            slots: [0; 4],
            options: Vec::new(),
            price: 1200,
        };
        let text = save_json("Shop", std::slice::from_ref(&entry));
        assert!(text.starts_with("{\n   \"data\" : {\n      \"Item\" : [\n         {\n            \"Count\" : 3,\n"));
        assert!(text.contains("\"RandomOptionList\" : null,"));
        assert!(text.ends_with("      \"Title\" : \"Shop\"\n   }\n}\n"));
        // rAthena echoes the stored JSON with "Type": 1.
        let answer = text.trim_end().strip_suffix('}').unwrap().to_owned() + ", \"Type\": 1}";
        let (title, entries) = parse_load(&answer).unwrap().unwrap();
        assert_eq!(title, "Shop");
        assert_eq!(entries, vec![entry.clone()]);
        assert_eq!(parse_load("{\"Type\": 1}"), Some(None));
        assert_eq!(parse_load("{\"Type\": 4}"), None);
        let mut other = entry.clone();
        other.count = 9;
        assert!(matches(&entry, &other));
        other.slots[0] = 4001;
        assert!(!matches(&entry, &other));
        assert_eq!(save_json("", &[]), "{\n   \"data\" : {\n      \"Item\" : null,\n      \"Title\" : \"\"\n   }\n}\n");
    }
}
