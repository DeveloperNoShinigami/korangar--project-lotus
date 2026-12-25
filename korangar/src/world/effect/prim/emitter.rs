//! ONE generic, data-driven particle emitter on the w3-e2 prim renderer (w3-e3-2-particle-presets, user direction 2026-10-15).
//! The old CEffectPrim types are not rebuilt one by one: each type is drawn with a preset of these parameters
//! (`data\korangar\exe\particle_presets.ron`). Trigger, step, life, host and textures come from the old effect host and
//! `old_effects.ron`; the motion is this emitter's own (enhanced looks are allowed for undecoded prim types).
//!
//! Depth follows the w3-e2 decode: ground-flat quads draw like type 12 (list +0xDC, ZENABLE 0), billboards like types 13 / 53
//! (ZENABLE 1, depth tested). Every value is sanitized, so a modded preset never panics, and particles are bounded per emitter
//! and in the whole client.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use cgmath::{InnerSpace, Point3, Vector2, Vector3};
use ragnarok_packets::EntityId;
use rand_aes::tls::rand_f32;
use serde::Deserialize;
use wgpu::BlendFactor;

use super::camera_axes;
use crate::graphics::{Color, Texture};
use crate::renderer::EffectRenderer;
use crate::world::{Camera, EffectBase, Entity, PointLightManager};

const TICK_SECONDS: f64 = 0.016;
/// Hard ceilings over any modded value.
const MAX_LIFE: u32 = 10_000;
/// Ceiling of an emitter's emit steps and of one particle's life (about 4.4 h of 16 ms steps). A held effect (a kept warp's ring, a
/// persistent site) runs until its host's tag removes it, not until `MAX_LIFE` (160 s).
const MAX_STEPS: u32 = 1_000_000;
const MAX_RATE: f32 = 64.0;
const MAX_RING_SEGMENTS: u32 = 64;

/// Where a particle starts.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub enum Shape {
    /// At the base (plus `height`).
    #[default]
    Point,
    /// On a horizontal circle of `radius` around the base.
    Ring,
}

/// Where a particle flies.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub enum Direction {
    /// Any direction.
    #[default]
    Sphere,
    /// Horizontally away from the base.
    Out,
    Up,
    Down,
    /// Straight from where it starts to the base point (the bolts: a prim aimed at its target, yaw / pitch from the start offset).
    ToBase,
}

/// What the emitter follows.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub enum Attach {
    /// The host's actor (it dies with it, like a prim with its owner, 0x68E550).
    #[default]
    Host,
    /// The spot where it was launched.
    Ground,
}

/// A curtain of light: stacked walls that stand on the ground as real 3D bands (not camera-facing quads), from the old client's
/// type 65 (the warp portal's light, exe 0x734593). Each layer is one particle of the emitter (its seed picks the layer). A layer
/// shrinks in `shrink` world units of radius per step; at radius 0 it starts again at `reset`. Its wall tilts with the radius: the
/// bottom ring has radius `r` on the ground, the top ring radius `r + r cos(a)` at height `r sin(a)` where `a = 90 - tilt * r` degrees
/// (a flat ring at `reset`, a standing band near 0). The band is `ring_segments` quads around, the texture's u around and v up
/// (1 at the base), the layer's alpha rises over `fade_in` steps of each cycle to `alpha.0`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Curtain {
    /// Start radius (world units) and texture phase (degrees around) of each layer.
    pub layers: Vec<(f32, f32)>,
    pub reset: f32,
    pub shrink: f32,
    pub tilt: f32,
}

impl Curtain {
    fn sanitized(mut self) -> Self {
        self.layers.truncate(16);
        for layer in &mut self.layers {
            *layer = (finite(layer.0, 1.0, 1000.0).max(0.0), finite(layer.1, 0.0, 360.0));
        }
        self.reset = finite(self.reset, 5.0, 1000.0).max(0.1);
        self.shrink = finite(self.shrink, 0.025, 100.0).max(self.reset / 10_000.0);
        self.tilt = finite(self.tilt, 18.0, 360.0);
        self
    }

    /// Radius and steps into the current cycle of `layer` at `age` (closed form of the per-step update: the layer shrinks from its start
    /// radius to 0, then repeats from `reset`).
    fn state(&self, layer: usize, age: u32) -> (f32, u32) {
        let Some(&(start, _)) = self.layers.get(layer) else { return (0.0, 0) };
        let first = (start / self.shrink).ceil() as u32;
        if age < first {
            return (start - self.shrink * age as f32, age);
        }
        let cycle = ((self.reset / self.shrink).ceil() as u32).max(1);
        let step = (age - first) % cycle;
        (self.reset - self.shrink * step as f32, step)
    }
}

