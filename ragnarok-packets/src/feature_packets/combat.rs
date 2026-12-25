//! Combat packets that were not part of the original flat packet list (feature slice `combat`, w2-r04-combat).

use crate::*;

/// `ZC_CHANGE_DIRECTION`: an entity turned (body and head direction).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x009C)]
pub struct ChangeDirectionPacket {
    pub entity_id: EntityId,
    pub head_direction: u16,
    pub direction: u8,
}

/// `CZ_CHANGE_DIRECTION2`: turn the player (body direction 0..7, head direction 0 straight, 1 right, 2 left).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0361)]
pub struct RequestChangeDirectionPacket {
    pub head_direction: u16,
    pub direction: u8,
}

/// `CZ_CANCEL_LOCKON` (`parse_StopAttack`): stop the continuous attack.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0118)]
pub struct StopAttackPacket {}

/// `ZC_MVP`: the account got the MVP of a boss monster.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x010C)]
pub struct MvpPacket {
    pub account_id: AccountId,
}

/// `ZC_MVP_GETTING_ITEM`: the MVP reward item.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x010A)]
pub struct MvpItemPacket {
    pub item_id: ItemId,
}

/// `ZC_THROW_MVPITEM`: the MVP reward fell to the ground (inventory full).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x010D)]
pub struct MvpItemThrownPacket {}

/// `ZC_SPIRITS`: spirit sphere count of an entity (monk, gunslinger coins).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01D0)]
pub struct SpiritsPacket {
    pub entity_id: EntityId,
    pub count: u16,
}

/// `ZC_COMBODELAY`: time window for the next combo skill.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01D2)]
pub struct ComboDelayPacket {
    pub entity_id: EntityId,
    pub delay: u32,
}

/// `ZC_SKILLMSG`: a message from the msgstringtable caused by a skill.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0215)]
pub struct SkillMessagePacket {
    pub message_id: u32,
}

/// `CZ_CMD_RESETCOOLTIME`: GM request to reset all skill cooldowns.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A88)]
pub struct ResetCooldownPacket {}

/// `ZC_NOTIFY_SKILL_POSITION`: skill damage that also moves the target (knockback) to `position`.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0115)]
pub struct SkillDamagePositionPacket {
    pub skill_id: SkillId,
    pub source_entity_id: EntityId,
    pub destination_entity_id: EntityId,
    pub start_time: ClientTick,
    pub source_delay: u32,
    pub destination_delay: u32,
    pub position: TilePosition,
    pub damage: i16,
    pub level: SkillLevel,
    pub div: u16,
    pub damage_type: u8,
}

/// `ZC_AUTORUN_SKILL`: an item (Magnifier, scrolls) lets the player use a skill once.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0147)]
pub struct AutorunSkillPacket {
    pub skill_id: SkillId,
    pub skill_type: u32,
    pub level: SkillLevel,
    pub spell_points: u16,
    pub range: u16,
    #[length(24)]
    pub name: String,
    pub upgradable: u8,
}

/// `ZC_DEVOTION`: the devotion links of a crusader (up to five targets).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01CF)]
pub struct DevotionPacket {
    pub source_entity_id: EntityId,
    pub targets: [u32; 5],
    pub range: u16,
}

/// `ZC_BLADESTOP`: Blade Stop (Root) between two entities starts (`active` 1) or ends.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01D1)]
pub struct BladeStopPacket {
    pub source_entity_id: EntityId,
    pub destination_entity_id: EntityId,
    pub active: u32,
}

/// `ZC_HIGHJUMP`: the entity slides to `position` (knockback, Leap, Back Slide).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01FF)]
pub struct HighJumpPacket {
    pub entity_id: EntityId,
    pub position: TilePosition,
}

/// `ZC_STARSKILL`: Star Gladiator feeling / hatred registration.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x020E)]
pub struct StarSkillPacket {
    #[length(24)]
    pub name: String,
    pub monster_id: u32,
    pub kind: u8,
    pub result: u8,
}

