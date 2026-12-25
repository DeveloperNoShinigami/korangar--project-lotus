//! Events of the status slice (`NetworkEvent::Status`), R5. Icon changes reuse `NetworkEvent::StatusChange`.

use ragnarok_packets::EntityId;

#[derive(Debug)]
pub enum StatusEvent {
    /// 0x0229: `body_state` (opt1: stone, freeze, stun, sleep, ...) and `health_state` (opt2: poison, curse, silence,
    /// confusion, blind, ...) of an entity. `options` is the option bit set (hide, cloak, ...).
    States {
        entity_id: EntityId,
        body_state: u16,
        health_state: u16,
        options: u32,
    },
    /// 0x01B9 `ZC_DISPEL`: the skill cast of an entity was interrupted.
    CastCancelled { entity_id: EntityId },
    /// 0x028A `ZC_NPC_SHOWEFST_UPDATE`: new option bits of an NPC.
    NpcOptions { entity_id: EntityId, options: u32 },
}
