//! MCP tool for the Kafra storage (`kg_storage`) and the main-thread side of its operations. put / get queue the
//! request (0x0364 / 0x0365) directly, skipping the drop handlers and the amount box; the other actions queue the
//! input event of the matching window control. log builds a 0x09DA, serializes it and parses it back like a received
//! packet before handing it to the storage handler.

use ragnarok_bytes::{ByteReader, ByteWriter};
use ragnarok_packets::{GuildStorageLogEntry, GuildStorageLogPacket, ItemId, PacketExt};
use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::item_name::ItemNameStatePathExt;
use crate::features::storage::{StorageInput, StorageStatePathExt};
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::state::inventory::InventoryPathExt;
use crate::state::{ClientStatePathExt, client_state};

/// Operations of the storage tool that run on the main thread.
#[derive(Debug)]
pub enum StorageOp {
    State,
    /// Deposit an inventory item (by item id or inventory index).
    Put { item_id: Option<u32>, index: Option<u16>, amount: u32 },
    /// Withdraw a storage item (by item id or zero based storage index).
    Get { item_id: Option<u32>, index: Option<u16>, amount: u32 },
    Tab { tab: usize },
    Search { text: String },
    Close,
    /// A filter check button (0..7).
    Filter { category: usize },
    /// An entry of the sort combo (0..2).
    Sort { index: usize },
    /// A synthetic 0x09DA.
    Log { result: u16, entries: Vec<Value> },
    LogTab { tab: usize },
    LogPage { next: bool },
    LogClose,
}

pub const TOOLS: &[ToolSpec] = &[ToolSpec {
    name: "kg_storage",
    title: "Kafra storage",
    description: "Kafra storage through the original storage window (open it with an NPC or @storage). action: state \
                  (default) | put (item_id or inventory index, amount: sends 0x0364 directly; a real drop goes \
                  through the amount box, use kg_mouse drag) | get (item_id or storage index, amount: sends 0x0365 \
                  directly) | tab (0..7: Item Cash Armor Wpn Cstm Ammo Card Misc) | search (text of the search box, \
                  then the search button) | close (the close button) | filter (category 0..7: a filter check button) | \
                  sort (index 0..2: an entry of the sort combo) | log (result, entries [{item_id, amount, action, name, \
                  time, attribute, identified}]: a synthetic 0x09DA through the packet parser and the handler) | \
                  log_tab (tab 0..2) | log_page (next) | log_close. Returns the storage state.",
    read_only: false,
    schema: || {
        json!({ "type": "object", "properties": {
            "action": { "type": "string", "enum": [
                "state", "put", "get", "tab", "search", "close", "filter", "sort", "log", "log_tab", "log_page", "log_close"
            ] },
            "item_id": { "type": "integer", "description": "put / get: item id." },
            "index": { "type": "integer", "description": "put: inventory index; get: storage index; sort: 0..2." },
            "amount": { "type": "integer", "description": "put / get: amount (default 1)." },
            "tab": { "type": "integer", "description": "tab: 0..7; log_tab: 0..2." },
            "text": { "type": "string", "description": "search: the text of the search box." },
            "category": { "type": "integer", "description": "filter: 0..7." },
            "result": { "type": "integer", "description": "log: the 0x09DA result (0 more follow, 1 last, 2 none)." },
            "entries": { "type": "array", "description": "log: the entries." },
            "next": { "type": "boolean", "description": "log_page: true next, false previous." }
        }})
    },
}];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    if name != "kg_storage" {
        return None;
    }
    Some((|| {
        let item_id = args.int("item_id")?.map(|id| id as u32);
        let index = args.int("index")?.map(|index| index as u16);
        let amount = args.int("amount")?.unwrap_or(1).max(1) as u32;
        let op = match args.string("action").as_deref().unwrap_or("state") {
            "state" => StorageOp::State,
            "put" => StorageOp::Put { item_id, index, amount },
            "get" => StorageOp::Get { item_id, index, amount },
            "tab" => StorageOp::Tab {
                tab: args.int("tab")?.ok_or("tab needs tab")?.clamp(0, 7) as usize,
            },
            "search" => StorageOp::Search {
                text: args.string("text").unwrap_or_default(),
            },
            "close" => StorageOp::Close,
            "filter" => StorageOp::Filter {
                category: args.int("category")?.ok_or("filter needs category")?.clamp(0, 7) as usize,
            },
            "sort" => StorageOp::Sort {
                index: args.int("index")?.ok_or("sort needs index")?.clamp(0, 2) as usize,
            },
            "log" => StorageOp::Log {
                result: args.int("result")?.unwrap_or(1).clamp(0, i64::from(u16::MAX)) as u16,
                entries: args.0.get("entries").and_then(Value::as_array).cloned().unwrap_or_default(),
            },
            "log_tab" => StorageOp::LogTab {
                tab: args.int("tab")?.unwrap_or(0).clamp(0, 2) as usize,
            },
            "log_page" => StorageOp::LogPage { next: args.bool("next", true) },
            "log_close" => StorageOp::LogClose,
            other => return Err(format!("Unknown action '{other}'.")),
        };
        call_json(context, Op::Storage(op)).map(ToolResult::json)
    })())
}

/// One log entry from the JSON of the log action.
fn log_entry(value: &Value) -> GuildStorageLogEntry {
    let int = |name: &str| value.get(name).and_then(Value::as_i64).unwrap_or(0);
    let text = |name: &str| value.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    GuildStorageLogEntry {
        id: int("id") as u32,
        item_id: ItemId(int("item_id") as u32),
        amount: int("amount") as i32,
        action: int("action") as u8,
        refine: int("refine") as i32,
        unique_id: int("unique_id"),
        identified: value.get("identified").and_then(Value::as_i64).unwrap_or(1) as u8,
        item_type: int("item_type") as u16,
        cards: [0; 4],
        name: text("name"),
        time: text("time"),
        attribute: int("attribute") as u8,
    }
}

