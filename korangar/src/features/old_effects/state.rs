use std::collections::{HashMap, HashSet};

use korangar_interface::element::StateElement;
use rust_state::RustState;

use cgmath::Point3;

use super::host::OldEffectHost;
use super::units::UnitRun;

/// A skill unit with a Process (the actor CSkill): its counter state and its cell position.
pub struct UnitState {
    pub run: UnitRun,
    pub position: Point3<f32>,
}

#[derive(Default, RustState, StateElement)]
pub struct OldEffectsState {
    /// The skill units that appeared (entity id -> Process state); removed when the unit disappears.
    #[hidden_element]
    pub units: HashMap<u32, UnitState>,
    /// The running old effects (one per launch).
    #[hidden_element]
    pub hosts: Vec<OldEffectHost>,
    /// Actor colours set by owner.SetColor 0x75CF20 ([a, r, g, b], the actor bytes +0x9B..+0x98); absent = untouched (opaque white).
    #[hidden_element]
    pub colors: HashMap<u32, [u8; 4]>,
    /// Ids already reported as not (fully) drawn (one report per id).
    #[hidden_element]
    pub reported: HashSet<u32>,
    /// Tags of the STR effects in the effect holder (high bit set, so they never meet a registry id).
    #[hidden_element]
    pub next_tag: u32,
    /// Tags of hosts the cap dropped: their prim actions queued in the same tick are skipped.
    #[hidden_element]
    pub dropped: Vec<u32>,
}
