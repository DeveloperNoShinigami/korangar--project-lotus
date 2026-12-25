//! MCP tools of the item feature (w2-r03-items): `kg_use_item`, `kg_drop_item`, `kg_identify`, `kg_inventory`,
//! `kg_item_info`, `kg_equip_switch`, plus the `items` part of `kg_get_state`.

use std::time::{Duration, Instant};

use ragnarok_packets::{InventoryIndex, ItemId};
use serde_json::{Value, json};

use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json, state, wait_for, wait_seconds};
use super::super::{ItemSelector, Op};
use crate::Client;
use crate::features::items::{InventoryTab, ItemsInput};
use crate::input::InputEvent;
use crate::state::inventory::InventoryPathExt;
use crate::state::{ClientStatePathExt, client_state};
use crate::world::{ItemInfo, ItemName, ItemNameKey};

/// Magnifier, the item the identify flow uses when no list is open.
const MAGNIFIER: u32 = 611;

#[derive(Debug)]
pub enum ItemsOp {
    Use { item: ItemSelector },
    Drop { item: ItemSelector, amount: u16 },
    /// Pick from the open magnifier list (`None` = the first entry).
    Identify { item: Option<ItemSelector> },
    Inventory { tab: Option<String> },
    Info { item_id: Option<u32>, item: Option<ItemSelector> },
    EquipSwitch { action: String, item: Option<ItemSelector> },
    /// Card, merge, favorite, expansion and take-off-all requests (`kg_item_action`).
    Action { action: String, item: Option<ItemSelector>, target: Option<ItemSelector>, confirm: bool },
}

fn selector_schema() -> Value {
    json!({
        "index": { "type": "integer", "description": "Inventory index (kg_get_state.inventory[].index)." },
        "item_id": { "type": "integer", "description": "Item id, for example 501 (Red Potion)." },
        "name": { "type": "string", "description": "Item name (exact, then substring)." }
    })
}

fn with_selector(extra: Value) -> Value {
    let mut properties = selector_schema();
    if let (Some(target), Value::Object(extra)) = (properties.as_object_mut(), extra) {
        target.extend(extra);
    }
    json!({ "type": "object", "properties": properties })
}

pub const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "kg_use_item",
        title: "Use item",
        description: "Uses an inventory item like a double click (CZ_USE_ITEM2 0x0439) and waits for the server's ZC_USE_ITEM_ACK2 \
                      (0x01C8). Returns success, the amount left, HP/SP before and after and new chat lines.",
        read_only: false,
        schema: || with_selector(json!({ "wait_seconds": { "type": "integer", "description": "Default 4." } })),
    },
    ToolSpec {
        name: "kg_drop_item",
        title: "Drop item",
        description: "Drops an amount of an inventory item on the ground (0x0363) and waits until the inventory shows it (0x00AF) and \
                      the ground item appears. Returns the ground item ids that kg_pick_up takes.",
        read_only: false,
        schema: || {
            with_selector(json!({
                "amount": { "type": "integer", "description": "Default 1." },
                "wait_seconds": { "type": "integer", "description": "Default 4." }
            }))
        },
    },
    ToolSpec {
        name: "kg_identify",
        title: "Identify item",
        description: "Identifies an unidentified item with the magnifier flow: when no appraisal list (0x0177) is open it uses a \
                      Magnifier (611) from the inventory first, then picks the item (0x0178) and waits for 0x0179. Returns the name \
                      before and after.",
        read_only: false,
        schema: || with_selector(json!({ "wait_seconds": { "type": "integer", "description": "Default 6." } })),
    },
    ToolSpec {
        name: "kg_inventory",
        title: "Inventory",
        description: "Inventory by tab of the original window (item, equip, etc, favorite or all) with identified flags, weight, \
                      weight percent, the 0x0ADE limit, capacity (100 + expansion), attack range and ammunition.",
        read_only: true,
        schema: || json!({ "type": "object", "properties": { "tab": { "type": "string", "enum": ["item", "equip", "etc", "favorite", "all"] } } }),
    },
    ToolSpec {
        name: "kg_item_info",
        title: "Item info",
        description: "Item description as the item info window shows it (iteminfo identified/unidentified name, resource, description \
                      lines, slot count), by item_id or by inventory item.",
        read_only: true,
        schema: || with_selector(json!({})),
    },
    ToolSpec {
        name: "kg_equip_switch",
        title: "Equip switch",
        description: "Swap Equipment window: action list, add (item + optional position), remove (item), switch (all, 0x0A9C) or \
                      single (item, 0x0ACE). Waits for the server answer and returns the switch list.",
        read_only: false,
        schema: || {
            with_selector(json!({
                "action": { "type": "string", "enum": ["list", "add", "remove", "switch", "single"] },
                "wait_seconds": { "type": "integer", "description": "Default 4." }
            }))
        },
    },
    ToolSpec {
        name: "kg_item_action",
        title: "Item action",
        description: "Item requests without their own tool: favorite / unfavorite (item, 0x0907 -> 0x0908), card (item = the card, \
                      target = the equipment: 0x017A list then 0x017C compound, answer 0x017D), merge (item: all stacks of that \
                      item id, 0x096E -> 0x096F), expand (0x0B14 ask, confirm=true sends 0x0B16 -> 0x0B18) and take_off_all \
                      (0x0BAE). Waits until the items state or the inventory changes and returns them.",
        read_only: false,
        schema: || {
            with_selector(json!({
                "action": { "type": "string", "enum": ["favorite", "unfavorite", "card", "merge", "expand", "take_off_all"] },
                "target_index": { "type": "integer", "description": "card: inventory index of the equipment." },
                "target_item_id": { "type": "integer", "description": "card: item id of the equipment." },
                "confirm": { "type": "boolean", "description": "expand: answer yes to the offer (default false = cancel)." },
                "wait_seconds": { "type": "integer", "description": "Default 5." }
            }))
        },
    },
];

