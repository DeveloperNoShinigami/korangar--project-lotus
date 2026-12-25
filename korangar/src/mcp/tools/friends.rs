//! MCP tools for the friend list (`kg_friend_*`) and the main-thread side of their operations.

use std::time::Duration;

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json, new_chat_lines, state, wait_for, wait_seconds};
use crate::Client;
use crate::features::friends::{FriendsInput, FriendsStatePathExt};
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::settings::GameSettingsPathExt;
use crate::state::{ClientStatePathExt, client_state};

/// Operations of the friend tools that run on the main thread.
#[derive(Debug)]
pub enum FriendsOp {
    /// List friends and pending friend requests.
    List,
    /// Send a friend request by character name.
    Add { name: String },
    /// Remove a friend by character name.
    Remove { name: String },
    /// Accept or reject a pending friend request (the first one when no name is given).
    Answer { accept: bool, name: Option<String> },
}

pub const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "kg_friend_list",
        title: "List friends",
        description: "Friend list (names, account and character ids) and the pending friend requests that can be answered with \
                      kg_friend_accept or kg_friend_reject.",
        read_only: true,
        schema: || json!({ "type": "object", "properties": {} }),
    },
    ToolSpec {
        name: "kg_friend_add",
        title: "Add friend",
        description: "Sends a friend request to an online character by name (the friend list's Add button). The other player has to \
                      accept it. Returns the server's chat answer.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "name": { "type": "string", "description": "Character name." },
                "wait_ms": { "type": "integer", "description": "How long to collect the server's answer (default 1500)." }
            }, "required": ["name"] })
        },
    },
    ToolSpec {
        name: "kg_friend_remove",
        title: "Remove friend",
        description: "Removes a friend by character name and waits until the friend list no longer contains them.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "name": { "type": "string", "description": "Friend's character name." },
                "wait_seconds": { "type": "integer", "description": "How long to wait (default 4)." }
            }, "required": ["name"] })
        },
    },
    ToolSpec {
        name: "kg_friend_accept",
        title: "Accept friend request",
        description: "Accepts a pending friend request (the open request box; the name must match when given) and waits until the friend \
                      appears in the friend list.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "name": { "type": "string", "description": "Requester's character name (optional check)." },
                "wait_seconds": { "type": "integer", "description": "How long to wait (default 4)." }
            }})
        },
    },
    ToolSpec {
        name: "kg_friend_reject",
        title: "Reject friend request",
        description: "Rejects a pending friend request (the open request box; the name must match when given).",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "name": { "type": "string", "description": "Requester's character name (optional check)." }
            }})
        },
    },
];

/// Whether a name is in the friend list of a state snapshot.
fn friend_listed(state: &Value, name: &str) -> bool {
    state.pointer("/friends/friends").and_then(Value::as_array).is_some_and(|friends| {
        friends
            .iter()
            .any(|friend| friend["name"].as_str().is_some_and(|candidate| candidate.eq_ignore_ascii_case(name)))
    })
}

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    Some(match name {
        "kg_friend_list" => call_json(context, Op::Friends(FriendsOp::List)).map(ToolResult::json),
        "kg_friend_add" => add(args, context),
        "kg_friend_remove" => remove(args, context),
        "kg_friend_accept" | "kg_friend_reject" => answer(name == "kg_friend_accept", args, context),
        _ => return None,
    })
}

fn add(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let name = args.required_string("name")?;
    let wait = Duration::from_millis(args.int("wait_ms")?.unwrap_or(1500).clamp(0, 10_000) as u64);
    let before = state(context, 0)?;
    let total_before = before.get("chat_total").and_then(Value::as_u64).unwrap_or(0);
    let queued = call_json(context, Op::Friends(FriendsOp::Add { name }))?;
    std::thread::sleep(wait);
    let after = state(context, 200)?;
    Ok(ToolResult::json(json!({
        "queued": queued,
        "new_chat": new_chat_lines(&after, total_before),
        "friends": after.get("friends"),
    })))
}

fn remove(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let name = args.required_string("name")?;
    let wait = wait_seconds(args, 4)?;
    let queued = call_json(context, Op::Friends(FriendsOp::Remove { name: name.clone() }))?;
    let (current, finished, _) = wait_for(context, wait, u64::MAX, |state| !friend_listed(state, &name))?;
    Ok(ToolResult::json(json!({ "done": finished, "queued": queued, "friends": current.get("friends") })))
}

