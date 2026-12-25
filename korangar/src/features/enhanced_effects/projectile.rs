//! The generic projectile emitter kind of the enhanced layer (w3-e3-8-bolt-projectiles, user direction 2026-11-02). Per orb:
//! - charge: the orb appears at `appear` (one by one over the cast), hovers in its slot of the formation (ring or arc) around the owner;
//! - fire: with a cast time the orb leaves on its own `flight` steps before the expected end of the cast and the damage packet (`Fire`,
//!   shared with the Client) fixes its arrival: hit k of the packet lands at k hit intervals, exactly when its damage number appears
//!   (`ProjectileDef::arrivals`). The path curves and follows the target, shedding a trail; shape `Orb` is a round glow, `Shard` is elongated along the path;
//! - strike (`ProjectileDef::strike`): no orb at all, a jagged beam from above the target hits it for a few steps at the arrival step.
//! The burst on arrival is a normal `ParticleEmitter` started by the Client. Nothing here knows a skill: a row of
//! `enhanced_effects.ron` is the whole look.

use std::sync::{Arc, Mutex};

use cgmath::{InnerSpace, Point3, Vector2, Vector3};
use ragnarok_packets::EntityId;
use rand_aes::tls::rand_f32;
use wgpu::BlendFactor;

use super::table::{Formation, ProjectileDef, Shape};
use crate::graphics::{Color, Texture};
use crate::renderer::EffectRenderer;
use crate::world::{Camera, EffectBase, ENHANCED_PARTICLES, Entity, PointLightManager};

const TICK_SECONDS: f64 = 0.016;
/// Trail particles alive per orb at most.
const MAX_TRAIL: usize = 64;
/// Steps the orb fades in after it appears, and flashes after its arrival.
const FADE_IN: u32 = 6;
const FLASH_STEPS: u32 = 3;
/// Steps the finished effect stays listed for MCP (kg_combat.cast_effects) with its arrival record; nothing is drawn then.
const LINGER_STEPS: u32 = 40;
/// Segments of a strike beam.
const BEAM_SEGMENTS: usize = 12;
/// Segments of a side arc.
const BRANCH_SEGMENTS: usize = 4;
const NEVER: u32 = u32::MAX;
/// Steps a charge outlives its cast when no damage packet comes (cast failed, caster gone): it is cancelled then.
const CHARGE_GRACE: u32 = 60;

/// What the Client tells a charging orb when the damage packet comes (the cast is over).
#[derive(Default)]
pub struct Fire {
    /// Steps from now to the arrival.
    pub arrive_in: Option<u32>,
    /// More orbs were charged than there are hits: this one fades away.
    pub cancel: bool,
}

pub type FireCell = Arc<Mutex<Fire>>;

struct Spark {
    position: Point3<f32>,
    velocity: Vector3<f32>,
    age: u32,
    seed: u32,
}

/// Where an effect is made and when it appears.
pub struct Spawn {
    pub caster: (EntityId, Point3<f32>),
    pub target: (EntityId, Point3<f32>),
    /// (index, count) of the orb in the formation.
    pub slot: (usize, usize),
    /// Step at which the orb starts to appear.
    pub appear: u32,
    /// Steps of the cast (0 = instant): the orb leaves on its own before this plus its hit offset, and a charge that gets no damage
    /// packet ends `CHARGE_GRACE` steps after it.
    pub cast_steps: u32,
    /// Arrival step when it is already known (hit without a charge); `None` = charging until fired.
    pub arrive: Option<u32>,
}

pub struct ProjectileEffect {
    def: ProjectileDef,
    orb: Vec<Arc<Texture>>,
    glow: Vec<Arc<Texture>>,
    trail_textures: Vec<Arc<Texture>>,
    caster: EntityId,
    target: EntityId,
    caster_position: Point3<f32>,
    target_position: Point3<f32>,
    slot: (usize, usize),
    /// Ring slot: angle, radius, height.
    ring: (f32, f32, f32),
    side: f32,
    seed: u32,
    appear: u32,
    /// `NEVER` while charging.
    arrive: u32,
    depart: u32,
    /// Step of the landing the cast time promises (`NEVER` without a cast time or for a strike); the orb flies towards it until the packet.
    expected: u32,
    /// Step after which a charge that got no damage packet is cancelled.
    deadline: u32,
    start: Point3<f32>,
    position: Point3<f32>,
    previous: Point3<f32>,
    step: u32,
    elapsed: f64,
    ticks: u64,
    trail: Vec<Spark>,
    carry: f32,
    deleted: bool,
    cancelled: bool,
    fire: FireCell,
    /// The strike beam of the current step.
    beam: Vec<Point3<f32>>,
    /// Side arcs forking off the beam of the current step.
    branches: Vec<Vec<Point3<f32>>>,
    /// (step, orb position, aim point) at the tick the orb arrived.
    landed: Option<(u32, Point3<f32>, Point3<f32>)>,
    /// First and last step the orb (or its strike beam) was drawn.
    shown: Option<(u32, u32)>,
    /// The screen's right as seen on the ground (set by the renderer): an arc spreads across it so it reads as an arc from any camera angle.
    view_right: Mutex<Option<Vector3<f32>>>,
    #[cfg(feature = "mcp")]
    reported: bool,
}