fn selector(args: &Args) -> Result<Option<ItemSelector>, String> {
    let index = args.int("index")?.map(|value| u16::try_from(value).map_err(|_| "index out of range".to_owned())).transpose()?;
    let item_id = args.int("item_id")?.map(|value| u32::try_from(value).map_err(|_| "item_id out of range".to_owned())).transpose()?;
    let name = args.string("name");
    Ok((index.is_some() || item_id.is_some() || name.is_some()).then_some(ItemSelector {
        index,
        item_id,
        name,
        slot: None,
    }))
}

fn required_selector(args: &Args) -> Result<ItemSelector, String> {
    selector(args)?.ok_or_else(|| "Give index, item_id or name.".to_owned())
}

fn inventory_item(state: &Value, index: u64) -> Option<&Value> {
    state["inventory"].as_array()?.iter().find(|item| item["index"].as_u64() == Some(index))
}

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    Some(match name {
        "kg_use_item" => use_item(args, context),
        "kg_drop_item" => drop_item(args, context),
        "kg_identify" => identify(args, context),
        "kg_inventory" => call_json(context, Op::Items(ItemsOp::Inventory { tab: args.string("tab") })).map(ToolResult::json),
        "kg_item_info" => (|| {
            let item_id = match selector(args)? {
                Some(ItemSelector { item_id: Some(id), index: None, name: None, .. }) => Some(id),
                _ => None,
            };
            let item = if item_id.is_some() { None } else { Some(required_selector(args)?) };
            call_json(context, Op::Items(ItemsOp::Info { item_id, item })).map(ToolResult::json)
        })(),
        "kg_equip_switch" => equip_switch(args, context),
        "kg_item_action" => item_action(args, context),
        _ => return None,
    })
}

fn use_item(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let item = required_selector(args)?;
    let wait = wait_seconds(args, 4)?;
    let before = state(context, 0)?;
    let count_before = before.pointer("/items/use_count").and_then(Value::as_u64).unwrap_or(0);
    let total_before = before["chat_total"].as_u64().unwrap_or(0);
    let queued = call_json(context, Op::Items(ItemsOp::Use { item }))?;
    let (after, done, _) = wait_for(context, wait, u64::MAX, |state| {
        state.pointer("/items/use_count").and_then(Value::as_u64).unwrap_or(0) > count_before
    })?;
    // HP arrives in its own UpdateStat right after the ack.
    std::thread::sleep(Duration::from_millis(300));
    let after = if done { state(context, 30)? } else { after };
    Ok(ToolResult::json(json!({
        "done": done,
        "queued": queued,
        "result": after.pointer("/items/last_use"),
        "hp_before": before["player"]["hp"], "hp_after": after["player"]["hp"],
        "sp_before": before["player"]["sp"], "sp_after": after["player"]["sp"],
        "new_chat": super::super::server::new_chat_lines(&after, total_before),
    })))
}

