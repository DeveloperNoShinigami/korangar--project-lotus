//! `data\korangar\enhanced_effects.ron`: the moddable table of the enhanced particle layer. A row names the official visual it
//! augments (`on`) and one or more emitters of the generic `world::ParticleEmitter`. The row starts with the official visual's own
//! start (old effect host launch, cast start, actor option bit) and ends with it; the table only adds a `delay` in 16 ms steps
//! after that start and the look. The file is read through the GameFileLoader (any archive layer overrides it); a missing or
//! broken file falls back to the shipped table, so built-in data never replaces a mod's file and nothing panics.

use std::sync::OnceLock;

use korangar_loaders::FileLoader;
use serde::Deserialize;

use crate::loaders::GameFileLoader;
use crate::world::EmitterParams;

const FILE: &str = r"data\korangar\enhanced_effects.ron";
const ORIGINAL: &str = include_str!("../../../archive/data/korangar/enhanced_effects.ron");
const MAX_PER_EMITTER: usize = 512;
/// Longest emit time of one emitter (16 ms steps, about 160 s); the official effect's end removes it earlier.
const MAX_STEPS: i64 = 10_000;
const MAX_ORBS: u32 = 16;
const MAX_BRANCHES: u32 = 12;
const MAX_FLIGHT: u32 = 600;
/// Steps between the hits of one damage packet: combat/network.rs HIT_INTERVAL (0.2 s, the damage numbers) in 16 ms steps.
const HIT_GAP_STEPS: f32 = crate::features::combat::HIT_INTERVAL / 0.016;

/// The official visual a row augments.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Hash)]
pub enum On {
    /// The old CRagEffect id launched by the old effect host (skill packets, ground skills, skill units, traps).
    Old(u32),
    /// The begin effect of a cast of this skill (ends with the cast, or with its cancel).
    Cast(u32),
    /// An actor option bit (the sight option 0x1): runs while the bit is set.
    Option(u32),
    /// The damage packet of a skill (ZC_NOTIFY_SKILL 0x01DE, the exe's Hit trigger): one start per packet, with the hit count.
    Hit(u32),
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct EmitterDef {
    /// Textures below `data\texture\` (`effect\..`).
    pub textures: Vec<String>,
    /// 16 ms steps after the official start.
    #[serde(default)]
    pub delay: u32,
    /// Emit time in steps; `None` = until the official effect ends.
    #[serde(default)]
    pub steps: Option<u32>,
    pub params: EmitterParams,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Row {
    pub name: String,
    /// The skill id, for the reader (the trigger carries the real key).
    #[serde(default)]
    pub skill: Option<u32>,
    pub on: On,
    #[serde(default)]
    pub emitters: Vec<EmitterDef>,
    /// Flying orbs (w3-e3-8): a row with a `Hit` trigger starts one projectile per hit.
    #[serde(default)]
    pub projectile: Option<ProjectileDef>,
    /// The old effect id this row's projectiles replace (see `replace_official`).
    #[serde(default)]
    pub official: Option<u32>,
    /// With the setting on, the `official` effect launched by this skill's Hit is not drawn (its sounds, damage numbers, timing and
    /// host life stay). Off: it draws as before.
    #[serde(default)]
    pub replace_official: bool,
}

/// How many orbs a start makes.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum Count {
    /// One per hit of the damage packet.
    PerHit,
    Fixed(u32),
}

/// Where the charging orbs hover around the owner.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub enum Formation {
    /// A horizontal ring that turns slowly.
    #[default]
    Ring,
    /// An arc standing over the owner, across the line to the target.
    Arc,
}

/// How an orb is drawn.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub enum Shape {
    /// A round glow.
    #[default]
    Orb,
    /// Elongated along the way it moves (or points at the target while it hovers).
    Shard,
}

