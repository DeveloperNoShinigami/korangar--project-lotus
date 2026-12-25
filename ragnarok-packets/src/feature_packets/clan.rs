//! Clan packets of w3-r18-friends-clan that the crate root does not have yet (0x098A `ClanInfoPacket` and 0x0988
//! `ClanOnlineCountPacket` live in `lib.rs`, 0x098D `ClanChatPacket` in `chat.rs`).

use crate::*;

/// `ZC_ACK_CLAN_LEAVE` 0x0989 (2 bytes, no body): kro_c1.exe 0x7F43D0.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0989)]
pub struct ClanLeavePacket {}

/// `ZC_NOTIFY_CLAN_CHAT` 0x098E: the name field (+4, 24 bytes) and the text from +0x1C (kro_c1.exe 0x7F4D60).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x098E)]
#[variable_length]
pub struct ClanChatMessagePacket {
    #[length(24)]
    pub name: String,
    #[length_remaining]
    pub message: String,
}
