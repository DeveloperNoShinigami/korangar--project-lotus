use std::collections::HashSet;

use ragnarok_packets::EntityId;
use korangar_interface::element::StateElement;
use rust_state::RustState;

#[derive(Default, RustState, StateElement)]
pub struct EnhancedEffectsState {
    /// (owner, tag) of every enhanced emitter group in the effect holder, so the switch can end them.
    #[hidden_element]
    pub active: Vec<(EntityId, u32)>,
    /// (entity, option bit) of the option-bit rows that are running.
    #[hidden_element]
    pub options: HashSet<(u32, u32)>,
    /// (caster, skill, fire cells) of the projectile rows that are charging during a cast.
    #[hidden_element]
    pub charging: Vec<(EntityId, u32, Vec<super::projectile::FireCell>)>,
    /// (target, skill) of the Hits whose official image the projectiles replace (consumed by the old host launch).
    #[hidden_element]
    pub replaced: Vec<(EntityId, u32)>,
}