/// `ZC_EQUIPITEM_DAMAGED`: an equipment piece of the player broke.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02BB)]
pub struct EquipItemDamagedPacket {
    pub equip_position: u16,
    pub account_id: AccountId,
}

/// `ZC_MILLENNIUMSHIELD`: Millennium Shield count of an entity.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0440)]
pub struct MillenniumShieldPacket {
    pub entity_id: EntityId,
    pub count: u16,
    pub state: u16,
}

/// `ZC_SKILL_SELECT_REQUEST`: choose one of `skills` (answered with 0x0443).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0442)]
#[variable_length]
pub struct SkillSelectRequestPacket {
    pub why: u32,
    #[repeating_remaining]
    pub skills: Vec<u16>,
}

/// `ZC_SPIRITS_ATTRIBUTE`: elemental spirit spheres (Sura / Shura) of an entity.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x08CF)]
pub struct SpiritsAttributePacket {
    pub entity_id: EntityId,
    pub kind: u16,
    pub count: u16,
}

/// `ZC_AUTOSPELLLIST`: Hindsight / Auto Spell choices (answered with 0x01CE).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AFB)]
#[variable_length]
pub struct AutospellListPacket {
    #[repeating_remaining]
    pub skills: Vec<u32>,
}

/// `ZC_TARGET_SPIRITS`: spirit spheres shown on another entity.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B68)]
pub struct TargetSpiritsPacket {
    pub entity_id: EntityId,
    pub unknown: u32,
    pub count: u16,
}

/// `ZC_SUMMON_HP_INIT`: HP of a summon (elemental, homunculus style).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B6B)]
pub struct SummonHpInitPacket {
    pub summon_id: u32,
    pub hit_points: u32,
    pub maximum_hit_points: u32,
}

/// `ZC_SUMMON_HP_UPDATE`: one HP value of a summon changed.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B6C)]
pub struct SummonHpUpdatePacket {
    pub summon_id: u32,
    pub kind: u16,
    pub value: u32,
}

/// `ZC_SOULENERGY`: Soul Reaper soul energy count.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B73)]
pub struct SoulEnergyPacket {
    pub entity_id: EntityId,
    pub count: u16,
}

/// `CZ_SELECTAUTOSPELL`: the answer to 0x0AFB.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01CE)]
pub struct SelectAutospellPacket {
    pub skill_id: u32,
}

/// `CZ_NOVICE_DORIDORI`: the novice head-shake (/doridori) for SP recovery.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01E7)]
pub struct NoviceDoriDoriPacket {}

/// `CZ_NOVICE_EXPLOSIONSPIRITS`: the super novice /explosion request.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01ED)]
pub struct NoviceExplosionSpiritsPacket {}

/// `CZ_AUTOREVIVE`: use Kaizel / Token of Siegfried revival.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0292)]
pub struct AutoRevivePacket {}

/// `CZ_REQUEST_MOVE` (`parse_WalkToXY` 0x035F): the older 3-byte walk request.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x035F)]
pub struct WalkToPacket {
    pub position: [u8; 3],
}

/// `CZ_USE_SKILL_TOGROUND` 0x0366.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0366)]
pub struct UseSkillToPositionPacket {
    pub skill_level: SkillLevel,
    pub skill_id: SkillId,
    pub position: TilePosition,
}

/// `CZ_USE_SKILL_TOGROUND_WITHTALKBOX` 0x0367 (Graffiti text).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0367)]
pub struct UseSkillToPositionTextPacket {
    pub skill_level: SkillLevel,
    pub skill_id: SkillId,
    pub position: TilePosition,
    #[length(21)]
    pub text: String,
}

/// `CZ_SKILL_SELECT_RESPONSE`: the answer to 0x0442.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0443)]
pub struct SkillSelectResponsePacket {
    pub why: u32,
    pub skill_id: SkillId,
}

/// `CZ_BLOCKING_PLAY_CANCEL`: the client finished loading / closed a blocking screen.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0447)]
pub struct BlockingPlayCancelPacket {}