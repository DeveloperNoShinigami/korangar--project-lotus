//! MCP tool for the chat room (`kg_chat_room`) and the main-thread side of its operations. Every action runs the input
//! events of the matching window control (Alt+C, the Create / Room Setup OK, the sign click and the password box, the
//! member menu, the room window's close button and edit field).

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::chatroom::{ChatroomInput, ChatroomStatePathExt, RoomCommand, RoomForm};
use crate::interface::windows::{ChatWindowStatePathExt, WindowClass};
use crate::state::{ClientStatePathExt, client_state};

/// Operations of the chat room tool that run on the main thread.
#[derive(Debug)]
pub enum ChatroomOp {
    State,
    /// Alt+C.
    Toggle,
    /// Fill the Create (`change == false`) or Room Setup window and press OK.
    Form {
        change: bool,
        title: String,
        password: String,
        limit: Option<u16>,
        private: bool,
    },
    /// Click the sign of `room_id`, typing `password` into the password box of a private room.
    Join { room_id: u32, password: String },
    /// Right-click `name` (or the empty part of the member list) and pick a row of the member menu.
    Member { name: Option<String>, command: RoomCommand },
    /// Type `text` into the room window's edit field and press Enter.
    Send { text: String },
    Leave,
}

pub const TOOLS: &[ToolSpec] = &[ToolSpec {
    name: "kg_chat_room",
    title: "Chat room",
    description: "Chat rooms through the original windows. action: state (default) | toggle (Alt+C) | create (title, password, \
                  limit 2/3/5/10/15/20, private: fills the Create window and presses OK) | join (room_id of a sign; password \
                  for a private room goes through the password box) | leave (the room window's close button) | kick / owner / \
                  info / friend (name: that row of the member menu) | save (the menu's Save Chat, no name) | setup (title, \
                  password, limit, private: Room Setup + OK) | send (text typed into the room window). Returns the chat room \
                  state (signs with their screen boxes, room, members, lines, open windows).",
    read_only: false,
    schema: || {
        json!({ "type": "object", "properties": {
            "action": { "type": "string", "enum": ["state", "toggle", "create", "join", "leave", "kick", "owner", "info", "friend", "save", "setup", "send"] },
            "title": { "type": "string", "description": "create / setup: room title." },
            "password": { "type": "string", "description": "create / setup / join: password (private rooms)." },
            "limit": { "type": "integer", "description": "create / setup: member limit (2, 3, 5, 10, 15, 20)." },
            "private": { "type": "boolean", "description": "create / setup: the Private radio." },
            "room_id": { "type": "integer", "description": "join: room id of a sign (state.signs)." },
            "name": { "type": "string", "description": "kick / owner / info / friend: member name." },
            "text": { "type": "string", "description": "send: the text." }
        }})
    },
}];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    if name != "kg_chat_room" {
        return None;
    }
    Some((|| {
        let action = args.string("action").unwrap_or_else(|| "state".to_owned());
        let form = |change| -> Result<ChatroomOp, String> {
            Ok(ChatroomOp::Form {
                change,
                title: args.string("title").unwrap_or_default(),
                password: args.string("password").unwrap_or_default(),
                limit: args.int("limit")?.map(|limit| limit as u16),
                private: args.bool("private", false),
            })
        };
        let member = |command| -> Result<ChatroomOp, String> {
            Ok(ChatroomOp::Member {
                name: Some(args.string("name").ok_or("needs name")?),
                command,
            })
        };
        let op = match action.as_str() {
            "state" => ChatroomOp::State,
            "toggle" => ChatroomOp::Toggle,
            "create" => form(false)?,
            "setup" => form(true)?,
            "join" => ChatroomOp::Join {
                room_id: args.int("room_id")?.ok_or("join needs room_id")? as u32,
                password: args.string("password").unwrap_or_default(),
            },
            "leave" => ChatroomOp::Leave,
            "kick" => member(RoomCommand::Kick)?,
            "owner" => member(RoomCommand::GiveOwner)?,
            "info" => member(RoomCommand::ViewInformation)?,
            "friend" => member(RoomCommand::Friend)?,
            "save" => ChatroomOp::Member {
                name: None,
                command: RoomCommand::SaveChat,
            },
            "send" => ChatroomOp::Send {
                text: args.string("text").ok_or("send needs text")?,
            },
            other => return Err(format!("Unknown action '{other}'.")),
        };
        call_json(context, Op::Chatroom(op)).map(ToolResult::json)
    })())
}

