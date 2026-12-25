//! MCP tool for the pushcart (`kg_cart`) and the main-thread side of its operations. put / get / to_storage /
//! from_storage queue the request (0x0126..0x0129) directly, skipping the drop handlers and the amount box; toggle and
//! close queue the input events of Alt+W and the close button. select_packet builds a 0x097F, serializes it and
//! parses it back like a received packet before handing it to the cart handler.

use korangar_networking::CartEvent;
use ragnarok_bytes::{ByteReader, ByteWriter};
use ragnarok_packets::{PacketExt, SelectCartPacket};
use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::cart::{CartInput, CartMove, CartStatePathExt};
use crate::features::storage::StorageStatePathExt;
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::state::inventory::InventoryPathExt;
use crate::state::{ClientStatePathExt, client_state};

/// Operations of the cart tool that run on the main thread.
#[derive(Debug)]
pub enum CartOp {
    State,
    Toggle,
    Close,
    /// A move by item id or index of the source list (inventory, cart or storage).
    Move { kind: CartMove, item_id: Option<u32>, index: Option<u16>, amount: u32 },
    Change { number: u16 },
    Select { kind: u8 },
    /// A synthetic 0x097F.
    SelectPacket { identity: u32, carts: Vec<u8> },
}

pub const TOOLS: &[ToolSpec] = &[ToolSpec {
    name: "kg_cart",
    title: "Pushcart",
    description: "Pushcart through the original cart window. action: state (default) | toggle (Alt+W) | close (the close \
                  button) | put (inventory item_id or index, amount: sends 0x0126 directly) | get (cart item_id or \
                  index: 0x0127) | to_storage (cart item: 0x0129) | from_storage (storage item: 0x0128) | change (number: \
                  0x01AF) | select (kind: a button of the select cart window, 0x0980 / 0x01AF) | select_packet \
                  (identity, carts [kinds]: a synthetic 0x097F through the packet parser and the handler). Real drops \
                  and the Alt + right click go through kg_mouse. Returns the cart state.",
    read_only: false,
    schema: || {
        json!({ "type": "object", "properties": {
            "action": { "type": "string", "enum": [
                "state", "toggle", "close", "put", "get", "to_storage", "from_storage", "change", "select", "select_packet"
            ] },
            "item_id": { "type": "integer", "description": "Moves: item id in the source list." },
            "index": { "type": "integer", "description": "Moves: index in the source list (inventory, cart or zero based storage)." },
            "amount": { "type": "integer", "description": "Moves: amount (default 1)." },
            "number": { "type": "integer", "description": "change: the cart number." },
            "kind": { "type": "integer", "description": "select: the cart look." },
            "identity": { "type": "integer", "description": "select_packet: the identity of the 0x097F." },
            "carts": { "type": "array", "items": { "type": "integer" }, "description": "select_packet: the looks." }
        }})
    },
}];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    if name != "kg_cart" {
        return None;
    }
    Some((|| {
        let item_id = args.int("item_id")?.map(|id| id as u32);
        let index = args.int("index")?.map(|index| index as u16);
        let amount = args.int("amount")?.unwrap_or(1).max(1) as u32;
        let moving = |kind| CartOp::Move { kind, item_id, index, amount };
        let op = match args.string("action").as_deref().unwrap_or("state") {
            "state" => CartOp::State,
            "toggle" => CartOp::Toggle,
            "close" => CartOp::Close,
            "put" => moving(CartMove::Put),
            "get" => moving(CartMove::Take),
            "to_storage" => moving(CartMove::ToStorage),
            "from_storage" => moving(CartMove::FromStorage),
            "change" => CartOp::Change {
                number: args.int("number")?.ok_or("change needs number")?.clamp(0, i64::from(u16::MAX)) as u16,
            },
            "select" => CartOp::Select {
                kind: args.int("kind")?.ok_or("select needs kind")?.clamp(0, 255) as u8,
            },
            "select_packet" => CartOp::SelectPacket {
                identity: args.int("identity")?.unwrap_or(0) as u32,
                carts: args
                    .0
                    .get("carts")
                    .and_then(Value::as_array)
                    .map(|carts| carts.iter().filter_map(Value::as_u64).map(|kind| kind as u8).collect())
                    .unwrap_or_default(),
            },
            other => return Err(format!("Unknown action '{other}'.")),
        };
        call_json(context, Op::Cart(op)).map(ToolResult::json)
    })())
}

