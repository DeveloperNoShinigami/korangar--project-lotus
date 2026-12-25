//! The cast effects as world effects: the begin ring on the caster (actor msg 0x55), the lock-on on the target (msg 0x56) and
//! the ground scope of a skill cast on the ground (CGroundScope, 0x89A900). Timing is the exe's: 16 ms ticks.

use std::sync::Arc;

use cgmath::{Point3, Vector2};
use ragnarok_packets::{EntityId, TilePosition};
use wgpu::BlendFactor;

use super::model::{Disc, LockOn, Ray, Ring, scope_pivot, scope_texture_centre, scope_uv};
use super::table::table;
use crate::graphics::{Color, Texture};
use crate::loaders::GAT_TILE_SIZE;
use crate::renderer::EffectRenderer;
use crate::world::{Camera, EffectBase, EffectWithLight, Entity, Map, PointLightManager};

const TICK_SECONDS: f64 = 0.016;

/// Counts the exe's 16 ms ticks.
#[derive(Default)]
pub struct Clock {
    elapsed: f64,
    ticks: u32,
}

impl Clock {
    /// Advances by `delta_time` and returns how many ticks became due.
    fn advance(&mut self, delta_time: f32) -> u32 {
        self.elapsed += f64::from(delta_time);
        let due = (self.elapsed / TICK_SECONDS) as u32;
        let new = due.saturating_sub(self.ticks);
        self.ticks = due.max(self.ticks);
        new
    }
}

fn follow(entities: &[Entity], id: EntityId, position: &mut Point3<f32>) -> bool {
    match entities.iter().find(|entity| entity.get_entity_id() == id) {
        Some(entity) => {
            *position = entity.get_position();
            true
        }
        None => false,
    }
}

pub struct RingParticle {
    pub ring: Ring,
    /// One texture, or the frames of an animated ring (chosen by the group tick).
    pub textures: Vec<Arc<Texture>>,
    pub mode: u32,
    pub base_pass: bool,
    pub alpha_scale: i32,
    /// Type 139: the colour modes the group tick cycles through.
    pub cycle: Vec<u32>,
}

/// The begin ring of a cast on its caster (`effect_id` 12 and 54..59).
#[cfg_attr(not(feature = "mcp"), allow(dead_code))]
pub struct CastRing {
    pub caster: EntityId,
    pub skill_id: u32,
    pub effect_id: u32,
    pub element: u32,
    pub position: Point3<f32>,
    pub particles: Vec<RingParticle>,
    pub clock: Clock,
    pub deleted: bool,
}

impl CastRing {
    pub fn new(caster: EntityId, skill_id: u32, effect_id: u32, element: u32, position: Point3<f32>, particles: Vec<RingParticle>) -> Self {
        Self {
            caster,
            skill_id,
            effect_id,
            element,
            position,
            particles,
            clock: Clock::default(),
            deleted: false,
        }
    }
}

impl EffectBase for CastRing {
    fn update(&mut self, entities: &[Entity], delta_time: f32) -> bool {
        // 0x7A0570 msg 0x55 goes to the caster actor: the ring is gone when the actor is.
        if !follow(entities, self.caster, &mut self.position) {
            return false;
        }
        for _ in 0..self.clock.advance(delta_time) {
            for particle in &mut self.particles {
                let mode = particle.mode;
                particle.ring.turn(mode);
            }
        }
        !self.deleted && self.particles.iter().any(|particle| particle.ring.age < particle.ring.life)
    }

    fn mark_for_deletion(&mut self) {
        self.deleted = true;
    }

    fn cast_caster(&self) -> Option<EntityId> {
        Some(self.caster)
    }

    #[cfg(feature = "mcp")]
    fn mcp_cast(&self) -> Option<serde_json::Value> {
        Some(serde_json::json!({
            "kind": "ring", "caster": self.caster.0, "skill_id": self.skill_id, "effect_id": self.effect_id, "element": self.element,
            "tick": self.particles.first().map(|p| p.ring.age), "life": self.particles.first().map(|p| p.ring.life),
            "quads": self.particles.iter().map(|p| p.ring.quads().len()).sum::<usize>(),
            "position": [self.position.x, self.position.y, self.position.z],
        }))
    }

    fn register_point_lights(&self, _: &mut PointLightManager, _: &dyn Camera) {}

