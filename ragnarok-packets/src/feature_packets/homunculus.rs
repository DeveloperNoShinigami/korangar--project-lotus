//! Homunculus packets (w4-r20-homunculus). Server side: kro_c1.exe handlers and rathena_2026 `clif.cpp` /
//! `packets_struct.hpp`; the skill entries reuse `SkillInformation` / `UpdateSkillPacket` (same 37 / 11 byte layout).

use crate::*;

/// `ZC_PROPERTY_HOMUN` 0x0BA4 (85 bytes, PACKETVER >= 20141016): kro_c1.exe 0x7CFF40 copies the fields into the
/// homunculus globals (name 0x1138DF0, flags [0x1138E68], level [E34], ... , skill points [0x1135254], range [E98]).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0BA4)]
pub struct HomunculusPropertyPacket {
    #[length(24)]
    pub name: String,
    /// bit 0 renamed, bit 1 vaporized, bit 2 alive (rathena `clif_hominfo`).
    pub flags: u8,
    pub level: u16,
    pub hunger: u16,
    /// Already divided by 100 by the server.
    pub intimacy: u16,
    pub attack: u16,
    pub magic_attack: u16,
    pub hit: u16,
    pub critical: u16,
    pub defense: u16,
    pub magic_defense: u16,
    pub flee: u16,
    pub attack_motion: u16,
    pub health_points: u32,
    pub maximum_health_points: u32,
    pub spell_points: u32,
    pub maximum_spell_points: u32,
    pub experience: i64,
    pub experience_next: i64,
    pub skill_points: u16,
    pub attack_range: u16,
}

/// `ZC_HO_PAR_CHANGE` 0x0BA5 (12 bytes): 0x7BF3C0, type 1 experience, 5 health points, 7 spell points.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0BA5)]
pub struct HomunculusParameterChangePacket {
    pub kind: u16,
    pub value: u64,
}

/// `ZC_CHANGESTATE_MER` 0x0230 (12 bytes): 0x7B9BB0. State 0 pre-init, 1 intimacy, 2 hunger, 3 accessory.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0230)]
pub struct HomunculusStatePacket {
    pub kind: u8,
    pub state: u8,
    pub entity_id: EntityId,
    pub data: u32,
}

/// `ZC_FEED_MER` 0x022F (7 bytes: result at +2, item id u32 at +3, kro_c1.exe 0x7BD8F0 and the length registry row
/// 0x47C46E; packet-ownership.csv said 5).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x022F)]
pub struct HomunculusFeedResultPacket {
    pub result: u8,
    pub item_id: u32,
}

/// `ZC_HOSKILLINFO_LIST` 0x0235 (4 byte header, 37 byte entries): the inline loop at 0x7A57C3.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0235)]
#[variable_length]
pub struct HomunculusSkillListPacket {
    #[repeating_remaining]
    pub skills: Vec<SkillInformation>,
}

/// `ZC_HOSKILLINFO_UPDATE` 0x0239 (11 bytes): 0x7D46A0.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0239)]
pub struct HomunculusSkillUpdatePacket {
    pub skill_id: SkillId,
    pub skill_level: SkillLevel,
    pub spell_point_cost: u16,
    pub attack_range: u16,
    pub upgradable: u8,
}

/// `CZ_COMMAND_MER` 0x022D (5 bytes): command 0 info, 1 feed, 2 delete (0x79290C).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x022D)]
pub struct HomunculusMenuPacket {
    #[new_default]
    pub kind: u16,
    pub command: u8,
}

/// `CZ_RENAME_MER` 0x0231 (26 bytes): 0x79292C.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0231)]
pub struct HomunculusRenamePacket {
    #[length(24)]
    pub name: String,
}

/// `CZ_REQUEST_ACTNPC` 0x0233 (11 bytes): 0x8265C6.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0233)]
pub struct HomunculusAttackPacket {
    pub entity_id: EntityId,
    pub target_id: EntityId,
    #[new_default]
    pub action: u8,
}

/// `CZ_REQUEST_MOVETOOWNER` 0x0234 (6 bytes).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0234)]
pub struct HomunculusFollowPacket {
    pub entity_id: EntityId,
}
