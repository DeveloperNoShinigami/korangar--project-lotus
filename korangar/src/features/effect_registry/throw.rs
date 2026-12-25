//! Throw arc (kro_c1.exe CThrowItemEffect, vt 0xD61CB0, allocator vt 0xD4DD40; facts in `work\phase2\exe-facts\effect-registry.md`):
//! ids 298 299 308 539 541 600 613-616 914 980-983. One generic kind: a billboard sprite (a UI item image or an effect bmp) flies
//! from the caster to the target along a sine arc and fades out where it lands. All numbers are data rows (`throws` of
//! `data\korangar\exe\registry_classes.ron`).
//!
//! Launch (0x772740 -> 0x96ACA0): source = the caster position, target = the target position, copied once; `item` ([this+0x30]) is the
//! extra argument. Per particle the setups 0x9BD5C0 (the id switch) fix texture, tint, size, spin start, speed, `rise` (the start
//! height above the feet) and the arc height [this+0xDC]; 0x9BE340 then derives direction `atan2(dz, dx)` in whole degrees, the
//! horizontal distance and the flight steps n (the first n in 0..99 with n * speed > distance). Update 0x9BDE50 -> 0x9BDEC0 (every
//! tick, from tick [this+0xCC]): lead particle spins 45 degrees; a follower copies the previous particle and its alpha steps by
//! -150 (first) / -25; while age / n <= 1.05 every particle moves `speed` along the direction (height by speed / distance * dy) and
//! is lifted by `arc * sin(int(180 * age / n))`; after that its alpha drops 20 per tick. Render 0x9BE2A0 -> 0x984470.

use std::collections::HashMap;
use std::sync::Arc;

use cgmath::{InnerSpace, Point3, Vector2, Vector3};
use serde::Deserialize;
use wgpu::BlendFactor;

use crate::graphics::{Color, Texture};
use crate::renderer::EffectRenderer;
use crate::world::{Camera, EffectBase, Entity, PointLightManager};

const TICK_SECONDS: f64 = 0.016;
/// 0xD2A698: the flight ends when age / steps passes this.
const FLIGHT_END: f32 = 1.05;
/// 0xD2A6F0: spin per tick of the lead particle (degrees).
const SPIN_STEP: f32 = 45.0;
/// The search of 0x9BE340 (loop bound 0x64).
const MAX_STEPS: u32 = 100;
/// Ceiling over a modded row (the ribbon engine's MAX_PARTICLES) and the longest life, in ticks.
const MAX_PARTICLES: usize = 2048;
const MAX_LIFE: i32 = 6000;
/// World units per tick, so positions stay finite over MAX_LIFE ticks.
const MAX_SPEED: f32 = 1000.0;