impl Client {
    /// The storage as the window shows it (all items, plus the rows of the current tab and search).
    pub(crate) fn mcp_storage_json(&self) -> Value {
        let storage = self.client_state.follow(client_state().storage());
        let names = self.client_state.follow(client_state().item_name().sources());
        let item = |item: &korangar_networking::InventoryItem<crate::world::ResourceMetadata>| {
            json!({
                "index": item.index.0,
                "item_id": item.item_id.0,
                "item_type": item.item_type,
                "name": item.metadata.name,
                "row_name": crate::features::storage::row_name(item, names),
                "amount": crate::features::storage::amount_of(item),
                "grade_icon": crate::features::storage::grade_icon(item),
            })
        };
        let log_rows = crate::features::storage::windows::log_rows(&storage.log, storage.log_tab);
        json!({
            "open": storage.open,
            "window_open": self.interface.is_window_with_class_open(WindowClass::Storage),
            "quantity_open": self.interface.is_window_with_class_open(WindowClass::StorageQuantity),
            "quantity_text": storage.quantity_text,
            "current": storage.current,
            "maximum": storage.maximum,
            "tab": storage.tab.get(),
            "search": storage.search,
            "closing": storage.closing,
            "filters": storage.filters,
            "filter_windows": crate::features::storage::FILTER_CLASSES.map(|class| self.interface.is_window_with_class_open(class)),
            "sort": storage.sort,
            "items": storage.items.iter().map(item).collect::<Vec<_>>(),
            "rows": crate::features::storage::visible_items(&storage.items, storage.tab.get(), &storage.search, storage.sort, names)
                .into_iter()
                .map(item)
                .collect::<Vec<_>>(),
            "log": {
                "open": self.interface.is_window_with_class_open(WindowClass::StorageLog),
                "tab": storage.log_tab,
                "page": storage.log_page,
                "pending": storage.log_pending.len(),
                "rows": log_rows
                    .into_iter()
                    .map(|(entry, name)| json!({
                        "item": name,
                        "item_id": entry.item_id.0,
                        "amount": entry.amount,
                        "action": entry.action,
                        "name": entry.name,
                        "time": entry.time,
                        "attribute": entry.attribute,
                    }))
                    .collect::<Vec<_>>(),
            },
        })
    }

    /// Serializes a 0x09DA, parses it back (`PacketExt::packet_from_bytes`, the variable length header included) and
    /// hands the result to the handler of `StorageEvent::GuildLog`.
    fn mcp_storage_log(&mut self, result: u16, entries: &[Value]) -> Result<(), String> {
        let packet = GuildStorageLogPacket {
            result,
            amount: entries.len() as u16,
            entries: entries.iter().map(log_entry).collect(),
        };
        let mut writer = ByteWriter::new();
        packet.packet_to_bytes(&mut writer).map_err(|error| format!("{error:?}"))?;
        let bytes = writer.into_inner();
        let mut reader = ByteReader::without_metadata(&bytes);
        let parsed = GuildStorageLogPacket::packet_from_bytes(&mut reader).map_err(|error| format!("{error:?}"))?;
        self.storage_guild_log(parsed.result, parsed.entries);
        Ok(())
    }

    pub(crate) fn mcp_storage_op(&mut self, op: StorageOp) -> Result<Value, String> {
        // The log window works without the storage window.
        let input = match op {
            StorageOp::Log { result, entries } => {
                self.mcp_storage_log(result, &entries)?;
                return Ok(self.mcp_storage_json());
            }
            StorageOp::LogTab { tab } => StorageInput::LogTab { tab },
            StorageOp::LogPage { next } => StorageInput::LogPage { next },
            StorageOp::LogClose => StorageInput::LogClose,
            StorageOp::State => return Ok(self.mcp_storage_json()),
            _ if !self.client_state.follow(client_state().storage().open()) => return Err("The storage is not open.".to_owned()),
            StorageOp::Put { item_id, index, amount } => {
                let inventory = self.client_state.follow(client_state().inventory().items());
                let item = inventory
                    .iter()
                    .find(|item| index.is_some_and(|index| item.index.0 == index) || item_id.is_some_and(|id| item.item_id.0 == id))
                    .ok_or("No such inventory item (give item_id or index).")?;
                StorageInput::Put { index: item.index, amount }
            }
            StorageOp::Get { item_id, index, amount } => {
                let items = self.client_state.follow(client_state().storage().items());
                let item = items
                    .iter()
                    .find(|item| index.is_some_and(|index| item.index.0 == index) || item_id.is_some_and(|id| item.item_id.0 == id))
                    .ok_or("No such storage item (give item_id or index).")?;
                StorageInput::Take { index: item.index.0, amount }
            }
            StorageOp::Tab { tab } => {
                self.client_state.follow(client_state().storage()).tab.set(tab);
                return Ok(self.mcp_storage_json());
            }
            StorageOp::Search { text } => {
                *self.client_state.follow_mut(client_state().storage().search_text()) = text;
                StorageInput::Search
            }
            StorageOp::Close => StorageInput::Close,
            StorageOp::Filter { category } => StorageInput::Filter { category },
            StorageOp::Sort { index } => StorageInput::Sort { index },
        };
        self.input_event_buffer.push(InputEvent::Storage(input));
        Ok(json!({ "queued": true, "storage": self.mcp_storage_json() }))
    }
}
