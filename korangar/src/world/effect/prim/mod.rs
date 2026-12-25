//! The old CRagEffect / CEffectPrim particle engine of kro_c1.exe (w3-e2-prim-engine, facts in
//! `work\phase2\exe-facts\effect-engines.md`): an effect id from `data\korangar\exe\prim_effects.ron` counts its steps (16 ms
//! ticks, handler vt1 0x6F85C0) and spawns prims of types 12 (ground ring), 13 (cone) and 53 (thrown item) at the listed steps.

mod emitter;
mod table;
mod types;

use std::sync::Arc;

use cgmath::{InnerSpace, Point3, Vector2, Vector3};
use ragnarok_packets::EntityId;
use wgpu::BlendFactor;

pub use self::emitter::{EmitterLabel, EmitterParams, ENHANCED_PARTICLES, PARTICLES, ParticleEmitter};
pub use self::table::{load, table};
use self::table::{EffectDef, PrimKind, SpawnDef};
pub use self::types::to_world;
use self::types::{Cone, GroundRing, Quad, Throw};
use crate::graphics::{Color, Texture};
use crate::renderer::EffectRenderer;
use crate::world::{Camera, EffectBase, Entity, PointLightManager};

const TICK_SECONDS: f64 = 0.016;

enum Prim {
    GroundRing(GroundRing),
    Cone(Cone),
    Throw(Throw),
}

struct LivePrim {
    prim: Prim,
    texture: Arc<Texture>,
    alive: bool,
}

/// One old CEffect (CRagEffect) with its prims.
pub struct PrimEffect {
    #[cfg(feature = "mcp")]
    effect_id: u32,
    owner: EntityId,
    position: Point3<f32>,
    /// The owner's facing in degrees ([owner+0x4C]).
    facing: f32,
    target: Point3<f32>,
    life: i32,
    step: i32,
    spawns: Vec<(SpawnDef, Option<Arc<Texture>>)>,
    prims: Vec<LivePrim>,
    elapsed: f64,
    ticks: u64,
    deleted: bool,
}

impl PrimEffect {
    /// `textures` holds the loaded texture of every spawn of `def` (None leaves that spawn out).
    pub fn new(def: &EffectDef, owner: &Entity, target: Point3<f32>, textures: Vec<Option<Arc<Texture>>>) -> Self {
        Self {
            #[cfg(feature = "mcp")]
            effect_id: def.id,
            owner: owner.get_entity_id(),
            position: owner.get_position(),
            facing: owner.get_rotation(),
            target,
            life: def.life,
            step: 0,
            spawns: def.spawns.iter().cloned().zip(textures).collect(),
            prims: Vec::new(),
            elapsed: 0.0,
            ticks: 0,
            deleted: false,
        }
    }

    fn tick(&mut self) {
        // The handler spawns the prims of this step (0x6DAF50 / 0x732EB0 step gates).
        for (def, texture) in &self.spawns {
            let Some(texture) = texture else { continue };
            if !def.steps.contains(&self.step) {
                continue;
            }
            let prim = match def.kind {
                PrimKind::GroundRing => Prim::GroundRing(GroundRing::new(def)),
                PrimKind::Cone => Prim::Cone(Cone::new(def, self.step, self.facing)),
                PrimKind::Throw => Prim::Throw(Throw::new(&table().throw, self.position.into(), self.target.into())),
            };
            self.prims.push(LivePrim {
                prim,
                texture: texture.clone(),
                alive: true,
            });
        }
        let (life, step) = (self.life, self.step);
        for live in self.prims.iter_mut().filter(|live| live.alive) {
            live.alive = match &mut live.prim {
                Prim::GroundRing(ring) => ring.tick(life, step),
                Prim::Cone(cone) => cone.tick(life, step),
                Prim::Throw(throw) => throw.tick(),
            };
        }
        // 0x6F8A6D: step++, the effect ends when the step reaches its life.
        self.step += 1;
    }

    fn world_quad(&self, quad: &Quad) -> ([Point3<f32>; 4], [Vector2<f32>; 4]) {
        let corners = quad.corners.map(|corner| {
            let offset = to_world(corner);
            Point3::new(self.position.x + offset[0], self.position.y + offset[1], self.position.z + offset[2])
        });
        (corners, quad.uv.map(|uv| Vector2::new(uv[0], uv[1])))
    }
}

