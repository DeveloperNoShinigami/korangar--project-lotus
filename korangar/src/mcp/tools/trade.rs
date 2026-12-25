//! MCP tool for the player trade (`kg_trade`) and the main-thread side of its operations. Every action queues the
//! input event of the matching trade window control.

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::item_name::{ItemNameStatePathExt, card_table, row_pieces};
use crate::features::trade::{TradeInput, TradeItem, TradeStatePathExt};
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};
use crate::world::EntityType;

/// Operations of the trade tool that run on the main thread.
#[derive(Debug)]
pub enum TradeOp {
    State,
    /// Ask a player for a deal (by entity / account id or by name).
    Request { account_id: Option<u32>, name: Option<String> },
    Answer { accept: bool },
    /// Put an inventory item (by inventory index) into the deal.
    AddItem { index: u16, amount: u32 },
    /// Type the zeny box (the OK button sends it).
    SetZeny { text: String },
    Lock,
    Commit,
    Cancel,
}

pub const TOOLS: &[ToolSpec] = &[ToolSpec {
    name: "kg_trade",
    title: "Player trade",
    description: "Player trade through the original trade windows. action: state (default) | request (account_id or name of a \
                  nearby player) | accept | reject (the pending request box) | add_item (inventory index, amount: the same as \
                  dropping the item on the trade window) | zeny (text typed into the zeny box) | ok (sends the zeny box and \
                  locks) | trade (the Trade button, after both sides pressed OK) | cancel. Returns the trade state.",
    read_only: false,
    schema: || {
        json!({ "type": "object", "properties": {
            "action": { "type": "string", "enum": ["state", "request", "accept", "reject", "add_item", "zeny", "ok", "trade", "cancel"] },
            "account_id": { "type": "integer", "description": "request: account (entity) id of the player." },
            "name": { "type": "string", "description": "request: name of a nearby player." },
            "index": { "type": "integer", "description": "add_item: inventory index." },
            "amount": { "type": "integer", "description": "add_item: amount (default 1)." },
            "text": { "type": "string", "description": "zeny: the text of the zeny box." }
        }})
    },
}];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    if name != "kg_trade" {
        return None;
    }
    Some((|| {
        let op = match args.string("action").as_deref().unwrap_or("state") {
            "state" => TradeOp::State,
            "request" => TradeOp::Request {
                account_id: args.int("account_id")?.map(|id| id as u32),
                name: args.string("name"),
            },
            "accept" => TradeOp::Answer { accept: true },
            "reject" => TradeOp::Answer { accept: false },
            "add_item" => TradeOp::AddItem {
                index: args.int("index")?.ok_or("add_item needs index")? as u16,
                amount: args.int("amount")?.unwrap_or(1).max(1) as u32,
            },
            "zeny" => TradeOp::SetZeny {
                text: args.string("text").unwrap_or_default(),
            },
            "ok" => TradeOp::Lock,
            "trade" => TradeOp::Commit,
            "cancel" => TradeOp::Cancel,
            other => return Err(format!("Unknown action '{other}'.")),
        };
        call_json(context, Op::Trade(op)).map(ToolResult::json)
    })())
}

/// The character name: entity details carry party / guild lines below it.
fn first_line(details: &str) -> &str {
    details.lines().next().unwrap_or_default().trim()
}

impl Client {
    /// The deal as the trade window shows it.
    pub(crate) fn mcp_trade_json(&self) -> Value {
        let trade = self.client_state.follow(client_state().trade());
        let sources = self.client_state.follow(client_state().item_name().sources());
        let hex = |color: crate::graphics::Color| format!("#{:02x}{:02x}{:02x}", color.red_as_u8(), color.green_as_u8(), color.blue_as_u8());
        // The row name as 0x579D00 draws it: the composed text and every segment's colour and shadow.
        let items = |items: &[TradeItem]| -> Vec<Value> {
            items
                .iter()
                .map(|item| {
                    let pieces = row_pieces(&item.item, card_table(), sources, crate::graphics::Color::BLACK, |_| 0.0);
                    let name: String = pieces.iter().map(|piece| piece.text.as_str()).collect();
                    let pieces: Vec<Value> = pieces
                        .iter()
                        .map(|piece| json!({ "text": piece.text, "color": hex(piece.color), "shadow": hex(piece.shadow) }))
                        .collect();
                    json!({ "item_id": item.item_id.0, "name": name, "amount": item.amount, "pieces": pieces })
                })
                .collect()
        };
        json!({
            "open": trade.open,
            "window_open": self.interface.is_window_with_class_open(WindowClass::Exchange),
            "request_open": self.interface.is_window_with_class_open(WindowClass::ExchangeAccept),
            "partner": trade.partner_name,
            "partner_id": trade.partner_id,
            "partner_level": trade.partner_level,
            "request": trade.request.as_ref().map(|request| json!({ "name": request.name, "character_id": request.character_id, "level": request.level })),
            "my_items": items(&trade.my_items),
            "other_items": items(&trade.other_items),
            "my_zeny": trade.my_zeny,
            "other_zeny": trade.other_zeny,
            "my_locked": trade.my_locked,
            "other_locked": trade.other_locked,
            "committed": trade.committed,
            "zeny_text": trade.zeny_text,
            "screenshot": trade.screenshot,
            "quantity_open": self.interface.is_window_with_class_open(WindowClass::ExchangeQuantity),
            "quantity_text": trade.quantity_text,
        })
    }

    pub(crate) fn mcp_trade_op(&mut self, op: TradeOp) -> Result<Value, String> {
        let input = match op {
            TradeOp::State => return Ok(self.mcp_trade_json()),
            TradeOp::Request { account_id, name } => {
                self.mcp_require_in_game()?;
                let players = self.client_state.follow(client_state().entities());
                let player = players.iter().skip(1).find(|entity| {
                    entity.get_entity_type() == EntityType::Player
                        && (account_id.is_some_and(|id| entity.get_entity_id().0 == id)
                            || name.as_ref().is_some_and(|name| entity.get_details().is_some_and(|details| first_line(details).eq_ignore_ascii_case(name.trim()))))
                });
                let Some(player) = player else {
                    return Err("No such player nearby (give account_id or the name of a visible player).".to_owned());
                };
                TradeInput::Request {
                    account_id: ragnarok_packets::AccountId(player.get_entity_id().0),
                    name: player.get_details().map(|details| first_line(details).to_owned()).or(name).unwrap_or_default(),
                }
            }
            TradeOp::Answer { accept } => {
                if !self.interface.is_window_with_class_open(WindowClass::ExchangeAccept) {
                    return Err("There is no pending trade request.".to_owned());
                }
                TradeInput::Answer { accept }
            }
            TradeOp::AddItem { index, amount } => TradeInput::AddItem {
                index: ragnarok_packets::InventoryIndex(index),
                amount,
            },
            TradeOp::SetZeny { text } => {
                *self.client_state.follow_mut(client_state().trade().zeny_text()) = text;
                return Ok(self.mcp_trade_json());
            }
            TradeOp::Lock => TradeInput::Lock,
            TradeOp::Commit => TradeInput::Commit,
            TradeOp::Cancel => TradeInput::Cancel,
        };
        self.input_event_buffer.push(InputEvent::Trade(input));
        Ok(json!({ "queued": true, "trade": self.mcp_trade_json() }))
    }
}