/// The parameters of one preset (all optional in the data file; missing ones take these defaults).
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default)]
pub struct EmitterParams {
    /// Particles spawned at the first step.
    pub count: u32,
    /// Particles per step while the emitter runs (fractions carry over).
    pub rate: f32,
    /// One particle every `period` steps from the first step while the emitter runs (instead of `rate`); 0 = off.
    pub period: u32,
    /// Life of one particle in 16 ms steps.
    pub life: u32,
    pub shape: Shape,
    pub radius: f32,
    /// Start height above the base (world units, up).
    pub height: f32,
    /// Horizontal start offset from the base (x, z) plus a random 0..start_jitter on each axis (world units).
    pub start_offset: (f32, f32),
    pub start_jitter: (f32, f32),
    pub direction: Direction,
    /// World units per step.
    pub speed: f32,
    /// Random extra speed, 0..speed_jitter.
    pub speed_jitter: f32,
    /// Subtracted from the vertical speed each step.
    pub gravity: f32,
    /// Degrees per step around the base's vertical axis.
    pub swirl: f32,
    /// Half size in world units over the particle's life (start, end).
    pub size: (f32, f32),
    /// Alpha 0..255 over the particle's life (start, end).
    pub alpha: (f32, f32),
    pub color: (u8, u8, u8),
    /// Lies on the ground (type 12 style, no depth test) instead of facing the camera.
    pub flat: bool,
    /// Flat particles only: drawn as ground quads under the sprites (whole texture, alpha blended), so characters standing in them draw on top
    /// instead of the ground effect covering everything (the official type 12 look, ZENABLE 0, stays the default).
    pub flat_depth: bool,
    /// A quad whose long axis follows the particle's flight (a bolt / arrow), facing the camera around that axis: `length` is its
    /// total length, the thickness follows the texture's aspect. The texture's right edge is the head.
    pub align: bool,
    pub length: f32,
    /// A particle is gone once it sank this far below the base (world units); the part under the ground is hidden by the depth
    /// test, so an aligned bolt passes through the ground like the exe's prim does.
    pub ground: f32,
    /// Flat particles only: drawn as a ring of this many segments (the texture is a band, u around, v across, like the
    /// type 12 ring textures); 0 = one quad.
    pub ring_segments: u32,
    /// Width of that ring as a fraction of its outer radius.
    pub ring_width: f32,
    /// Flat single quads only: the quad turns on the spot by this many degrees per step (prim type 39: 6 for kind 4, 3 for kinds 10 / 11 /
    /// 12, none for 1 / 2 / 3; update 0x6927A0).
    pub spin: f32,
    /// Flat single quads only, `Some` marks a type 39 disc (a square of equal sides): its half size is multiplied by 0.9 + 0.1 * sin of an
    /// angle that grows by this many degrees per step (the render 0x6A6EE0: corner radius 0.8..1.0 of 0x468; 0.9 when the angle stays 0).
    pub pulse: Option<f32>,
    /// Flat single quads only: fraction of the half size the radius loses at the low point of a triangle wave of 120 steps (kind 10 of
    /// type 39: 0x468 -= 0.3 per step for 60 steps, then += 0.3, 0x6928B3).
    pub swing: f32,
    pub additive: bool,
    pub depth_test: bool,
    pub attach: Attach,
    /// Steps per texture frame (animated textures / sprite frames).
    pub frame_period: u32,
    /// Sprite frames (`sprite\이팩트\*.spr`) are drawn at their pixel size times this (like actor sprites), scaled over the
    /// particle's life by `size.1 / size.0`; plain textures use `size` in world units.
    pub sprite_scale: f32,
    /// Steps over which a new particle fades in from 0 (its alpha curve is multiplied by age / fade_in); 0 = off.
    pub fade_in: u32,
    /// Steps before the end of its life over which a particle fades out to 0; 0 = off.
    pub fade_out: u32,
    /// Random extra radius 0..radius_jitter of a `Ring` start (world units).
    pub radius_jitter: f32,
    /// Random extra `swirl` of a particle, +-`swirl_jitter` degrees per step, and a random direction when `swirl_flip`.
    pub swirl_jitter: f32,
    pub swirl_flip: bool,
    /// The particles are the layers of a curtain of light (see [`Curtain`]); `count` is the number of layers.
    pub curtain: Option<Curtain>,
}

impl Default for EmitterParams {
    fn default() -> Self {
        Self {
            count: 8,
            rate: 0.0,
            period: 0,
            life: 30,
            shape: Shape::Point,
            radius: 0.0,
            height: 0.0,
            start_offset: (0.0, 0.0),
            start_jitter: (0.0, 0.0),
            direction: Direction::Sphere,
            speed: 0.5,
            speed_jitter: 0.0,
            gravity: 0.0,
            swirl: 0.0,
            size: (2.0, 2.0),
            alpha: (255.0, 0.0),
            color: (255, 255, 255),
            flat: false,
            flat_depth: false,
            align: false,
            length: 0.0,
            ground: 0.5,
            ring_segments: 0,
            ring_width: 0.35,
            spin: 0.0,
            pulse: None,
            swing: 0.0,
            additive: false,
            depth_test: true,
            attach: Attach::Host,
            frame_period: 2,
            sprite_scale: 1.0,
            fade_in: 0,
            fade_out: 0,
            radius_jitter: 0.0,
            swirl_jitter: 0.0,
            swirl_flip: false,
            curtain: None,
        }
    }
}

fn finite(value: f32, default: f32, limit: f32) -> f32 {
    if value.is_finite() { value.clamp(-limit, limit) } else { default }
}

