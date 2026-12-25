//! MCP tool for the homunculus / mercenary Lua AI (`kg_companion_ai`) and the main-thread side of its operations.

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::companion_ai::host::{Command, Kind};

/// Operations of `kg_companion_ai` that run on the main thread.
#[derive(Debug)]
pub enum CompanionAiOp {
    State,
    /// `/hoai`, `/merai` or `/traceai` typed in the chat.
    Toggle { command: String },
    /// A message for `GetMsg` / `GetResMsg` (what Alt+click queues).
    Cmd { kind: Option<Kind>, command: Command, reserve: bool },
    /// Close the Lua state; the next tick loads the script again (the exe does the same after a script error).
    Reload { kind: Kind },
}

pub const TOOLS: &[ToolSpec] = &[ToolSpec {
    name: "kg_companion_ai",
    title: "Companion AI",
    description: "Lua AI of the homunculus and the mercenary (AI\\AI.lua, AI\\AI_M.lua, USER_AI). op: state (default: loaded script, last error, \
                  ticks, sent 0x0232 / 0x0233 / 0x0234 / skill counters and the last actions), toggle {command: /hoai | /merai | /traceai}, \
                  cmd {kind?: homunculus | mercenary, type, x, y, level, skill, target, reserve} (queue a GetMsg / GetResMsg command), \
                  reload {kind} (drop the Lua state, the next tick loads the script again).",
    read_only: false,
    schema: || {
        json!({ "type": "object", "properties": {
            "op": { "type": "string", "enum": ["state", "toggle", "cmd", "reload"] },
            "command": { "type": "string" },
            "kind": { "type": "string", "enum": ["homunculus", "mercenary"] },
            "type": { "type": "integer" },
            "x": { "type": "integer" }, "y": { "type": "integer" },
            "level": { "type": "integer" }, "skill": { "type": "integer" }, "target": { "type": "integer" },
            "reserve": { "type": "boolean" }
        }})
    },
}];

fn parse_kind(args: &Args) -> Result<Option<Kind>, String> {
    match args.string("kind").as_deref() {
        None => Ok(None),
        Some("homunculus") => Ok(Some(Kind::Homunculus)),
        Some("mercenary") => Ok(Some(Kind::Mercenary)),
        Some(other) => Err(format!("unknown kind {other}")),
    }
}

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    if name != "kg_companion_ai" {
        return None;
    }
    let op = match args.string("op").as_deref().unwrap_or("state") {
        "state" => CompanionAiOp::State,
        "toggle" => match args.string("command") {
            Some(command) => CompanionAiOp::Toggle { command },
            None => return Some(Err("toggle needs command".to_string())),
        },
        "cmd" => {
            let kind = match parse_kind(args) {
                Ok(kind) => kind,
                Err(error) => return Some(Err(error)),
            };
            let int = |key: &str| args.int(key).ok().flatten().unwrap_or(0) as i32;
            let command = Command { kind: int("type"), x: int("x"), y: int("y"), level: int("level"), skill: int("skill"), target: int("target") };
            CompanionAiOp::Cmd { kind, command, reserve: args.bool("reserve", false) }
        }
        "reload" => match parse_kind(args) {
            Ok(Some(kind)) => CompanionAiOp::Reload { kind },
            Ok(None) => return Some(Err("reload needs kind".to_string())),
            Err(error) => return Some(Err(error)),
        },
        other => return Some(Err(format!("unknown op {other}"))),
    };
    Some(call_json(context, Op::CompanionAi(op)).map(ToolResult::json))
}

impl Client {
    pub(crate) fn mcp_companion_ai_op(&mut self, op: CompanionAiOp) -> Result<Value, String> {
        match op {
            CompanionAiOp::State => Ok(self.companion_ai_json()),
            CompanionAiOp::Toggle { command } => {
                if !self.companion_ai_chat_command(&command) {
                    return Err(format!("{command} is not a companion AI command"));
                }
                Ok(self.companion_ai_json())
            }
            CompanionAiOp::Cmd { kind, command, reserve } => {
                self.mcp_require_in_game()?;
                let pushed = self.companion_ai_push_command(kind, command, reserve);
                Ok(json!({ "queued": pushed }))
            }
            CompanionAiOp::Reload { kind } => {
                self.companion_ai_reload(kind);
                Ok(json!({ "reloaded": kind.name() }))
            }
        }
    }
}