fn drop_item(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let item = required_selector(args)?;
    let amount = u16::try_from(args.int("amount")?.unwrap_or(1).max(1)).map_err(|_| "amount out of range".to_owned())?;
    let wait = wait_seconds(args, 4)?;
    let before = state(context, 0)?;
    let ground_before: Vec<u64> = before["ground_items"].as_array().map(|items| items.iter().filter_map(|item| item["id"].as_u64()).collect()).unwrap_or_default();
    let queued = call_json(context, Op::Items(ItemsOp::Drop { item, amount }))?;
    let index = queued["index"].as_u64().unwrap_or(u64::MAX);
    let item_id = queued["item_id"].as_u64();
    let amount_before = inventory_item(&before, index).and_then(|item| item["amount"].as_u64()).unwrap_or(0);
    let (after, done, _) = wait_for(context, wait, u64::MAX, |state| {
        let amount_now = inventory_item(state, index).and_then(|item| item["amount"].as_u64()).unwrap_or(0);
        let ground_new = state["ground_items"].as_array().is_some_and(|items| {
            items.iter().any(|ground| ground["item_id"].as_u64() == item_id && !ground_before.contains(&ground["id"].as_u64().unwrap_or(0)))
        });
        amount_now + u64::from(amount) <= amount_before && ground_new
    })?;
    let new_ground: Vec<Value> = after["ground_items"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|ground| ground["item_id"].as_u64() == item_id && !ground_before.contains(&ground["id"].as_u64().unwrap_or(0)))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    Ok(ToolResult::json(json!({
        "done": done,
        "queued": queued,
        "amount_before": amount_before,
        "amount_after": inventory_item(&after, index).and_then(|item| item["amount"].as_u64()).unwrap_or(0),
        "ground_items": new_ground,
    })))
}

fn identify(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let item = selector(args)?;
    let wait = wait_seconds(args, 6)?;
    let deadline = Instant::now() + wait;
    let before = state(context, 0)?;
    let mut used_magnifier = false;
    if before.pointer("/items/identify_list").and_then(Value::as_array).is_none_or(|list| list.is_empty()) {
        call_json(
            context,
            Op::Items(ItemsOp::Use {
                item: ItemSelector { index: None, item_id: Some(MAGNIFIER), name: None, slot: None },
            }),
        )?;
        used_magnifier = true;
        let (current, opened, _) = wait_for(context, wait, u64::MAX, |state| {
            state.pointer("/items/identify_list").and_then(Value::as_array).is_some_and(|list| !list.is_empty())
        })?;
        if !opened {
            return Err(format!(
                "The appraisal list did not open (no Magnifier, or nothing unidentified). Chat: {}",
                current["chat"]
            ));
        }
    }
    let queued = call_json(context, Op::Items(ItemsOp::Identify { item }))?;
    let index = queued["index"].as_u64().unwrap_or(u64::MAX);
    let remaining = deadline.saturating_duration_since(Instant::now()).max(Duration::from_secs(2));
    let (after, done, _) = wait_for(context, remaining, u64::MAX, |state| {
        inventory_item(state, index).is_some_and(|item| item["identified"].as_bool() == Some(true))
    })?;
    Ok(ToolResult::json(json!({
        "done": done,
        "used_magnifier": used_magnifier,
        "queued": queued,
        "item": inventory_item(&after, index),
        "chat": after["chat"],
    })))
}