impl EmitterParams {
    /// The same parameters with every value in a safe range (modded data never panics or explodes).
    pub fn sanitized(mut self, per_emitter_cap: usize) -> Self {
        let defaults = Self::default();
        self.count = self.count.min(u32::try_from(per_emitter_cap).unwrap_or(u32::MAX));
        self.rate = finite(self.rate, 0.0, MAX_RATE).max(0.0);
        self.life = self.life.clamp(1, MAX_STEPS);
        self.fade_in = self.fade_in.min(MAX_STEPS);
        self.fade_out = self.fade_out.min(MAX_STEPS);
        self.radius_jitter = finite(self.radius_jitter, 0.0, 1000.0).max(0.0);
        self.radius = finite(self.radius, 0.0, 1000.0);
        self.height = finite(self.height, 0.0, 1000.0);
        self.start_offset = (finite(self.start_offset.0, 0.0, 1000.0), finite(self.start_offset.1, 0.0, 1000.0));
        self.start_jitter = (finite(self.start_jitter.0, 0.0, 1000.0).max(0.0), finite(self.start_jitter.1, 0.0, 1000.0).max(0.0));
        self.length = finite(self.length, 0.0, 1000.0).max(0.0);
        self.ground = finite(self.ground, 0.5, 1000.0).max(0.0);
        self.speed = finite(self.speed, defaults.speed, 100.0);
        self.speed_jitter = finite(self.speed_jitter, 0.0, 100.0);
        self.gravity = finite(self.gravity, 0.0, 100.0);
        self.swirl = finite(self.swirl, 0.0, 360.0);
        self.swirl_jitter = finite(self.swirl_jitter, 0.0, 360.0).max(0.0);
        self.curtain = self.curtain.map(Curtain::sanitized).filter(|curtain| !curtain.layers.is_empty());
        self.spin = finite(self.spin, 0.0, 360.0);
        self.pulse = self.pulse.map(|rate| finite(rate, 0.0, 360.0));
        self.swing = finite(self.swing, 0.0, 0.95).max(0.0);
        self.size = (finite(self.size.0, 2.0, 1000.0).max(0.0), finite(self.size.1, 2.0, 1000.0).max(0.0));
        self.alpha = (finite(self.alpha.0, 255.0, 255.0).max(0.0), finite(self.alpha.1, 0.0, 255.0).max(0.0));
        self.frame_period = self.frame_period.max(1);
        self.ring_segments = self.ring_segments.min(MAX_RING_SEGMENTS);
        self.ring_width = finite(self.ring_width, defaults.ring_width, 1.0).clamp(0.01, 1.0);
        self.sprite_scale = finite(self.sprite_scale, 1.0, 100.0).max(0.0);
        self
    }
}

/// The particles alive in the whole client, bounded by `cap`.
pub struct ParticlePool {
    live: AtomicUsize,
    cap: AtomicUsize,
}

impl ParticlePool {
    pub const fn new(cap: usize) -> Self {
        Self {
            live: AtomicUsize::new(0),
            cap: AtomicUsize::new(cap),
        }
    }

    pub fn set_cap(&self, cap: usize) {
        self.cap.store(cap, Ordering::Relaxed);
    }

    #[cfg(test)]
    pub fn live(&self) -> usize {
        self.live.load(Ordering::Relaxed)
    }

    pub(crate) fn try_take(&self) -> bool {
        let cap = self.cap.load(Ordering::Relaxed);
        self.live
            .fetch_update(Ordering::AcqRel, Ordering::Relaxed, |live| (live < cap).then_some(live + 1))
            .is_ok()
    }

    pub(crate) fn release(&self, count: usize) {
        let _ = self
            .live
            .fetch_update(Ordering::AcqRel, Ordering::Relaxed, |live| Some(live.saturating_sub(count)));
    }
}

/// World units per unscaled sprite pixel (`WORLD_UNITS_PER_PIXEL` of the entity look = SPRITE_SCALE / TILE_SIZE). Under the
/// perspective camera a length at the owner's position projects like a sprite pixel drawn at the owner's depth, so offsets and
/// sizes in these units follow the sprites' depth scale.
pub const WORLD_UNITS_PER_SPRITE_PIXEL: f32 = 0.14;

/// The client's particle pool (its cap comes from the preset table).
pub static PARTICLES: ParticlePool = ParticlePool::new(2048);

/// The enhanced layer's own pool: when it is full only enhanced particles are skipped, official ones (`PARTICLES`) never lose a slot to it.
pub static ENHANCED_PARTICLES: ParticlePool = ParticlePool::new(2048);

struct Particle {
    /// From the base, world units (y up).
    offset: Vector3<f32>,
    velocity: Vector3<f32>,
    age: u32,
    seed: u32,
    /// Its own (sin, cos) of the turn per step when the preset randomises the swirl; else the emitter's.
    turn: Option<(f32, f32)>,
    /// The emitter step it was spawned at.
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    born: u32,
}

/// What the emitter reports to MCP (`kg_combat.cast_effects`, kind `particle`).
#[derive(Clone, Debug, Default)]
#[cfg_attr(not(feature = "mcp"), allow(dead_code))]
pub struct EmitterLabel {
    pub effect_id: u32,
    pub prim_type: u32,
    pub preset: String,
    pub site_step: i64,
    /// The sprite files (`이팩트\x.spr`) the site draws, empty for texture sites.
    pub sprites: Vec<String>,
    /// The texture files (`effect\x.tga`) the site draws, as the row names them (empty: the preset's texture).
    pub texture_files: Vec<String>,
}

/// One emitter: spawns at its first step, emits for `emit_steps`, ends when its last particle is gone.
pub struct ParticleEmitter {
    params: EmitterParams,
    textures: Vec<Arc<Texture>>,
    /// The textures are sprite frames (drawn at their pixel size, like actor sprites).
    sprite_frames: bool,
    owner: Option<EntityId>,
    base: Point3<f32>,
    emit_steps: u32,
    per_emitter_cap: usize,
    pool: &'static ParticlePool,
    particles: Vec<Particle>,
    step: u32,
    carry: f32,
    spawned: u32,
    elapsed: f64,
    ticks: u64,
    deleted: bool,
    /// The cast whose cancel packet (0x01B9) ends this emitter (an enhanced layer emitter on a cast effect).
    cast_caster: Option<EntityId>,
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    label: EmitterLabel,
}

