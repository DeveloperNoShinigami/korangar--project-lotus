//! Packet gaps of the W3 matrix (w3-f15-packet-gaps), after kro_c1.exe (2022): the NPC buy result 0x00CA, the stat up answer
//! 0x00BC, the quit request 0x018A with its answer 0x018B, the reset requests 0x0197 / 0x0BB1 (slash commands `/resetstate`
//! and `/resetskill [n]`), the actor parameter 0x01AB, the trap trigger 0x01AC, the skill update 0x07E1, the server sound
//! 0x01D3 and the effect packets 0x0284 / 0x08D2 / 0x0B0D. 0x021D (CZ_LESSEFFECT) is never sent by the exe (N/A).
//!
//! - `state.rs`: [`PacketGapsState`] (`ClientState::packet_gaps`).
//! - `network.rs`: `Client::handle_packet_gaps_event` and the per-frame sound loops.
//! - `input.rs`: the slash commands.

mod input;
mod network;
mod state;

#[allow(unused_imports)]
pub use self::state::{PacketGapsState, PacketGapsStatePathExt};
