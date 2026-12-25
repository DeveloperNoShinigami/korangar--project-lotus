//! MCP tool for the RODEX mail (`kg_mail`) and the main-thread side of its operations. Every action queues the input
//! event of the matching RODEX window control (the same path as a click).

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::rodex::RodexInput;
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// Operations of the mail tool that run on the main thread.
#[derive(Debug)]
pub enum RodexOp {
    State,
    Input(RodexInput),
    /// Types into an edit of the compose window, the search box or the amount box.
    SetText { field: String, text: String },
    /// Raw map server packets run through the packet handlers as if the server sent them (results rAthena never sends).
    Inject(Vec<u8>),
}

pub const TOOLS: &[ToolSpec] = &[ToolSpec {
    name: "kg_mail",
    title: "RODEX mail",
    description: "RODEX mail through the original mail windows. action: state (default) | toggle (the mail icon / tray Mail \
                  button) | close_inbox | refresh | tab (box 1 Notice, 0 General, 2 Return, or search) | page (next) | check \
                  (mail_id) | read (mail_id, confirmed) | write (name: the Write button or 'Send a mail', 0x0A08) | return \
                  (mail_id) | delete / retrieve (confirmed) | search_by (sender) | search | close_contents | take_items | \
                  take_zeny | delete_read (confirmed) | reply | type (field receiver|title|body|zeny|search|quantity, text) | \
                  newline | check_name (Validate name) | drop (inventory index: the item dropped on the compose window) | \
                  quantity_ok | detach (inventory index: the slot dragged back to the inventory) | link (inventory index: a shift-click on the item; \
                  needs shift held and the compose body focused) | send | close_compose | inject (hex: \
                  little-endian map server packets fed to the handlers, for results the test server never sends). \
                  Returns the mail state.",
    read_only: false,
    schema: || {
        json!({ "type": "object", "properties": {
            "action": { "type": "string", "enum": [
                "state", "toggle", "close_inbox", "refresh", "tab", "page", "check", "read", "write", "return", "delete",
                "retrieve", "search_by", "search", "close_contents", "take_items", "take_zeny", "delete_read", "reply", "type",
                "newline", "check_name", "drop", "quantity_ok", "detach", "link", "send", "close_compose", "inject"
            ] },
            "mail_id": { "type": "integer" },
            "box": { "type": "string", "description": "tab: 0, 1, 2 or search." },
            "next": { "type": "boolean", "description": "page: true for Next." },
            "confirmed": { "type": "boolean", "description": "read / delete / retrieve / delete_read: skip the box." },
            "sender": { "type": "boolean", "description": "search_by: true searches the sender." },
            "name": { "type": "string", "description": "write: the recipient (empty for the Write button)." },
            "field": { "type": "string", "description": "type: receiver, title, body, zeny, search or quantity." },
            "text": { "type": "string", "description": "type: the text." },
            "index": { "type": "integer", "description": "drop / detach / link: inventory index." },
            "hex": { "type": "string", "description": "inject: packet bytes as hex pairs." }
        }})
    },
}];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    if name != "kg_mail" {
        return None;
    }
    Some((|| {
        let mail_id = || -> Result<u64, String> { Ok(args.int("mail_id")?.ok_or("this action needs mail_id")? as u64) };
        let index = || -> Result<ragnarok_packets::InventoryIndex, String> {
            Ok(ragnarok_packets::InventoryIndex(args.int("index")?.ok_or("this action needs index")? as u16))
        };
        let confirmed = args.bool("confirmed", false);
        let input = match args.string("action").as_deref().unwrap_or("state") {
            "state" => return call_json(context, Op::Rodex(RodexOp::State)).map(ToolResult::json),
            "type" => {
                let op = RodexOp::SetText {
                    field: args.string("field").ok_or("type needs field")?,
                    text: args.string("text").unwrap_or_default(),
                };
                return call_json(context, Op::Rodex(op)).map(ToolResult::json);
            }
            "toggle" => RodexInput::ToggleInbox,
            "close_inbox" => RodexInput::CloseInbox,
            "refresh" => RodexInput::Refresh,
            "tab" => RodexInput::Tab {
                box_type: match args.string("box").as_deref() {
                    Some("search") => None,
                    Some(value) => Some(value.parse().map_err(|_| "box is 0, 1, 2 or search")?),
                    None => return Err("tab needs box".to_owned()),
                },
            },
            "page" => RodexInput::Page {
                next: args.bool("next", true),
            },
            "check" => RodexInput::Check { mail_id: mail_id()? },
            "read" => RodexInput::Read {
                mail_id: mail_id()?,
                confirmed,
            },
            "write" => RodexInput::Write {
                name: args.string("name").unwrap_or_default(),
            },
            "return" => RodexInput::Return { mail_id: mail_id()? },
            "delete" => RodexInput::Delete { confirmed },
            "retrieve" => RodexInput::Retrieve { confirmed },
            "search_by" => RodexInput::SearchBy {
                sender: args.bool("sender", false),
            },
            "search" => RodexInput::Search,
            "close_contents" => RodexInput::CloseContents,
            "take_items" => RodexInput::TakeItems,
            "take_zeny" => RodexInput::TakeZeny,
            "delete_read" => RodexInput::DeleteRead { confirmed },
            "reply" => RodexInput::Reply,
            "newline" => RodexInput::BodyNewline,
            "check_name" => RodexInput::CheckName,
            "drop" => RodexInput::Drop { index: index()? },
            "quantity_ok" => RodexInput::QuantityConfirm,
            "detach" => RodexInput::Detach { index: index()? },
            "link" => RodexInput::LinkItem { index: index()? },
            "send" => RodexInput::Send,
            "close_compose" => RodexInput::CloseCompose,
            "inject" => {
                let hex: String = args.string("hex").ok_or("inject needs hex")?.chars().filter(|c| !c.is_whitespace()).collect();
                let bytes = (0..hex.len())
                    .step_by(2)
                    .map(|at| hex.get(at..at + 2).and_then(|pair| u8::from_str_radix(pair, 16).ok()))
                    .collect::<Option<Vec<u8>>>()
                    .ok_or("hex must be pairs of hex digits")?;
                return call_json(context, Op::Rodex(RodexOp::Inject(bytes))).map(ToolResult::json);
            }
            other => return Err(format!("Unknown action '{other}'.")),
        };
        call_json(context, Op::Rodex(RodexOp::Input(input))).map(ToolResult::json)
    })())
}