impl Client {
    /// The cart as the window shows it.
    pub(crate) fn mcp_cart_json(&self) -> Value {
        let cart = self.client_state.follow(client_state().cart());
        json!({
            "active": cart.active,
            "window_open": self.interface.is_window_with_class_open(WindowClass::Cart),
            "quantity_open": self.interface.is_window_with_class_open(WindowClass::CartQuantity),
            "quantity_text": cart.quantity_text,
            "select_open": self.interface.is_window_with_class_open(WindowClass::SelectCart),
            "select_identity": cart.select_identity,
            "select_carts": cart.select_carts,
            "count": cart.count,
            "maximum": cart.maximum,
            "weight": cart.weight,
            "maximum_weight": cart.maximum_weight,
            "alt_waiting": cart.alt_waiting,
            // 0x746B70 property 0x28 of the current map type (0x099B bit 9).
            "map_type": cart.map_type,
            "usable_here": cart.usable_here(),
            // [0x11394B0] (0x09BB result 1 / 0x09BF): storage moves go out as 0x09E4 / 0x09E3.
            "guild_storage": cart.guild_storage,
            "items": cart.items.iter().map(|item| json!({
                "index": item.index.0,
                "item_id": item.item_id.0,
                "name": item.metadata.name,
                "amount": crate::features::storage::amount_of(item),
                "grade_icon": crate::features::storage::grade_icon(item),
            })).collect::<Vec<_>>(),
        })
    }

    pub(crate) fn mcp_cart_op(&mut self, op: CartOp) -> Result<Value, String> {
        let input = match op {
            CartOp::State => return Ok(self.mcp_cart_json()),
            CartOp::Toggle => CartInput::ToggleWindow,
            CartOp::Close => CartInput::Close,
            CartOp::Change { number } => CartInput::Change { number },
            CartOp::Select { kind } => CartInput::Select { kind },
            CartOp::SelectPacket { identity, carts } => {
                let packet = SelectCartPacket { identity, carts };
                let mut writer = ByteWriter::new();
                packet.packet_to_bytes(&mut writer).map_err(|error| format!("{error:?}"))?;
                let bytes = writer.into_inner();
                let mut reader = ByteReader::without_metadata(&bytes);
                let parsed = SelectCartPacket::packet_from_bytes(&mut reader).map_err(|error| format!("{error:?}"))?;
                self.handle_cart_event(
                    CartEvent::SelectCart {
                        identity: parsed.identity,
                        carts: parsed.carts,
                    },
                    ragnarok_packets::ClientTick(0),
                );
                return Ok(self.mcp_cart_json());
            }
            CartOp::Move { kind, item_id, index, amount } => {
                let found = |items: &[korangar_networking::InventoryItem<crate::world::ResourceMetadata>]| {
                    items
                        .iter()
                        .find(|item| index.is_some_and(|index| item.index.0 == index) || item_id.is_some_and(|id| item.item_id.0 == id))
                        .map(|item| item.index.0)
                };
                let index = match kind {
                    CartMove::Put => found(self.client_state.follow(client_state().inventory().items())),
                    CartMove::FromStorage => found(self.client_state.follow(client_state().storage().items())),
                    CartMove::Take | CartMove::ToStorage => found(self.client_state.follow(client_state().cart().items())),
                }
                .ok_or("No such item in the source list (give item_id or index).")?;
                CartInput::Move { kind, index, amount }
            }
        };
        self.input_event_buffer.push(InputEvent::Cart(input));
        Ok(json!({ "queued": true, "cart": self.mcp_cart_json() }))
    }
}