/// A point on the curved path from `start` to `end` at `u` in 0..1: the straight line, bulged sideways and up by `side` / `up`
/// (zero at both ends, so the orb leaves and arrives exactly on the line's end points) plus the wobble.
pub fn flight_position(start: Point3<f32>, end: Point3<f32>, u: f32, side: f32, up: f32, wobble: Vector3<f32>) -> Point3<f32> {
    let u = u.clamp(0.0, 1.0);
    // the orb starts slowly and hits fast
    let eased = 0.35 * u + 0.65 * u * u;
    let line = end - start;
    let horizontal = Vector3::new(line.z, 0.0, -line.x);
    let across = if horizontal.magnitude2() > 1e-6 { horizontal.normalize() } else { Vector3::new(1.0, 0.0, 0.0) };
    let bulge = (u * std::f32::consts::PI).sin();
    start + line * eased + across * (side * bulge) + Vector3::new(0.0, up * bulge, 0.0) + wobble * bulge
}

impl ProjectileEffect {
    pub fn new(def: ProjectileDef, textures: [Vec<Arc<Texture>>; 3], spawn: Spawn) -> (Self, FireCell) {
        let [orb, glow, trail_textures] = textures;
        let (index, count) = spawn.slot;
        let angle = (index as f32 + rand_f32() * 0.4) / count.max(1) as f32 * std::f32::consts::TAU;
        let ring = (angle, def.ring_radius + rand_f32() * def.ring_spread, def.ring_height + rand_f32() * def.ring_spread);
        let side = if def.random_side && rand_f32() < 0.5 { -1.0 } else { 1.0 };
        let fire: FireCell = Arc::new(Mutex::new(Fire::default()));
        let expected = if spawn.cast_steps > 0 && !def.strike { spawn.cast_steps.saturating_add(def.hit_offset(index)) } else { NEVER };
        let depart = if expected == NEVER { NEVER } else { expected.saturating_sub(def.flight).max(spawn.appear.saturating_add(4)).min(expected.saturating_sub(1)) };
        let deadline = spawn.cast_steps.max(def.quick_steps).saturating_add(CHARGE_GRACE);
        let mut effect = Self {
            seed: (rand_f32() * 1000.0) as u32,
            def,
            orb,
            glow,
            trail_textures,
            caster: spawn.caster.0,
            target: spawn.target.0,
            caster_position: spawn.caster.1,
            target_position: spawn.target.1,
            slot: spawn.slot,
            ring,
            side,
            appear: spawn.appear,
            arrive: NEVER,
            depart,
            expected,
            deadline,
            start: spawn.caster.1,
            position: spawn.caster.1,
            previous: spawn.caster.1,
            step: 0,
            elapsed: 0.0,
            ticks: 0,
            trail: Vec::new(),
            carry: 0.0,
            deleted: false,
            cancelled: false,
            fire: fire.clone(),
            beam: Vec::new(),
            branches: Vec::new(),
            landed: None,
            shown: None,
            view_right: Mutex::new(None),
            #[cfg(feature = "mcp")]
            reported: false,
        };
        effect.position = effect.hover_position();
        effect.start = effect.position;
        effect.previous = effect.position;
        if let Some(arrive) = spawn.arrive {
            effect.set_arrival(arrive);
        }
        (effect, fire)
    }

    /// The orb arrives `arrive_in` steps from now (at least one) and leaves `flight` steps before that, or at once.
    fn set_arrival(&mut self, arrive_in: u32) {
        let arrive_in = arrive_in.max(1);
        self.arrive = self.step.saturating_add(arrive_in);
        self.depart = if self.def.strike {
            self.arrive
        } else if self.depart <= self.step {
            self.depart
        } else {
            self.arrive.saturating_sub(self.def.flight).max(self.step).min(self.arrive - 1)
        };
    }

    fn charging(&self) -> bool {
        self.arrive == NEVER
    }

    /// The step the orb flies to: its arrival, or while charging the landing the cast time promises.
    fn end_step(&self) -> u32 {
        if self.charging() { self.expected } else { self.arrive }
    }

    fn flying(&self) -> bool {
        !self.def.strike && self.step >= self.depart && self.step < self.end_step()
    }

