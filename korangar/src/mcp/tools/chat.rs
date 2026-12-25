//! MCP tools of the chat feature (`kg_whisper`, `kg_ignore`, `kg_msgstring`, the `channel` of `kg_chat`) and the
//! main-thread side of their operations.

use std::time::{Duration, Instant};

use korangar_networking::SendChannel;
use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json, new_chat_lines, state};
use crate::Client;
use crate::features::chat::{TalkInput, TalkStatePathExt, msg_table};
use crate::input::InputEvent;
use crate::state::{ClientStatePathExt, client_state};

#[derive(Debug)]
pub enum TalkOp {
    Whisper { name: String, text: String },
    Channel { channel: SendChannel, text: String },
    Ignore { name: String, ignore: bool },
    IgnoreAll { ignore: bool },
    IgnoreList,
    MsgString { id: u32 },
}

pub const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "kg_whisper",
        title: "Whisper",
        description: "Whispers to a character by name (CZ_WHISPER 0x0096) and returns the server result (0x09DF: 0 sent, 1 offline / \
                      unknown, 2 ignored by the target, 3 target ignores everybody) and the new chat lines.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "name": { "type": "string" },
                "text": { "type": "string" },
                "wait_ms": { "type": "integer", "description": "How long to collect the answer (default 1500)." }
            }, "required": ["name", "text"] })
        },
    },
    ToolSpec {
        name: "kg_ignore",
        title: "Ignore whispers",
        description: "Blocks (on) or allows (off) the whispers of a character (0x00CF), of everybody with name 'all' (0x00D0), or \
                      with action 'list' requests the ignore list (0x00D3). Returns the new chat lines and kg_get_state.talk.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "name": { "type": "string", "description": "Character name, or 'all'." },
                "action": { "type": "string", "enum": ["on", "off", "list"], "description": "Default on." },
                "wait_ms": { "type": "integer", "description": "How long to collect the answer (default 1500)." }
            }})
        },
    },
    ToolSpec {
        name: "kg_msgstring",
        title: "msgstringtable line",
        description: "Text of a msgstringtable id as the client shows it for ZC_MSG 0x0291 and the other message packets, plus the \
                      table source and size.",
        read_only: true,
        schema: || json!({ "type": "object", "properties": { "id": { "type": "integer" } }, "required": ["id"] }),
    },
];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    Some(match name {
        "kg_whisper" => (|| {
            let op = TalkOp::Whisper {
                name: args.required_string("name")?,
                text: args.required_string("text")?,
            };
            send_and_collect(args, context, op, Some("whisper_result"))
        })(),
        "kg_ignore" => (|| {
            let action = args.string("action").unwrap_or_else(|| "on".to_owned());
            let op = match (action.as_str(), args.string("name")) {
                ("list", _) => TalkOp::IgnoreList,
                (_, None) => return Err("name is required for on/off.".to_owned()),
                (action, Some(name)) if name.eq_ignore_ascii_case("all") => TalkOp::IgnoreAll { ignore: action != "off" },
                (action, Some(name)) => TalkOp::Ignore {
                    name,
                    ignore: action != "off",
                },
            };
            send_and_collect(args, context, op, None)
        })(),
        "kg_msgstring" => (|| {
            let id = args.int("id")?.ok_or("id is required")?;
            call_json(context, Op::Talk(TalkOp::MsgString { id: id as u32 })).map(ToolResult::json)
        })(),
        _ => return None,
    })
}

/// `kg_chat` with a `channel` other than public (called from server.rs).
pub fn channel_op(channel: &str, text: String) -> Result<Op, String> {
    let channel = match channel {
        "party" => SendChannel::Party,
        "guild" => SendChannel::Guild,
        "clan" => SendChannel::Clan,
        "battle" => SendChannel::Battle,
        "broadcast" => SendChannel::Broadcast,
        "local_broadcast" => SendChannel::LocalBroadcast,
        other => return Err(format!("Unknown channel '{other}' (public, party, guild, clan, battle, broadcast, local_broadcast).")),
    };
    Ok(Op::Talk(TalkOp::Channel { channel, text }))
}

