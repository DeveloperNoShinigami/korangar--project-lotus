//! MCP tool for the cash shop (`kg_cash_shop`) and the main-thread side of its operations.

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::cash_shop::CashShopInput;
use crate::features::cash_shop::CashShopStatePathExt;
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// Operations of `kg_cash_shop` that run on the main thread.
#[derive(Debug)]
pub enum CashShopOp {
    State,
    Open { tab: u32 },
    Close,
    List,
    Buy { item_id: u32, amount: u32, tab: u16 },
    NpcBuy { item_id: u32, amount: u16 },
    Sale { open: bool },
    Inject(Vec<u8>),
    /// The exact bytes of the 0x0848 / 0x0AEF / 0x0AFC packets this client sent.
    Sent,
    /// Puts an item into the cart (the add button of a cell).
    CartAdd { item_id: u32, tab: u16, price: u32 },
    /// Sets the "Use Free points" edit.
    SetPoints(String),
}

pub const TOOLS: &[ToolSpec] = &[ToolSpec {
    name: "kg_cash_shop",
    title: "Cash shop",
    description: "Cash shop. op: state (default: points, tab, items, last buy), open {tab} (0x0B6D), close (0x084A), list (0x08C9), \
                  buy {item_id, amount, tab} (0x0848), npc_buy {item_id, amount} (0x0288, NPC cash shop), sale_open / sale_close \
                  (0x09B4 / 0x09BC).",
    read_only: false,
    schema: || {
        json!({ "type": "object", "properties": {
            "op": { "type": "string", "enum": ["state", "open", "close", "list", "buy", "npc_buy", "sale_open", "sale_close", "inject", "sent", "cart_add", "set_points"] },
            "price": { "type": "integer" },
            "points": { "type": "string" },
            "tab": { "type": "integer" },
            "item_id": { "type": "integer" },
            "amount": { "type": "integer" },
            "hex": { "type": "string", "description": "inject: map-server packet bytes as hex pairs (parsed like server data)." }
        }})
    },
}];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    if name != "kg_cash_shop" {
        return None;
    }
    let tab = args.int("tab").ok().flatten().unwrap_or(0);
    let amount = args.int("amount").ok().flatten().unwrap_or(1);
    let op = match args.string("op").as_deref().unwrap_or("state") {
        "state" => CashShopOp::State,
        "open" => CashShopOp::Open { tab: tab as u32 },
        "close" => CashShopOp::Close,
        "list" => CashShopOp::List,
        "inject" => {
            let hex: String = match args.string("hex") {
                Some(hex) => hex.chars().filter(|c| !c.is_whitespace()).collect(),
                None => return Some(Err("inject needs hex".to_owned())),
            };
            let bytes: Result<Vec<u8>, _> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16)).collect();
            match bytes {
                Ok(bytes) => CashShopOp::Inject(bytes),
                Err(error) => return Some(Err(format!("bad hex: {error}"))),
            }
        }
        "sent" => CashShopOp::Sent,
        "set_points" => CashShopOp::SetPoints(args.string("points").unwrap_or_default()),
        "cart_add" => match args.required_int("item_id") {
            Ok(item_id) => CashShopOp::CartAdd { item_id: item_id as u32, tab: tab as u16, price: args.int("price").ok().flatten().unwrap_or(0) as u32 },
            Err(error) => return Some(Err(error)),
        },
        "sale_open" => CashShopOp::Sale { open: true },
        "sale_close" => CashShopOp::Sale { open: false },
        "buy" => match args.required_int("item_id") {
            Ok(item_id) => CashShopOp::Buy { item_id: item_id as u32, amount: amount as u32, tab: tab as u16 },
            Err(error) => return Some(Err(error)),
        },
        "npc_buy" => match args.required_int("item_id") {
            Ok(item_id) => CashShopOp::NpcBuy { item_id: item_id as u32, amount: amount as u16 },
            Err(error) => return Some(Err(error)),
        },
        other => return Some(Err(format!("unknown op {other}"))),
    };
    Some(call_json(context, Op::CashShop(op)).map(ToolResult::json))
}

impl Client {
    pub(crate) fn mcp_cash_shop_json(&self) -> Value {
        let shop = self.client_state.follow(client_state().cash_shop());
        json!({
            "open": shop.open,
            "cash_points": shop.cash_points,
            "kafra_points": shop.kafra_points,
            "tab": shop.tab,
            "items": shop.items.iter().map(|(tab, item_id, price)| json!({ "tab": tab, "item_id": item_id, "price": price })).collect::<Vec<_>>(),
            "last_buy": shop.last_buy.map(|(item_id, result)| json!({ "item_id": item_id, "result": result })),
            "npc_open": shop.npc_open,
            "npc_items": shop.npc_items.iter().map(|(item_id, price, discount, kind)| json!({ "item_id": item_id, "price": price, "discount_price": discount, "type": kind })).collect::<Vec<_>>(),
            "last_npc_result": shop.last_npc_result,
            "sale_open": shop.sale_open,
            "window_open": self.interface.is_window_with_class_open(WindowClass::CashShop),
        })
    }

    pub(crate) fn mcp_cash_shop_op(&mut self, op: CashShopOp) -> Result<Value, String> {
        let input = match op {
            CashShopOp::State => return Ok(self.mcp_cash_shop_json()),
            CashShopOp::Inject(bytes) => {
                for event in korangar_networking::NetworkingSystem::<ragnarok_packets::handler::NoPacketCallback>::parse_map_server_packets(&bytes)? {
                    self.network_event_buffer.push(event);
                }
                return Ok(self.mcp_cash_shop_json());
            }
            CashShopOp::Sent => {
                let packets: Vec<String> = korangar_networking::NetworkingSystem::<ragnarok_packets::handler::NoPacketCallback>::sent_packets()
                    .iter()
                    .map(|bytes| bytes.iter().map(|byte| format!("{byte:02X}")).collect::<String>())
                    .collect();
                return Ok(json!({ "sent": packets }));
            }
            CashShopOp::SetPoints(points) => {
                *self.client_state.follow_mut(client_state().cash_shop().use_points()) = points;
                return Ok(self.mcp_cash_shop_json());
            }
            CashShopOp::CartAdd { item_id, tab, price } => {
                let name = self.client_state.follow(client_state().cash_shop().names()).iter().find(|(id, _)| *id == item_id).map_or_else(|| item_id.to_string(), |(_, name)| name.clone());
                CashShopInput::CartAdd { item_id, tab, price, name }
            }
            CashShopOp::Open { tab } => CashShopInput::Open { tab },
            CashShopOp::Close => CashShopInput::Close,
            CashShopOp::List => CashShopInput::List,
            CashShopOp::Buy { item_id, amount, tab } => CashShopInput::Buy { items: vec![(item_id, amount, tab)] },
            CashShopOp::NpcBuy { item_id, amount } => CashShopInput::NpcBuy { items: vec![(item_id, amount)] },
            CashShopOp::Sale { open } => CashShopInput::Sale { open },
        };
        self.mcp_require_in_game()?;
        self.input_event_buffer.push(InputEvent::CashShop(input));
        Ok(json!({ "queued": "cash_shop" }))
    }
}