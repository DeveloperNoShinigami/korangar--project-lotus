//! MCP tool for the attendance and the private airship (`kg_attendance`).

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::attendance::AttendanceInput;
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// Operations of `kg_attendance` that run on the main thread.
#[derive(Debug)]
pub enum AttendanceOp {
    State,
    Window,
    Close,
    Claim,
    Airship { map_name: String, item_id: u32 },
    Inject(Vec<u8>),
}

pub const TOOLS: &[ToolSpec] = &[ToolSpec {
    name: "kg_attendance",
    title: "Attendance",
    description: "Daily attendance (needs `feature.attendance` on the server). op: state (default), window (open the window), claim \
                  (0x0AEF), airship {map_name, item_id} (0x0A49 private airship request).",
    read_only: false,
    schema: || {
        json!({ "type": "object", "properties": {
            "op": { "type": "string", "enum": ["state", "window", "close", "claim", "airship", "inject"] },
            "map_name": { "type": "string" },
            "item_id": { "type": "integer" },
            "hex": { "type": "string", "description": "inject: map-server packet bytes as hex pairs (parsed like server data)." }
        }})
    },
}];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    if name != "kg_attendance" {
        return None;
    }
    let op = match args.string("op").as_deref().unwrap_or("state") {
        "state" => AttendanceOp::State,
        "window" => AttendanceOp::Window,
        "close" => AttendanceOp::Close,
        "inject" => {
            let hex: String = match args.string("hex") {
                Some(hex) => hex.chars().filter(|c| !c.is_whitespace()).collect(),
                None => return Some(Err("inject needs hex".to_owned())),
            };
            let bytes: Result<Vec<u8>, _> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16)).collect();
            match bytes {
                Ok(bytes) => AttendanceOp::Inject(bytes),
                Err(error) => return Some(Err(format!("bad hex: {error}"))),
            }
        }
        "claim" => AttendanceOp::Claim,
        "airship" => match args.required_string("map_name") {
            Ok(map_name) => AttendanceOp::Airship { map_name, item_id: args.int("item_id").ok().flatten().unwrap_or(0) as u32 },
            Err(error) => return Some(Err(error)),
        },
        other => return Some(Err(format!("unknown op {other}"))),
    };
    Some(call_json(context, Op::Attendance(op)).map(ToolResult::json))
}

impl Client {
    pub(crate) fn mcp_attendance_json(&self) -> Value {
        let attendance = self.client_state.follow(client_state().attendance());
        json!({
            "counter": attendance.counter,
            "claimed": attendance.claimed,
            "airship_response": attendance.airship_response,
            "window_open": self.interface.is_window_with_class_open(WindowClass::Attendance),
        })
    }

    pub(crate) fn mcp_attendance_op(&mut self, op: AttendanceOp) -> Result<Value, String> {
        match op {
            AttendanceOp::State => Ok(self.mcp_attendance_json()),
            AttendanceOp::Inject(bytes) => {
                for event in korangar_networking::NetworkingSystem::<ragnarok_packets::handler::NoPacketCallback>::parse_map_server_packets(&bytes)? {
                    self.network_event_buffer.push(event);
                }
                Ok(self.mcp_attendance_json())
            }
            AttendanceOp::Window => {
                self.mcp_require_in_game()?;
                self.attendance_open_window(0);
                Ok(json!({ "opened": "attendance" }))
            }
            AttendanceOp::Close => {
                self.handle_attendance_input(crate::features::attendance::AttendanceInput::Close);
                Ok(json!({ "closed": "attendance" }))
            }
            AttendanceOp::Claim => {
                self.mcp_require_in_game()?;
                self.input_event_buffer.push(InputEvent::Attendance(AttendanceInput::Claim));
                Ok(json!({ "queued": "attendance_claim" }))
            }
            AttendanceOp::Airship { map_name, item_id } => {
                self.mcp_require_in_game()?;
                self.input_event_buffer.push(InputEvent::Attendance(AttendanceInput::Airship { map_name, item_id }));
                Ok(json!({ "queued": "airship" }))
            }
        }
    }
}