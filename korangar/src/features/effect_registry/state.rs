use std::collections::HashSet;

use korangar_interface::element::StateElement;
use ragnarok_packets::EntityId;
use rust_state::RustState;

use super::table::Launch;

/// A launch that waits for its start delay (bson `StartDelayTime`, milliseconds).
pub struct PendingLaunch {
    pub remaining_ms: f32,
    pub entity_id: EntityId,
    pub id: u32,
    pub launch: Launch,
    /// The caster of a thrown effect and the extra argument (-1 = none).
    pub source: Option<EntityId>,
    pub item: i32,
    /// A skill unit is not an entity: its cell (the unit launches of 0x8A18F0 pass the unit as owner and offset 0).
    pub ground: Option<cgmath::Point3<f32>>,
    /// The server unit that launched it (also for an owner-0 launch): its removal ends a stand-in.
    pub unit: Option<EntityId>,
}

#[derive(Default, RustState, StateElement)]
pub struct EffectRegistryState {
    #[hidden_element]
    pub pending: Vec<PendingLaunch>,
    /// Ids already reported as not drawn (one report per id).
    #[hidden_element]
    pub reported: HashSet<u32>,
}