    /// The slot of the orb in the formation: a ring that turns slowly, or an arc standing over the owner across the line to the target.
    fn hover_position(&self) -> Point3<f32> {
        let bob = (self.step as f32 * 0.2 + self.seed as f32).sin() * 0.4;
        let (index, count) = self.slot;
        if self.def.fall_height > 0.0 && !self.def.strike {
            let side = self.view_right.lock().ok().and_then(|right| *right).unwrap_or(Vector3::new(1.0, 0.0, 0.0));
            return self.aim() + Vector3::new(0.0, self.def.fall_height, 0.0) + side * self.def.fall_side;
        }
        match self.def.formation {
            Formation::Ring => {
                let angle = self.ring.0 + self.step as f32 * 0.06;
                self.caster_position + Vector3::new(angle.cos() * self.ring.1, self.ring.2 + bob, angle.sin() * self.ring.1)
            }
            Formation::Arc => {
                let to_target = self.target_position - self.caster_position;
                let forward = Vector3::new(to_target.x, 0.0, to_target.z);
                let forward = if forward.magnitude2() > 1e-6 { forward.normalize() } else { Vector3::new(0.0, 0.0, 1.0) };
                let lateral = self.view_right.lock().ok().and_then(|right| *right).unwrap_or(Vector3::new(forward.z, 0.0, -forward.x));
                let t = if count > 1 { index as f32 / (count - 1) as f32 - 0.5 } else { 0.0 };
                let angle = (t * self.def.arc_degrees).to_radians();
                let (sin, cos) = angle.sin_cos();
                self.caster_position
                    + lateral * (sin * self.ring.1)
                    + Vector3::new(0.0, self.ring.2 + cos * self.ring.1 * 0.5 + bob, 0.0)
                    + forward * (0.2 * self.ring.1)
            }
        }
    }

    fn aim(&self) -> Point3<f32> {
        self.target_position + Vector3::new(0.0, self.def.aim_height, 0.0)
    }

    #[cfg(test)]
    pub fn arrive_step(&self) -> u32 {
        self.arrive
    }

    pub fn arrived(&self) -> bool {
        self.step >= self.arrive
    }

    #[cfg(test)]
    pub fn position(&self) -> Point3<f32> {
        self.position
    }

    /// Steps after the arrival during which the orb (or the strike) is drawn.
    fn shown_after(&self) -> u32 {
        if self.def.strike { self.def.strike_steps.max(1) } else { FLASH_STEPS }
    }

    /// The orb has arrived and flashed (or never will: cancelled).
    fn orb_over(&self) -> bool {
        self.cancelled || self.step > self.arrive.saturating_add(self.shown_after())
    }

    /// The Client fired the charge (the damage packet) or cancelled it.
    fn take_fire(&mut self) {
        let (cancel, arrive_in) = match self.fire.lock() {
            Ok(mut fire) => (fire.cancel, fire.arrive_in.take()),
            Err(_) => return,
        };
        if cancel {
            self.cancelled = true;
        }
        if let (true, Some(arrive_in)) = (self.charging(), arrive_in) {
            self.set_arrival(arrive_in);
        }
    }

    /// One 16 ms step. The owner and the target move: the hover follows the caster, the end of the flight follows the target.
    pub fn tick(&mut self, caster: Option<Point3<f32>>, target: Option<Point3<f32>>) {
        if let Some(caster) = caster {
            self.caster_position = caster;
        }
        if let (Some(target), true) = (target, self.def.follow_target) {
            self.target_position = target;
        }
        self.step = self.step.saturating_add(1);
        if self.charging() && self.step > self.deadline {
            self.cancelled = true;
        }
        self.previous = self.position;
        if self.step < self.depart {
            self.position = self.hover_position();
            self.start = self.position;
        } else if self.step < self.end_step() {
            let u = (self.step - self.depart) as f32 / (self.end_step() - self.depart).max(1) as f32;
            let wobble = Vector3::new(rand_f32() - 0.5, rand_f32() - 0.5, rand_f32() - 0.5) * (2.0 * self.def.wobble);
            self.position = flight_position(self.start, self.aim(), u, self.def.arc_side * self.side, self.def.arc_up, wobble);
        } else if !self.orb_over() {
            self.position = self.aim();
        }
        if self.step == self.arrive {
            self.landed = Some((self.step, self.position, self.aim()));
        }
        self.beam = if self.def.strike && self.arrived() && !self.orb_over() { self.strike_beam() } else { Vec::new() };
        self.branches = self.strike_branches();
        if self.visible() || !self.beam.is_empty() {
            self.shown = Some((self.shown.map_or(self.step, |(first, _)| first), self.step));
        }
        self.shed_trail();
        self.move_trail();
    }

    /// A jagged line from above the target down to its aim point, new every step.
    fn strike_beam(&self) -> Vec<Point3<f32>> {
        let aim = self.aim();
        let top = aim + Vector3::new((rand_f32() - 0.5) * self.def.strike_jag, self.def.strike_height, (rand_f32() - 0.5) * self.def.strike_jag);
        (0..=BEAM_SEGMENTS)
            .map(|i| {
                let u = i as f32 / BEAM_SEGMENTS as f32;
                let jag = self.def.strike_jag * (1.0 - u);
                let point = top + (aim - top) * u;
                if i == BEAM_SEGMENTS { point } else { point + Vector3::new((rand_f32() - 0.5) * jag, 0.0, (rand_f32() - 0.5) * jag) }
            })
            .collect()
    }

