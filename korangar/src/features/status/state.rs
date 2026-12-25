use std::time::Instant;

use hashbrown::HashMap;
use korangar_interface::element::StateElement;
use rust_state::RustState;

/// One active status (EFST icon id) of an entity.
#[derive(Debug, Clone)]
pub struct ActiveStatus {
    /// EFST id (index into `stateiconimginfo.lub` / `stateiconinfo.lub`).
    pub index: u16,
    /// Total duration in ms (0 = no time limit sent).
    pub duration_ms: u32,
    /// Remaining ms at `received` (0 = no time limit sent).
    pub remaining_ms: u32,
    pub received: Instant,
}

impl ActiveStatus {
    /// Milliseconds left now, `None` for a status without time limit.
    pub fn remaining_now(&self) -> Option<u32> {
        (self.remaining_ms != 0).then(|| self.remaining_ms.saturating_sub(self.received.elapsed().as_millis() as u32))
    }
}

/// Everything the client knows about the statuses of one entity.
#[derive(Debug, Clone, Default)]
pub struct EntityStatus {
    /// Active statuses in arrival order (the official icon column is sorted by `StateIcon::priority` on top of that).
    pub effects: Vec<ActiveStatus>,
    /// opt1 of 0x0229: 1 stone, 2 freeze, 3 stun, 4 sleep, 6 stone (curse wait), 7 burning, 8 imprison, 9 crystalize.
    pub body_state: u16,
    /// opt2 of 0x0229 (bit set): 0x1 poison, 0x2 curse, 0x4 silence, 0x8 confusion, 0x10 blind, 0x20 angelus,
    /// 0x40 bleeding, 0x80 dpoison, 0x100 fear.
    pub health_state: u16,
    /// Option bits of 0x0229 (0x2 hide, 0x4 cloak, 0x40 GM invisible, ...).
    pub options: u32,
    /// Number of 0x01B9 `ZC_DISPEL` (cast interrupted) received for this entity.
    pub casts_cancelled: u32,
    /// When the body or health state last changed (start of the over-head effect animation).
    pub states_since: Option<Instant>,
    /// Actor position when the over-head effects were created (`CMsgEffect` types 7..9 stay there, 0x008A1270).
    pub created_at: Option<cgmath::Point3<f32>>,
}

impl EntityStatus {
    /// Stores a body/health state pair; a change restarts the over-head effect animation.
    pub fn set_states(&mut self, body_state: u16, health_state: u16) {
        if (body_state, health_state) != (self.body_state, self.health_state) {
            self.states_since = Some(Instant::now());
            self.created_at = None;
        }
        self.body_state = body_state;
        self.health_state = health_state;
    }
}

/// Status effects of every known entity (key: entity id), filled from 0x0983/0x0196/0x0984/0x0229.
#[derive(Default, RustState, StateElement)]
pub struct StatusState {
    #[hidden_element]
    pub entities: HashMap<u32, EntityStatus>,
}

#[cfg_attr(not(feature = "mcp"), allow(dead_code))]
pub const BODY_STATE_NAMES: [&str; 10] = [
    "none",
    "stone",
    "freeze",
    "stun",
    "sleep",
    "unknown_5",
    "stone_wait",
    "burning",
    "imprison",
    "crystalize",
];

#[cfg_attr(not(feature = "mcp"), allow(dead_code))]
pub const HEALTH_STATE_NAMES: [(u16, &str); 9] = [
    (0x1, "poison"),
    (0x2, "curse"),
    (0x4, "silence"),
    (0x8, "confusion"),
    (0x10, "blind"),
    (0x20, "angelus"),
    (0x40, "bleeding"),
    (0x80, "deadly_poison"),
    (0x100, "fear"),
];

#[cfg_attr(not(feature = "mcp"), allow(dead_code))]
pub const OPTION_NAMES: [(u32, &str); 5] = [(0x1, "sight"), (0x2, "hide"), (0x4, "cloak"), (0x40, "invisible"), (0x4000, "chasewalk")];
