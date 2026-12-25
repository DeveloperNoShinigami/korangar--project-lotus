//! MCP tool for the styling shop (`kg_stylist`).

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::stylist::StylistInput;
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// Operations of `kg_stylist` that run on the main thread.
#[derive(Debug)]
pub enum StylistOp {
    State,
    Window,
    Buy { values: [i16; 7] },
    /// A card / swatch click (0xAE2C3B selection) and the buy button.
    Select { slot: usize, id: i16 },
    BuySelected,
    Close,
    DressRoom,
}

pub const TOOLS: &[ToolSpec] = &[ToolSpec {
    name: "kg_stylist",
    title: "Stylist",
    description: "Styling shop. op: state (default), window (open the window), buy {head_palette, head_style, body_palette, top, mid, \
                  bottom, body_style} (0x0AFC), close (0x0A48), dress_room (0x0AE8).",
    read_only: false,
    schema: || {
        json!({ "type": "object", "properties": {
            "op": { "type": "string", "enum": ["state", "window", "buy", "select", "buy_selected", "close", "dress_room"] },
            "slot": { "type": "integer", "description": "select: 0 head palette, 1 head style, 2 body palette, 3 top, 4 mid, 5 bottom." },
            "id": { "type": "integer", "description": "select: the Add* id of the card." },
            "head_palette": { "type": "integer" }, "head_style": { "type": "integer" }, "body_palette": { "type": "integer" },
            "top": { "type": "integer" }, "mid": { "type": "integer" }, "bottom": { "type": "integer" }, "body_style": { "type": "integer" }
        }})
    },
}];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    if name != "kg_stylist" {
        return None;
    }
    let op = match args.string("op").as_deref().unwrap_or("state") {
        "state" => StylistOp::State,
        "window" => StylistOp::Window,
        "close" => StylistOp::Close,
        "dress_room" => StylistOp::DressRoom,
        "buy_selected" => StylistOp::BuySelected,
        "select" => StylistOp::Select { slot: args.int("slot").ok().flatten().unwrap_or(0) as usize, id: args.int("id").ok().flatten().unwrap_or(0) as i16 },
        "buy" => {
            let value = |key: &str| args.int(key).ok().flatten().unwrap_or(0) as i16;
            StylistOp::Buy {
                values: [value("head_palette"), value("head_style"), value("body_palette"), value("top"), value("mid"), value("bottom"), value("body_style")],
            }
        }
        other => return Some(Err(format!("unknown op {other}"))),
    };
    Some(call_json(context, Op::Stylist(op)).map(ToolResult::json))
}

impl Client {
    pub(crate) fn mcp_stylist_json(&self) -> Value {
        let stylist = self.client_state.follow(client_state().stylist());
        json!({
            "open": stylist.open,
            "last_result": stylist.last_result,
            "dress_room": stylist.dress_room,
            "catalog": stylist.catalog.len(),
            "selected": stylist.selected,
            "zeny": self.client_state.try_follow(crate::state::this_player()).map(|player| player.zeny),
            "tab": stylist.tab,
            "tabs": crate::features::stylist::windows::tabs(&stylist.catalog).len(),
            "direction": stylist.direction,
            "favorites": stylist.favorites.len(),
            "window_open": self.interface.is_window_with_class_open(WindowClass::Stylist),
        })
    }

    pub(crate) fn mcp_stylist_op(&mut self, op: StylistOp) -> Result<Value, String> {
        let input = match op {
            StylistOp::State => return Ok(self.mcp_stylist_json()),
            StylistOp::Window => {
                self.mcp_require_in_game()?;
                self.stylist_open_window();
                return Ok(json!({ "opened": "stylist" }));
            }
            StylistOp::Buy { values } => StylistInput::Buy { values },
            StylistOp::Select { slot, id } => StylistInput::Select { slot, id },
            StylistOp::BuySelected => StylistInput::BuySelected,
            StylistOp::Close => StylistInput::Close,
            StylistOp::DressRoom => StylistInput::DressRoom,
        };
        self.mcp_require_in_game()?;
        self.input_event_buffer.push(InputEvent::Stylist(input));
        Ok(json!({ "queued": "stylist" }))
    }
}