impl ParticleEmitter {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        params: EmitterParams,
        textures: Vec<Arc<Texture>>,
        owner: Option<EntityId>,
        base: Point3<f32>,
        emit_steps: u32,
        per_emitter_cap: usize,
        pool: &'static ParticlePool,
        label: EmitterLabel,
    ) -> Self {
        Self {
            params: params.sanitized(per_emitter_cap),
            textures,
            sprite_frames: false,
            owner,
            base,
            emit_steps: emit_steps.clamp(1, MAX_STEPS),
            per_emitter_cap,
            pool,
            particles: Vec::new(),
            step: 0,
            carry: 0.0,
            spawned: 0,
            elapsed: 0.0,
            ticks: 0,
            deleted: false,
            cast_caster: None,
            label,
        }
    }

    /// Starts `steps` (16 ms) after creation (the enhanced layer follows the official effect's own step).
    pub fn with_delay(mut self, steps: u32) -> Self {
        self.elapsed = -f64::from(steps.min(MAX_LIFE)) * TICK_SECONDS;
        self
    }

    /// The cancel of this caster's cast ends the emitter.
    pub fn with_cast_caster(mut self, caster: EntityId) -> Self {
        self.cast_caster = Some(caster);
        self
    }

    /// The textures are the frames of a sprite (`sprite\이팩트\*.spr`).
    pub fn with_sprite_frames(mut self) -> Self {
        self.sprite_frames = true;
        self
    }

    #[cfg(test)]
    pub fn live(&self) -> usize {
        self.particles.len()
    }

    /// Still spawning (its emit steps have not run out).
    #[cfg(test)]
    pub fn emitting(&self) -> bool {
        self.step < self.emit_steps
    }

    fn spawn(&mut self, count: u32) {
        for _ in 0..count {
            if self.particles.len() >= self.per_emitter_cap || !self.pool.try_take() {
                return;
            }
            let params = &self.params;
            let angle = rand_f32() * std::f32::consts::TAU;
            let (sin, cos) = angle.sin_cos();
            let mut start = match params.shape {
                Shape::Point => Vector3::new(0.0, params.height, 0.0),
                Shape::Ring => {
                    let radius = params.radius + rand_f32() * params.radius_jitter;
                    Vector3::new(cos * radius, params.height, sin * radius)
                }
            };
            start.x += params.start_offset.0 + rand_f32() * params.start_jitter.0;
            start.z += params.start_offset.1 + rand_f32() * params.start_jitter.1;
            let speed = params.speed + rand_f32() * params.speed_jitter;
            let direction = match params.direction {
                Direction::Sphere => {
                    let elevation = (rand_f32() * 2.0 - 1.0).asin();
                    Vector3::new(cos * elevation.cos(), elevation.sin(), sin * elevation.cos())
                }
                Direction::Out => Vector3::new(cos, 0.0, sin),
                Direction::Up => Vector3::new(0.0, 1.0, 0.0),
                Direction::Down => Vector3::new(0.0, -1.0, 0.0),
                Direction::ToBase if start.magnitude2() > 1e-6 => -start.normalize(),
                Direction::ToBase => Vector3::new(0.0, -1.0, 0.0),
            };
            let turn = (params.swirl_jitter > 0.0 || params.swirl_flip).then(|| {
                let swirl = params.swirl + (rand_f32() * 2.0 - 1.0) * params.swirl_jitter;
                let swirl = if params.swirl_flip && rand_f32() < 0.5 { -swirl } else { swirl };
                swirl.to_radians().sin_cos()
            });
            self.particles.push(Particle {
                offset: start,
                velocity: direction * speed,
                age: 0,
                seed: self.spawned,
                turn,
                born: self.step,
            });
            self.spawned = self.spawned.saturating_add(1);
        }
    }

    /// One 16 ms step: spawn, move, age.
    pub fn tick(&mut self) {
        if self.step == 0 {
            self.spawn(self.params.count);
        }
        if self.step < self.emit_steps {
            if self.params.period > 0 {
                if self.step % self.params.period == 0 {
                    self.spawn(1);
                }
            } else {
                self.carry += self.params.rate;
                let whole = self.carry.floor();
                self.carry -= whole;
                self.spawn(whole as u32);
            }
        }
        let shared = self.params.swirl.to_radians().sin_cos();
        let (life, gravity, flat, ground) = (self.params.life, self.params.gravity, self.params.flat, self.params.ground);
        let before = self.particles.len();
        self.particles.retain_mut(|particle| {
            particle.age += 1;
            particle.velocity.y -= gravity;
            particle.offset += particle.velocity;
            let (sin, cos) = particle.turn.unwrap_or(shared);
            let (x, z) = (particle.offset.x, particle.offset.z);
            particle.offset.x = x * cos - z * sin;
            particle.offset.z = x * sin + z * cos;
            // Gone at the end of its life, or once it went into the ground.
            particle.age < life && (flat || particle.offset.y >= -ground)
        });
        self.pool.release(before - self.particles.len());
        self.step = self.step.saturating_add(1);
    }

    /// Done when it stopped emitting and its particles are gone (or after a hard limit).
    pub fn is_done(&self) -> bool {
        let emitting = self.step < self.emit_steps;
        (!emitting && self.particles.is_empty()) || self.step >= self.emit_steps.saturating_add(self.params.life).saturating_add(1)
    }
}

