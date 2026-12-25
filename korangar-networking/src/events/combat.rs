//! Events of the combat feature (`NetworkEvent::Combat`, w2-r04-combat).

use ragnarok_packets::{AccountId, AmmunitionActionType, EntityId, HealType, ExperienceSource, ExperienceType, ItemId, SkillId, SkillLevel, TilePosition};

#[derive(Debug)]
pub enum CombatEvent {
    /// `ZC_NOTIFY_SKILL` 0x01DE: skill damage, `hits` = div (the damage is split over the hits).
    SkillDamage {
        skill_id: SkillId,
        source_entity_id: EntityId,
        destination_entity_id: EntityId,
        damage: i32,
        level: SkillLevel,
        hits: u16,
        source_delay: u32,
        /// rAthena e_damage_type: 8 multi-hit, 10 critical, 11 lucky dodge, 13 critical multi-hit.
        damage_type: u8,
    },
    /// `ZC_USESKILL_ACK2/3` 0x013E / 0x07FB / 0x0B1A: an entity starts casting (`cast_time` ms, 0 = instant).
    Casting {
        source_entity_id: EntityId,
        destination_entity_id: EntityId,
        position: TilePosition,
        skill_id: SkillId,
        cast_time: u32,
        /// The skill element (property), which selects the cast ring of elemental skills.
        element: u32,
    },
    /// `ZC_USE_SKILL` 0x09CB: a no-damage skill was used (heal, buff, Kyrie Eleison); the client plays its use sounds.
    SkillUse {
        skill_id: SkillId,
        source_entity_id: EntityId,
        destination_entity_id: EntityId,
    },
    /// `ZC_NOTIFY_GROUNDSKILL` 0x0117.
    GroundSkill {
        skill_id: SkillId,
        entity_id: EntityId,
        level: SkillLevel,
        position: TilePosition,
    },
    /// `ZC_SKILL_POSTDELAY` 0x043D: the skill can be used again `delay` ms from now.
    Cooldown { skill_id: SkillId, delay: u32 },
    /// `ZC_STOPMOVE` 0x0088.
    StopMove { entity_id: EntityId, position: TilePosition },
    /// `ZC_CHANGE_DIRECTION` 0x009C.
    ChangeDirection { entity_id: EntityId, head_direction: u16, direction: u8 },
    /// Damage type SitDown of 0x008A / 0x08C8.
    SitDown { entity_id: EntityId },
    /// Damage type LuckyDodge of 0x008A / 0x08C8.
    LuckyDodge { source_entity_id: EntityId, destination_entity_id: EntityId, attack_duration: u32 },
    /// `ZC_NOTIFY_EXP2` 0x0ACC.
    Experience {
        account_id: AccountId,
        amount: u64,
        experience_type: ExperienceType,
        experience_source: ExperienceSource,
    },
    Mvp { account_id: AccountId },
    /// `None` = the reward was thrown to the ground (0x010D).
    MvpItem { item_id: Option<ItemId> },
    Spirits { entity_id: EntityId, count: u16 },
    ComboDelay { entity_id: EntityId, delay: u32 },
    SkillMessage { message_id: u32 },
    /// `ZC_NOTIFY_SKILL_POSITION` 0x0115 / `ZC_HIGHJUMP` 0x01FF: the entity is pushed / slides to `position`.
    Knockback { entity_id: EntityId, position: TilePosition },
    /// `ZC_AUTORUN_SKILL` 0x0147 (`skill_type` = the skill's inf bits: 1 enemy, 2 ground, 4 self, 16 friend).
    AutorunSkill { skill_id: SkillId, level: SkillLevel, skill_type: u32 },
    /// `ZC_DEVOTION` 0x01CF.
    Devotion { source_entity_id: EntityId, targets: Vec<EntityId> },
    /// `ZC_BLADESTOP` 0x01D1.
    BladeStop { source_entity_id: EntityId, destination_entity_id: EntityId, active: bool },
    /// `ZC_STARSKILL` 0x020E.
    StarSkill { name: String, monster_id: u32, kind: u8, result: u8 },
    /// `ZC_EQUIPITEM_DAMAGED` 0x02BB.
    EquipDamaged { equip_position: u16, account_id: AccountId },
    /// Counters shown over an entity: millennium shields 0x0440, elemental spheres 0x08CF, target spirits 0x0B68, soul energy 0x0B73.
    Counter { entity_id: EntityId, kind: &'static str, count: u16 },
    /// `ZC_SKILL_SELECT_REQUEST` 0x0442.
    SkillSelect { why: u32, skills: Vec<SkillId> },
    /// `ZC_AUTOSPELLLIST` 0x0AFB.
    AutospellList { skills: Vec<SkillId> },
    /// `ZC_SUMMON_HP_INIT` 0x0B6B / `ZC_SUMMON_HP_UPDATE` 0x0B6C (`maximum` None on an update).
    SummonHitPoints { summon_id: u32, hit_points: u32, maximum: Option<u32> },
    /// `ZC_ACTION_FAILURE` 0x013B.
    ActionFailure { kind: AmmunitionActionType },
    /// `ZC_RECOVERY` 0x0A27: the own HP or SP was restored by `amount`.
    Recovery { kind: HealType, amount: u32 },
}