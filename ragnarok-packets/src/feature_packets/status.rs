//! Status effect packets (R5). 0x0983 and 0x0196 live in the crate root (pre-slice), 0x0229 in the root too.

use crate::*;

/// 0x0984 `ZC_EFST_SET_ENTER`: an active status of an entity that just came into sight.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0984)]
pub struct StatusEnterPacket {
    pub entity_id: EntityId,
    pub index: u16,
    pub duration_in_milliseconds: u32,
    pub remaining_in_milliseconds: u32,
    pub value: [u32; 3],
}

/// 0x01B9 `ZC_DISPEL`: the skill cast of an entity was interrupted.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01B9)]
pub struct CastCancelledPacket {
    pub entity_id: EntityId,
}

/// 0x028A `ZC_NPC_SHOWEFST_UPDATE`: new option bits (`effect_state`) of an NPC.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x028A)]
pub struct NpcShowEfstUpdatePacket {
    pub entity_id: EntityId,
    pub effect_state: u32,
    pub level: i32,
    pub show_efst: u32,
}

/// 0x012A `CZ_REQ_CARTOFF`: remove the cart, or first the riding/falcon/dragon/madogear option (`clif_parse_RemoveOption`).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x012A)]
pub struct RemoveOptionPacket {}

/// 0x0B35 `CZ_UNINSTALLATION`: same server handler as 0x012A in rAthena; `installation_kind` is sent as given.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B35)]
pub struct UninstallationPacket {
    pub installation_kind: u8,
}
