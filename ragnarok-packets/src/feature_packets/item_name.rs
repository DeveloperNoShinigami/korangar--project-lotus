//! The creator names of named and forged items (shared item name slice): 0x5802B0 looks a character id up in the name
//! cache 0x8F1BE0, which queues an unknown id for CZ_REQNAME_BYGID and shows "Nameless" until the answer arrives.

use crate::*;

/// CZ_REQNAME_BYGID: the name of a character id (answered by 0x0194).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0369)]
pub struct RequestCharacterNamePacket {
    pub character_id: CharacterId,
}

/// ZC_ACK_REQNAME_BYGID: the name of a character id.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0194)]
pub struct CharacterNamePacket {
    pub character_id: CharacterId,
    #[length(24)]
    pub name: String,
}
