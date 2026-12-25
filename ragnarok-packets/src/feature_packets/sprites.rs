//! Packets of the sprite and appearance package (R2): the legacy vanish packet, and the monster info window.

use crate::*;

/// `ZC_DISAPPEAR_ENTRY`: the entity left the view (older servers and some scripts use it instead of 0x0080).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0132)]
pub struct DisappearEntryPacket {
    pub entity_id: EntityId,
}

/// `ZC_MONSTER_INFO`: answer of the Monster Info skill (size, race, element and element table of a monster).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x018C)]
pub struct MonsterInfoPacket {
    pub monster_id: u16,
    pub level: u16,
    pub size: u16,
    pub health_points: u32,
    pub defense: u16,
    pub race: u16,
    pub magic_defense: u16,
    pub element: u16,
    pub resistances: [u8; 9],
}