impl Drop for ParticleEmitter {
    fn drop(&mut self) {
        self.pool.release(self.particles.len());
    }
}

fn lerp((start, end): (f32, f32), t: f32) -> f32 {
    start + (end - start) * t
}

type QuadFn = fn(&mut EffectRenderer, &dyn Camera, [Point3<f32>; 4], [Vector2<f32>; 4], &Arc<Texture>, Color, BlendFactor, BlendFactor, u32);

impl ParticleEmitter {
    /// One layer of a [`Curtain`]: a band of `ring_segments` quads between the ground ring of radius `r` and the raised ring above it.
    fn render_curtain(&self, renderer: &mut EffectRenderer, camera: &dyn Camera, curtain: &Curtain, particle: &Particle, quad: QuadFn) {
        let params = &self.params;
        let layer = particle.seed as usize % curtain.layers.len();
        let (radius, step) = curtain.state(layer, particle.age);
        let ramp = if params.fade_in > 0 { (step as f32 / params.fade_in as f32).min(1.0) } else { 1.0 };
        let alpha = (params.alpha.0 * ramp).clamp(0.0, 255.0) as u8;
        let segments = params.ring_segments.max(3);
        if radius <= 0.0 || alpha == 0 {
            return;
        }
        let tilt = (90.0 - curtain.tilt * radius).to_radians();
        let (top_radius, top_height) = (radius + radius * tilt.cos(), radius * tilt.sin());
        let phase = curtain.layers[layer].1.to_radians();
        let destination = if params.additive { BlendFactor::One } else { BlendFactor::OneMinusSrcAlpha };
        let color = Color::rgba_u8(params.color.0, params.color.1, params.color.2, alpha);
        let center = self.base + particle.offset;
        let texture = &self.textures[0];
        let point = |radius: f32, height: f32, i: u32| {
            let (sin, cos) = (i as f32 / segments as f32 * std::f32::consts::TAU + phase).sin_cos();
            center + Vector3::new(cos * radius, height, sin * radius)
        };
        for i in 0..segments {
            // the exe's quad helper (0x6C4430) steps u by 1 / 21 over its 21 vertices, so the band stops 1/21 short of the texture's far edge
            let (u0, u1) = (i as f32 / (segments + 1) as f32, (i + 1) as f32 / (segments + 1) as f32);
            let corners = [point(top_radius, top_height, i), point(top_radius, top_height, i + 1), point(radius, 0.0, i), point(radius, 0.0, i + 1)];
            let uv = [Vector2::new(u0, 0.0), Vector2::new(u1, 0.0), Vector2::new(u0, 1.0), Vector2::new(u1, 1.0)];
            quad(renderer, camera, corners, uv, texture, color, BlendFactor::SrcAlpha, destination, 1);
        }
    }
}

impl EffectBase for ParticleEmitter {
    fn update(&mut self, entities: &[Entity], delta_time: f32) -> bool {
        if let (Attach::Host, Some(owner)) = (self.params.attach, self.owner) {
            match entities.iter().find(|entity| entity.get_entity_id() == owner) {
                Some(entity) => self.base = entity.get_position(),
                None => return false,
            }
        }
        if delta_time.is_finite() && delta_time > 0.0 {
            self.elapsed += f64::from(delta_time);
        }
        let due = (self.elapsed / TICK_SECONDS) as u64;
        while self.ticks < due && !self.is_done() {
            self.ticks += 1;
            self.tick();
        }
        !self.deleted && !self.is_done()
    }

    fn mark_for_deletion(&mut self) {
        self.deleted = true;
    }

    fn cast_caster(&self) -> Option<EntityId> {
        self.cast_caster
    }

    /// `depth_test`: the quad is drawn depth-tested (the exe list's ZENABLE). Since w5-fix-3 flat prims report it too (before, every
    /// flat prim reported false).
    #[cfg(feature = "mcp")]
    fn mcp_cast(&self) -> Option<serde_json::Value> {
        Some(serde_json::json!({
            "kind": "particle", "effect_id": self.label.effect_id, "prim_type": self.label.prim_type, "preset": self.label.preset,
            "site_step": self.label.site_step, "sprites": self.label.sprites, "texture_files": self.label.texture_files, "owner": self.owner.map(|owner| owner.0), "step": self.step,
            "emit_steps": self.emit_steps, "particles": self.particles.len(), "spawned": self.spawned,
            "textures": self.textures.len(), "depth_test": self.params.depth_test, "flat": self.params.flat,
            "half_size": self.params.size.0, "spin": self.params.spin, "pulse": self.params.pulse, "swing": self.params.swing,
            "position": [self.base.x, self.base.y, self.base.z],
            "live": self.particles.iter().map(|particle| serde_json::json!([particle.born, particle.age, particle.offset.x, particle.offset.y, particle.offset.z])).collect::<Vec<_>>(),
        }))
    }

    fn register_point_lights(&self, _: &mut PointLightManager, _: &dyn Camera) {}