/// The generic projectile emitter kind (see `projectile.rs`): orbs form on a ring around the owner, fly over to the target on a
/// curved path and burst on arrival. World units (a cell is 5, a body about 10 tall), steps of 16 ms.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default)]
pub struct ProjectileDef {
    pub count: Count,
    /// Orbs charged during the cast (the cast packet carries no skill level); the damage packet then fires them, and adds or drops
    /// orbs to match its hits. 0 = nothing charges (instant strikes).
    pub charge_count: u32,
    /// Formation of the charging orbs and the arc's opening in degrees.
    pub formation: Formation,
    pub arc_degrees: f32,
    /// Steps over which the orbs of an instant cast (or of a hit without a charge) appear.
    pub quick_steps: u32,
    pub shape: Shape,
    /// Half length of a shard along its way (`orb_size` is its half width).
    pub shard_length: f32,
    /// Strike mode: no orb, a jagged beam from `strike_height` above the target hits it for `strike_steps` steps at the arrival.
    pub strike: bool,
    pub strike_height: f32,
    pub strike_steps: u32,
    /// Sideways jag of the beam, and its half width.
    pub strike_jag: f32,
    pub strike_width: f32,
    /// Side arcs forking off the strike beam (new every step, they flicker): how many (0 = none), their reach and sideways jag.
    pub strike_branches: u32,
    pub strike_branch_length: f32,
    pub strike_branch_jag: f32,
    /// Steps over which the charging orbs appear (0 = over the whole cast), and how much bigger they are when they pop in (0 = fade in
    /// instead; the extra size shrinks to 1 over a few steps).
    pub charge_appear: u32,
    pub pop_in: f32,
    /// A non-strike orb that starts this high above its aim point (0 = off: it hovers around the caster) and falls onto it; `fall_side`
    /// shifts that start along the screen's right.
    pub fall_height: f32,
    pub fall_side: f32,
    /// The orb texture is drawn opaque (alpha blended, not additive): a solid body such as a rock, inside its glow.
    pub orb_solid: bool,
    /// Host rows (`on: Old(..)` and the like): one effect per listed step (after the host's start) aimed at the host's cell, `per_at`
    /// of them at each step, each on a random cell within `scatter_cells` cells of it (0 = the cell itself). Empty = none.
    pub at: Vec<u32>,
    pub per_at: u32,
    pub scatter_cells: u32,
    /// Most orbs of one start.
    pub max: u32,
    /// Steps an orb flies (it leaves the ring this long before its arrival step, or at once when the arrival is nearer).
    pub flight: u32,
    pub ring_radius: f32,
    pub ring_height: f32,
    /// Random extra radius / height of an orb on the ring.
    pub ring_spread: f32,
    /// Height above the target's feet the orb arrives at.
    pub aim_height: f32,
    /// Sideways / upward bulge of the path (world units); the side sign is random per orb when `random_side`.
    pub arc_side: f32,
    pub arc_up: f32,
    pub random_side: bool,
    /// Random wobble of the path (crackling arcs).
    pub wobble: f32,
    pub follow_target: bool,
    pub orb_textures: Vec<String>,
    pub orb_color: (u8, u8, u8),
    pub orb_size: f32,
    pub orb_alpha: f32,
    pub glow_textures: Vec<String>,
    pub glow_color: (u8, u8, u8),
    pub glow_size: f32,
    pub glow_alpha: f32,
    pub additive: bool,
    /// Trail particles shed by the orb (the generic emitter's units: size, alpha, life in steps).
    pub trail_textures: Vec<String>,
    pub trail_rate: f32,
    pub trail_life: u32,
    pub trail_size: (f32, f32),
    pub trail_alpha: (f32, f32),
    pub trail_color: (u8, u8, u8),
    pub trail_spread: f32,
    pub trail_gravity: f32,
    /// The burst on arrival: a generic emitter on the target (its `delay` is added to the arrival step).
    pub impact: Option<EmitterDef>,
}