impl EffectBase for PrimEffect {
    fn update(&mut self, entities: &[Entity], delta_time: f32) -> bool {
        // The prims die with their effect (0x68E550: no owner, no prim); the effect follows its actor.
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
        let prims: Vec<_> = self
            .prims
            .iter()
            .filter(|live| live.alive)
            .map(|live| match &live.prim {
                Prim::GroundRing(ring) => serde_json::json!({
                    "type": 12, "age": ring.envelope.age, "life": ring.envelope.life, "alpha": ring.envelope.alpha,
                    "radius": ring.radius, "size": ring.draw_size,
                }),
                Prim::Cone(cone) => serde_json::json!({
                    "type": 13, "age": cone.envelope.age, "life": cone.envelope.life, "alpha": cone.envelope.alpha,
                    "size_a": cone.size_a, "size_b": cone.size_b, "height": cone.height, "yaw": cone.yaw,
                }),
                Prim::Throw(throw) => serde_json::json!({
                    "type": 53, "count": throw.count, "steps": throw.steps, "alpha": throw.slots[0].alpha,
                    "position": throw.slots[0].position,
                }),
            })
            .collect();
        Some(serde_json::json!({
            "kind": "prim", "effect_id": self.effect_id, "caster": self.owner.0, "step": self.step, "life": self.life,
            "position": [self.position.x, self.position.y, self.position.z], "prims": prims,
        }))
    }

    fn register_point_lights(&self, _: &mut PointLightManager, _: &dyn Camera) {}

    fn render(&self, renderer: &mut EffectRenderer, camera: &dyn Camera) {
        for live in self.prims.iter().filter(|live| live.alive) {
            match &live.prim {
                // List +0xDC (flags 0x201): ZENABLE 0, blend 5 / 6 (0x4EACA6, 0x4EAD95).
                Prim::GroundRing(ring) => {
                    let color = Color::rgba_u8(255, 255, 255, ring.envelope.alpha_byte());
                    for quad in ring.quads() {
                        let (corners, uv) = self.world_quad(&quad);
                        renderer.render_world_quad(
                            camera,
                            corners,
                            uv,
                            &live.texture,
                            color,
                            BlendFactor::SrcAlpha,
                            BlendFactor::OneMinusSrcAlpha,
                            2,
                        );
                    }
                }
                // List +0xD0 (flags 1): ZENABLE 1 (0x4EA385), blend 5 / 6, drawn by 0x4E8570.
                Prim::Cone(cone) => {
                    let color = Color::rgba_u8(255, 255, 255, cone.envelope.alpha_byte());
                    for quad in cone.quads() {
                        let (corners, uv) = self.world_quad(&quad);
                        renderer.render_world_quad_depth_tested(
                            camera,
                            corners,
                            uv,
                            &live.texture,
                            color,
                            BlendFactor::SrcAlpha,
                            BlendFactor::OneMinusSrcAlpha,
                            2,
                        );
                    }
                }
                // List +0x160 (flags 5): ZENABLE 1, per-quad blend (0x4EABAD); here source alpha / inverse source alpha.
                Prim::Throw(throw) => {
                    let def = &table().throw;
                    let (right, up) = camera_axes(camera);
                    for slot in throw.slots.iter().filter(|slot| slot.alpha > 0) {
                        let center = Point3::from(slot.position);
                        // 0x6B3E77..0x6B3F31 + 0x6C6800: a square of half diagonal `half_size`, spun by the slot angle and turned to
                        // face the camera.
                        let corner = |quarter: i32| {
                            let angle = ((slot.spin + 90 * quarter) as f32).to_radians();
                            center + (right * angle.cos() + up * angle.sin()) * def.half_size
                        };
                        let color = Color::rgba_u8(def.color.0, def.color.1, def.color.2, slot.alpha.clamp(0, 255) as u8);
                        renderer.render_world_quad_depth_tested(
                            camera,
                            [corner(1), corner(0), corner(2), corner(3)],
                            [Vector2::new(0.0, 0.0), Vector2::new(1.0, 0.0), Vector2::new(0.0, 1.0), Vector2::new(1.0, 1.0)],
                            &live.texture,
                            color,
                            BlendFactor::SrcAlpha,
                            BlendFactor::OneMinusSrcAlpha,
                            1,
                        );
                    }
                }
            }
        }
    }
}

/// The camera's right and up directions in the world.
pub(super) fn camera_axes(camera: &dyn Camera) -> (Vector3<f32>, Vector3<f32>) {
    let forward = camera.view_direction().normalize();
    let right = forward.cross(camera.look_up_vector()).normalize();
    let up = right.cross(forward).normalize();
    (right, up)
}