    fn render(&self, renderer: &mut EffectRenderer, camera: &dyn Camera) {
        if self.textures.is_empty() {
            return;
        }
        let params = &self.params;
        let (right, up) = camera_axes(camera);
        let destination = if params.additive { BlendFactor::One } else { BlendFactor::OneMinusSrcAlpha };
        let uv = [Vector2::new(0.0, 0.0), Vector2::new(1.0, 0.0), Vector2::new(0.0, 1.0), Vector2::new(1.0, 1.0)];
        // The exe tests a prim against the scene depth unless its RP lands in a ZENABLE 0 list (flush 0x4E9B80; spec() sets
        // `depth_test` from the site's 0x1C4 flags), flat ground prims included (Sanctuary disc 0x710400 flags 5 -> +0x160).
        let quad: QuadFn =
            if params.depth_test { EffectRenderer::render_world_quad_depth_tested } else { EffectRenderer::render_world_quad };
        for particle in &self.particles {
            if let Some(curtain) = &params.curtain {
                self.render_curtain(renderer, camera, curtain, particle, quad);
                continue;
            }
            let t = particle.age as f32 / params.life as f32;
            let half = lerp(params.size, t);
            let mut alpha = lerp(params.alpha, t);
            if params.fade_in > 0 {
                alpha *= (particle.age as f32 / params.fade_in as f32).min(1.0);
            }
            if params.fade_out > 0 {
                alpha *= (params.life.saturating_sub(particle.age) as f32 / params.fade_out as f32).min(1.0);
            }
            let alpha = alpha.clamp(0.0, 255.0) as u8;
            if half <= 0.0 || alpha == 0 {
                continue;
            }
            // Animated textures / sprite frames advance with the particle's age; single images pick one per particle.
            let frame = (particle.age / params.frame_period + particle.seed) as usize % self.textures.len();
            let texture = &self.textures[frame];
            let size = texture.get_size();
            let aspect = if size.height > 0 { size.width as f32 / size.height as f32 } else { 1.0 };
            // A type 39 disc (pulse set): a square of equal sides whatever the texture's aspect, its radius pulsing and swinging.
            let half = match params.pulse {
                Some(rate) => {
                    let age = particle.age as f32;
                    let phase = (age % 120.0) / 60.0;
                    let swing = 1.0 - params.swing * if phase <= 1.0 { phase } else { 2.0 - phase };
                    half * (0.9 + 0.1 * (rate * age).to_radians().sin()) * swing
                }
                None => half,
            };
            let (half_x, half_y) = if params.pulse.is_some() {
                (half, half)
            } else if self.sprite_frames {
                // Native sprite pixels at the owner's depth, scaled by the preset's size curve.
                let curve = if params.size.0 > 0.0 { half / params.size.0 } else { 1.0 };
                let scale = params.sprite_scale * WORLD_UNITS_PER_SPRITE_PIXEL * 0.5 * curve;
                (size.width as f32 * scale, size.height as f32 * scale)
            } else {
                (half * aspect.min(4.0), half)
            };
            // Prim placement as in the exe: CEffectPrim init 0x68E350 sets the base +0x37C..0x384 to the effect's world position
            // (the owner's feet) and the prim draws at base + offset +0x394..0x39C in world units (the preset height / site
            // offset_y is that offset).
            let center = self.base + particle.offset;
            let color = Color::rgba_u8(params.color.0, params.color.1, params.color.2, alpha);
            if params.flat && params.ring_segments > 0 {
                // Type 12 style ring: a band texture around the circle, on the ground.
                let n = params.ring_segments;
                let inner = half * (1.0 - params.ring_width);
                // `spin` turns the whole ring (a held ring like the warp's); the texture's bands turn with it
                let turn = (params.spin * particle.age as f32).to_radians();
                let point = |radius: f32, i: u32| {
                    let (sin, cos) = (i as f32 / n as f32 * std::f32::consts::TAU + turn).sin_cos();
                    center + Vector3::new(cos * radius, 0.0, sin * radius)
                };
                for i in 0..n {
                    let (u0, u1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
                    let corners = [point(half, i), point(half, i + 1), point(inner, i), point(inner, i + 1)];
                    let uv = [Vector2::new(u0, 0.0), Vector2::new(u1, 0.0), Vector2::new(u0, 1.0), Vector2::new(u1, 1.0)];
                    quad(renderer, camera, corners, uv, texture, color, BlendFactor::SrcAlpha, destination, 1);
                }
            } else if params.flat {
                // Type 12 style: on the ground.
                // spin turns the quad on the spot (type 39: the exe adds 6 degrees to its angle every tick, 0x6927A0)
                let (sin, cos) = (params.spin * particle.age as f32).to_radians().sin_cos();
                let x = Vector3::new(half_x * cos, 0.0, half_x * sin);
                let z = Vector3::new(-half_y * sin, 0.0, half_y * cos);
                let corners = [center - x + z, center + x + z, center - x - z, center + x - z];
                if params.flat_depth {
                    renderer.render_ground_quad(corners, texture, color);
                } else {
                    quad(renderer, camera, corners, uv, texture, color, BlendFactor::SrcAlpha, destination, 1);
                }
            } else if params.align && particle.velocity.magnitude2() > 1e-9 {
                // A quad along the flight, turned about that axis to face the camera.
                let axis = particle.velocity.normalize();
                let side = axis.cross(camera.view_direction().normalize());
                if side.magnitude2() > 1e-9 {
                    let half_length = if params.length > 0.0 { params.length * 0.5 } else { half_x };
                    let (x, y) = (axis * half_length, side.normalize() * (half_length / aspect.clamp(0.25, 4.0)));
                    let corners = [center - x + y, center + x + y, center - x - y, center + x - y];
                    quad(renderer, camera, corners, uv, texture, color, BlendFactor::SrcAlpha, destination, 1);
                }
            } else {
                let (x, y) = (right * half_x, up * half_y);
                let corners = [center - x + y, center + x + y, center - x - y, center + x - y];
                quad(renderer, camera, corners, uv, texture, color, BlendFactor::SrcAlpha, destination, 1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn emitter(params: EmitterParams, emit_steps: u32, cap: usize, pool: &'static ParticlePool) -> ParticleEmitter {
        ParticleEmitter::new(params, Vec::new(), None, Point3::new(0.0, 0.0, 0.0), emit_steps, cap, pool, EmitterLabel::default())
    }

    #[test]
    fn a_curtain_layer_shrinks_then_repeats_from_the_reset_radius() {
        let curtain = Curtain { layers: vec![(1.25, 270.0), (5.0, 0.0)], reset: 5.0, shrink: 0.025, tilt: 18.0 }.sanitized();
        // the first layer starts at 1.25 and loses 0.025 a step: gone after 50 steps, then a new cycle from 5.0 (200 steps)
        assert_eq!(curtain.state(0, 0), (1.25, 0));
        let (radius, step) = curtain.state(0, 25);
        assert!((radius - 0.625).abs() < 1e-4 && step == 25);
        assert_eq!(curtain.state(0, 50), (5.0, 0));
        let (radius, step) = curtain.state(0, 50 + 199);
        assert!((radius - 0.025).abs() < 1e-3 && step == 199);
        assert_eq!(curtain.state(0, 50 + 200), (5.0, 0));
        assert_eq!(curtain.state(1, 200), (5.0, 0));
        // a layer that does not exist, or a modded preset with no layers / NaN values, never panics
        assert_eq!(curtain.state(9, 3), (0.0, 0));
        let broken = EmitterParams { curtain: Some(Curtain { layers: vec![(f32::NAN, f32::INFINITY)], reset: f32::NAN, shrink: 0.0, tilt: f32::NAN }), ..EmitterParams::default() }.sanitized(8);
        let broken = broken.curtain.expect("one layer is kept");
        assert!(broken.state(0, u32::MAX / 2).0.is_finite());
        assert!(EmitterParams { curtain: Some(Curtain { layers: vec![], reset: 5.0, shrink: 0.025, tilt: 18.0 }), ..EmitterParams::default() }.sanitized(8).curtain.is_none());
    }

    #[test]
    fn a_curtain_emitter_keeps_one_particle_per_layer_for_its_life() {
        static POOL: ParticlePool = ParticlePool::new(100);
        let curtain = Curtain { layers: vec![(1.25, 270.0), (2.5, 0.0), (3.75, 90.0), (5.0, 180.0)], reset: 5.0, shrink: 0.025, tilt: 18.0 };
        let params = EmitterParams { count: 4, life: 1_000_000, speed: 0.0, curtain: Some(curtain), ..EmitterParams::default() };
        let mut emitter = emitter(params, 1_000_000, 16, &POOL);
        for _ in 0..1000 {
            emitter.tick();
        }
        assert_eq!(emitter.live(), 4);
    }

    #[test]
    fn a_swirl_jitter_gives_each_particle_its_own_turn_in_both_directions() {
        static POOL: ParticlePool = ParticlePool::new(1000);
        let params = EmitterParams { count: 200, life: 10, speed: 0.0, swirl: 2.0, swirl_jitter: 0.5, swirl_flip: true, ..EmitterParams::default() };
        let mut emitter = emitter(params, 1, 256, &POOL);
        emitter.tick();
        let turns: Vec<_> = emitter.particles.iter().filter_map(|particle| particle.turn).collect();
        assert_eq!(turns.len(), 200);
        let degrees = |(sin, cos): (f32, f32)| sin.atan2(cos).to_degrees();
        assert!(turns.iter().all(|&turn| (1.4..=2.6).contains(&degrees(turn).abs())));
        assert!(turns.iter().any(|&turn| degrees(turn) > 0.0) && turns.iter().any(|&turn| degrees(turn) < 0.0));
    }

    #[test]
    fn per_emitter_cap_bounds_count_and_rate() {
        static POOL: ParticlePool = ParticlePool::new(10_000);
        let params = EmitterParams { count: 1_000_000, rate: 1e9, life: 1000, speed: 0.0, ..EmitterParams::default() };
        let mut emitter = emitter(params, 500, 16, &POOL);
        for _ in 0..200 {
            emitter.tick();
            assert!(emitter.live() <= 16);
        }
        assert_eq!(emitter.live(), 16);
        assert_eq!(POOL.live(), 16);
        drop(emitter);
        assert_eq!(POOL.live(), 0);
    }

    #[test]
    fn a_full_enhanced_pool_never_takes_official_particles() {
        let params = EmitterParams { count: 100_000, rate: 1e9, life: 1000, speed: 0.0, ..EmitterParams::default() };
        let mut enhanced = emitter(params, 500, 100_000, &ENHANCED_PARTICLES);
        enhanced.tick();
        let enhanced_live = enhanced.live();
        assert!(enhanced_live > 0);
        // the enhanced budget is full: more enhanced particles are skipped, an official emitter still spawns
        let mut more = emitter(EmitterParams { count: 5, life: 1000, speed: 0.0, ..EmitterParams::default() }, 1, 8, &ENHANCED_PARTICLES);
        more.tick();
        assert_eq!(more.live(), 0);
        let mut official = emitter(EmitterParams { count: 5, life: 1000, speed: 0.0, ..EmitterParams::default() }, 1, 8, &PARTICLES);
        official.tick();
        assert_eq!(official.live(), 5);
    }

    #[test]
    fn global_cap_bounds_all_emitters_and_frees_on_death() {
        static POOL: ParticlePool = ParticlePool::new(50);
        let params = EmitterParams { count: 30, life: 5, speed: 0.0, ..EmitterParams::default() };
        let mut emitters: Vec<_> = (0..4).map(|_| emitter(params.clone(), 1, 64, &POOL)).collect();
        emitters.iter_mut().for_each(ParticleEmitter::tick);
        assert_eq!(emitters.iter().map(ParticleEmitter::live).sum::<usize>(), 50);
        assert_eq!(POOL.live(), 50);
        // Life 5: all gone after the fifth step, the pool is free again.
        for _ in 0..5 {
            emitters.iter_mut().for_each(ParticleEmitter::tick);
        }
        assert!(emitters.iter().all(ParticleEmitter::is_done));
        assert_eq!(POOL.live(), 0);
        let mut late = emitter(params, 1, 64, &POOL);
        late.tick();
        assert_eq!(late.live(), 30);
    }

    #[test]
    fn particles_fall_and_die_in_the_ground_and_emitter_ends() {
        static POOL: ParticlePool = ParticlePool::new(100);
        let params = EmitterParams { count: 3, life: 1000, height: 10.0, direction: Direction::Down, speed: 2.0, ..EmitterParams::default() };
        let mut emitter = emitter(params, 1, 8, &POOL);
        let mut steps = 0;
        while !emitter.is_done() {
            emitter.tick();
            steps += 1;
            assert!(steps < 20, "a falling particle dies in the ground");
        }
        assert_eq!(steps, 6);
        assert_eq!(POOL.live(), 0);
    }

    #[test]
    fn a_period_spawns_one_per_round_and_aimed_particles_land_on_the_base() {
        // w3-f14: the bolts of Fire / Cold Bolt: one particle per `period` steps for `emit_steps`, each starting offset and up, aimed at
        // the base, gone once it sank through the ground.
        static POOL: ParticlePool = ParticlePool::new(100);
        let params = EmitterParams {
            count: 0,
            period: 10,
            life: 70,
            height: 60.0,
            start_offset: (25.0, 15.0),
            start_jitter: (10.0, 10.0),
            direction: Direction::ToBase,
            speed: 2.75,
            ground: 12.0,
            ..EmitterParams::default()
        };
        let mut bolts = emitter(params, 30, 8, &POOL);
        let mut born = Vec::new();
        for step in 0..120 {
            bolts.tick();
            for particle in &bolts.particles {
                if particle.age == 1 {
                    born.push(step);
                    // starts up and away, falls toward the base along the straight line to it
                    assert!(particle.offset.x >= 22.0 && particle.offset.x < 36.0 && particle.offset.z >= 12.0 && particle.offset.z < 26.0);
                    assert!(particle.offset.y > 55.0, "starts about 60 up: {}", particle.offset.y);
                    assert!((particle.velocity.magnitude() - 2.75).abs() < 1e-3);
                    let to_base = -particle.offset.normalize();
                    assert!(to_base.dot(particle.velocity.normalize()) > 0.999, "aimed at the base");
                }
                // never leaves the line to the base by more than a step's rounding
                assert!(particle.offset.y > -12.0 - 3.0);
            }
        }
        assert_eq!(born.len(), 3, "emit_steps 30 / period 10 = 3 bolts");
        assert_eq!(born.iter().map(|step| step - born[0]).collect::<Vec<_>>(), [0, 10, 20]);
        assert!(bolts.is_done());
        assert_eq!(POOL.live(), 0);
        // a period of 0 keeps the rate path (nothing spawned with no rate and no count)
        let mut quiet = emitter(EmitterParams { count: 0, ..EmitterParams::default() }, 30, 8, &POOL);
        (0..40).for_each(|_| quiet.tick());
        assert_eq!(quiet.spawned, 0);
    }

    #[test]
    fn modded_extremes_are_sanitized() {
        static POOL: ParticlePool = ParticlePool::new(100);
        let params = EmitterParams {
            count: u32::MAX,
            rate: f32::NAN,
            life: 0,
            radius: f32::INFINITY,
            speed: f32::NAN,
            gravity: f32::NEG_INFINITY,
            swirl: 1e30,
            size: (f32::NAN, -5.0),
            alpha: (1e9, f32::NAN),
            frame_period: 0,
            ..EmitterParams::default()
        };
        let mut emitter = emitter(params, u32::MAX, 4, &POOL);
        for _ in 0..50 {
            emitter.tick();
            assert!(emitter.live() <= 4);
        }
        // emit_steps u32::MAX is clamped: the emitter still ends.
        assert!(emitter.emit_steps <= MAX_STEPS);
        let wild = EmitterParams { start_offset: (f32::NAN, f32::INFINITY), start_jitter: (-5.0, f32::NAN), length: f32::NAN, ground: -1.0, ..EmitterParams::default() }.sanitized(4);
        assert_eq!((wild.start_offset, wild.start_jitter, wild.length, wild.ground), ((0.0, 0.0), (0.0, 0.0), 0.0, 0.0));
        let sane = EmitterParams { count: u32::MAX, life: 0, frame_period: 0, ..EmitterParams::default() }.sanitized(4);
        assert_eq!((sane.count, sane.life, sane.frame_period), (4, 1, 1));
        let ring = EmitterParams { ring_segments: u32::MAX, ring_width: f32::NAN, ..EmitterParams::default() }.sanitized(4);
        assert_eq!((ring.ring_segments, ring.ring_width), (MAX_RING_SEGMENTS, 0.35));
        drop(emitter);
        assert_eq!(POOL.live(), 0);
    }
}