impl Default for ProjectileDef {
    fn default() -> Self {
        Self {
            count: Count::PerHit,
            charge_count: 3,
            formation: Formation::Ring,
            arc_degrees: 150.0,
            quick_steps: 20,
            shape: Shape::Orb,
            shard_length: 4.0,
            strike: false,
            strike_height: 40.0,
            strike_steps: 5,
            strike_jag: 5.0,
            strike_width: 0.8,
            strike_branches: 0,
            strike_branch_length: 8.0,
            strike_branch_jag: 2.0,
            charge_appear: 0,
            pop_in: 0.0,
            fall_height: 0.0,
            fall_side: 0.0,
            orb_solid: false,
            at: Vec::new(),
            per_at: 1,
            scatter_cells: 0,
            max: 10,
            flight: 24,
            ring_radius: 7.0,
            ring_height: 12.0,
            ring_spread: 1.5,
            aim_height: 6.0,
            arc_side: 8.0,
            arc_up: 6.0,
            random_side: true,
            wobble: 0.0,
            follow_target: true,
            orb_textures: Vec::new(),
            orb_color: (255, 255, 255),
            orb_size: 2.2,
            orb_alpha: 255.0,
            glow_textures: Vec::new(),
            glow_color: (255, 255, 255),
            glow_size: 5.0,
            glow_alpha: 160.0,
            additive: true,
            trail_textures: Vec::new(),
            trail_rate: 1.0,
            trail_life: 18,
            trail_size: (1.4, 0.2),
            trail_alpha: (230.0, 0.0),
            trail_color: (255, 255, 255),
            trail_spread: 0.5,
            trail_gravity: 0.0,
            impact: None,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct EnhancedTable {
    pub per_emitter_cap: usize,
    pub rows: Vec<Row>,
}

fn finite(value: f32, default: f32, limit: f32) -> f32 {
    if value.is_finite() { value.clamp(-limit, limit) } else { default }
}

impl ProjectileDef {
    /// Bounds over any modded value, so nothing panics or runs away.
    fn sanitize(&mut self) {
        self.max = self.max.clamp(1, MAX_ORBS);
        self.count = match self.count {
            Count::Fixed(count) => Count::Fixed(count.clamp(1, self.max)),
            per_hit => per_hit,
        };
        self.charge_count = self.charge_count.min(self.max);
        self.quick_steps = self.quick_steps.min(MAX_FLIGHT);
        self.strike_steps = self.strike_steps.clamp(1, 60);
        self.strike_branches = self.strike_branches.min(MAX_BRANCHES);
        self.flight = self.flight.clamp(1, MAX_FLIGHT);
        self.charge_appear = self.charge_appear.min(MAX_FLIGHT);
        self.per_at = self.per_at.clamp(1, 8);
        self.scatter_cells = self.scatter_cells.min(20);
        self.at.truncate(32);
        for step in &mut self.at {
            *step = (*step).clamp(1, MAX_FLIGHT);
        }
        self.pop_in = finite(self.pop_in, 0.0, 20.0).max(0.0);
        self.fall_height = finite(self.fall_height, 0.0, 400.0).max(0.0);
        self.fall_side = finite(self.fall_side, 0.0, 400.0);
        for value in [&mut self.ring_radius, &mut self.ring_height, &mut self.ring_spread, &mut self.aim_height, &mut self.arc_side, &mut self.arc_up, &mut self.wobble, &mut self.trail_spread, &mut self.trail_gravity, &mut self.arc_degrees, &mut self.shard_length, &mut self.strike_height, &mut self.strike_jag, &mut self.strike_width, &mut self.strike_branch_length, &mut self.strike_branch_jag] {
            *value = finite(*value, 0.0, 200.0);
        }
        for value in [&mut self.orb_size, &mut self.glow_size] {
            *value = finite(*value, 2.0, 200.0).max(0.0);
        }
        for value in [&mut self.orb_alpha, &mut self.glow_alpha, &mut self.trail_alpha.0, &mut self.trail_alpha.1] {
            *value = finite(*value, 255.0, 255.0).max(0.0);
        }
        self.trail_rate = finite(self.trail_rate, 0.0, 8.0).max(0.0);
        self.trail_life = self.trail_life.clamp(1, 600);
        self.trail_size = (finite(self.trail_size.0, 1.0, 200.0).max(0.0), finite(self.trail_size.1, 0.0, 200.0).max(0.0));
        if let Some(impact) = &mut self.impact {
            impact.delay = impact.delay.min(MAX_FLIGHT);
            impact.steps = impact.steps.map(|steps| steps.clamp(1, MAX_STEPS as u32));
        }
    }

    /// Orbs of a start with `hits` hits in the damage packet.
    pub fn orbs(&self, hits: u32) -> u32 {
        match self.count {
            Count::PerHit => hits,
            Count::Fixed(count) => count,
        }
        .clamp(1, self.max)
    }

    /// Orbs charged at the cast start (none for a strike).
    pub fn charged(&self) -> u32 {
        if self.strike { 0 } else { self.charge_count.min(self.max) }
    }

    /// Step at which orb `index` of `count` appears: one by one over `over` steps (the cast time; `quick_steps` when instant).
    pub fn appear_at(&self, index: usize, count: usize, over: u32) -> u32 {
        let over = if self.charge_appear > 0 { self.charge_appear } else if over == 0 { self.quick_steps } else { over };
        ((index as u64 * u64::from(over)) / count.max(1) as u64) as u32
    }

    /// Steps from the damage packet to hit `k` of it: its damage number appears at `k` hit intervals (combat/network.rs).
    pub fn hit_offset(&self, k: usize) -> u32 {
        (k as f32 * HIT_GAP_STEPS).round() as u32
    }

    /// Arrival step of every orb (16 ms steps after the Hit): orb `k` lands exactly when damage number `k` appears (at least one step
    /// after the packet, so the first orb of a packet that carries no cast time still flies).
    pub fn arrivals(&self, hits: u32) -> Vec<i64> {
        (0..self.orbs(hits) as usize).map(|k| i64::from(self.hit_offset(k).clamp(1, MAX_FLIGHT))).collect()
    }
}

/// One emitter to start: row index, emitter index, steps to emit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Planned {
    pub row: usize,
    pub emitter: usize,
    pub emit_steps: u32,
}

static TABLE: OnceLock<EnhancedTable> = OnceLock::new();

pub fn load(game_file_loader: &GameFileLoader) {
    let bytes = game_file_loader.get(FILE).ok();
    if bytes.as_deref().is_some_and(|bytes| parse(bytes).is_none()) {
        eprintln!("[enhanced effects] {FILE} could not be parsed (or has no rows); using the shipped table");
    }
    let _ = TABLE.set(parse_or_original(bytes.as_deref()));
}

pub fn parse(bytes: &[u8]) -> Option<EnhancedTable> {
    let options = ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME);
    let mut table: EnhancedTable = options.from_bytes(bytes).ok()?;
    if table.rows.is_empty() {
        return None;
    }
    table.per_emitter_cap = table.per_emitter_cap.clamp(1, MAX_PER_EMITTER);
    for projectile in table.rows.iter_mut().filter_map(|row| row.projectile.as_mut()) {
        projectile.sanitize();
    }
    Some(table)
}

pub fn parse_or_original(bytes: Option<&[u8]>) -> EnhancedTable {
    bytes
        .and_then(parse)
        .unwrap_or_else(|| parse(ORIGINAL.as_bytes()).expect("the shipped enhanced_effects.ron is valid"))
}

pub fn table() -> &'static EnhancedTable {
    TABLE.get_or_init(|| parse_or_original(None))
}

