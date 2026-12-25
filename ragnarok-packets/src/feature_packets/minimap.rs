//! Minimap, markers, memo / warp list and boss packets (w3-r25-minimap). 0x0144 (`MarkMinimapPositionPacket`) and
//! 0x08E2 (`NavigateToMonsterPacket`) stay in `lib.rs`.

use crate::*;

/// ZC_C_MARKERINFO 0x09C1 (0x7B8380): aid u32@2, x i16@6, y i16@8.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09C1)]
pub struct MarkerInfoPacket {
    pub account_id: u32,
    pub x: i16,
    pub y: i16,
}

/// ZC_BOSS_INFO 0x0293 (0x7B69D0): type u8@2, x u32@3, y u32@7, hours u16@11, minutes u16@13, name@19.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0293)]
pub struct BossInfoPacket {
    pub info_type: u8,
    pub x: u32,
    pub y: u32,
    pub hours: u16,
    pub minutes: u16,
    /// @15, not read by the exe.
    pub unused: u32,
    #[length(51)]
    pub name: String,
}

/// ZC_ACK_REMEMBER_WARPPOINT 0x011E (0x7A609B): result u8@2.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x011E)]
pub struct RememberWarpPointResultPacket {
    pub result: u8,
}

/// ZC_WARPLIST 0x0ABE (0x815330): len@2, skill u16@4, 16-byte names from @6.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0ABE)]
#[variable_length]
pub struct WarpListPacket {
    pub skill_id: u16,
    #[repeating_remaining]
    pub names: Vec<u8>,
}

/// CZ_SELECT_WARPPOINT 0x011B: skill u16, 16-byte map name.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x011B)]
pub struct SelectWarpPointPacket {
    pub skill_id: u16,
    #[length(16)]
    pub map_name: String,
}

/// CZ_REMEMBER_WARPPOINT 0x011D (/memo).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x011D)]
pub struct RememberWarpPointPacket {}