    fn render(&self, renderer: &mut EffectRenderer, camera: &dyn Camera) {
        let table = table();
        for particle in &self.particles {
            // The bubble rings (type 149) draw every segment plain first (colour mode 0) and then tinted (0x6CB4F3 / 0x6CB68D).
            for quad in particle.ring.quads() {
                let mode = if particle.cycle.is_empty() {
                    particle.mode
                } else {
                    // 0x6C8E80: the mode changes at the group ticks 0 / 25 / 50 / 75 of every 100.
                    particle.cycle[(quad.tick.rem_euclid(100) as usize / 25).min(particle.cycle.len() - 1)]
                };
                let passes: &[(u32, i32)] = if particle.base_pass { &[(0, 1), (mode, particle.alpha_scale)] } else { &[(mode, 1)] };
                let Some(texture) = particle.textures.get(quad.tick.rem_euclid(particle.textures.len().max(1) as i32) as usize) else {
                    continue;
                };
                let world = quad.positions.map(|p| Point3::new(self.position.x + p[0], self.position.y + p[1], self.position.z + p[2]));
                // Polygon order previous inner, current inner, current outer, previous outer -> top left, top right, bottom left, bottom right.
                let uv = quad.uv.map(|uv| Vector2::new(uv[0], uv[1]));
                for &(mode, scale) in passes {
                    let (rgb, alpha_override, additive) = table.color(mode);
                    let destination = if additive { BlendFactor::One } else { BlendFactor::OneMinusSrcAlpha };
                    let alpha = alpha_override.map_or((quad.alpha * scale).clamp(0, 255) as u8, |alpha| alpha);
                    let color = Color::rgba(f32::from(rgb[0]) / 255.0, f32::from(rgb[1]) / 255.0, f32::from(rgb[2]) / 255.0, f32::from(alpha) / 255.0);
                    renderer.render_world_quad(
                        camera,
                        [world[0], world[1], world[3], world[2]],
                        [uv[0], uv[1], uv[3], uv[2]],
                        texture,
                        color,
                        BlendFactor::SrcAlpha,
                        destination,
                        1,
                    );
                }
            }
        }
    }
}

/// EF_BASH (16), the default start of a cast: a disc and 20 rays in screen space around the caster (particle types 4 and 3).
#[cfg_attr(not(feature = "mcp"), allow(dead_code))]
pub struct CastBurst {
    pub caster: EntityId,
    pub skill_id: u32,
    pub position: Point3<f32>,
    pub disc_texture: Arc<Texture>,
    pub ray_texture: Arc<Texture>,
    pub disc: Option<Disc>,
    pub rays: Vec<Ray>,
    pub clock: Clock,
    pub deleted: bool,
}

impl EffectBase for CastBurst {
    fn update(&mut self, entities: &[Entity], delta_time: f32) -> bool {
        if !follow(entities, self.caster, &mut self.position) {
            return false;
        }
        for _ in 0..self.clock.advance(delta_time) {
            if self.disc.as_mut().is_some_and(|disc| !disc.tick()) {
                self.disc = None;
            }
            self.rays.retain_mut(Ray::tick);
        }
        !self.deleted && (self.disc.is_some() || !self.rays.is_empty())
    }

    fn mark_for_deletion(&mut self) {
        self.deleted = true;
    }

    fn cast_caster(&self) -> Option<EntityId> {
        Some(self.caster)
    }

    #[cfg(feature = "mcp")]
    fn mcp_cast(&self) -> Option<serde_json::Value> {
        Some(serde_json::json!({
            "kind": "burst", "caster": self.caster.0, "skill_id": self.skill_id, "effect_id": 16,
            "disc_alpha": self.disc.as_ref().map(|disc| disc.envelope.alpha), "rays": self.rays.len(),
            "tick": self.disc.as_ref().map(|disc| disc.envelope.age).or_else(|| self.rays.first().map(|ray| ray.envelope.age)),
            "position": [self.position.x, self.position.y, self.position.z],
        }))
    }

    fn register_point_lights(&self, _: &mut PointLightManager, _: &dyn Camera) {}

