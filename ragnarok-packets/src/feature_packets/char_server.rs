//! Character server extras (w4-r26-charserver): rename, name check, block list, second password (pincode),
//! accessible map choice and the map-entry refusal. Exe: CLoginMode packet switch 0x00820BD0 (ids below),
//! rathena_2026 `char_clif.cpp` / `packets.hpp` for the layouts.

use crate::*;

/// 0x028D `CH_REQ_IS_VALID_CHARNAME`: ask whether a name is free. The 2022 exe never sends it (only its length
/// table entry exists, 0x0047C9C5); the answer 0x028E is handled (0x00821603).
#[derive(Debug, Clone, Packet, ClientPacket, CharacterServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x028D)]
pub struct CheckCharacterNamePacket {
    pub account_id: AccountId,
    pub character_id: CharacterId,
    #[length(24)]
    pub name: String,
}

/// 0x028E `HC_ACK_IS_VALID_CHARNAME`: `result` 0 = name refused, otherwise accepted (rAthena sends 1). Exe handler
/// 0x00821603 (`word` at +2).
#[derive(Debug, Clone, Packet, ServerPacket, CharacterServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x028E)]
pub struct CheckCharacterNameResponsePacket {
    pub result: u16,
}

/// 0x08FC `CH_REQ_CHANGE_CHARNAME`: rename a character; the exe sends it from the answer of the type-2 box
/// "Do you want to change your name to '%s'?" (0x005D5E5F, `UIChangeNameWnd`).
#[derive(Debug, Clone, Packet, ClientPacket, CharacterServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x08FC)]
pub struct RenameCharacterPacket {
    pub character_id: CharacterId,
    #[length(24)]
    pub name: String,
}

/// 0x08FD `HC_ACK_CHANGE_CHARNAME`: 0 renamed, 1 already renamed, 2 information wrong, 3 failed, 4 name taken, 5 guild,
/// 6 party, 7 too long, 8 invalid characters, 9 prohibited, 10 unknown. Exe handler 0x00819810 (`dword` at +2).
#[derive(Debug, Clone, Packet, ServerPacket, CharacterServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x08FD)]
pub struct RenameCharacterResponsePacket {
    pub result: u32,
}

/// 0x0841 `CH_SELECT_ACCESSIBLE_MAPNAME`: pick the start map from the list of 0x0840 when the character's map is
/// not served (exe 0x0081FE2F: slot `[0x1131AEA]`, map number = first byte of the chosen list entry).
#[derive(Debug, Clone, Packet, ClientPacket, CharacterServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0841)]
pub struct SelectAccessibleMapPacket {
    pub slot: u8,
    pub map_number: u8,
}

/// 0x08B8 `CH_SECOND_PASSWD_ACK`: the entered pin, each digit as the position of the key that was pressed (the server
/// maps positions with the seed of 0x08B9). Exe sender 0x005A5A2E.
#[derive(Debug, Clone, Packet, ClientPacket, CharacterServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x08B8)]
pub struct PincodeAnswerPacket {
    pub account_id: AccountId,
    pub pin: [u8; 4],
}

/// 0x08BA `CH_MAKE_SECOND_PASSWD`: set the first pin. Exe sender 0x005A4756.
#[derive(Debug, Clone, Packet, ClientPacket, CharacterServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x08BA)]
pub struct PincodeCreatePacket {
    pub account_id: AccountId,
    pub pin: [u8; 4],
}

/// 0x08BE `CH_EDIT_SECOND_PASSWD`: change the pin. Exe sender 0x005A5E16.
#[derive(Debug, Clone, Packet, ClientPacket, CharacterServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x08BE)]
pub struct PincodeChangePacket {
    pub account_id: AccountId,
    pub old_pin: [u8; 4],
    pub new_pin: [u8; 4],
}

/// 0x08C5 `CH_AVAILABLE_SECOND_PASSWD`: ask the server for the pin window (button of the select window, case 14 of
/// the command switch, 0x00AA5B3F).
#[derive(Debug, Clone, Packet, ClientPacket, CharacterServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x08C5)]
pub struct PincodeRequestPacket {
    pub account_id: AccountId,
}

/// 0x0074 `ZC_REFUSE_ENTER`: the server refused the entry; exe handler 0x008212EA (message MSI 9 "Rejected from
/// Server", then the connection is closed and the client returns to the login).
#[derive(Debug, Clone, Packet, ServerPacket, CharacterServer, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0074)]
pub struct RefuseEnterPacket {
    pub error: u8,
}
