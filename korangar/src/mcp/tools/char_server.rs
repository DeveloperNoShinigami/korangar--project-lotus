//! MCP tools for the character server extras (`kg_rename_character`, `kg_pincode`, `kg_select_accessible_map`) and the
//! main-thread side of their operations.

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json, state, wait_for, wait_seconds};
use crate::Client;
use crate::features::char_server::{CharServerInput, CharServerStatePathExt};
use crate::input::InputEvent;
use crate::state::{ClientStatePathExt, client_state};

/// Operations of the character server tools that run on the main thread.
#[derive(Debug)]
pub enum CharServerOp {
    /// Rename the character of a slot (the "yes" of the question of MSI 0x4BD: 0x08FC).
    Rename { slot: usize, name: String, via_window: bool },
    /// A pincode packet: `request` 0x08C5, `answer` 0x08B8, `create` 0x08BA, `change` 0x08BE.
    Pincode { action: String, pin: String, old_pin: String },
    /// 0x0841.
    SelectMap { slot: u8, map_number: u8 },
}

pub const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "kg_rename_character",
        title: "Rename character",
        description: "Renames the character of a slot on the character select screen (0x08FC after the confirm question; the account needs \
                      a name change right on the server: char.rename). Waits for the answer 0x08FD and returns its result code (0 = \
                      renamed).",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "slot": { "type": "integer", "description": "Slot number (0 based)." },
                "name": { "type": "string", "description": "The new name." },
                "via_window": { "type": "boolean", "description": "Open the rename window, type the name and press OK (stops at the question of MSI 0x4BD, answer it with the OK of the box). Default: send 0x08FC like the question's yes." },
                "wait_seconds": { "type": "integer", "description": "How long to wait for the answer (default 6)." }
            }, "required": ["slot", "name"] })
        },
    },
    ToolSpec {
        name: "kg_pincode",
        title: "Pincode",
        description: "The second password (pincode) of the character server: action 'state' returns the last 0x08B9 state, the \
                      keypad and the block list; 'request' sends 0x08C5; 'answer', 'create' and 'change' send 0x08B8 / 0x08BA / \
                      0x08BE with the pin as key positions of the current keypad.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "action": { "type": "string", "enum": ["state", "request", "answer", "create", "change", "inject", "inject_maps"] },
                "pin": { "type": "string", "description": "Four digits (answer, create, change: the new pin). inject: the seed. inject_maps: 'status:map,status:map'." },
                "old_pin": { "type": "string", "description": "Four digits (change). inject: the 0x08B9 state." }
            }, "required": ["action"] })
        },
    },
    ToolSpec {
        name: "kg_select_accessible_map",
        title: "Select accessible map",
        description: "0x0841: picks the start map of the list of 0x0840 for the character of a slot.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "slot": { "type": "integer" },
                "map_number": { "type": "integer", "description": "The number of the list entry." }
            }, "required": ["slot", "map_number"] })
        },
    },
];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    Some(match name {
        "kg_rename_character" => rename(args, context),
        "kg_pincode" => pincode(args, context),
        "kg_select_accessible_map" => select_map(args, context),
        _ => return None,
    })
}

fn rename(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let slot = args.required_int("slot")?.max(0) as usize;
    let name = args.required_string("name")?;
    let via_window = args.bool("via_window", false);
    let wait = wait_seconds(args, 6)?;
    let before = state(context, 0)?;
    let answers_before = before.pointer("/char_server/rename_answers").and_then(Value::as_u64).unwrap_or(0);
    let queued = call_json(context, Op::CharServer(CharServerOp::Rename { slot, name, via_window }))?;
    let (current, finished, _) = wait_for(context, wait, u64::MAX, |state| {
        state.pointer("/char_server/rename_answers").and_then(Value::as_u64).unwrap_or(0) > answers_before
    })?;
    Ok(ToolResult::json(json!({
        "answered": finished,
        "queued": queued,
        "result": current.pointer("/char_server/rename_result"),
        "character_slots": current.get("character_slots"),
    })))
}

fn pincode(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let action = args.required_string("action")?;
    let pin = args.string("pin").unwrap_or_default();
    let old_pin = args.string("old_pin").unwrap_or_default();
    call_json(context, Op::CharServer(CharServerOp::Pincode { action, pin, old_pin })).map(ToolResult::json)
}

fn select_map(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let slot = args.required_int("slot")?.clamp(0, 255) as u8;
    let map_number = args.required_int("map_number")?.clamp(0, 255) as u8;
    call_json(context, Op::CharServer(CharServerOp::SelectMap { slot, map_number })).map(ToolResult::json)
}