    fn render(&self, renderer: &mut EffectRenderer, camera: &dyn Camera) {
        let bash = &table().bash;
        let white = |alpha: f32| Color::rgba(1.0, 1.0, 1.0, alpha.clamp(0.0, 255.0).floor() / 255.0);
        let lift = |point: [f32; 2], height: f32| Vector2::new(point[0], point[1] + height);
        if let Some(disc) = &self.disc {
            for (corners, uv) in disc.quads(&bash.disc) {
                renderer.render_screen_quad(
                    camera,
                    self.position,
                    corners.map(|corner| lift(corner, bash.disc.height)),
                    uv.map(|uv| Vector2::new(uv[0], uv[1])),
                    &self.disc_texture,
                    white(disc.envelope.alpha),
                    BlendFactor::SrcAlpha,
                    BlendFactor::One,
                );
            }
        }
        for ray in &self.rays {
            // The triangle centre - far corner 1 - far corner 2 as a quad with the centre twice.
            let [first, second] = ray.corners();
            let centre = [0.0, 0.0];
            renderer.render_screen_quad(
                camera,
                self.position,
                [centre, centre, first, second].map(|corner| lift(corner, bash.ray.height)),
                [Vector2::new(0.5, 0.0), Vector2::new(0.5, 0.0), Vector2::new(1.0, 1.0), Vector2::new(0.0, 1.0)],
                &self.ray_texture,
                white(ray.envelope.alpha),
                BlendFactor::SrcAlpha,
                BlendFactor::One,
            );
        }
    }
}
/// EF_LOCKON on the target of a cast (two type-15 particles).
#[cfg_attr(not(feature = "mcp"), allow(dead_code))]
pub struct CastLockOn {
    pub caster: EntityId,
    pub target: EntityId,
    pub skill_id: u32,
    pub position: Point3<f32>,
    pub texture: Arc<Texture>,
    pub particles: [LockOn; 2],
    pub life: u32,
    pub clock: Clock,
    pub deleted: bool,
}

impl EffectBase for CastLockOn {
    fn update(&mut self, entities: &[Entity], delta_time: f32) -> bool {
        if !follow(entities, self.target, &mut self.position) {
            return false;
        }
        let def = &table().lock_on;
        for _ in 0..self.clock.advance(delta_time) {
            if self.particles[0].tick < self.life {
                for particle in &mut self.particles {
                    particle.step(def);
                }
            }
        }
        !self.deleted && self.particles[0].tick < self.life
    }

    fn mark_for_deletion(&mut self) {
        self.deleted = true;
    }

    fn cast_caster(&self) -> Option<EntityId> {
        Some(self.caster)
    }

    #[cfg(feature = "mcp")]
    fn mcp_cast(&self) -> Option<serde_json::Value> {
        Some(serde_json::json!({
            "kind": "lock_on", "caster": self.caster.0, "target": self.target.0, "skill_id": self.skill_id,
            "tick": self.particles[0].tick, "life": self.life,
            "target_position": { "x": self.position.x, "z": self.position.z },
            "centres": self.particles.iter().map(|particle| {
                let centre = particle.centre(&table().lock_on);
                serde_json::json!({ "x": self.position.x + centre[0], "z": self.position.z + centre[2], "angle": particle.angle })
            }).collect::<Vec<_>>(),
        }))
    }

    fn register_point_lights(&self, _: &mut PointLightManager, _: &dyn Camera) {}

    fn render(&self, renderer: &mut EffectRenderer, camera: &dyn Camera) {
        if self.particles[0].tick == 0 {
            return;
        }
        let def = &table().lock_on;
        let center = Point3::new(self.position.x, self.position.y + def.height, self.position.z);
        for particle in &self.particles {
            let color = Color::rgba(
                particle.rgb[0] as f32 / 255.0,
                particle.rgb[1] as f32 / 255.0,
                particle.rgb[2] as f32 / 255.0,
                f32::from(def.alpha) / 255.0,
            );
            let corners = particle.corners(def).map(|c| Point3::new(center.x + c[0], center.y + c[1], center.z + c[2]));
            renderer.render_world_quad(
                camera,
                corners,
                [Vector2::new(0.0, 0.0), Vector2::new(1.0, 0.0), Vector2::new(0.0, 1.0), Vector2::new(1.0, 1.0)],
                &self.texture,
                color,
                BlendFactor::SrcAlpha,
                BlendFactor::OneMinusSrcAlpha,
                4,
            );
        }
    }
}

/// CGroundScope: the (size + 2) square of `magic_target.tga` laid on the terrain around the cast cell until the cast ends.
#[cfg_attr(not(feature = "mcp"), allow(dead_code))]
pub struct CastScope {
    pub caster: EntityId,
    pub skill_id: u32,
    pub tile: TilePosition,
    pub cells: i32,
    pub angle: f32,
    pub remaining: f32,
    pub map: Arc<Map>,
    pub texture: Arc<Texture>,
    /// 0x8A030D: some scopes scale the alpha.
    pub alpha_scale: f32,
    pub clock: Clock,
}

impl CastScope {
    /// World x / z of the point the scope texture spins about: the centre of the (cells x cells) area.
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub fn centre_world(&self) -> [f32; 2] {
        let [a, b] = scope_texture_centre(self.angle, self.cells);
        let origin = |tile: u16| i32::from(tile) as f32 - (self.cells / 2) as f32 + scope_pivot(self.cells);
        [(origin(self.tile.x) + a) * GAT_TILE_SIZE, (origin(self.tile.y) + b) * GAT_TILE_SIZE]
    }
}

