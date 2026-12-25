//! MCP tool for the store search (`kg_search_store`): it fills the window's edits and presses its buttons through the
//! same input events as the window.

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::search_store::SearchStoreInput;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// Operations of the store search tool that run on the main thread.
#[derive(Debug)]
pub enum SearchStoreOp {
    State,
    /// Fills the edits, sets the kind and the partial box, then presses find.
    Search {
        kind: u8,
        item: String,
        card: String,
        minimum: String,
        maximum: String,
        partial: Option<bool>,
    },
    Input(SearchStoreInput),
}

pub const TOOLS: &[ToolSpec] = &[ToolSpec {
    name: "kg_search_store",
    title: "Store search",
    description: "Store search (Universal Catalog) through the original window. action: state (default) | search (item, \
                  card, minimum, maximum, kind 0 sell / 1 buying, partial: fills the edits and presses find, 0x0835) | \
                  next (0x0838 when the list needs it) | prev | click (row on the page: the shop name click, 0x083C; \
                  answers yes to MSI 1785 with confirm) | close (0x083B). Returns the search state.",
    read_only: false,
    schema: || {
        json!({ "type": "object", "properties": {
            "action": { "type": "string", "enum": ["state", "search", "next", "prev", "click", "close"] },
            "item": { "type": "string" },
            "card": { "type": "string" },
            "minimum": { "type": "string" },
            "maximum": { "type": "string" },
            "kind": { "type": "integer" },
            "partial": { "type": "boolean" },
            "row": { "type": "integer" },
            "confirm": { "type": "boolean", "description": "click: answer the MSI 1785 question (default true)." }
        }})
    },
}];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    if name != "kg_search_store" {
        return None;
    }
    Some((|| {
        let text = |key: &str| args.string(key).unwrap_or_default();
        let op = match args.string("action").as_deref().unwrap_or("state") {
            "state" => SearchStoreOp::State,
            "search" => SearchStoreOp::Search {
                kind: args.int("kind")?.unwrap_or(0).clamp(0, 1) as u8,
                item: text("item"),
                card: text("card"),
                minimum: text("minimum"),
                maximum: text("maximum"),
                partial: args.0.get("partial").and_then(Value::as_bool),
            },
            "next" => SearchStoreOp::Input(SearchStoreInput::Next),
            "prev" => SearchStoreOp::Input(SearchStoreInput::Prev),
            "click" => {
                let row = args.int("row")?.unwrap_or(0).max(0) as usize;
                let confirm = args.0.get("confirm").and_then(Value::as_bool).unwrap_or(true);
                let value = call_json(context, Op::SearchStore(SearchStoreOp::Input(SearchStoreInput::Row { row, shop: true })))?;
                let value = match value.pointer("/windows/question").and_then(Value::as_bool) {
                    Some(true) => call_json(context, Op::SearchStore(SearchStoreOp::Input(SearchStoreInput::Confirm { accept: confirm })))?,
                    _ => value,
                };
                return Ok(ToolResult::json(value));
            }
            "close" => SearchStoreOp::Input(SearchStoreInput::Close),
            other => return Err(format!("Unknown action '{other}'.")),
        };
        call_json(context, Op::SearchStore(op)).map(ToolResult::json)
    })())
}

impl Client {
    /// The store search state as the window shows it.
    pub(crate) fn mcp_search_store_json(&self) -> Value {
        let search = self.client_state.follow(client_state().search_store());
        let open = |class| self.interface.is_window_with_class_open(class);
        json!({
            "windows": { "search": open(WindowClass::SearchStore), "question": open(WindowClass::SearchStoreQuestion) },
            "effect": search.effect,
            "uses": search.uses,
            "kind": search.kind,
            "item": search.item_text,
            "card": search.card_text,
            "minimum": search.minimum_text,
            "maximum": search.maximum_text,
            "partial": search.partial,
            "searching": search.searching,
            "error": search.error,
            "page": search.page,
            "more_pages": search.more_pages,
            "buttons": search.buttons(),
            "selected": search.selected,
            "position": search.position,
            "rows": search.rows.iter().map(|row| json!({
                "account_id": row.account_id, "store_id": row.store_id, "shop": row.shop_name,
                "item_id": row.item.item_id.0, "name": row.item.metadata.name, "amount": row.amount, "price": row.price,
            })).collect::<Vec<_>>(),
        })
    }

    pub(crate) fn mcp_search_store_op(&mut self, op: SearchStoreOp) -> Result<Value, String> {
        match op {
            SearchStoreOp::State => {}
            SearchStoreOp::Input(input) => self.handle_search_store_input(input),
            SearchStoreOp::Search {
                kind,
                item,
                card,
                minimum,
                maximum,
                partial,
            } => {
                if !self.interface.is_window_with_class_open(WindowClass::SearchStore) {
                    return Err("The search window is not open (use the Universal Catalog first).".to_owned());
                }
                let search = self.client_state.follow_mut(client_state().search_store());
                search.item_text = item;
                search.card_text = card;
                search.minimum_text = minimum;
                search.maximum_text = maximum;
                let toggle = partial.is_some_and(|partial| partial != search.partial);
                self.handle_search_store_input(SearchStoreInput::Kind { kind });
                if toggle {
                    self.handle_search_store_input(SearchStoreInput::TogglePartial);
                }
                self.handle_search_store_input(SearchStoreInput::Find);
            }
        }
        Ok(self.mcp_search_store_json())
    }
}
