use std::time::{Duration, Instant};

use korangar_interface::element::StateElement;
use ragnarok_packets::{EntityId, SkillId, SkillLevel, TilePosition};
use rust_state::RustState;

/// A running cast (0x07FB / 0x0B1A with a cast time), drawn as the cast bar over the caster.
#[derive(Clone, Debug)]
pub struct CastBar {
    pub entity_id: EntityId,
    pub target_id: EntityId,
    pub position: TilePosition,
    pub skill_id: SkillId,
    pub started: Instant,
    pub duration: Duration,
}

impl CastBar {
    /// 0.0 at the start, 1.0 when the cast completes.
    pub fn progress(&self, now: Instant) -> f32 {
        if self.duration.is_zero() {
            return 1.0;
        }
        (now.saturating_duration_since(self.started).as_secs_f32() / self.duration.as_secs_f32()).min(1.0)
    }

    pub fn finished(&self, now: Instant) -> bool {
        now >= self.started + self.duration
    }
}

/// A skill delay from 0x043D (shown on the hotbar slot of that skill).
#[derive(Clone, Debug)]
pub struct Cooldown {
    pub skill_id: SkillId,
    pub started: Instant,
    pub duration: Duration,
}

impl Cooldown {
    pub fn remaining(&self, now: Instant) -> Duration {
        (self.started + self.duration).saturating_duration_since(now)
    }

    /// 1.0 right after the skill was used, 0.0 when it can be used again.
    pub fn fraction_left(&self, now: Instant) -> f32 {
        if self.duration.is_zero() {
            return 0.0;
        }
        self.remaining(now).as_secs_f32() / self.duration.as_secs_f32()
    }
}

/// Everything the combat feature keeps.
#[derive(Default, RustState, StateElement)]
pub struct CombatState {
    /// Running casts of all visible entities (finished ones are dropped every frame).
    #[hidden_element]
    pub casts: Vec<CastBar>,
    /// Running skill delays of the own character.
    #[hidden_element]
    pub cooldowns: Vec<Cooldown>,
    /// Spirit sphere counts (0x01D0) per entity.
    #[hidden_element]
    pub spirits: Vec<(EntityId, u16)>,
    /// The own character sits (0x008A/0x08C8 damage type SitDown / StandUp).
    pub sitting: bool,
    /// Combo window end (0x01D2) of the own character.
    #[hidden_element]
    pub combo_until: Option<Instant>,
    /// Totals of 0x0ACC since login: base, job.
    #[hidden_element]
    pub exp_gained: (u64, u64),
    /// A target skill granted by an item (0x0147) waiting for its target.
    #[hidden_element]
    pub autorun_skill: Option<(SkillId, SkillLevel)>,
    /// Counters over entities: millennium shields, elemental / target spirits, soul energy.
    #[hidden_element]
    pub counters: Vec<(EntityId, &'static str, u16)>,
    /// Open skill choice: 0x0442 (`why`) or 0x0AFB autospell (`why` = u32::MAX).
    #[hidden_element]
    pub skill_select: Option<(u32, Vec<SkillId>)>,
}

impl CombatState {
    /// Drops finished casts and cooldowns.
    pub fn prune(&mut self, now: Instant) {
        self.casts.retain(|cast| !cast.finished(now));
        self.cooldowns.retain(|cooldown| !cooldown.remaining(now).is_zero());
    }

    pub fn cast_of(&self, entity_id: EntityId) -> Option<&CastBar> {
        self.casts.iter().find(|cast| cast.entity_id == entity_id)
    }

    pub fn cooldown_of(&self, skill_id: SkillId) -> Option<&Cooldown> {
        self.cooldowns.iter().find(|cooldown| cooldown.skill_id == skill_id)
    }
}