impl EffectBase for CastScope {
    fn update(&mut self, _: &[Entity], delta_time: f32) -> bool {
        self.remaining -= delta_time;
        // 0x8A00A0 turns the scope by 0.5 / N every rendered frame; a 16 ms tick stands for a frame.
        let step = table().scope.turn_total / self.cells as f32;
        self.angle += step * self.clock.advance(delta_time) as f32;
        self.remaining > 0.0
    }

    fn mark_for_deletion(&mut self) {
        // The scope is not tied to the caster: it runs to its end time (0x89C710) even when the cast is cancelled.
    }

    #[cfg(feature = "mcp")]
    fn mcp_cast(&self) -> Option<serde_json::Value> {
        Some(serde_json::json!({
            "kind": "scope", "caster": self.caster.0, "skill_id": self.skill_id, "cells": self.cells,
            "tile": { "x": self.tile.x, "y": self.tile.y }, "remaining_ms": (self.remaining * 1000.0) as i64, "angle": self.angle,
            "centre": { "x": self.centre_world()[0], "z": self.centre_world()[1] },
        }))
    }

    fn register_point_lights(&self, _: &mut PointLightManager, _: &dyn Camera) {}

    fn render(&self, renderer: &mut EffectRenderer, camera: &dyn Camera) {
        // Slightly above the ground, the exe draws the cells with a depth bias.
        const LIFT: f32 = 1.0;
        let scope = &table().scope;
        let alpha = ((scope.alpha_base + scope.alpha_swing * self.angle.sin()) as i32 as f32 * self.alpha_scale) as i32 as f32 / 255.0;
        let color = Color::rgba(1.0, 1.0, 1.0, alpha);
        let half = self.cells / 2;
        let pivot = scope_pivot(self.cells);
        for i in 0..self.cells {
            for j in 0..self.cells {
                let (x, y) = (i32::from(self.tile.x) - half + i, i32::from(self.tile.y) - half + j);
                if x < 0 || y < 0 {
                    continue;
                }
                let Some(tile) = self.map.get_tile(TilePosition { x: x as u16, y: y as u16 }) else {
                    continue;
                };
                let (base_x, base_z) = (x as f32 * GAT_TILE_SIZE, y as f32 * GAT_TILE_SIZE);
                let corners = [
                    Point3::new(base_x, tile.southwest_corner_height + LIFT, base_z),
                    Point3::new(base_x + GAT_TILE_SIZE, tile.southeast_corner_height + LIFT, base_z),
                    Point3::new(base_x, tile.northwest_corner_height + LIFT, base_z + GAT_TILE_SIZE),
                    Point3::new(base_x + GAT_TILE_SIZE, tile.northeast_corner_height + LIFT, base_z + GAT_TILE_SIZE),
                ];
                let (a, b) = (i as f32 - pivot, j as f32 - pivot);
                let uv = [(a, b), (a + 1.0, b), (a, b + 1.0), (a + 1.0, b + 1.0)].map(|(a, b)| {
                    let uv = scope_uv(self.angle, self.cells, a, b);
                    Vector2::new(uv[0], uv[1])
                });
                renderer.render_world_quad(
                    camera,
                    corners,
                    uv,
                    &self.texture,
                    color,
                    BlendFactor::SrcAlpha,
                    BlendFactor::OneMinusSrcAlpha,
                    1,
                );
            }
        }
    }
}

/// A begin effect that is an STR file (CEffect id 144 = Brandish2.str): the STR effect engine draws it; this wrapper reports it to kg_combat.
#[cfg_attr(not(feature = "mcp"), allow(dead_code))]
pub struct CastStr {
    pub caster: EntityId,
    pub skill_id: u32,
    pub effect_id: u32,
    pub inner: EffectWithLight,
}

impl EffectBase for CastStr {
    fn update(&mut self, entities: &[Entity], delta_time: f32) -> bool {
        self.inner.update(entities, delta_time)
    }

    fn mark_for_deletion(&mut self) {
        self.inner.mark_for_deletion();
    }

    fn register_point_lights(&self, point_light_manager: &mut PointLightManager, camera: &dyn Camera) {
        self.inner.register_point_lights(point_light_manager, camera);
    }

    fn render(&self, renderer: &mut EffectRenderer, camera: &dyn Camera) {
        self.inner.render(renderer, camera);
    }

    #[cfg(feature = "mcp")]
    fn mcp_cast(&self) -> Option<serde_json::Value> {
        Some(serde_json::json!({ "kind": "str", "caster": self.caster.0, "skill_id": self.skill_id, "effect_id": self.effect_id }))
    }
}