impl Client {
    /// The mail state as the RODEX windows show it.
    pub(crate) fn mcp_rodex_json(&self) -> Value {
        let rodex = self.client_state.follow(client_state().rodex());
        let mails: Vec<Value> = rodex
            .mails
            .iter()
            .map(|mail| {
                json!({
                    "box": mail.box_type, "mail_id": mail.mail_id, "read": mail.read, "flags": mail.flags,
                    "sender": mail.sender, "title": mail.title, "deleted": mail.deleted, "trusted": mail.trusted,
                    "expires_in": mail.expires_at - crate::features::rodex::now_seconds(),
                })
            })
            .collect();
        let rows: Vec<Value> = rodex.rows().iter().map(|mail| json!([mail.box_type, mail.mail_id])).collect();
        let contents = rodex.contents.as_ref().map(|contents| {
            let items: Vec<Value> = contents
                .items
                .iter()
                .map(|item| json!({ "item_id": item.row.item_id.0, "amount": item.row.amount, "grade": item.grade, "name": item.name }))
                .collect();
            json!({
                "box": contents.box_type, "mail_id": contents.mail_id, "sender": contents.sender, "title": contents.title,
                "text": contents.text, "zeny": contents.zeny, "items": items, "no_reply": contents.no_reply,
                "taking_zeny": contents.taking_zeny, "taking_items": contents.taking_items, "body_first": contents.body_first,
            })
        });
        let attachments: Vec<Value> = rodex
            .attachments
            .iter()
            .map(|attachment| {
                json!({ "index": attachment.index - 2, "item_id": attachment.row.item_id.0, "amount": attachment.row.amount, "name": attachment.name })
            })
            .collect();
        let open = |class: WindowClass| self.interface.is_window_with_class_open(class);
        json!({
            "unread_notice": rodex.unread_notice,
            "unread_count": rodex.unread_count,
            "daily_sent": rodex.daily_sent,
            "loaded": rodex.loaded,
            "refreshing": rodex.refreshing,
            "box": rodex.box_type,
            "searching": rodex.searching,
            "page": rodex.page,
            "checked": rodex.checked,
            "search_text": rodex.search_text,
            "search_sender": rodex.search_sender,
            "mails": mails,
            "rows": rows,
            "contents": contents,
            "compose": {
                "receiver": rodex.receiver,
                "recipient": rodex.recipient.as_ref().map(|recipient| json!({
                    "character_id": recipient.character_id, "class": recipient.class, "level": recipient.base_level, "name": recipient.name,
                })),
                "title": rodex.title_text,
                "body": rodex.body_text,
                "zeny": rodex.zeny_text,
                "attachments": attachments,
                "weight": rodex.attached_weight,
                "quantity_text": rodex.quantity_text,
                "links": rodex.links.iter().map(|link| json!({
                    "shown": link.shown(), "payload": link.payload, "item_id": link.item_id.0, "order": link.order,
                })).collect::<Vec<_>>(),
                "links_seen": rodex.links_seen,
                "body_thumb": rodex.body_thumb,
                "body_scroll": rodex.body_scroll,
            },
            "windows": {
                "icon": open(WindowClass::RodexIcon),
                "inbox": open(WindowClass::RodexInbox),
                "compose": open(WindowClass::RodexCompose),
                "contents": open(WindowClass::RodexContents),
                "quantity": open(WindowClass::RodexQuantity),
            },
        })
    }

    pub(crate) fn mcp_rodex_op(&mut self, op: RodexOp) -> Result<Value, String> {
        match op {
            RodexOp::State => Ok(self.mcp_rodex_json()),
            RodexOp::SetText { field, text } => {
                let rodex = self.client_state.follow_mut(client_state().rodex());
                let target = match field.as_str() {
                    "receiver" => &mut rodex.receiver,
                    "title" => &mut rodex.title_text,
                    "body" => &mut rodex.body_text,
                    "zeny" => &mut rodex.zeny_text,
                    "search" => &mut rodex.search_text,
                    "quantity" => &mut rodex.quantity_text,
                    other => return Err(format!("Unknown field '{other}'.")),
                };
                *target = text;
                Ok(self.mcp_rodex_json())
            }
            RodexOp::Inject(bytes) => {
                self.mcp_require_in_game()?;
                for event in korangar_networking::NetworkingSystem::<ragnarok_packets::handler::NoPacketCallback>::parse_map_server_packets(&bytes)? {
                    self.network_event_buffer.push(event);
                }
                Ok(json!({ "injected": bytes.len(), "mail": self.mcp_rodex_json() }))
            }
            RodexOp::Input(input) => {
                self.mcp_require_in_game()?;
                self.input_event_buffer.push(InputEvent::Rodex(input));
                Ok(json!({ "queued": true, "mail": self.mcp_rodex_json() }))
            }
        }
    }
}