impl Client {
    /// The chat room state as the windows show it.
    pub(crate) fn mcp_chatroom_json(&self) -> Value {
        let room = self.client_state.follow(client_state().chatroom());
        let hex = |color: crate::graphics::Color| format!("#{:02x}{:02x}{:02x}", color.red_as_u8(), color.green_as_u8(), color.blue_as_u8());
        let info = |info: &korangar_networking::ChatRoomInfo| {
            json!({ "room_id": info.room_id, "owner_id": info.owner_id, "title": info.title, "users": info.users, "limit": info.limit, "kind": info.kind })
        };
        let hits = room.sign_hits.borrow();
        let signs: Vec<Value> = room
            .signs
            .iter()
            .map(|sign| {
                let mut value = info(sign);
                value["box"] = json!(hits.iter().find(|(room_id, ..)| *room_id == sign.room_id).map(|(_, _, area)| area));
                value
            })
            .collect();
        let open = |class| self.interface.is_window_with_class_open(class);
        json!({
            "windows": {
                "make": open(WindowClass::ChatRoomMake),
                "change": open(WindowClass::ChatRoomChange),
                "room": open(WindowClass::ChatRoom),
                "password": open(WindowClass::ChatRoomPassword),
                "menu": open(WindowClass::ChatRoomMenu),
            },
            "signs": signs,
            "room": room.current.as_ref().map(info),
            "title": room.title,
            "members": room.members.iter().map(|(name, role)| json!({ "name": name, "role": role })).collect::<Vec<_>>(),
            "selected": room.selected,
            "lines": room.lines.iter().map(|line| json!({
                "text": line.text, "color": hex(line.color), "name": line.name,
                "links": line.links.iter().map(|link| json!({ "left": link.left, "text": link.text, "item_id": link.item_id })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "link_hovered": room.link_hovered.get(),
            "first": room.first,
            "member_first": room.member_first,
            "rows": room.rows.get(),
            "line_selected": room.line_selected,
            "input": room.input,
            // The chat window's whisper name edit (set by a double click on a line, 0x62A130).
            "whisper_target": self.client_state.follow(client_state().chat_window().whisper_name()),
            "form": {
                "title": room.form.title, "limit": room.form.limit, "private": room.form.private, "kind_index": room.form.kind_index,
                "dropdown": room.form.dropdown, "drop_first": room.form.drop_first, "drop_row": room.form.drop_row,
            },
            "password_room": room.password_room,
        })
    }

    pub(crate) fn mcp_chatroom_op(&mut self, op: ChatroomOp) -> Result<Value, String> {
        match op {
            ChatroomOp::State => return Ok(self.mcp_chatroom_json()),
            ChatroomOp::Toggle => self.handle_chatroom_input(ChatroomInput::ToggleMake),
            ChatroomOp::Form {
                change,
                title,
                password,
                limit,
                private,
            } => {
                self.mcp_require_in_game()?;
                if change {
                    if !self.interface.is_window_with_class_open(WindowClass::ChatRoom) {
                        return Err("Not in a chat room.".to_owned());
                    }
                    self.handle_chatroom_input(ChatroomInput::Menu(RoomCommand::Setup));
                } else if !self.interface.is_window_with_class_open(WindowClass::ChatRoomMake) {
                    self.handle_chatroom_input(ChatroomInput::ToggleMake);
                }
                let class = if change { WindowClass::ChatRoomChange } else { WindowClass::ChatRoomMake };
                if !self.interface.is_window_with_class_open(class) {
                    return Err("The window did not open.".to_owned());
                }
                let form = self.client_state.follow_mut(client_state().chatroom().form());
                *form = RoomForm {
                    title,
                    password,
                    limit: limit.unwrap_or(form.limit),
                    private,
                    ..form.clone()
                };
                self.handle_chatroom_input(ChatroomInput::FormOk { change });
            }
            ChatroomOp::Join { room_id, password } => {
                self.mcp_require_in_game()?;
                let room = self.client_state.follow(client_state().chatroom());
                let Some(kind) = room.signs.iter().find(|sign| sign.room_id == room_id).map(|sign| sign.kind) else {
                    return Err(format!("No sign of room {room_id} in view."));
                };
                self.handle_chatroom_input(ChatroomInput::SignClick { room_id, kind });
                if kind == 0 {
                    *self.client_state.follow_mut(client_state().chatroom().password_text()) = password;
                    self.handle_chatroom_input(ChatroomInput::PasswordOk);
                }
            }
            ChatroomOp::Member { name, command } => {
                if !self.interface.is_window_with_class_open(WindowClass::ChatRoom) {
                    return Err("Not in a chat room.".to_owned());
                }
                if let Some(name) = &name
                    && self.client_state.follow(client_state().chatroom()).role_of(name).is_none()
                {
                    return Err(format!("'{name}' is not in the room."));
                }
                // The row must be in the menu msg 0x31 builds for this selection.
                if name.is_none() {
                    self.client_state.follow_mut(client_state().chatroom()).selected = None;
                }
                self.handle_chatroom_input(ChatroomInput::OpenMenu { name, left: 0.0, top: 0.0 });
                let rows = self.room_menu_rows();
                if !rows.contains(&command) {
                    self.handle_chatroom_input(ChatroomInput::CloseMenu);
                    return Err(format!("The member menu has no {command:?} row here (rows: {rows:?})."));
                }
                self.handle_chatroom_input(ChatroomInput::Menu(command));
            }
            ChatroomOp::Send { text } => {
                if !self.interface.is_window_with_class_open(WindowClass::ChatRoom) {
                    return Err("Not in a chat room.".to_owned());
                }
                *self.client_state.follow_mut(client_state().chatroom().input()) = text;
                self.handle_chatroom_input(ChatroomInput::Send);
            }
            ChatroomOp::Leave => {
                if !self.interface.is_window_with_class_open(WindowClass::ChatRoom) {
                    return Err("Not in a chat room.".to_owned());
                }
                self.handle_chatroom_input(ChatroomInput::Leave);
            }
        }
        Ok(json!({ "done": true, "chat_room": self.mcp_chatroom_json() }))
    }
}