impl EnhancedTable {
    /// The emitters of every row of `on`. `enabled` is the Enhanced effects setting (off: nothing); `official_steps` is how long the
    /// official visual lives (its host life, the cast length), which ends every emitter that has no steps of its own.
    pub fn plan(&self, enabled: bool, on: On, official_steps: i64) -> Vec<Planned> {
        if !enabled {
            return Vec::new();
        }
        let mut planned = Vec::new();
        for (row_index, row) in self.rows.iter().enumerate().filter(|(_, row)| row.on == on) {
            for (emitter_index, emitter) in row.emitters.iter().enumerate() {
                let until_end = official_steps.saturating_sub(i64::from(emitter.delay));
                let steps = emitter.steps.map_or(until_end, |own| i64::from(own).min(until_end.max(1)));
                planned.push(Planned { row: row_index, emitter: emitter_index, emit_steps: steps.clamp(1, MAX_STEPS) as u32 });
            }
        }
        planned
    }

    /// The Hit row (with a projectile) of `skill`.
    pub fn hit_row(&self, skill: u32) -> Option<&Row> {
        self.rows.iter().find(|row| row.on == On::Hit(skill) && row.projectile.is_some())
    }

    /// Whether the Hit of `skill` that launches the old effect `effect` is replaced by the row's projectiles (setting on).
    pub fn replaces(&self, enabled: bool, skill: u32, effect: u32) -> bool {
        enabled && self.hit_row(skill).is_some_and(|row| row.replace_official && row.official == Some(effect))
    }

    /// The option bits some row follows.
    pub fn option_bits(&self) -> Vec<u32> {
        let mut bits: Vec<u32> = self.rows.iter().filter_map(|row| if let On::Option(bit) = row.on { Some(bit) } else { None }).collect();
        bits.sort_unstable();
        bits.dedup();
        bits
    }

    /// Row name per trigger, for the coverage report.
    #[cfg(test)]
    pub fn by_trigger(&self) -> std::collections::HashMap<On, &str> {
        self.rows.iter().map(|row| (row.on, row.name.as_str())).collect()
    }
}