/// Queues an operation, waits for `wait_ms` (or until an event of kind `until` arrives) and returns the new chat lines.
fn send_and_collect(args: &Args, context: &ServerContext, op: TalkOp, until: Option<&str>) -> Result<ToolResult, String> {
    let wait = Duration::from_millis(args.int("wait_ms")?.unwrap_or(1500).clamp(0, 10_000) as u64);
    let before = state(context, 0)?;
    let total_before = before.get("chat_total").and_then(Value::as_u64).unwrap_or(0);
    let queued = call_json(context, Op::Talk(op))?;
    let start = Instant::now();
    let mut result = Value::Null;
    while start.elapsed() < wait {
        std::thread::sleep(Duration::from_millis(100));
        if let Some(kind) = until {
            let current = state(context, 200)?;
            if !new_chat_lines(&current, total_before).is_empty() {
                result = json!(kind);
                break;
            }
        }
    }
    let after = state(context, 200)?;
    Ok(ToolResult::json(json!({
        "queued": queued,
        "answered": !result.is_null(),
        "new_chat": new_chat_lines(&after, total_before),
        "talk": after.get("talk"),
    })))
}

impl Client {
    /// `kg_get_state.talk`: ignore list, bubbles (with remaining ms), fonts, pending whispers.
    pub(crate) fn mcp_talk_json(&self) -> Value {
        let now = crate::features::chat::bubble_now_ms();
        let chat = client_state().chat();
        let bubbles: Vec<Value> = self
            .client_state
            .follow(chat.bubbles())
            .iter()
            .filter(|bubble| bubble.expires_ms > now)
            .map(|bubble| json!({ "entity_id": bubble.entity_id.0, "text": bubble.text, "remaining_ms": bubble.expires_ms - now }))
            .collect();
        let fonts: Vec<Value> = self
            .client_state
            .follow(chat.fonts())
            .iter()
            .map(|font| json!({ "account_id": font.account_id, "font": font.font }))
            .collect();
        json!({
            "ignore_list": self.client_state.follow(chat.ignore_list()),
            "ignore_all": self.client_state.follow(chat.ignore_all()),
            "bubbles": bubbles,
            "fonts": fonts,
            "pending_whispers": self.client_state.follow(chat.pending_whispers()).len(),
            "last_whisper_from": self.client_state.follow(chat.last_whisper_from()),
            "whispers": self
                .client_state
                .follow(chat.whispers())
                .iter()
                .map(|conversation| json!({
                    "name": conversation.name,
                    "open": conversation.open,
                    "lines": conversation.lines.iter().map(|line| json!({ "text": line.text, "own": line.own })).collect::<Vec<Value>>(),
                }))
                .collect::<Vec<Value>>(),
        })
    }

    pub(crate) fn mcp_chat_op(&mut self, op: TalkOp) -> Result<Value, String> {
        let input = match op {
            TalkOp::MsgString { id } => {
                let (lines, source) = msg_table(&self.game_file_loader);
                return Ok(json!({ "id": id, "text": lines.get(id as usize), "source": source, "count": lines.len() }));
            }
            TalkOp::Whisper { name, text } => {
                let name = name.trim().to_owned();
                if name.is_empty() || name.len() > 23 || text.trim().is_empty() {
                    return Err("The name must be 1 to 23 bytes and the text must not be empty.".to_owned());
                }
                TalkInput::Whisper { name, text }
            }
            TalkOp::Channel { channel, text } => {
                if text.trim().is_empty() {
                    return Err("The chat text is empty.".to_owned());
                }
                TalkInput::Channel { channel, text }
            }
            TalkOp::Ignore { name, ignore } => TalkInput::Ignore {
                name: name.trim().to_owned(),
                ignore,
            },
            TalkOp::IgnoreAll { ignore } => TalkInput::IgnoreAll { ignore },
            TalkOp::IgnoreList => TalkInput::RequestIgnoreList,
        };
        self.mcp_require_in_game()?;
        let queued = format!("{input:?}");
        self.input_event_buffer.push(InputEvent::Talk(input));
        Ok(json!({ "queued": queued }))
    }
}
