//! Reputation packets of w3-r18-friends-clan (0x0B8D `ReputationPacket` lives in `lib.rs`).

use crate::*;

/// `ZC_UI_OPEN_REPUTE` 0x0B8E (18 bytes): u64 group id at +2, u64 reputation id at +0xA (kro_c1.exe 0x806780 -> 0x8FD7F0).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B8E)]
pub struct ReputationOpenPacket {
    pub group_id: u64,
    pub reputation_id: u64,
}