    /// Thin arcs forking off the beam (biased towards its foot, so they dance around the target), new every step so they flicker.
    fn strike_branches(&self) -> Vec<Vec<Point3<f32>>> {
        if self.beam.is_empty() {
            return Vec::new();
        }
        (0..self.def.strike_branches)
            .map(|_| {
                let r = rand_f32();
                let index = (BEAM_SEGMENTS as f32 * (1.0 - 0.9 * r * r)) as usize;
                let side = rand_f32() * std::f32::consts::TAU;
                let step = Vector3::new(side.cos(), -0.35, side.sin()) * (self.def.strike_branch_length / BRANCH_SEGMENTS as f32);
                let jag = self.def.strike_branch_jag;
                let mut point = self.beam[index.min(BEAM_SEGMENTS)];
                let mut line = vec![point];
                for _ in 0..BRANCH_SEGMENTS {
                    point += step + Vector3::new((rand_f32() - 0.5) * jag, (rand_f32() - 0.5) * jag, (rand_f32() - 0.5) * jag);
                    line.push(point);
                }
                line
            })
            .collect()
    }

    fn visible(&self) -> bool {
        !self.def.strike && self.step >= self.appear && !self.orb_over()
    }

    fn shed_trail(&mut self) {
        // the trail comes off the orb while it hovers (a quarter) and flies
        if self.def.trail_textures.is_empty() || self.def.strike || !self.visible() || self.arrived() {
            return;
        }
        let flying = self.step >= self.depart;
        self.carry += if flying { self.def.trail_rate } else { self.def.trail_rate * 0.25 };
        let whole = self.carry.floor();
        self.carry -= whole;
        for _ in 0..whole as u32 {
            if self.trail.len() >= MAX_TRAIL || !ENHANCED_PARTICLES.try_take() {
                return;
            }
            let spread = self.def.trail_spread;
            let jitter = Vector3::new(rand_f32() - 0.5, rand_f32() - 0.5, rand_f32() - 0.5);
            self.trail.push(Spark {
                position: self.position + jitter * spread,
                velocity: jitter * (spread * 0.1),
                age: 0,
                seed: (rand_f32() * 1000.0) as u32,
            });
        }
    }

    fn move_trail(&mut self) {
        let (life, gravity) = (self.def.trail_life, self.def.trail_gravity);
        let before = self.trail.len();
        self.trail.retain_mut(|spark| {
            spark.age += 1;
            spark.velocity.y -= gravity;
            spark.position += spark.velocity;
            spark.age < life
        });
        ENHANCED_PARTICLES.release(before - self.trail.len());
    }

    pub fn is_done(&self) -> bool {
        (self.cancelled || self.step > self.arrive.saturating_add(self.shown_after()).saturating_add(LINGER_STEPS)) && self.trail.is_empty()
    }
}

/// What finished orbs report to `kg_events` (drained once a frame by the client).
#[cfg(feature = "mcp")]
static REPORTS: Mutex<Vec<serde_json::Value>> = Mutex::new(Vec::new());

#[cfg(feature = "mcp")]
pub fn take_reports() -> Vec<serde_json::Value> {
    REPORTS.lock().map(|mut reports| std::mem::take(&mut *reports)).unwrap_or_default()
}

#[cfg(feature = "mcp")]
impl ProjectileEffect {
    /// Once, when the orb (or its strike) has been drawn out: the record of its life, for the live test.
    fn report(&mut self) {
        if self.reported || !self.orb_over() {
            return;
        }
        self.reported = true;
        let arrived = self.arrive != NEVER;
        let landed = self.landed.map(|(step, position, aim)| serde_json::json!({ "step": step, "position": [position.x, position.y, position.z], "aim": [aim.x, aim.y, aim.z] }));
        if let Ok(mut reports) = REPORTS.lock() {
            reports.push(serde_json::json!({
                "phase": "orb", "caster": self.caster.0, "target": self.target.0, "slot": [self.slot.0, self.slot.1], "strike": self.def.strike,
                "appear": self.appear, "arrive": arrived.then_some(self.arrive), "shown": self.shown.map(|(first, last)| [first, last]),
                "landed": landed, "cancelled": self.cancelled,
                "depart": (self.depart != NEVER).then_some(self.depart), "expected": (self.expected != NEVER).then_some(self.expected),
            }));
        }
    }
}

impl Drop for ProjectileEffect {
    fn drop(&mut self) {
        ENHANCED_PARTICLES.release(self.trail.len());
    }
}

fn lerp((start, end): (f32, f32), t: f32) -> f32 {
    start + (end - start) * t
}

impl EffectBase for ProjectileEffect {
    fn update(&mut self, entities: &[Entity], delta_time: f32) -> bool {
        self.take_fire();
        let find = |id: EntityId| entities.iter().find(|entity| entity.get_entity_id() == id).map(|entity| entity.get_position());
        let (caster, target) = (find(self.caster), find(self.target));
        if self.charging() && caster.is_none() {
            // the caster died or left the view mid-cast: the charge ends
            self.cancelled = true;
        }
        if delta_time.is_finite() && delta_time > 0.0 {
            self.elapsed += f64::from(delta_time);
        }
        let due = (self.elapsed / TICK_SECONDS) as u64;
        while self.ticks < due && !self.is_done() {
            self.ticks += 1;
            self.tick(caster, target);
            self.take_fire();
        }
        #[cfg(feature = "mcp")]
        self.report();
        !self.deleted && !self.is_done()
    }

