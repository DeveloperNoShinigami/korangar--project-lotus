//! MCP tool for the clan (`kg_clan`) and the main-thread side of its operations.

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::clan::ClanInput;
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// Operations of `kg_clan` that run on the main thread.
#[derive(Debug)]
pub enum ClanOp {
    State,
    Window,
    Chat { text: String },
}

pub const TOOLS: &[ToolSpec] = &[ToolSpec {
    name: "kg_clan",
    title: "Clan",
    description: "Clan state and actions. op: state (default: the record of 0x098A / 0x0988, joined flag, window open), window \
                  (toggle the clan window, Ctrl+G), chat {text} (the exe's clan chat send, like `/cl text`).",
    read_only: false,
    schema: || {
        json!({ "type": "object", "properties": {
            "op": { "type": "string", "enum": ["state", "window", "chat"] },
            "text": { "type": "string" }
        }})
    },
}];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    if name != "kg_clan" {
        return None;
    }
    let op = match args.string("op").as_deref().unwrap_or("state") {
        "state" => ClanOp::State,
        "window" => ClanOp::Window,
        "chat" => match args.required_string("text") {
            Ok(text) => ClanOp::Chat { text },
            Err(error) => return Some(Err(error)),
        },
        other => return Some(Err(format!("unknown op {other}"))),
    };
    Some(call_json(context, Op::Clan(op)).map(ToolResult::json))
}

impl Client {
    pub(crate) fn mcp_clan_json(&self) -> Value {
        let clan = self.client_state.follow(client_state().clan());
        json!({
            "joined": clan.joined,
            "id": clan.id,
            "name": clan.name,
            "master": clan.master,
            "map": clan.map,
            "allies": clan.allies,
            "hostiles": clan.hostiles,
            "online": clan.online,
            "total": clan.total,
            "window_open": self.interface.is_window_with_class_open(WindowClass::Clan),
        })
    }

    pub(crate) fn mcp_clan_op(&mut self, op: ClanOp) -> Result<Value, String> {
        match op {
            ClanOp::State => Ok(self.mcp_clan_json()),
            ClanOp::Window => {
                self.mcp_require_in_game()?;
                self.input_event_buffer.push(InputEvent::Clan(ClanInput::ToggleWindow));
                Ok(json!({ "queued": "clan_window" }))
            }
            ClanOp::Chat { text } => {
                self.mcp_require_in_game()?;
                self.input_event_buffer.push(InputEvent::Clan(ClanInput::Chat { text, public: false }));
                Ok(json!({ "queued": "clan_chat" }))
            }
        }
    }
}
