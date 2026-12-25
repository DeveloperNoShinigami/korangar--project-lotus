//! MCP tool for the roulette (`kg_roulette`) and the main-thread side of its operations.

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::roulette::RouletteInput;
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// Operations of `kg_roulette` that run on the main thread.
#[derive(Debug)]
pub enum RouletteOp {
    State,
    Open,
    Spin,
    Claim,
    Close,
}

pub const TOOLS: &[ToolSpec] = &[ToolSpec {
    name: "kg_roulette",
    title: "Roulette",
    description: "Roulette (needs `feature.roulette` on the server). op: state (default), open (0x0A19), spin (0x0A1F), claim (0x0A21), close (0x0A1D).",
    read_only: false,
    schema: || {
        json!({ "type": "object", "properties": {
            "op": { "type": "string", "enum": ["state", "open", "spin", "claim", "close"] }
        }})
    },
}];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    if name != "kg_roulette" {
        return None;
    }
    let op = match args.string("op").as_deref().unwrap_or("state") {
        "state" => RouletteOp::State,
        "open" => RouletteOp::Open,
        "spin" => RouletteOp::Spin,
        "claim" => RouletteOp::Claim,
        "close" => RouletteOp::Close,
        other => return Some(Err(format!("unknown op {other}"))),
    };
    Some(call_json(context, Op::Roulette(op)).map(ToolResult::json))
}

impl Client {
    pub(crate) fn mcp_roulette_json(&self) -> Value {
        let roulette = self.client_state.follow(client_state().roulette());
        json!({
            "open": roulette.open,
            "serial": roulette.serial,
            "step": roulette.step,
            "index": roulette.index,
            "bonus_item_id": roulette.bonus_item_id,
            "gold": roulette.gold,
            "silver": roulette.silver,
            "bronze": roulette.bronze,
            "prizes": roulette.prizes.iter().map(|(row, position, item_id, count)| json!({ "row": row, "position": position, "item_id": item_id, "count": count })).collect::<Vec<_>>(),
            "last_spin": roulette.last_spin,
            "last_claim": roulette.last_claim,
            "window_open": self.interface.is_window_with_class_open(WindowClass::Roulette),
        })
    }

    pub(crate) fn mcp_roulette_op(&mut self, op: RouletteOp) -> Result<Value, String> {
        let input = match op {
            RouletteOp::State => return Ok(self.mcp_roulette_json()),
            RouletteOp::Open => RouletteInput::Open,
            RouletteOp::Spin => RouletteInput::Spin,
            RouletteOp::Claim => RouletteInput::Claim,
            RouletteOp::Close => RouletteInput::Close,
        };
        self.mcp_require_in_game()?;
        self.input_event_buffer.push(InputEvent::Roulette(input));
        Ok(json!({ "queued": "roulette" }))
    }
}