fn answer(accept: bool, args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let requester = args.string("name");
    let wait = wait_seconds(args, 4)?;
    let queued = call_json(context, Op::Friends(FriendsOp::Answer { accept, name: requester }))?;
    let who = queued.get("name").and_then(Value::as_str).unwrap_or("").to_owned();
    if !accept {
        return Ok(ToolResult::json(json!({ "queued": queued })));
    }
    let (current, finished, _) = wait_for(context, wait, u64::MAX, |state| friend_listed(state, &who))?;
    Ok(ToolResult::json(json!({ "done": finished, "queued": queued, "friends": current.get("friends") })))
}

impl Client {
    /// The friend list (with the online flags) and the open request, for `kg_friend_list` and `kg_get_state.friends`.
    pub(crate) fn mcp_friends_json(&self) -> Value {
        let state = self.client_state.follow(client_state().friends());
        let options = *self.client_state.follow(client_state().game_settings().whisper_options());
        // MESSENGERGROUPWNDINFO (the one record of both modes, 0x630170 / 0x644B30).
        let record = *self.client_state.follow(client_state().game_settings().messenger());
        let friend = |friend: &ragnarok_packets::Friend| {
            json!({
                "name": friend.name,
                "account_id": friend.account_id.0,
                "character_id": friend.character_id.0,
                "online": state.is_online(friend),
            })
        };
        let friends: Vec<Value> = state.list.iter().map(friend).collect();
        let requests: Vec<Value> = state.pending.iter().map(friend).collect();

        json!({
            "friends": friends,
            "pending_requests": requests,
            "title": state.title,
            "selected": state.selected,
            "scroll": state.scroll,
            "options": { "strangers": options[0], "friends": options[1], "alarm": options[2] },
            "compact": state.compact,
            "messenger": {
                "x": record.x, "y": record.y, "w": record.w, "h": record.h,
                "show": record.show, "radio": record.radio, "size_mode": record.size_mode,
            },
            "hi_counter": state.hi_counter,
            "friend_list_open": self.interface.is_window_with_class_open(WindowClass::FriendList),
            "request_open": self.interface.is_window_with_class_open(WindowClass::FriendRequest),
            "options_open": self.interface.is_window_with_class_open(WindowClass::FriendOptions),
        })
    }
    pub(crate) fn mcp_friends_op(&mut self, op: FriendsOp) -> Result<Value, String> {
        match op {
            FriendsOp::List => Ok(self.mcp_friends_json()),
            FriendsOp::Add { name } => {
                self.mcp_require_in_game()?;
                let name = name.trim().to_owned();
                if name.is_empty() || name.len() > 24 {
                    return Err("The character name must be 1 to 24 bytes long.".to_owned());
                }
                if self.client_state.follow(client_state().player_name()).eq_ignore_ascii_case(&name) {
                    return Err("You cannot add yourself as a friend.".to_owned());
                }
                if self
                    .client_state
                    .follow(client_state().friends().list())
                    .iter()
                    .any(|friend| friend.name.eq_ignore_ascii_case(&name))
                {
                    return Err(format!("{name} is already a friend."));
                }
                self.input_event_buffer
                    .push(InputEvent::Friends(FriendsInput::Add { character_name: name.clone() }));
                Ok(json!({ "queued": "friend_add", "name": name }))
            }
            FriendsOp::Remove { name } => {
                self.mcp_require_in_game()?;
                let friend = self
                    .client_state
                    .follow(client_state().friends().list())
                    .iter()
                    .find(|friend| friend.name.eq_ignore_ascii_case(name.trim()))
                    .cloned()
                    .ok_or_else(|| format!("{name} is not in the friend list."))?;
                self.input_event_buffer.push(InputEvent::Friends(FriendsInput::Remove {
                    account_id: friend.account_id,
                    character_id: friend.character_id,
                }));
                Ok(json!({ "queued": "friend_remove", "name": friend.name }))
            }
            FriendsOp::Answer { accept, name } => {
                self.mcp_require_in_game()?;
                let pending = self.client_state.follow(client_state().friends().pending()).clone();
                let Some(request) = pending.filter(|request| name.as_ref().is_none_or(|name| request.name.eq_ignore_ascii_case(name.trim())))
                else {
                    return Err(match name {
                        Some(name) => format!("There is no open friend request from {name}."),
                        None => "There is no open friend request.".to_owned(),
                    });
                };
                self.input_event_buffer.push(InputEvent::Friends(FriendsInput::Answer { accept }));
                Ok(json!({ "queued": if accept { "friend_accept" } else { "friend_reject" }, "name": request.name }))
            }
        }
    }
}
