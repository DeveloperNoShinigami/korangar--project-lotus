//! Events of the effect registry (`NetworkEvent::EffectRegistry`).

use ragnarok_packets::EntityId;

#[derive(Debug)]
pub enum EffectRegistryEvent {
    /// 0x01F3: launch effect `effect_id` (CEffectMgr::Launch id) on an entity.
    Launch { entity_id: EntityId, effect_id: u32 },
    /// 0x0A3B: hat effects (entries are 1-based `GetHatEfResName` indices) switched on or off for an entity.
    HatEffects { entity_id: EntityId, enabled: bool, entries: Vec<u16> },
}
