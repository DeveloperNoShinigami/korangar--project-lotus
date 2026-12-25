//! CRibbonEffect (kro_c1.exe vt 0xD60948; facts in `work\phase2\exe-facts\effect-registry.md`): ids 253 (Absorb Spirits, wedding),
//! 312 / 313, 320 (Heal hit) and 325 (Heal use). The exe class is a particle animator: its spawner 0x9AABF0 (per update, counter
//! [this+0x100]) creates ribbon particles (0x9A9AA0 curtains, 0x9AA090 cones) and rising sparkles (0x9A9680) in three lists;
//! the update 0x9AB4F0 runs 0x9AB770 / 0x9AB970 / the sparkle step per particle every 16 ms tick; the render 0x9ABBA0 draws each
//! ribbon segment (particle i against i - 1, u = (i - 1) / 21 .. i / 21) and each sparkle with 0x984470 (additive: blend 5 / 2
//! from the CParticle ctor 0x983C10, depth tested). All values are data (`data\korangar\exe\registry_classes.ron`, an archive layer
//! overrides it, the same file is built in).

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use cgmath::{InnerSpace, Point3, Vector2};
use korangar_loaders::FileLoader;
use ragnarok_packets::EntityId;
use rand_aes::tls::rand_f32;
use serde::Deserialize;
use wgpu::BlendFactor;

use crate::graphics::{Color, Texture};
use crate::loaders::GameFileLoader;
use crate::renderer::EffectRenderer;
use crate::world::{Camera, EffectBase, Entity, PointLightManager};

const PATH: &str = "data\\korangar\\exe\\registry_classes.ron";
const ORIGINAL: &str = include_str!("../../../archive/data/korangar/exe/registry_classes.ron");
const TICK_SECONDS: f64 = 0.016;
/// 0x9A9AA0 / 0x9AA090: particles per ribbon ring (loop bound 0x15) and rings (loop bound 0x168 / 0xB4).
const RING_PARTICLES: i32 = 21;
const RING_GROUPS: i32 = 2;
/// Ceiling over a modded schedule.
const MAX_PARTICLES: usize = 2048;

