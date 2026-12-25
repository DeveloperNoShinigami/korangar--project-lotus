//! Timed character delete of the character server (w2-r26a-char-delete): reserve 0x0827/0x0828, cancel 0x082B/0x082C,
//! final delete 0x0829/0x082A. Send sites in the original exe: 0x0827 at 0x00AA54B9, 0x082B at 0x00AA54F3 (both in the
//! UINewSelectCharWnd command handler), 0x0829 at 0x0081F42C (CLoginMode, with the text of the input window).

use crate::*;

/// 0x0827 `CH_DELETE_CHAR3_RESERVED`: queue the character for deletion.
#[derive(Debug, Clone, Packet, ClientPacket, CharacterServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0827)]
pub struct ReserveDeleteCharacterPacket {
    pub character_id: CharacterId,
}

/// 0x0828 `HC_DELETE_CHAR3_RESERVED`: `result` 1 = queued; `delete_date` is the number of seconds until the character
/// can be deleted (the exe adds it to `_time32()`, 0x0081B545).
#[derive(Debug, Clone, Packet, ServerPacket, CharacterServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0828)]
pub struct DeleteCharacterReservedPacket {
    pub character_id: CharacterId,
    pub result: u32,
    pub delete_date: u32,
}

/// 0x082B `CH_DELETE_CHAR3_CANCEL`: take the character out of the deletion queue.
#[derive(Debug, Clone, Packet, ClientPacket, CharacterServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x082B)]
pub struct CancelDeleteCharacterPacket {
    pub character_id: CharacterId,
}

/// 0x082C `HC_DELETE_CHAR3_CANCEL`: `result` 1 = the reservation is cancelled.
#[derive(Debug, Clone, Packet, ServerPacket, CharacterServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x082C)]
pub struct DeleteCharacterCancelledPacket {
    pub character_id: CharacterId,
    pub result: u32,
}

/// 0x0829 `CH_DELETE_CHAR3`: delete a character whose deletion time has passed; `birth_date` is the YYMMDD key (the exe
/// copies 6 bytes of the entered text, `strncpy` at 0x0081F448).
#[derive(Debug, Clone, Packet, ClientPacket, CharacterServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0829)]
pub struct ConfirmDeleteCharacterPacket {
    pub character_id: CharacterId,
    pub birth_date: [u8; 6],
}

/// 0x082A `HC_DELETE_CHAR3`: `result` 1 = deleted.
#[derive(Debug, Clone, Packet, ServerPacket, CharacterServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x082A)]
pub struct DeleteCharacterConfirmedPacket {
    pub character_id: CharacterId,
    pub result: u32,
}