    fn mark_for_deletion(&mut self) {
        self.deleted = true;
    }

    /// A charging orb ends with its cast (a cast cancel or a new cast of the caster); a fired one does not.
    fn cast_caster(&self) -> Option<EntityId> {
        self.charging().then_some(self.caster)
    }

    #[cfg(feature = "mcp")]
    fn mcp_cast(&self) -> Option<serde_json::Value> {
        let aim = self.aim();
        Some(serde_json::json!({
            "kind": "projectile", "caster": self.caster.0, "target": self.target.0, "step": self.step, "appear": self.appear,
            "visible": self.visible() || !self.beam.is_empty(), "charging": self.charging(), "strike": self.def.strike,
            "depart": if self.depart == NEVER { None } else { Some(self.depart) }, "arrive": if self.charging() { None } else { Some(self.arrive) },
            "expected": if self.expected == NEVER { None } else { Some(self.expected) },
            "arrived": self.arrived(), "flying": self.flying(),
            "position": [self.position.x, self.position.y, self.position.z], "aim": [aim.x, aim.y, aim.z],
            "caster_position": [self.caster_position.x, self.caster_position.y, self.caster_position.z],
            "slot": [self.slot.0, self.slot.1], "shown": self.shown.map(|(first, last)| [first, last]), "ring_radius": self.ring.1, "trail": self.trail.len(),
            "landed": self.landed.map(|(step, position, aim)| serde_json::json!({ "step": step, "position": [position.x, position.y, position.z], "aim": [aim.x, aim.y, aim.z] })),
        }))
    }

    fn register_point_lights(&self, _: &mut PointLightManager, _: &dyn Camera) {}

