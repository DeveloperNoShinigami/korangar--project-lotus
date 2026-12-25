//! MCP tool of the packet gaps package (w3-f15-packet-gaps): `kg_packet_gaps` reads the state the gap packets leave
//! (sound loops, manner, triggered traps), injects raw server packets for the ones no GM command can cause, and asks for the
//! Esc menu "Exit" (0x018A).

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::input::InputEvent;
use crate::state::{ClientStatePathExt, client_state};

#[derive(Debug)]
pub enum PacketGapsOp {
    State,
    Inject(Vec<u8>),
    Exit,
}

pub const TOOLS: &[ToolSpec] = &[ToolSpec {
    name: "kg_packet_gaps",
    title: "Packet gaps",
    description: "action state: sound loops (0x01D3), manner of actors (0x01AB), triggered trap units (0x01AC). action inject (hex): \
                  feeds server packet bytes to the map packet handlers as if the server had sent them (for packets no GM command \
                  causes). action exit: the Esc menu Exit (sends 0x018A in the game; the answer 0x018B closes the program).",
    read_only: false,
    schema: || {
        json!({ "type": "object", "properties": {
            "action": { "type": "string", "enum": ["state", "inject", "exit"] },
            "hex": { "type": "string", "description": "inject: packet bytes as hex pairs." }
        }, "required": ["action"] })
    },
}];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    if name != "kg_packet_gaps" {
        return None;
    }
    Some((|| {
        let op = match args.required_string("action")?.as_str() {
            "state" => PacketGapsOp::State,
            "exit" => PacketGapsOp::Exit,
            "inject" => {
                let hex: String = args.required_string("hex")?.chars().filter(|c| !c.is_whitespace()).collect();
                if hex.len() % 2 != 0 || !hex.is_ascii() {
                    return Err("hex needs pairs of hex digits.".to_owned());
                }
                let bytes = (0..hex.len())
                    .step_by(2)
                    .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).map_err(|_| "hex needs hex digits.".to_owned()))
                    .collect::<Result<Vec<u8>, String>>()?;
                PacketGapsOp::Inject(bytes)
            }
            other => return Err(format!("Unknown action '{other}'.")),
        };
        call_json(context, Op::PacketGaps(op)).map(ToolResult::json)
    })())
}

impl Client {
    fn mcp_packet_gaps_json(&self) -> Value {
        let state = self.client_state.follow(client_state().packet_gaps());
        let now = std::time::Instant::now();
        json!({
            "sound_loops": state.sound_loops.iter().map(|entry| json!({
                "name": entry.name, "entity": entry.entity_id.0, "term_ms": entry.term.as_millis() as u64,
                "next_in_ms": entry.next.saturating_duration_since(now).as_millis() as u64,
            })).collect::<Vec<_>>(),
            "manner": state.manner.iter().map(|(id, value)| (id.to_string(), json!(value))).collect::<serde_json::Map<_, _>>(),
            "triggered": state.triggered.iter().copied().collect::<Vec<u32>>(),
            "shutdown": crate::SHUTDOWN_SIGNAL.load(std::sync::atomic::Ordering::SeqCst),
        })
    }

    pub(crate) fn mcp_packet_gaps_op(&mut self, op: PacketGapsOp) -> Result<Value, String> {
        match op {
            PacketGapsOp::State => Ok(self.mcp_packet_gaps_json()),
            PacketGapsOp::Exit => {
                self.mcp_require_in_game()?;
                self.input_event_buffer.push(InputEvent::Exit);
                Ok(json!({ "queued": true }))
            }
            PacketGapsOp::Inject(bytes) => {
                self.mcp_require_in_game()?;
                for event in korangar_networking::NetworkingSystem::<ragnarok_packets::handler::NoPacketCallback>::parse_map_server_packets(&bytes)? {
                    self.network_event_buffer.push(event);
                }
                Ok(json!({ "injected": bytes.len() }))
            }
        }
    }
}
