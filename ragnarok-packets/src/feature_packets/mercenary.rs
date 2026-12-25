//! Mercenary and elemental packets of w4-r21-merc-elemental (rathena_2026 clif.cpp; handlers in kro_c1.exe:
//! 0x029B 0x7C5010, 0x02A2 0x7C5130, 0x029D 0x7A57C3, 0x081D 0x7BADE0, 0x081E 0x7BAE50).

use crate::*;

/// `ZC_MER_INIT` 0x029B (80 bytes, kro_c1.exe 0x7C5010): the mercenary's id, base status, name, hp/sp and contract.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x029B)]
pub struct MercenaryInfoPacket {
    pub entity_id: EntityId,
    pub attack: u16,
    pub magic_attack: u16,
    pub hit: u16,
    pub critical: u16,
    pub defense: u16,
    pub magic_defense: u16,
    pub flee: u16,
    /// Raw attack delay (the window shows `(2000 - aspd) / 10`, 0xA565D0).
    pub attack_speed: u16,
    #[length(24)]
    pub name: String,
    pub level: u16,
    pub health_points: u32,
    pub maximum_health_points: u32,
    pub spell_points: u32,
    pub maximum_spell_points: u32,
    /// Contract end, unix time (the window prints it with `_strftime`, 0xA565D0).
    pub expire_time: u32,
    pub faith: u16,
    pub calls: u32,
    pub kills: u32,
    pub attack_range: u16,
}

/// `ZC_MER_PAR_CHANGE` 0x02A2 (8 bytes, kro_c1.exe 0x7C5130).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02A2)]
pub struct MercenaryUpdatePacket {
    pub variable: u16,
    pub value: u32,
}

/// `ZC_MER_SKILLINFO_LIST` 0x029D (variable, 37 byte records, kro_c1.exe 0x7A57C3).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x029D)]
#[variable_length]
pub struct MercenarySkillListPacket {
    #[repeating_remaining]
    pub skills: Vec<MercenarySkillInformation>,
}

/// One 37 byte record of 0x029D. Like `SkillInformation`, but the `inf` stays a raw number: the exe does not validate it
/// and an unknown value must not drop the whole list.
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct MercenarySkillInformation {
    pub skill_id: SkillId,
    pub skill_type: u32,
    pub skill_level: SkillLevel,
    pub spell_point_cost: u16,
    pub attack_range: AttackRange,
    #[length(24)]
    pub skill_name: String,
    pub upgradable: u8,
}

/// `CZ_MER_COMMAND` 0x029F (3 bytes): 1 = info, 2 = dismiss (kro_c1.exe 0x7929A5, mode message 0xBA).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x029F)]
pub struct MercenaryCommandPacket {
    pub command: u8,
}

/// `ZC_EL_INIT` 0x081D (22 bytes, kro_c1.exe 0x7BADE0): the elemental's id, hp and sp.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x081D)]
pub struct ElementalInfoPacket {
    pub entity_id: EntityId,
    pub health_points: u32,
    pub maximum_health_points: u32,
    pub spell_points: u32,
    pub maximum_spell_points: u32,
}

/// `ZC_EL_PAR_CHANGE` 0x081E (8 bytes, kro_c1.exe 0x7BAE50): types 5 hp, 6 max hp, 7 sp, 8 max sp.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x081E)]
pub struct ElementalUpdatePacket {
    pub variable: u16,
    pub value: u32,
}
