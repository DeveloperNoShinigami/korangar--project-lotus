//! MCP tool for the reputation window (`kg_reputation`) and the main-thread side of its operations.

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::reputation::ReputationInput;
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// Operations of `kg_reputation` that run on the main thread.
#[derive(Debug)]
pub enum ReputationOp {
    State,
    Window,
}

pub const TOOLS: &[ToolSpec] = &[ToolSpec {
    name: "kg_reputation",
    title: "Reputation",
    description: "Reputation state: op state (default: points per type from 0x0B8D, window open) or window (toggle the \
                  reputation window like the basic info tray's Reputation Status button).",
    read_only: false,
    schema: || json!({ "type": "object", "properties": { "op": { "type": "string", "enum": ["state", "window"] } } }),
}];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    if name != "kg_reputation" {
        return None;
    }
    let op = match args.string("op").as_deref().unwrap_or("state") {
        "state" => ReputationOp::State,
        "window" => ReputationOp::Window,
        other => return Some(Err(format!("unknown op {other}"))),
    };
    Some(call_json(context, Op::Reputation(op)).map(ToolResult::json))
}

impl Client {
    pub(crate) fn mcp_reputation_op(&mut self, op: ReputationOp) -> Result<Value, String> {
        match op {
            ReputationOp::State => {
                let reputation = self.client_state.follow(client_state().reputation());
                let points: Vec<Value> = reputation
                    .points
                    .iter()
                    .map(|(kind, points)| json!({ "type": kind, "points": points }))
                    .collect();
                Ok(json!({
                    "loading": reputation.loading,
                    "combo": reputation.combo,
                    "page": reputation.page,
                    "pages": reputation.pages,
                    "list": reputation.list,
                    "highlights": reputation.highlights,
                    "search": reputation.search,
                    "points": points,
                    "window_open": self.interface.is_window_with_class_open(WindowClass::Reputation),
                }))
            }
            ReputationOp::Window => {
                self.mcp_require_in_game()?;
                self.input_event_buffer.push(InputEvent::Reputation(ReputationInput::ToggleWindow));
                Ok(json!({ "queued": "reputation_window" }))
            }
        }
    }
}