    fn render(&self, renderer: &mut EffectRenderer, camera: &dyn Camera) {
        let forward = camera.view_direction().normalize();
        let right = forward.cross(camera.look_up_vector()).normalize();
        let up = right.cross(forward).normalize();
        if let (Ok(mut view_right), true) = (self.view_right.lock(), right.x.is_finite() && right.z.is_finite()) {
            let flat = Vector3::new(right.x, 0.0, right.z);
            *view_right = (flat.magnitude2() > 1e-6).then(|| flat.normalize());
        }
        let def = &self.def;
        let destination = std::cell::Cell::new(if def.additive { BlendFactor::One } else { BlendFactor::OneMinusSrcAlpha });
        let uv = [Vector2::new(0.0, 0.0), Vector2::new(1.0, 0.0), Vector2::new(0.0, 1.0), Vector2::new(1.0, 1.0)];
        // a quad of `half` (x, y) along the screen axes `axis_x` / `axis_y`
        let mut quad = |textures: &[Arc<Texture>], frame: usize, center: Point3<f32>, half: (f32, f32), axes: (Vector3<f32>, Vector3<f32>), color: (u8, u8, u8), alpha: f32| {
            let alpha = alpha.clamp(0.0, 255.0) as u8;
            if textures.is_empty() || half.0 <= 0.0 || half.1 <= 0.0 || alpha == 0 {
                return;
            }
            let texture = &textures[frame % textures.len()];
            let (x, y) = (axes.0 * half.0, axes.1 * half.1);
            let corners = [center - x + y, center + x + y, center - x - y, center + x - y];
            let color = Color::rgba_u8(color.0, color.1, color.2, alpha);
            renderer.render_world_quad_depth_tested(camera, corners, uv, texture, color, BlendFactor::SrcAlpha, destination.get(), 1);
        };
        let screen = (right, up);
        for spark in &self.trail {
            let t = spark.age as f32 / def.trail_life as f32;
            let half = lerp(def.trail_size, t);
            quad(&self.trail_textures, (spark.age / 2 + spark.seed) as usize, spark.position, (half, half), screen, def.trail_color, lerp(def.trail_alpha, t));
        }
        if !self.beam.is_empty() {
            let fade = 1.0 - 0.4 * (self.step - self.arrive) as f32 / (self.shown_after() + 1) as f32;
            for pair in self.beam.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let center = Point3::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5, (a.z + b.z) * 0.5);
                let along = b - a;
                // a segment is a quad whose long axis runs along the segment as seen on screen
                let flat = Vector2::new(along.dot(right), along.dot(up));
                let length = flat.magnitude().max(1e-4);
                let axis = (right * (flat.x / length) + up * (flat.y / length), right * (-flat.y / length) + up * (flat.x / length));
                let half_length = along.magnitude() * 0.6;
                quad(&self.glow, self.step as usize, center, (half_length, def.strike_width * 3.0), (axis.0, axis.1), def.glow_color, def.glow_alpha * fade);
                quad(&self.glow, self.step as usize, center, (half_length, def.strike_width * 1.5), (axis.0, axis.1), def.orb_color, def.orb_alpha * fade);
                quad(&self.orb, self.step as usize, center, (half_length, def.strike_width), (axis.0, axis.1), def.orb_color, def.orb_alpha * fade);
            }
            // thin side arcs: a glow and a core, flickering with the beam
            for line in &self.branches {
                for pair in line.windows(2) {
                    let (a, b) = (pair[0], pair[1]);
                    let center = Point3::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5, (a.z + b.z) * 0.5);
                    let along = b - a;
                    let flat = Vector2::new(along.dot(right), along.dot(up));
                    let length = flat.magnitude().max(1e-4);
                    let axis = (right * (flat.x / length) + up * (flat.y / length), right * (-flat.y / length) + up * (flat.x / length));
                    let half_length = along.magnitude() * 0.6;
                    quad(&self.glow, self.step as usize, center, (half_length, def.strike_width * 1.6), axis, def.glow_color, def.glow_alpha * fade);
                    quad(&self.orb, self.step as usize, center, (half_length, def.strike_width * 0.45), axis, def.orb_color, def.orb_alpha * fade);
                }
            }
            // the flash where it hits
            let flash = 1.0 + fade;
            quad(&self.glow, self.step as usize, self.aim(), (def.glow_size * flash, def.glow_size * flash), screen, def.glow_color, def.glow_alpha * fade);
        }
        if !self.visible() {
            return;
        }
        let grown = ((self.step - self.appear) as f32 / FADE_IN as f32).min(1.0);
        let (fade, pop) = if def.pop_in > 0.0 { (1.0, 1.0 + def.pop_in * (1.0 - grown)) } else { (grown, 1.0) };
        // the flash at the arrival: bigger, then gone
        let flash = pop * if self.arrived() { 1.6 - 0.3 * (self.step - self.arrive) as f32 } else { 1.0 };
        let frame = (self.step / 2 + self.seed) as usize;
        quad(&self.glow, frame, self.position, (def.glow_size * flash, def.glow_size * flash), screen, def.glow_color, def.glow_alpha * fade);
        match def.shape {
            Shape::Orb => {
                if def.orb_solid {
                    destination.set(BlendFactor::OneMinusSrcAlpha);
                }
                quad(&self.orb, frame, self.position, (def.orb_size * flash, def.orb_size * flash), screen, def.orb_color, def.orb_alpha * fade)
            }
            Shape::Shard => {
                // elongated along the way it moves (or points) as seen on screen
                let direction = if self.flying() { self.position - self.previous } else { self.aim() - self.position };
                let flat = Vector2::new(direction.dot(right), direction.dot(up));
                let length = flat.magnitude();
                let (cos, sin) = if length > 1e-5 { (flat.x / length, flat.y / length) } else { (0.0, 1.0) };
                let axes = (right * cos + up * sin, right * (-sin) + up * cos);
                quad(&self.orb, frame, self.position, (def.shard_length * flash, def.orb_size * flash), axes, def.orb_color, def.orb_alpha * fade);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def() -> ProjectileDef {
        ProjectileDef { ring_radius: 7.0, ring_height: 12.0, ring_spread: 0.0, aim_height: 6.0, flight: 20, ..ProjectileDef::default() }
    }

    fn spawn(arrive: Option<u32>, slot: (usize, usize), appear: u32) -> Spawn {
        Spawn { caster: (EntityId(1), Point3::new(0.0, 0.0, 0.0)), target: (EntityId(2), Point3::new(40.0, 0.0, 10.0)), slot, appear, cast_steps: 0, arrive }
    }

    fn effect(def: ProjectileDef, arrive: u32) -> ProjectileEffect {
        ProjectileEffect::new(def, [Vec::new(), Vec::new(), Vec::new()], spawn(Some(arrive), (0, 1), 0)).0
    }

    #[test]
    fn the_orb_forms_on_the_ring_and_arrives_on_the_target_at_its_step() {
        let mut orb = effect(def(), 34);
        let ring = orb.position() - Point3::new(0.0, 0.0, 0.0);
        let radial = (ring.x * ring.x + ring.z * ring.z).sqrt();
        assert!((radial - 7.0).abs() < 0.01 && (ring.y - 12.0).abs() < 0.5, "starts on the ring: {ring:?}");
        let target = Point3::new(40.0, 0.0, 10.0);
        let mut seen = Vec::new();
        for _ in 0..34 {
            assert!(!orb.arrived());
            orb.tick(None, None);
            seen.push(orb.position());
        }
        assert!(orb.arrived() && orb.step == 34 && orb.arrive_step() == 34);
        let at = orb.position();
        assert!((at - Point3::new(target.x, 6.0, target.z)).magnitude() < 1e-3, "arrives on the target: {at:?}");
        assert!((seen[32] - at).magnitude() > 0.5);
        assert!((seen[12] - Point3::new(0.0, 0.0, 0.0)).magnitude() < 15.0, "still around the owner at step 13");
        assert!((seen[26] - Point3::new(0.0, 0.0, 0.0)).magnitude() > 10.0, "in flight at step 27");
        assert_eq!(orb.landed.map(|(step, ..)| step), Some(34));
    }

    #[test]
    fn the_flight_follows_a_moving_target_and_bulges_by_the_arc() {
        let mut orb = effect(ProjectileDef { arc_side: 8.0, arc_up: 0.0, random_side: false, ..def() }, 30);
        for step in 0..30 {
            orb.tick(None, Some(Point3::new(40.0 + step as f32, 0.0, 10.0)));
        }
        assert!((orb.position() - Point3::new(69.0, 6.0, 10.0)).magnitude() < 1e-3, "{:?}", orb.position());
        let (from, to) = (Point3::new(0.0, 0.0, 0.0), Point3::new(10.0, 0.0, 0.0));
        let none = Vector3::new(0.0, 0.0, 0.0);
        let bulged = flight_position(from, to, 0.5, 8.0, 0.0, none);
        let straight = flight_position(from, to, 0.5, 0.0, 0.0, none);
        assert!(((bulged - straight).magnitude() - 8.0).abs() < 1e-3, "the middle of the path is 8 off the line");
        assert!((flight_position(from, to, 1.0, 8.0, 5.0, none) - to).magnitude() < 1e-4, "the end is on the target");
    }

    #[test]
    fn an_arrival_nearer_than_the_flight_leaves_at_once_and_the_effect_ends() {
        let mut orb = effect(def(), 5);
        assert_eq!(orb.depart, 0);
        for _ in 0..5 {
            orb.tick(None, None);
        }
        assert!(orb.arrived());
        for _ in 0..60 {
            orb.tick(None, None);
        }
        assert!(orb.is_done());
    }

    #[test]
    fn a_charging_orb_appears_in_its_arc_slot_holds_and_fires_when_told() {
        let arc = ProjectileDef { formation: Formation::Arc, arc_degrees: 120.0, ..def() };
        // three orbs of an arc over the caster, across the line to the target (+x, +z): the middle one is on the line's normal plane
        let slots: Vec<_> = (0..3).map(|i| ProjectileEffect::new(arc.clone(), [Vec::new(), Vec::new(), Vec::new()], spawn(None, (i, 3), 10 * (i as u32 + 1))).0).collect();
        let heights: Vec<f32> = slots.iter().map(|orb| orb.position().y).collect();
        assert!(heights[1] > heights[0] && heights[1] > heights[2], "an arc: the middle is the highest {heights:?}");
        assert!(slots.iter().all(|orb| orb.charging() && orb.cast_caster() == Some(EntityId(1))));
        let (mut orb, fire) = ProjectileEffect::new(arc, [Vec::new(), Vec::new(), Vec::new()], spawn(None, (1, 3), 20));
        let hover = orb.position();
        for _ in 0..30 {
            orb.tick(None, None);
        }
        assert!(!orb.visible() || orb.step >= 20);
        assert!((orb.position() - hover).magnitude() < 1.0, "holds its slot while charging");
        assert!(!orb.arrived());
        // the damage packet: arrive 12 steps from now
        fire.lock().unwrap().arrive_in = Some(12);
        orb.take_fire();
        assert_eq!((orb.charging(), orb.cast_caster(), orb.arrive_step()), (false, None, 30 + 12));
        for _ in 0..12 {
            orb.tick(None, None);
        }
        assert!(orb.arrived() && (orb.position() - Point3::new(40.0, 6.0, 10.0)).magnitude() < 1e-3);
        // a surplus orb is cancelled
        let (mut extra, fire) = ProjectileEffect::new(def(), [Vec::new(), Vec::new(), Vec::new()], spawn(None, (0, 1), 0));
        fire.lock().unwrap().cancel = true;
        extra.take_fire();
        assert!(extra.is_done());
    }

    #[test]
    fn a_charge_with_a_cast_time_flies_on_its_own_and_the_packet_fixes_the_arrival() {
        // cast of 40 steps, flight 20: leaves at 33 towards the promised landing at 40 + hit offset (orb 1 of 3: 13)
        let mut spawn = spawn(None, (1, 3), 0);
        spawn.cast_steps = 40;
        let (mut orb, fire) = ProjectileEffect::new(def(), [Vec::new(), Vec::new(), Vec::new()], spawn);
        assert_eq!((orb.depart, orb.expected), (53 - 20, 40 + 13));
        for _ in 0..35 {
            orb.tick(None, None);
        }
        assert!(orb.flying() && orb.charging(), "flying before the packet, still cancellable");
        let before = orb.position();
        // the packet comes at step 40: orb 1 lands one hit interval (13 steps) later
        for _ in 0..5 {
            orb.tick(None, None);
        }
        fire.lock().unwrap().arrive_in = Some(13);
        orb.take_fire();
        assert_eq!((orb.arrive_step(), orb.depart), (53, 33), "keeps its departure");
        for _ in 0..13 {
            orb.tick(None, None);
        }
        assert!(orb.arrived() && (orb.position() - Point3::new(40.0, 6.0, 10.0)).magnitude() < 1e-3);
        assert!((orb.position() - before).magnitude() > 1.0);
    }

    #[test]
    fn a_charge_without_a_damage_packet_ends() {
        // no packet (cast failed): cancelled after the cast plus the grace
        let mut spawn = spawn(None, (0, 1), 0);
        spawn.cast_steps = 30;
        let (mut orb, _fire) = ProjectileEffect::new(def(), [Vec::new(), Vec::new(), Vec::new()], spawn);
        for _ in 0..(30 + CHARGE_GRACE) {
            orb.tick(None, None);
        }
        assert!(!orb.is_done());
        orb.tick(None, None);
        assert!(orb.is_done(), "ended at the deadline");
        // an instant cast uses quick_steps as its cast
        let (mut quick, _fire) = ProjectileEffect::new(def(), [Vec::new(), Vec::new(), Vec::new()], self::spawn(None, (0, 1), 0));
        for _ in 0..(quick.def.quick_steps + CHARGE_GRACE + 1) {
            quick.tick(None, None);
        }
        assert!(quick.is_done());
        // a fired orb does not time out
        let mut fired = effect(def(), 200);
        for _ in 0..150 {
            fired.tick(None, None);
        }
        assert!(!fired.is_done());
    }

    #[test]
    fn a_strike_is_a_jagged_beam_on_the_target_at_the_arrival_step_only() {
        let strike = ProjectileDef { strike: true, strike_steps: 4, strike_height: 40.0, strike_jag: 6.0, ..def() };
        let mut orb = effect(strike, 9);
        for _ in 0..8 {
            orb.tick(None, None);
            assert!(orb.beam.is_empty() && !orb.visible());
        }
        orb.tick(None, None);
        assert_eq!(orb.beam.len(), BEAM_SEGMENTS + 1);
        let (top, end) = (orb.beam[0], orb.beam[BEAM_SEGMENTS]);
        assert!((end - Point3::new(40.0, 6.0, 10.0)).magnitude() < 1e-4, "ends on the target");
        assert!((top.y - 46.0).abs() < 1e-3, "starts above it");
        for _ in 0..5 {
            orb.tick(None, None);
        }
        assert!(orb.beam.is_empty(), "gone after strike_steps");
        assert_eq!(orb.shown.map(|(first, _)| first), Some(9), "drawn from the arrival step");
        assert!(orb.shown.is_some_and(|(first, last)| last > first && last <= 9 + 4));
    }

    #[test]
    fn strike_branches_fork_off_the_beam_and_default_to_none() {
        let mut plain = effect(ProjectileDef { strike: true, ..def() }, 1);
        plain.tick(None, None);
        assert!(!plain.beam.is_empty() && plain.branches.is_empty(), "absent = no branches");
        let forked = ProjectileDef { strike: true, strike_branches: 5, strike_branch_length: 8.0, strike_branch_jag: 0.0, ..def() };
        let mut orb = effect(forked, 1);
        orb.tick(None, None);
        assert_eq!(orb.branches.len(), 5);
        for line in &orb.branches {
            assert_eq!(line.len(), BRANCH_SEGMENTS + 1);
            assert!(orb.beam.contains(&line[0]), "starts on the beam");
            assert!(((line[BRANCH_SEGMENTS] - line[0]).magnitude() - 8.0 * (1.0f32 + 0.35 * 0.35).sqrt()).abs() < 1e-2, "reach is the length");
        }
        for _ in 0..30 {
            orb.tick(None, None);
        }
        assert!(orb.branches.is_empty(), "gone with the beam");
    }

    #[test]
    fn modded_extremes_never_panic() {
        let mut def = ProjectileDef { flight: 0, trail_rate: f32::NAN, ring_radius: f32::NAN, ..ProjectileDef::default() };
        def.trail_textures = vec!["x".to_owned()];
        let mut orb = effect(def, 0);
        for _ in 0..10 {
            orb.tick(Some(Point3::new(f32::NAN, 0.0, 0.0)), None);
        }
    }
    #[test]
    fn a_falling_orb_starts_in_the_sky_above_its_cell_and_lands_on_it() {
        let mut orb = effect(ProjectileDef { fall_height: 90.0, fall_side: 0.0, flight: 20, ..def() }, 30);
        let start = orb.position();
        assert!((start.x - 40.0).abs() < 1e-3 && (start.z - 10.0).abs() < 1e-3 && start.y > 90.0, "above the cell: {start:?}");
        for _ in 0..30 {
            orb.tick(None, None);
        }
        assert!(orb.arrived() && (orb.position() - Point3::new(40.0, 6.0, 10.0)).magnitude() < 1e-3);
        // default (no fall) keeps the ring start
        assert!(effect(def(), 30).position().y < 20.0);
    }

    #[test]
    fn charge_appear_shows_every_charging_orb_at_once() {
        let spread = ProjectileDef { charge_appear: 0, ..def() };
        assert_eq!(spread.appear_at(4, 5, 40), 32);
        let quick = ProjectileDef { charge_appear: 5, ..def() };
        assert_eq!([0, 4].map(|i| quick.appear_at(i, 5, 40)), [0, 4]);
        assert!(quick.appear_at(4, 5, 0) <= 5);
    }
}