impl Client {
    /// The extras for `kg_get_state.char_server`.
    pub(crate) fn mcp_char_server_json(&self) -> Value {
        let state = self.client_state.follow(client_state().char_server());
        json!({
            "blocked": state.blocked.iter().map(|(id, until)| json!({ "character_id": id, "until": until })).collect::<Vec<_>>(),
            "pin_state": state.pin_state,
            "pin_mode": state.pin_mode,
            "pin_seed": state.pin_seed,
            "pin_wrong": state.pin_wrong,
            "keypad": crate::features::char_server::keypad(state.pin_seed),
            "pin_phase": state.pin_phase,
            "pin_digits": [state.pin_a.len(), state.pin_b.len(), state.pin_c.len()],
            "pin_opened": state.pin_opened,
            "pin_sent": state.pin_sent,
            "pin_layout": state.pin_layout,
            "selected_slot": state.selected_slot,
            "map_pick_sent": state.map_pick_sent,
            "switch_sent": state.switch_sent,
            "switch_source": self.client_state.follow(client_state().switch_request()),
            "accessible_maps": state.accessible_maps.iter().map(|(index, name)| json!({ "index": index, "name": name })).collect::<Vec<_>>(),
            "accessible_maps_received": state.accessible_maps_received,
            "rename_result": state.rename_result,
            "rename_answers": state.rename_answers,
            "rename_window_opened": state.rename_opened,
        })
    }

    pub(crate) fn mcp_char_server_op(&mut self, op: CharServerOp) -> Result<Value, String> {
        match op {
            CharServerOp::Rename { slot, name, via_window } => {
                let character_id = self
                    .client_state
                    .follow(client_state().character_slots())
                    .at_slot(slot)
                    .map(|character| character.character_id)
                    .ok_or_else(|| format!("There is no character in slot {slot}."))?;
                let name = name.trim().to_owned();
                if name.is_empty() || name.len() > 23 {
                    return Err("The name must be 1 to 23 bytes long.".to_owned());
                }
                if via_window {
                    self.open_rename_window(character_id);
                    *self.client_state.follow_mut(client_state().char_server().rename_text()) = name.clone();
                    self.input_event_buffer.push(InputEvent::CharServer(CharServerInput::SubmitRename));
                } else {
                    self.input_event_buffer
                        .push(InputEvent::CharServer(CharServerInput::SendRename { character_id, name: name.clone() }));
                }
                Ok(json!({ "queued": "rename", "slot": slot, "character_id": character_id.0, "name": name }))
            }
            CharServerOp::Pincode { action, pin, old_pin } => {
                let event = match action.as_str() {
                    "state" => return Ok(self.mcp_char_server_json()),
                    // Test injection of a 0x08B9 (pin = the seed): the pincode packets are recorded in pin_sent, not sent.
                    "inject" => {
                        let seed: u32 = pin.parse().map_err(|_| "pin must be the seed number.".to_owned())?;
                        let state: u16 = old_pin.parse().map_err(|_| "old_pin must be the state number.".to_owned())?;
                        *self.client_state.follow_mut(client_state().char_server().pin_simulated()) = true;
                        self.char_server_pincode(seed, state);
                        return Ok(json!({ "injected": { "seed": seed, "state": state } }));
                    }
                    // Test injection of a 0x0840: pin = "status:map,status:map,...".
                    // The raw packet goes through the real parser; old_pin = number of extra bytes (a size that is no
                    // multiple of 20 gives the mismatch box).
                    "inject_maps" => {
                        let extra: usize = old_pin.parse().unwrap_or(0);
                        let mut entries = Vec::new();
                        for part in pin.split(',').filter(|part| !part.is_empty()) {
                            let (status, name) = part.split_once(':').ok_or_else(|| "entries are 'status:map'.".to_owned())?;
                            let status: u32 = status.trim().parse().map_err(|_| "status must be a number.".to_owned())?;
                            let mut entry = [0u8; 20];
                            entry[..4].copy_from_slice(&status.to_le_bytes());
                            let name = name.trim().as_bytes();
                            let length = name.len().min(15);
                            entry[4..4 + length].copy_from_slice(&name[..length]);
                            entries.extend_from_slice(&entry);
                        }
                        entries.extend(std::iter::repeat(0u8).take(extra));
                        let mut bytes = 0x0840u16.to_le_bytes().to_vec();
                        bytes.extend_from_slice(&((entries.len() + 4) as u16).to_le_bytes());
                        bytes.extend_from_slice(&entries);
                        for event in korangar_networking::NetworkingSystem::<ragnarok_packets::handler::NoPacketCallback>::parse_character_server_packets(&bytes)? {
                            self.network_event_buffer.push(event);
                        }
                        return Ok(json!({ "injected": bytes.len() }));
                    }
                    "request" => CharServerInput::RequestPincode,
                    "answer" => CharServerInput::AnswerPincode { pin },
                    "create" => CharServerInput::CreatePincode { pin },
                    "change" => CharServerInput::ChangePincode { old_pin, new_pin: pin },
                    other => return Err(format!("Unknown action '{other}'.")),
                };
                self.input_event_buffer.push(InputEvent::CharServer(event));
                Ok(json!({ "queued": action }))
            }
            CharServerOp::SelectMap { slot, map_number } => {
                self.input_event_buffer
                    .push(InputEvent::CharServer(CharServerInput::SelectMap { slot, map_number }));
                Ok(json!({ "queued": "select_map", "slot": slot, "map_number": map_number }))
            }
        }
    }
}