#[derive(Debug, Clone, Deserialize)]
pub struct Size {
    pub base: f32,
    pub group: f32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Jitter {
    pub modulo: u32,
    pub scale: f32,
}

#[derive(Debug, Clone, Deserialize)]
pub enum Height {
    Fixed(f32),
    /// One draw per spawn call: `base + rand % modulo`.
    PerCall { base: f32, modulo: u32 },
    /// `(rand % modulo) * group + base` per particle.
    PerParticle { base: f32, modulo: u32 },
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
pub enum Start {
    /// 180 degrees per group.
    Group,
    /// A random angle per group.
    Random,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Curtain {
    pub kind: u32,
    pub texture: String,
    pub color: (u8, u8, u8),
    pub c0: Height,
    pub angle: Start,
    pub size: Size,
    pub jitter: Option<Jitter>,
    pub fade: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Ring {
    pub kind: u32,
    pub texture: String,
    pub color: (u8, u8, u8),
    pub c0: f32,
    pub size: Size,
    pub drop: i32,
    pub fade: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SparkSize {
    pub base: f32,
    pub modulo: u32,
    pub scale: f32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Spark {
    pub kind: u32,
    pub size: SparkSize,
    pub rise_base: f32,
    pub color: Option<(u8, u8, u8)>,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
pub enum When {
    At(i32),
    Every { period: i32, phase: i32, until: i32 },
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
pub enum What {
    Curtain(u32),
    Ring(u32),
    Spark(u32),
}

#[derive(Debug, Clone, Deserialize)]
pub struct Spawn {
    pub when: When,
    pub what: What,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
pub struct EffectDef {
    pub id: u32,
    pub sound: Option<String>,
    /// Sparkles swap to the second texture on their blink ages (0x9AB4F0 skips this for id 312).
    #[serde(default = "yes")]
    pub blink: bool,
    pub spawns: Vec<Spawn>,
}

#[derive(Debug, Deserialize)]
pub struct ClassRows {
    pub life: i32,
    pub curtains: Vec<Curtain>,
    pub rings: Vec<Ring>,
    pub sparks: Vec<Spark>,
    pub effects: Vec<EffectDef>,
    pub spark_textures: (String, String),
    /// CThrowItemEffect rows (throw.rs).
    #[serde(default)]
    pub throws: Vec<super::throw::ThrowDef>,
    /// Classes built from CEZ2STR sub-effects (composite.rs).
    #[serde(default)]
    pub strs: Vec<super::composite::StrClassDef>,
    /// Enhanced stand-ins, not exe parity (standin.rs).
    #[serde(default)]
    pub standins: Vec<super::standin::StandInDef>,
}

impl ClassRows {
    pub fn str_class(&self, id: u32) -> Option<&super::composite::StrClassDef> {
        self.strs.iter().find(|row| row.id == id)
    }

    pub fn standin(&self, id: u32) -> Option<&super::standin::StandInDef> {
        self.standins.iter().find(|row| row.id == id)
    }

    pub fn throw(&self, id: u32) -> Option<&super::throw::ThrowDef> {
        self.throws.iter().find(|row| row.id == id)
    }

    pub fn effect(&self, id: u32) -> Option<&EffectDef> {
        self.effects.iter().find(|effect| effect.id == id)
    }

    /// Every texture the effect `id` can need (paths below `data\texture`).
    pub fn textures(&self, id: u32) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(row) = self.throw(id) {
            out.push(row.texture.clone());
        }
        let mut add = |path: &str| {
            if !out.iter().any(|known| known == path) {
                out.push(path.to_owned());
            }
        };
        for spawn in self.effect(id).map(|effect| effect.spawns.as_slice()).unwrap_or_default() {
            match spawn.what {
                What::Curtain(kind) => self.curtains.iter().filter(|row| row.kind == kind).for_each(|row| add(&row.texture)),
                What::Ring(kind) => self.rings.iter().filter(|row| row.kind == kind).for_each(|row| add(&row.texture)),
                What::Spark(_) => {
                    add(&self.spark_textures.0);
                    add(&self.spark_textures.1);
                }
            }
        }
        out
    }
}

static SPEC: OnceLock<ClassRows> = OnceLock::new();

pub(super) fn original() -> ClassRows {
    ron::from_str(ORIGINAL).expect("data/korangar/exe/registry_classes.ron parses")
}

/// The loaded spec: an archive layer's file when it parses, else the built-in one.
pub fn spec() -> &'static ClassRows {
    SPEC.get_or_init(original)
}

pub fn load(loader: &GameFileLoader) {
    SPEC.get_or_init(|| {
        loader
            .get(PATH)
            .ok()
            .and_then(|bytes| ron::from_str(&String::from_utf8_lossy(&bytes)).ok())
            .unwrap_or_else(original)
    });
}

/// sin / cos of a whole number of degrees (the exe tables 0xEE4538 / 0xEE5080, filled at 0x4DD5A0 for 0..=360).
fn sin(degrees: i32) -> f32 {
    (degrees.rem_euclid(360) as f32).to_radians().sin()
}

fn cos(degrees: i32) -> f32 {
    (degrees.rem_euclid(360) as f32).to_radians().cos()
}

/// `rand() % modulo` of the exe (rand is non negative).
fn rand_below(modulo: u32) -> u32 {
    ((rand_f32() * modulo as f32) as u32).min(modulo.saturating_sub(1))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum List {
    Curtain,
    Ring,
    Spark,
}

struct Particle {
    list: List,
    /// [+0xC] index in the ring, [+0x10] ring.
    index: i32,
    group: i32,
    /// [+0xC0], [+0xC4], [+0x20], [+0x4C].
    c0: f32,
    c4: f32,
    size: f32,
    elevation: i32,
    /// [+0x44], [+0xE8].
    alpha: i32,
    age: i32,
    color: (u8, u8, u8),
    texture: Arc<Texture>,
    /// Sparkle: [+0x50] spin, [+0xD0..+0xD8] offset (client frame, y down), [+0x54] rise per tick, pok3 on the blink ages.
    spin: i32,
    offset: [f32; 3],
    rise: f32,
    blink: bool,
    /// Ribbon corners (client frame offsets): previous top, top, previous bottom, bottom.
    corners: Option<[[f32; 3]; 4]>,
}

pub struct RibbonEffect {
    id: u32,
    blink: bool,
    owner: EntityId,
    position: Point3<f32>,
    life: i32,
    /// [this+0x100].
    step: i32,
    /// [this+0xF8] / [this+0xFC]: the age from which the ribbons fade.
    fade_curtain: i32,
    fade_ring: i32,
    /// [this+0xC8..0xDC] / [this+0xE0..0xF4]: the previous bottom and top of the ribbon update.
    previous_curtain: ([f32; 3], [f32; 3]),
    previous_ring: ([f32; 3], [f32; 3]),
    textures: HashMap<String, Arc<Texture>>,
    particles: Vec<Particle>,
    elapsed: f64,
    ticks: u64,
    deleted: bool,
}

impl RibbonEffect {
    /// None when the id is not a CRibbonEffect id this spec draws or a texture it needs does not load.
    pub fn new(id: u32, owner: &Entity, textures: HashMap<String, Arc<Texture>>) -> Option<Self> {
        let spec = spec();
        spec.effect(id)?;
        if spec.textures(id).iter().any(|path| !textures.contains_key(path)) {
            return None;
        }
        Some(Self {
            id,
            blink: spec.effect(id).is_some_and(|effect| effect.blink),
            owner: owner.get_entity_id(),
            position: owner.get_position(),
            life: spec.life,
            step: 0,
            fade_curtain: 0,
            fade_ring: 0,
            previous_curtain: ([0.0; 3], [0.0; 3]),
            previous_ring: ([0.0; 3], [0.0; 3]),
            textures,
            particles: Vec::new(),
            elapsed: 0.0,
            ticks: 0,
            deleted: false,
        })
    }

    fn texture(&self, path: &str) -> Arc<Texture> {
        self.textures[path].clone()
    }

    /// 0x9A9AA0 (kind).
    fn spawn_curtain(&mut self, kind: u32) {
        let Some(row) = spec().curtains.iter().find(|row| row.kind == kind) else { return };
        let call = match &row.c0 {
            Height::PerCall { base, modulo } => *base + rand_below(*modulo) as f32,
            _ => 0.0,
        };
        for group in 0..RING_GROUPS {
            let random = rand_below(360) as f32;
            for index in 0..RING_PARTICLES {
                let c0 = match &row.c0 {
                    Height::Fixed(value) => *value,
                    Height::PerCall { .. } => call,
                    Height::PerParticle { base, modulo } => rand_below(*modulo) as f32 * group as f32 + *base,
                };
                let jitter = row.jitter.as_ref().map_or(0.0, |jitter| rand_below(jitter.modulo) as f32 * jitter.scale);
                self.particles.push(Particle {
                    list: List::Curtain,
                    index,
                    group,
                    c0,
                    c4: if row.angle == Start::Group { (group * 180) as f32 } else { random },
                    size: row.size.base + row.size.group * group as f32 + jitter,
                    elevation: 90,
                    alpha: 0,
                    age: 0,
                    color: row.color,
                    texture: self.texture(&row.texture),
                    spin: 360,
                    offset: [0.0; 3],
                    rise: 0.0,
                    blink: false,
                    corners: None,
                });
            }
        }
        self.fade_curtain = row.fade;
    }

    /// 0x9AA090 (kind).
    fn spawn_ring(&mut self, kind: u32) {
        let Some(row) = spec().rings.iter().find(|row| row.kind == kind) else { return };
        for group in 0..RING_GROUPS {
            let random = rand_below(360) as f32;
            for index in 0..RING_PARTICLES {
                self.particles.push(Particle {
                    list: List::Ring,
                    index,
                    group,
                    c0: row.c0,
                    c4: random,
                    size: row.size.base + row.size.group * group as f32,
                    elevation: 50 - 2 * group - row.drop,
                    alpha: 0,
                    age: 0,
                    color: row.color,
                    texture: self.texture(&row.texture),
                    spin: 360,
                    offset: [0.0; 3],
                    rise: 0.0,
                    blink: false,
                    corners: None,
                });
            }
        }
        self.fade_ring = row.fade;
    }

    /// 0x9A9680 (kind): four sparkles.
    fn spawn_spark(&mut self, kind: u32) {
        let Some(row) = spec().sparks.iter().find(|row| row.kind == kind) else { return };
        let (first, _) = &spec().spark_textures;
        for index in 0..4 {
            let x = rand_below(13) as f32 - 6.0;
            let z = rand_below(13) as f32 - 6.0;
            self.particles.push(Particle {
                list: List::Spark,
                index,
                group: 0,
                c0: 0.0,
                c4: 0.0,
                size: row.size.base + rand_below(row.size.modulo) as f32 * row.size.scale,
                elevation: 90,
                alpha: 0,
                age: 0,
                color: row.color.unwrap_or((220, 250, 220)),
                texture: self.texture(first),
                spin: 0,
                offset: [x, 0.0, z],
                rise: row.rise_base + rand_below(40) as f32 * 0.01,
                blink: false,
                corners: None,
            });
        }
    }

    fn matches(when: When, step: i32) -> bool {
        match when {
            When::At(at) => step == at,
            When::Every { period, phase, until } => step <= until && period > 0 && step % period == phase,
        }
    }

    fn tick(&mut self) {
        // 0x9AABF0
        if let Some(effect) = spec().effect(self.id) {
            let step = self.step;
            for spawn in effect.spawns.iter().filter(|spawn| Self::matches(spawn.when, step)) {
                if self.particles.len() >= MAX_PARTICLES {
                    break;
                }
                match spawn.what {
                    What::Curtain(kind) => self.spawn_curtain(kind),
                    What::Ring(kind) => self.spawn_ring(kind),
                    What::Spark(kind) => self.spawn_spark(kind),
                }
            }
        }
        self.step += 1;

        // 0x9AB4F0: every list in turn, each particle updated and then aged.
        for list in [List::Curtain, List::Ring, List::Spark] {
            for index in 0..self.particles.len() {
                if self.particles[index].list == list {
                    match list {
                        List::Spark => self.update_spark(index),
                        _ => self.update_ribbon(index),
                    }
                    self.particles[index].age += 1;
                }
            }
        }
    }

    /// 0x9AB770 (curtains, fade [+0xF8]) / 0x9AB970 (cones, fade [+0xFC]).
    fn update_ribbon(&mut self, index: usize) {
        let curtain = self.particles[index].list == List::Curtain;
        let fade = if curtain { self.fade_curtain } else { self.fade_ring };
        let (previous_bottom, previous_top) = if curtain { self.previous_curtain } else { self.previous_ring };
        let p = &mut self.particles[index];
        let age = p.age;
        if fade >= 0 && fade <= age {
            p.alpha = (p.alpha - 2).max(0);
        } else if age < 16 {
            p.alpha = (p.alpha + 5).min(180);
        }
        let swing = if curtain { (4 - p.group) * age + 34 * p.index } else { 2 * (17 * p.index + age) };
        let mut height = p.c0 * 0.25 * sin(swing) + p.c0 * 0.75;
        if age <= 90 {
            height *= sin(age);
        }
        let height = height.max(0.0);
        let turn = (p.spin as f32 / 20.0) as i32 * p.index;
        let angle = (turn as f32 + p.c4) as i32;
        let (cos_a, sin_a) = (cos(angle), sin(angle));
        let (cos_e, sin_e) = (cos(p.elevation), sin(p.elevation));
        let bottom = [p.size * cos_a, 0.0, p.size * sin_a];
        let top = [height * cos_e * cos_a + bottom[0], -height * sin_e, height * cos_e * sin_a + bottom[2]];
        // i == 0 keeps the unit quad of 0x9843E0 and is not drawn (0x9ABBA0 draws index > 0).
        p.corners = (p.index != 0).then_some([previous_top, top, previous_bottom, bottom]);
        if curtain {
            self.previous_curtain = (bottom, top);
        } else {
            self.previous_ring = (bottom, top);
        }
    }

    /// The sparkle step of 0x9AB4F0 (third list) and its corners 0x9AA400.
    fn update_spark(&mut self, index: usize) {
        let blink_texture = spec().spark_textures.1.clone();
        let first_texture = spec().spark_textures.0.clone();
        let blink_ages = self.blink;
        let p = &mut self.particles[index];
        p.spin = if p.spin >= 5 { p.spin - 5 } else { p.spin + 355 };
        let age = p.age;
        let mut alpha = p.alpha;
        if age <= 10 {
            alpha += 15;
        } else if blink_ages {
            let at = 35 - 7 * p.index;
            p.blink = age == at || age == at + 1;
            let path = if p.blink { blink_texture } else { first_texture };
            p.texture = self.textures[&path].clone();
        }
        p.alpha = (alpha - 3).max(0);
        p.offset[1] -= p.rise;
    }

    fn quad_color(&self, p: &Particle) -> Color {
        Color::rgba_u8(p.color.0, p.color.1, p.color.2, p.alpha.clamp(0, 255) as u8)
    }

    fn world(&self, offset: [f32; 3]) -> Point3<f32> {
        Point3::new(self.position.x + offset[0], self.position.y - offset[1], self.position.z + offset[2])
    }
}

impl EffectBase for RibbonEffect {
    fn update(&mut self, entities: &[Entity], delta_time: f32) -> bool {
        match entities.iter().find(|entity| entity.get_entity_id() == self.owner) {
            Some(entity) => self.position = entity.get_position(),
            None => return false,
        }
        self.elapsed += f64::from(delta_time);
        let due = (self.elapsed / TICK_SECONDS) as u64;
        while self.ticks < due && self.step < self.life {
            self.ticks += 1;
            self.tick();
        }
        !self.deleted && self.step < self.life
    }

    fn mark_for_deletion(&mut self) {
        self.deleted = true;
    }

    #[cfg(feature = "mcp")]
    fn mcp_cast(&self) -> Option<serde_json::Value> {
        let count = |list: List| self.particles.iter().filter(|p| p.list == list).count();
        let visible = self.particles.iter().filter(|p| p.alpha > 0).count();
        let drawn = self.particles.iter().filter(|p| p.alpha > 0 && (p.list == List::Spark || p.corners.is_some())).count();
        let alpha_max = self.particles.iter().map(|p| p.alpha).max().unwrap_or(0);
        Some(serde_json::json!({
            "kind": "ribbon", "effect_id": self.id, "caster": self.owner.0, "step": self.step, "life": self.life,
            "position": [self.position.x, self.position.y, self.position.z],
            "curtains": count(List::Curtain), "rings": count(List::Ring), "sparks": count(List::Spark),
            "visible": visible, "drawn": drawn, "alpha_max": alpha_max,
        }))
    }

    fn register_point_lights(&self, _: &mut PointLightManager, _: &dyn Camera) {}

    fn render(&self, renderer: &mut EffectRenderer, camera: &dyn Camera) {
        let forward = camera.view_direction().normalize();
        let right = forward.cross(camera.look_up_vector()).normalize();
        let up = right.cross(forward).normalize();
        for p in self.particles.iter().filter(|p| p.alpha > 0) {
            let color = self.quad_color(p);
            match p.list {
                List::Curtain | List::Ring => {
                    let Some(corners) = p.corners else { continue };
                    let (low, high) = ((p.index - 1) as f32 / 21.0, p.index as f32 / 21.0);
                    renderer.render_world_quad_depth_tested(
                        camera,
                        corners.map(|corner| self.world(corner)),
                        [Vector2::new(low, 0.0), Vector2::new(high, 0.0), Vector2::new(low, 1.0), Vector2::new(high, 1.0)],
                        &p.texture,
                        color,
                        BlendFactor::SrcAlpha,
                        BlendFactor::One,
                        2,
                    );
                }
                // 0x9AA400 + 0x9ABE10: a square of half diagonal `size` spinning by [+0x50], turned to face the camera.
                List::Spark => {
                    let center = self.world(p.offset);
                    let corner = |quarter: i32| {
                        let angle = ((p.spin + 90 * quarter) as f32).to_radians();
                        center + (right * angle.cos() + up * angle.sin()) * p.size
                    };
                    renderer.render_world_quad_depth_tested(
                        camera,
                        [corner(3), corner(0), corner(2), corner(1)],
                        [Vector2::new(0.0, 0.0), Vector2::new(1.0, 0.0), Vector2::new(0.0, 1.0), Vector2::new(1.0, 1.0)],
                        &p.texture,
                        color,
                        BlendFactor::SrcAlpha,
                        BlendFactor::One,
                        1,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_spec_parses_with_every_referenced_row() {
        let spec = original();
        assert_eq!(spec.life, 100);
        for effect in &spec.effects {
            for spawn in &effect.spawns {
                let found = match spawn.what {
                    What::Curtain(kind) => spec.curtains.iter().any(|row| row.kind == kind),
                    What::Ring(kind) => spec.rings.iter().any(|row| row.kind == kind),
                    What::Spark(kind) => spec.sparks.iter().any(|row| row.kind == kind),
                };
                assert!(found, "id {} spawns a row that is not defined: {:?}", effect.id, spawn.what);
            }
        }
    }

    #[test]
    fn heal_use_and_hit_schedules() {
        let spec = original();
        let use_heal = spec.effect(325).unwrap();
        let steps = |what: fn(&What) -> bool, step: i32| use_heal.spawns.iter().filter(|s| what(&s.what) && RibbonEffect::matches(s.when, step)).count();
        // Heal use: curtains at 0 and 1, sparks of kind 1 every 6 up to 50 and of kind 2 at 2, 11, ..., 47.
        assert_eq!(steps(|w| matches!(w, What::Curtain(_)), 0), 1);
        assert_eq!(steps(|w| matches!(w, What::Curtain(_)), 1), 1);
        assert_eq!(steps(|w| matches!(w, What::Curtain(_)), 2), 0);
        let spark_steps: Vec<i32> = (0..100).filter(|&step| steps(|w| matches!(w, What::Spark(1)), step) == 1).collect();
        assert_eq!(spark_steps, [0, 6, 12, 18, 24, 30, 36, 42, 48]);
        let second: Vec<i32> = (0..100).filter(|&step| steps(|w| matches!(w, What::Spark(2)), step) == 1).collect();
        assert_eq!(second, [2, 11, 20, 29, 38, 47]);
        // Heal hit: sparks every 6 up to 0x19.
        let hit = spec.effect(320).unwrap();
        let hit_steps: Vec<i32> = (0..100).filter(|&step| hit.spawns.iter().any(|s| matches!(s.what, What::Spark(3)) && RibbonEffect::matches(s.when, step))).collect();
        assert_eq!(hit_steps, [0, 6, 12, 18, 24]);
        assert_eq!(use_heal.sound.as_deref(), Some("_heal_effect.wav"));
        assert_eq!(spec.effect(253).unwrap().sound.as_deref(), Some("effect\\흡기.wav"));
    }

    /// 0x9AB159 / 0x9AAF89 / 0x9AADBC (the leash ids): one curtain at step 0 (ring_white purple, cyan and yellow alpha_down), sparks every 6 up to 50, no sound.
    #[test]
    fn leash_rows_follow_the_spawner_branches() {
        let spec = original();
        for (id, curtain, spark, texture, color) in [
            (1113, 6, 6, r"effect\ring_white.tga", (115, 25, 115)),
            (1143, 7, 7, r"effect\alpha_down.tga", (0, 255, 255)),
            (1144, 8, 8, r"effect\alpha_down.tga", (255, 255, 0)),
        ] {
            let row = spec.effect(id).unwrap();
            assert_eq!(row.sound, None);
            let at = |kind: What, step: i32| row.spawns.iter().filter(|s| s.what == kind && RibbonEffect::matches(s.when, step)).count();
            assert_eq!((at(What::Curtain(curtain), 0), at(What::Curtain(curtain), 1)), (1, 0));
            let steps: Vec<i32> = (0..100).filter(|&step| at(What::Spark(spark), step) == 1).collect();
            assert_eq!(steps, [0, 6, 12, 18, 24, 30, 36, 42, 48]);
            let row = spec.curtains.iter().find(|row| row.kind == curtain).unwrap();
            assert_eq!((row.texture.as_str(), row.color, row.fade), (texture, color, 60));
        }
    }

    #[test]
    fn textures_of_heal_use() {
        let spec = original();
        let mut names = spec.textures(325);
        names.sort();
        assert_eq!(names, ["effect\\alpha_down.tga", "effect\\pok1.tga", "effect\\pok3.tga", "effect\\ring_white.tga"]);
        assert_eq!(spec.textures(253), ["effect\\ring_blue.tga"]);
    }

    #[test]
    fn ribbon_geometry_matches_the_exe_formulas() {
        // 0x9AB770 at age 0 of the first curtain particle: sin(0) = 0 so the ribbon has no height; the bottom is the ring.
        let (cos_a, sin_a) = (cos(0), sin(0));
        let size = 4.6_f32;
        let bottom = [size * cos_a, 0.0, size * sin_a];
        assert_eq!(bottom, [4.6, 0.0, 0.0]);
        // age 45 (sin 45), index 3, group 0: swing = 4 * 45 + 34 * 3 = 282 degrees.
        let swing = (4 - 0) * 45 + 34 * 3;
        assert_eq!(swing, 282);
        let height = (60.0_f32 * 0.25 * sin(swing) + 60.0 * 0.75) * sin(45);
        assert!((height - 21.445).abs() < 0.01, "{height}");
    }
}