fn finite(value: f32) -> f32 {
    if value.is_finite() { value } else { 0.0 }
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
pub enum Speed {
    /// `distance / n` ([p+0xC0] = [p+0x54] / 25.0 at 0xD1D310): the flight takes about n ticks wherever it goes.
    Steps(f32),
    Fixed(f32),
}

fn one() -> u32 {
    1
}

fn four() -> u32 {
    4
}

fn eight() -> f32 {
    8.0
}

fn first_item() -> i32 {
    1
}

#[derive(Debug, Clone, Deserialize)]
pub struct ThrowDef {
    pub id: u32,
    /// [this+0x2C]: the effect ends after this many ticks.
    pub life: i32,
    /// Below `data\texture`.
    pub texture: String,
    /// [p+0x20]: the half extent of the quad.
    pub size: f32,
    pub tint: (u8, u8, u8),
    /// Tint by the extra argument (0x9BCF80); an item not listed keeps `tint`.
    #[serde(default)]
    pub tint_by_item: Vec<(i32, (u8, u8, u8))>,
    /// Item used when the launch has none (-1): 0x9BD730 turns -1 into 1.
    #[serde(default = "first_item")]
    pub default_item: i32,
    /// [p+0xC4].
    pub spin: f32,
    pub speed: Speed,
    /// [this+0xDC].
    pub arc: f32,
    /// [p+0xD4] = source height - rise (0xD15B48 = 8.0, 0xD29CEC = 15.0).
    #[serde(default = "eight")]
    pub rise: f32,
    /// [this+0xCC]: nothing moves or shows before this tick.
    #[serde(default)]
    pub delay: i32,
    /// Outer particles ([this+0xD0]); the ctor value is 1.
    #[serde(default = "one")]
    pub outer: u32,
    /// The outer particles fly 360 / outer degrees apart (only id 981: 0x9BE340 tests the id).
    #[serde(default)]
    pub spread: bool,
    /// Inner particles ([this+0xD4], ctor 4): the lead and its followers.
    #[serde(default = "four")]
    pub ghosts: u32,
    /// Destination blend: false = inverse source alpha ([p+0x2AC] = 6), true = one (the CParticle default 2).
    #[serde(default)]
    pub additive: bool,
    pub sound: Option<String>,
}

impl ThrowDef {
    fn tint_for(&self, item: i32) -> (u8, u8, u8) {
        let item = if item == -1 { self.default_item } else { item };
        self.tint_by_item.iter().find(|row| row.0 == item).map_or(self.tint, |row| row.1)
    }
}

/// sin of a whole number of degrees (0x4DD5A0 table 0xEE4538, indexed 0..=360 and read at int(180 * ratio) <= 189).
fn sin(degrees: i32) -> f32 {
    (degrees.rem_euclid(360) as f32).to_radians().sin()
}

fn cos(degrees: i32) -> f32 {
    (degrees.rem_euclid(360) as f32).to_radians().cos()
}

/// 0x981440: the angle of (dx, dz) in degrees, 0..360 (acos of dx / length, mirrored for dz < 0).
fn angle_of(dx: f32, dz: f32) -> f32 {
    let length = (dx * dx + dz * dz).sqrt();
    let angle = (dx / length).acos().to_degrees();
    if dz < 0.0 { 360.0 - angle } else { angle }
}

/// 0x9BE340: the first n in 0..100 with n * speed > distance (0 when there is none: [this+0xC8] keeps its ctor value).
pub fn flight_steps(speed: f32, distance: f32) -> u32 {
    (0..MAX_STEPS).find(|&n| n as f32 * speed > distance).unwrap_or(0)
}

struct Particle {
    sub: u32,
    /// [p+0xD0..0xD8] relative to the source (client frame: y down).
    offset: [f32; 3],
    spin: f32,
    alpha: i32,
    /// [p+0x4C].
    direction: i32,
    shown: bool,
    lift: f32,
}

/// The flight itself (no texture): launch -> particles per tick.
pub struct Flight {
    row: ThrowDef,
    tint: (u8, u8, u8),
    source: Point3<f32>,
    /// [p+0x54], the horizontal distance, and the height difference [this+0xD8] (client frame: y down).
    distance: f32,
    drop: f32,
    speed: f32,
    steps: u32,
    age: i32,
    particles: Vec<Particle>,
}

impl Flight {
    pub fn new(row: &ThrowDef, source: Point3<f32>, target: Point3<f32>, item: i32) -> Self {
        // A modded row is data: keep every number finite and every count bounded.
        let mut row = row.clone();
        row.life = row.life.clamp(0, MAX_LIFE);
        row.delay = row.delay.clamp(0, MAX_LIFE);
        row.ghosts = row.ghosts.min(MAX_PARTICLES as u32);
        row.outer = row.outer.min((MAX_PARTICLES as u32 / row.ghosts.max(1)).max(1));
        for value in [&mut row.size, &mut row.spin, &mut row.arc, &mut row.rise] {
            *value = finite(*value);
        }
        let (dx, dz) = (target.x - source.x, target.z - source.z);
        let distance = finite((dx * dx + dz * dz).sqrt());
        let speed = finite(match row.speed {
            Speed::Steps(count) if count.is_finite() && count > 0.0 => distance / count,
            Speed::Steps(_) => 0.0,
            Speed::Fixed(value) => value,
        })
        .clamp(-MAX_SPEED, MAX_SPEED);
        // The client frame has y down: the height difference of 0x9BE340 is target - source in that frame.
        let drop = finite(-(target.y - source.y));
        let base = if distance > 0.0 { angle_of(dx, dz) as i32 } else { 0 };
        let mut particles = Vec::new();
        for outer in 0..row.outer {
            for sub in 0..row.ghosts {
                // 0x9BE340: `(360 / outer * outer index + angle) % 360`, only for id 981.
                let spread = if row.spread { (360 / row.outer.max(1) * outer) as i32 } else { 0 };
                particles.push(Particle {
                    sub,
                    offset: [0.0, -row.rise, 0.0],
                    spin: row.spin,
                    alpha: 255,
                    direction: (base + spread).rem_euclid(360),
                    shown: false,
                    lift: 0.0,
                });
            }
        }
        Self { tint: row.tint_for(item), steps: flight_steps(speed, distance), row, source, distance, drop, speed, age: 0, particles }
    }

    /// 0x9BDE50: one update of every particle, in order (a follower reads the state the previous particle left).
    pub fn tick(&mut self) {
        let age = self.age;
        self.age += 1;
        if self.row.delay > age {
            return;
        }
        let ratio = age as f32 / self.steps.max(1) as f32;
        let (mut previous_offset, mut previous_spin, mut previous_alpha) = ([0.0_f32; 3], 0.0_f32, 0_i32);
        for particle in &mut self.particles {
            if particle.sub == 0 {
                particle.spin = ((particle.spin + SPIN_STEP) as i32).rem_euclid(360) as f32;
            } else {
                previous_alpha += if particle.sub == 1 { -150 } else { -25 };
                particle.alpha = previous_alpha;
                particle.offset = previous_offset;
                particle.spin = previous_spin;
            }
            if ratio > FLIGHT_END {
                particle.alpha = (particle.alpha - 20).max(0);
                particle.lift = 0.0;
            } else {
                particle.offset[0] += cos(particle.direction) * self.speed;
                particle.offset[2] += sin(particle.direction) * self.speed;
                if self.distance > 0.0 {
                    particle.offset[1] += self.speed / self.distance * self.drop;
                }
                particle.lift = self.row.arc * sin((ratio * 180.0) as i32);
            }
            particle.shown = particle.alpha > 0;
            previous_offset = particle.offset;
            previous_spin = particle.spin;
            previous_alpha = particle.alpha;
        }
    }

    pub fn finished(&self) -> bool {
        self.age >= self.row.life
    }

    /// The Korangar world position of a particle (the client frame y points down).
    fn world(&self, particle: &Particle) -> Point3<f32> {
        let y = particle.offset[1] - particle.lift;
        Point3::new(self.source.x + particle.offset[0], self.source.y - y, self.source.z + particle.offset[2])
    }
}

pub struct ThrowEffect {
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    id: u32,
    flight: Flight,
    texture: Arc<Texture>,
    elapsed: f64,
    ticks: u64,
    deleted: bool,
}

impl ThrowEffect {
    /// None when the id has no row or its texture is not loaded.
    pub fn new(id: u32, source: Point3<f32>, target: Point3<f32>, item: i32, textures: &HashMap<String, Arc<Texture>>) -> Option<Self> {
        let row = super::ribbon::spec().throw(id)?;
        let texture = textures.get(&row.texture)?.clone();
        Some(Self { id, flight: Flight::new(row, source, target, item), texture, elapsed: 0.0, ticks: 0, deleted: false })
    }
}

impl EffectBase for ThrowEffect {
    fn update(&mut self, _entities: &[Entity], delta_time: f32) -> bool {
        self.elapsed += f64::from(delta_time);
        let due = (self.elapsed / TICK_SECONDS) as u64;
        while self.ticks < due && !self.flight.finished() {
            self.ticks += 1;
            self.flight.tick();
        }
        !self.deleted && !self.flight.finished()
    }

    fn mark_for_deletion(&mut self) {
        self.deleted = true;
    }

    #[cfg(feature = "mcp")]
    fn mcp_cast(&self) -> Option<serde_json::Value> {
        let flight = &self.flight;
        let lead = flight.particles.iter().find(|particle| particle.sub == 0);
        let position = lead.map(|particle| flight.world(particle));
        Some(serde_json::json!({
            "kind": "throw", "effect_id": self.id, "age": flight.age, "life": flight.row.life, "steps": flight.steps,
            "speed": flight.speed, "distance": flight.distance, "texture": flight.row.texture,
            "particles": flight.particles.len(), "shown": flight.particles.iter().filter(|particle| particle.shown).count(),
            "alpha": lead.map(|particle| particle.alpha), "lift": lead.map(|particle| particle.lift),
            "position": position.map(|position| [position.x, position.y, position.z]),
            "source": [flight.source.x, flight.source.y, flight.source.z],
            "tint": [flight.tint.0, flight.tint.1, flight.tint.2],
        }))
    }

    fn register_point_lights(&self, _: &mut PointLightManager, _: &dyn Camera) {}

    fn render(&self, renderer: &mut EffectRenderer, camera: &dyn Camera) {
        // 0x984470 with the camera yaw matrix: a vertical billboard facing the camera, rolled by the spin.
        let forward = camera.view_direction().normalize();
        let right = forward.cross(Vector3::new(0.0, 1.0, 0.0)).normalize();
        let up = Vector3::new(0.0, 1.0, 0.0);
        let destination = if self.flight.row.additive { BlendFactor::One } else { BlendFactor::OneMinusSrcAlpha };
        for particle in self.flight.particles.iter().filter(|particle| particle.shown) {
            let center = self.flight.world(particle);
            let angle = particle.spin.to_radians();
            let (sin_a, cos_a) = angle.sin_cos();
            let corner = |x: f32, y: f32| {
                let (rx, ry) = (x * cos_a - y * sin_a, x * sin_a + y * cos_a);
                center + (right * rx + up * ry) * self.flight.row.size
            };
            let color = Color::rgba_u8(self.flight.tint.0, self.flight.tint.1, self.flight.tint.2, particle.alpha.clamp(0, 255) as u8);
            renderer.render_world_quad_depth_tested(
                camera,
                [corner(-1.0, 1.0), corner(1.0, 1.0), corner(-1.0, -1.0), corner(1.0, -1.0)],
                [Vector2::new(0.0, 0.0), Vector2::new(1.0, 0.0), Vector2::new(0.0, 1.0), Vector2::new(1.0, 1.0)],
                &self.texture,
                color,
                BlendFactor::SrcAlpha,
                destination,
                1,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_are_the_first_n_past_the_distance() {
        // speed = distance / 25: n * speed > distance first holds at 26.
        let distance = 40.0_f32;
        assert_eq!(flight_steps(distance / 25.0, distance), 26);
        assert_eq!(flight_steps(3.0, 30.0), 11);
        assert_eq!(flight_steps(3.0, 0.0), 1);
        // no n below 100 reaches the distance: the ctor value 0 stays
        assert_eq!(flight_steps(1.0, 500.0), 0);
    }

    fn original_throw(id: u32) -> ThrowDef {
        super::super::ribbon::original().throw(id).expect("row").clone()
    }

    fn flown(id: u32, item: i32, source: Point3<f32>, target: Point3<f32>) -> Flight {
        Flight::new(&original_throw(id), source, target, item)
    }

    /// Potion Pitcher 299: 26 steps at distance / 25 per tick, lifts by 30 * sin(180 * age / 26), lands on the target, then fades by 20.
    #[test]
    fn potion_pitcher_flies_an_arc_and_lands() {
        let (source, target) = (Point3::new(100.0, 10.0, 100.0), Point3::new(140.0, 10.0, 100.0));
        let mut flight = flown(299, -1, source, target);
        assert_eq!(flight.steps, 26);
        assert_eq!(flight.tint, (255, 135, 135));
        let mut max_lift = 0.0_f32;
        for _ in 0..13 {
            flight.tick();
            max_lift = max_lift.max(flight.particles[0].lift);
        }
        assert!(max_lift > 29.0 && max_lift <= 30.0, "{max_lift}");
        for _ in 0..13 {
            flight.tick();
        }
        // ages 0..=25 moved 26 steps of 1.6 units along x
        let lead = &flight.particles[0];
        assert!((lead.offset[0] - 41.6).abs() < 0.2, "{:?}", lead.offset);
        assert!(lead.offset[2].abs() < 0.01);
        // ages 26 and 27 (ratio 1.0, 1.04) still move; age 28 (1.077 > 1.05) fades by 20
        flight.tick();
        flight.tick();
        assert_eq!(flight.particles[0].alpha, 255);
        flight.tick();
        assert_eq!(flight.particles[0].alpha, 235);
        assert_eq!(flight.particles.len(), 4);
    }

    #[test]
    fn followers_start_dimmer_and_the_effect_ends_at_its_life() {
        let mut flight = flown(298, -1, Point3::new(0.0, 0.0, 0.0), Point3::new(0.0, 0.0, 30.0));
        flight.tick();
        let alphas: Vec<i32> = flight.particles.iter().map(|particle| particle.alpha).collect();
        assert_eq!(alphas, [255, 105, 80, 55]);
        for _ in 0..298 {
            assert!(!flight.finished());
            flight.tick();
        }
        assert!(!flight.finished());
        flight.tick();
        assert!(flight.finished());
    }

    #[test]
    fn delayed_rows_wait_and_981_fans_out() {
        let mut acid = flown(980, -1, Point3::new(0.0, 0.0, 0.0), Point3::new(30.0, 0.0, 0.0));
        for _ in 0..10 {
            acid.tick();
        }
        assert!(acid.particles.iter().all(|particle| !particle.shown), "nothing shows before tick 10");
        acid.tick();
        assert!(acid.particles[0].shown);
        let kunai = flown(981, -1, Point3::new(0.0, 0.0, 0.0), Point3::new(30.0, 0.0, 0.0));
        let mut directions: Vec<i32> = kunai.particles.iter().filter(|particle| particle.sub == 0).map(|particle| particle.direction).collect();
        directions.sort();
        assert_eq!(directions, [0, 45, 90, 135, 180, 225, 270, 315]);
        assert_eq!(kunai.particles.len(), 32);
    }

    /// A modded row with extreme / NaN values must neither panic nor allocate without bound nor produce non-finite positions.
    #[test]
    fn extreme_rows_are_clamped() {
        for speed in [Speed::Steps(0.0), Speed::Steps(-3.0), Speed::Steps(f32::NAN), Speed::Fixed(f32::NAN), Speed::Fixed(f32::INFINITY), Speed::Fixed(1e38)] {
            let mut row = original_throw(299);
            row.speed = speed;
            row.outer = u32::MAX;
            row.ghosts = u32::MAX;
            row.life = i32::MAX;
            row.delay = i32::MIN;
            row.arc = f32::NAN;
            row.size = f32::INFINITY;
            row.rise = f32::NEG_INFINITY;
            row.spin = f32::NAN;
            let mut flight = Flight::new(&row, Point3::new(0.0, 0.0, 0.0), Point3::new(f32::NAN, 5.0, 30.0), -1);
            assert!(flight.particles.len() <= MAX_PARTICLES, "{}", flight.particles.len());
            assert!(flight.row.life <= MAX_LIFE);
            for _ in 0..50 {
                flight.tick();
            }
            for particle in &flight.particles {
                assert!(particle.offset.iter().all(|value| value.is_finite()) && particle.lift.is_finite(), "{:?}", particle.offset);
            }
        }
        let mut row = original_throw(299);
        row.ghosts = 0;
        row.outer = 0;
        let mut flight = Flight::new(&row, Point3::new(0.0, 0.0, 0.0), Point3::new(10.0, 0.0, 10.0), -1);
        flight.tick();
    }

    #[test]
    fn every_throw_row_is_loaded_with_its_exe_values() {
        for id in [298, 299, 308, 539, 541, 600, 613, 614, 615, 616, 914, 980, 981, 982, 983] {
            assert!(super::super::ribbon::original().throw(id).is_some(), "row {id}");
        }
        let blade = original_throw(613);
        assert_eq!((blade.life, blade.size, blade.spin, blade.speed), (200, 2.0, 330.0, Speed::Fixed(3.0)));
        assert_eq!(original_throw(539).delay, 5);
        assert_eq!(original_throw(299).sound, None);
        assert!(original_throw(613).sound.as_deref().is_some_and(|sound| sound.starts_with("effect\\")));
    }

    #[test]
    fn angle_follows_0x981440() {
        assert!((angle_of(1.0, 0.0) - 0.0).abs() < 0.01);
        assert!((angle_of(0.0, 1.0) - 90.0).abs() < 0.01);
        assert!((angle_of(-1.0, 0.0) - 180.0).abs() < 0.01);
        assert!((angle_of(0.0, -1.0) - 270.0).abs() < 0.01);
    }
}
