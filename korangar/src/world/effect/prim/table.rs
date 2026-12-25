//! `data\korangar\exe\prim_effects.ron`: the exe-baked spawn lists of the old particle effects. A missing or broken file (a bad
//! mod layer) falls back to the shipped original; loading never panics on modded data.

use std::sync::OnceLock;

use korangar_loaders::FileLoader;
use serde::Deserialize;

use crate::loaders::GameFileLoader;

const FILE: &str = "data\\korangar\\exe\\prim_effects.ron";
/// The shipped original values.
const ORIGINAL: &str = include_str!("../../../../archive/data/korangar/exe/prim_effects.ron");

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum PrimKind {
    /// Type 12: a flat ring band that grows (0x6961C0 / 0x6A9810).
    GroundRing,
    /// Type 13: a truncated cone between two rings (0x696440 / 0x6AA920).
    Cone,
    /// Type 53: an item icon thrown in an arc to the target (0x6A4580 / 0x6B3CF0).
    Throw,
}

/// One prim an effect spawns. Fields a kind does not use keep their defaults (the CEffectPrim constructor 0x68D510).
#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct SpawnDef {
    pub kind: PrimKind,
    /// The effect steps at which the prim spawns.
    pub steps: Vec<i32>,
    pub texture: String,
    pub life: i32,
    pub life_per_step: i32,
    pub pitch: f32,
    pub yaw: f32,
    pub yaw_per_step: f32,
    /// Subtract the owner's facing from the yaw (0x6DAF50: 180 - [owner+0x4C]).
    pub yaw_from_owner: bool,
    pub size_a: f32,
    pub size_a_speed: f32,
    pub size_a_accel: f32,
    pub size_b: f32,
    pub size_b_speed: f32,
    pub size_b_accel: f32,
    pub height: f32,
    pub radius: f32,
    pub radius_speed: f32,
    pub radius_accel: f32,
    pub switch_tick: i32,
    pub switch_accel: f32,
    pub switch_speed: f32,
    pub alpha: f32,
    pub alpha_per_step: f32,
    pub fade_start: i32,
    pub fade_at_half_life: bool,
}

impl Default for SpawnDef {
    fn default() -> Self {
        Self {
            kind: PrimKind::GroundRing,
            steps: Vec::new(),
            texture: String::new(),
            life: 100,
            life_per_step: 0,
            pitch: 0.0,
            yaw: 0.0,
            yaw_per_step: 0.0,
            yaw_from_owner: false,
            size_a: 0.0,
            size_a_speed: 0.0,
            size_a_accel: 0.0,
            size_b: 0.0,
            size_b_speed: 0.0,
            size_b_accel: 0.0,
            height: 0.0,
            radius: 0.0,
            radius_speed: 0.0,
            radius_accel: 0.0,
            switch_tick: -1,
            switch_accel: 0.0,
            switch_speed: 0.0,
            alpha: 255.0,
            alpha_per_step: 0.0,
            fade_start: -1,
            fade_at_half_life: false,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct EffectDef {
    pub id: u32,
    /// CRagEffect life in ticks (table 0xE907A0); the effect ends when its step reaches it.
    pub life: i32,
    pub spawns: Vec<SpawnDef>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct SkillEffect {
    pub skill: u32,
    pub effect: u32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ThrowDef {
    pub start_height: f32,
    pub speed_divisor: f32,
    pub max_steps: i32,
    pub half_size: f32,
    pub arc_height: f32,
    pub spin_per_tick: i32,
    pub fade_after: f32,
    pub fade_per_tick: i32,
    pub trail_alpha_drop: i32,
    pub trail_alpha_step: i32,
    pub color: (u8, u8, u8),
}

#[derive(Debug, Deserialize)]
pub struct PrimTable {
    pub cast_start: Vec<SkillEffect>,
    pub cast_target: Vec<SkillEffect>,
    pub effects: Vec<EffectDef>,
    pub throw: ThrowDef,
}

static TABLE: OnceLock<PrimTable> = OnceLock::new();

/// Loads `data\korangar\exe\prim_effects.ron` (once, at start-up).
pub fn load(game_file_loader: &GameFileLoader) {
    let _ = TABLE.set(parse_or_original(game_file_loader.get(FILE).ok().as_deref()));
}

fn parse(bytes: &[u8]) -> Option<PrimTable> {
    let table: PrimTable = ron::de::from_bytes(bytes).ok()?;
    // A table the prims cannot run on is as good as a broken one.
    (table.throw.speed_divisor > 0.0 && table.effects.iter().all(|effect| effect.life >= 0)).then_some(table)
}

fn parse_or_original(bytes: Option<&[u8]>) -> PrimTable {
    bytes
        .and_then(parse)
        .unwrap_or_else(|| parse(ORIGINAL.as_bytes()).expect("the shipped prim_effects.ron is valid"))
}

pub fn table() -> &'static PrimTable {
    TABLE.get_or_init(|| parse_or_original(None))
}

impl PrimTable {
    pub fn effect(&self, id: u32) -> Option<&EffectDef> {
        self.effects.iter().find(|effect| effect.id == id)
    }

    /// 0x7EF530: the old effect a skill starts on its caster when the cast starts.
    pub fn cast_start_effect(&self, skill: u32) -> Option<u32> {
        self.cast_start.iter().find(|entry| entry.skill == skill).map(|entry| entry.effect)
    }

    /// 0x7EF710: the old effect a skill starts from its caster to the entity target.
    pub fn cast_target_effect(&self, skill: u32) -> Option<u32> {
        self.cast_target.iter().find(|entry| entry.skill == skill).map(|entry| entry.effect)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_parses() {
        let table = parse(ORIGINAL.as_bytes()).expect("original parses");
        assert_eq!(table.effect(73).map(|effect| effect.life), Some(250));
        assert_eq!(table.effect(539).map(|effect| effect.life), Some(300));
        assert_eq!(table.cast_start_effect(73), Some(73));
        assert_eq!(table.cast_target_effect(490), Some(539));
        let kyrie = table.effect(73).unwrap();
        assert_eq!(kyrie.spawns[0].kind, PrimKind::Cone);
        assert_eq!(kyrie.spawns[0].steps, [0, 5]);
        assert_eq!(kyrie.spawns[1].kind, PrimKind::GroundRing);
    }

    #[test]
    fn broken_or_short_table_falls_back() {
        for bytes in [&b""[..], b"(", b"(cast_start: [], cast_target: [], effects: [])", b"\xff\xfe garbage"] {
            let table = parse_or_original(Some(bytes));
            assert_eq!(table.effect(73).map(|effect| effect.life), Some(250));
        }
        assert_eq!(parse_or_original(None).effects.len(), 2);
    }

    #[test]
    fn modded_table_wins() {
        let modded = ORIGINAL.replace("life: 250", "life: 260");
        assert_eq!(parse_or_original(Some(modded.as_bytes())).effect(73).map(|effect| effect.life), Some(260));
    }
}