fn equip_switch(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let action = args.string("action").unwrap_or_else(|| "list".to_owned());
    let item = selector(args)?;
    let wait = wait_seconds(args, 4)?;
    let before = state(context, 0)?;
    let list_before = before.pointer("/items/equip_switch").cloned();
    let queued = call_json(context, Op::Items(ItemsOp::EquipSwitch { action: action.clone(), item }))?;
    if action == "list" {
        return Ok(ToolResult::json(queued));
    }
    let (after, done, _) = wait_for(context, wait, u64::MAX, |state| state.pointer("/items/equip_switch").cloned() != list_before)?;
    // "switch" and "single" swap worn and stored items: the list content can stay equal, so give the server a moment.
    if !done {
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(ToolResult::json(json!({
        "changed": done,
        "queued": queued,
        "equip_switch": after.pointer("/items/equip_switch"),
        "equipment": after["equipment"],
        "chat": after["chat"],
    })))
}

fn item_action(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let action = args.string("action").ok_or_else(|| "Give action.".to_owned())?;
    let item = selector(args)?;
    let target_index = args.int("target_index")?.map(|value| u16::try_from(value).map_err(|_| "target_index out of range".to_owned())).transpose()?;
    let target_item_id = args.int("target_item_id")?.map(|value| u32::try_from(value).map_err(|_| "target_item_id out of range".to_owned())).transpose()?;
    let target = (target_index.is_some() || target_item_id.is_some()).then_some(ItemSelector { index: target_index, item_id: target_item_id, name: None, slot: None });
    let confirm = args.bool("confirm", false);
    let wait = wait_seconds(args, 5)?;
    let snapshot = |state: &Value| (state["items"].clone(), state["inventory"].clone(), state["equipment"].clone());
    let before = state(context, 0)?;
    let before_snapshot = snapshot(&before);
    let mut before_snapshot = before_snapshot;
    let mut queued = call_json(context, Op::Items(ItemsOp::Action { action: action.clone(), item: item.clone(), target: None, confirm }))?;
    // Card: the first call asks for the list (0x017A); compound once 0x017B has arrived.
    if action == "card" {
        let (_, opened, _) = wait_for(context, wait, u64::MAX, |state| {
            state.pointer("/items/composition_list").and_then(Value::as_array).is_some_and(|list| !list.is_empty())
        })?;
        if !opened {
            return Err("The card list (0x017B) did not open: the card fits no equipment in the inventory.".to_owned());
        }
        let target = target.ok_or_else(|| "card needs target_index or target_item_id.".to_owned())?;
        // Snapshot before the compound request so a fast 0x017D is not missed.
        before_snapshot = snapshot(&state(context, 0)?);
        queued = call_json(context, Op::Items(ItemsOp::Action { action: "compound".to_owned(), item, target: Some(target), confirm }))?;
    }
    let (after, changed, _) = wait_for(context, wait, u64::MAX, |state| snapshot(state) != before_snapshot)?;
    std::thread::sleep(Duration::from_millis(200));
    let after = if changed { state(context, 30)? } else { after };
    Ok(ToolResult::json(json!({
        "changed": changed,
        "queued": queued,
        "items": after["items"],
        "inventory": after["inventory"],
        "chat": after["chat"],
    })))
}

impl Client {
    fn mcp_item_entry(&self, item: &korangar_networking::InventoryItem<crate::world::ResourceMetadata>) -> Value {
        let mut value = super::super::features::item_json(item);
        let items = self.client_state.follow(client_state().items());
        value["identified"] = json!(item.is_identified());
        value["tab"] = json!(InventoryTab::of(item.item_type).name());
        value["favorite"] = json!(items.favorites.contains(&item.index));
        value["cards"] = json!(item.slot);
        value
    }

    /// The `items` part of `kg_get_state`.
    pub(crate) fn mcp_items_json(&self) -> Value {
        let items = self.client_state.follow(client_state().items());
        let indices = |list: &[InventoryIndex]| list.iter().map(|index| index.0).collect::<Vec<u16>>();
        json!({
            "weight": items.weight,
            "max_weight": items.maximum_weight,
            "weight_percent": items.weight_percent(),
            "weight_limit_percent": items.weight_limit_percent,
            "attack_range": items.attack_range,
            "ammunition": items.ammunition.map(|index| index.0),
            "identify_list": indices(&items.identify_list),
            "composition_list": indices(&items.composition_list),
            "merge_list": indices(&items.merge_list),
            "item_list_window": items.item_list_window,
            "favorites": indices(&items.favorites),
            "equip_switch": items.equip_switch.iter().map(|(index, position)| json!({ "index": index.0, "position": position })).collect::<Vec<_>>(),
            "inventory_expansion": items.inventory_expansion,
            "capacity": 100 + u32::from(items.inventory_expansion),
            "expansion_offer": items.expansion_offer.map(|item_id| item_id.0),
            "info_item": items.info_item.map(|item_id| item_id.0),
            "quantity_target": items.quantity_target.map(|(buy, row, remove)| json!({ "buy": buy, "row": row, "remove": remove })),
            "show_equip": items.show_equip,
            "param_change": items.param_change,
            "equip_tab": items.equip_tab,
            "book": items.book.map(|(book_id, page)| json!({ "book_id": book_id, "page": page })),
            "bound": indices(&items.bound),
            "use_count": items.use_count,
            "last_use": items.last_use.as_ref().map(|last| json!({
                "index": last.index.0, "item_id": last.item_id.0, "amount_left": last.amount_left, "success": last.success,
            })),
        })
    }

    fn mcp_items_queue(&mut self, input: ItemsInput) {
        self.input_event_buffer.push(InputEvent::Items(input));
    }

    pub(crate) fn mcp_items_op(&mut self, op: ItemsOp) -> Result<Value, String> {
        match op {
            ItemsOp::Use { item } => {
                self.mcp_require_in_game()?;
                let found = self.mcp_find_item(&item, Some(false))?;
                let entry = self.mcp_item_entry(found);
                let index = found.index;
                self.mcp_items_queue(ItemsInput::UseItem { index });
                Ok(json!({ "queued": "use_item", "index": index.0, "item_id": entry["item_id"], "item": entry }))
            }
            ItemsOp::Drop { item, amount } => {
                self.mcp_require_in_game()?;
                let found = self.mcp_find_item(&item, Some(false))?;
                let entry = self.mcp_item_entry(found);
                let index = found.index;
                let have = entry["amount"].as_u64().unwrap_or(1);
                if u64::from(amount) > have {
                    return Err(format!("Only {have} of {} in the inventory.", entry["name"]));
                }
                self.mcp_items_queue(ItemsInput::DropItem { index, amount });
                Ok(json!({ "queued": "drop_item", "index": index.0, "item_id": entry["item_id"], "amount": amount }))
            }
            ItemsOp::Identify { item } => {
                self.mcp_require_in_game()?;
                let list = self.client_state.follow(client_state().items()).identify_list.clone();
                let index = match item {
                    Some(item) => self.mcp_find_item(&item, None)?.index,
                    None => *list.first().ok_or_else(|| "The appraisal list is empty.".to_owned())?,
                };
                if !list.contains(&index) {
                    return Err(format!("Item {} is not in the appraisal list {:?}.", index.0, list.iter().map(|index| index.0).collect::<Vec<_>>()));
                }
                self.mcp_items_queue(ItemsInput::Identify { index: Some(index) });
                Ok(json!({ "queued": "identify", "index": index.0 }))
            }
            ItemsOp::Inventory { tab } => {
                let wanted = tab.as_deref().unwrap_or("all").to_ascii_lowercase();
                let entries: Vec<Value> = self
                    .client_state
                    .follow(client_state().inventory().items())
                    .iter()
                    .map(|item| self.mcp_item_entry(item))
                    .filter(|entry| match wanted.as_str() {
                        "all" => true,
                        "favorite" => entry["favorite"] == json!(true),
                        tab => entry["tab"] == json!(tab),
                    })
                    .collect();
                let mut value = self.mcp_items_json();
                value["tab"] = json!(wanted);
                value["count"] = json!(entries.len());
                value["items"] = json!(entries);
                Ok(value)
            }
            ItemsOp::Info { item_id, item } => {
                let (item_id, identified) = match (item_id, item) {
                    (Some(item_id), _) => (ItemId(item_id), true),
                    (None, Some(item)) => {
                        let found = self.mcp_find_item(&item, None)?;
                        (found.item_id, found.is_identified())
                    }
                    (None, None) => return Err("Give item_id or an inventory item.".to_owned()),
                };
                let info = self.library.get::<ItemInfo>(item_id);
                let name = |is_identified| self.library.get::<ItemName>(ItemNameKey { item_id, is_identified }).to_string();
                Ok(json!({
                    "item_id": item_id.0,
                    "identified": identified,
                    "name": name(identified),
                    "identified_name": name(true),
                    "unidentified_name": name(false),
                    "description": info.description(identified),
                    "slot_count": info.slot_count(),
                    "class_num": info.class_num(),
                }))
            }
            ItemsOp::EquipSwitch { action, item } => {
                if action != "list" {
                    self.mcp_require_in_game()?;
                }
                let input = match (action.as_str(), item) {
                    ("list", _) => None,
                    ("switch", _) => Some(ItemsInput::EquipSwitchAll),
                    ("add", Some(item)) => {
                        let found = self.mcp_find_item(&item, None)?;
                        let position = match &found.details {
                            korangar_networking::InventoryItemDetails::Equippable { equip_position, .. } => *equip_position,
                            _ => return Err(format!("{} is not equipment.", found.metadata.name)),
                        };
                        Some(ItemsInput::EquipSwitchAdd { index: found.index, position })
                    }
                    ("remove", Some(item)) => Some(ItemsInput::EquipSwitchRemove { index: self.mcp_find_item(&item, None)?.index }),
                    ("single", Some(item)) => Some(ItemsInput::EquipSwitchSingle { index: self.mcp_find_item(&item, None)?.index }),
                    (other, _) => return Err(format!("Unknown action '{other}' or missing item.")),
                };
                if let Some(input) = input {
                    self.mcp_items_queue(input);
                }
                Ok(json!({ "action": action, "equip_switch": self.mcp_items_json()["equip_switch"].clone() }))
            }
            ItemsOp::Action { action, item, target, confirm } => {
                self.mcp_require_in_game()?;
                let input = match (action.as_str(), item) {
                    ("favorite" | "unfavorite", Some(item)) => ItemsInput::SetFavorite {
                        index: self.mcp_find_item(&item, None)?.index,
                        favorite: action == "favorite",
                    },
                    ("card", Some(item)) => ItemsInput::RequestCompositionList { card_index: self.mcp_find_item(&item, Some(false))?.index },
                    ("compound", Some(item)) => {
                        let card_index = self.mcp_find_item(&item, Some(false))?.index;
                        let target = target.ok_or_else(|| "Missing the equipment.".to_owned())?;
                        let list = self.client_state.follow(client_state().items()).composition_list.clone();
                        let equip_index = match (target.index, target.item_id) {
                            (Some(index), _) => InventoryIndex(index),
                            (None, Some(item_id)) => *list
                                .iter()
                                .find(|index| {
                                    self.client_state
                                        .follow(client_state().inventory().items())
                                        .iter()
                                        .any(|entry| entry.index == **index && entry.item_id.0 == item_id)
                                })
                                .ok_or_else(|| format!("No item {item_id} in the card list."))?,
                            _ => return Err("Missing the equipment.".to_owned()),
                        };
                        if !list.contains(&equip_index) {
                            return Err(format!("Item {} is not in the card list {:?}.", equip_index.0, list.iter().map(|index| index.0).collect::<Vec<_>>()));
                        }
                        ItemsInput::Compound { card_index, equip_index }
                    }
                    ("merge", Some(item)) => {
                        let item_id = self.mcp_find_item(&item, None)?.item_id;
                        let indices: Vec<InventoryIndex> = self
                            .client_state
                            .follow(client_state().inventory().items())
                            .iter()
                            .filter(|entry| entry.item_id == item_id)
                            .map(|entry| entry.index)
                            .collect();
                        if indices.len() < 2 {
                            return Err(format!("Only {} stack(s) of item {}: nothing to merge.", indices.len(), item_id.0));
                        }
                        ItemsInput::Merge { indices }
                    }
                    ("expand", _) => match self.client_state.follow(client_state().items()).expansion_offer {
                        Some(_) => ItemsInput::ExtendInventory { confirm },
                        None => ItemsInput::OpenExtendInventory,
                    },
                    ("take_off_all", _) => ItemsInput::TakeOffAll,
                    (other, _) => return Err(format!("Unknown action '{other}' or missing item.")),
                };
                let name = format!("{input:?}");
                self.mcp_items_queue(input);
                Ok(json!({ "action": action, "input": name }))
            }
        }
    }
}
