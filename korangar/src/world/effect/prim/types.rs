//! The CEffectPrim types 12, 13 and 53 of kro_c1.exe: per-tick update maths and quad geometry. Positions are offsets from the
//! prim's base in the client's frame (y down) until [`to_world`] turns them into Korangar's (y up).

use super::table::{SpawnDef, ThrowDef};

/// The client's sine / cosine tables (0xEE4538 / 0xEE5080, built in 0x4DD5A0) are indexed by whole degrees.
fn sin(degrees: i32) -> f32 {
    (degrees.rem_euclid(360) as f32).to_radians().sin()
}

fn cos(degrees: i32) -> f32 {
    (degrees.rem_euclid(360) as f32).to_radians().cos()
}

/// Rows of the 3x3 part of RotX(pitch) * RotY(yaw) (0x4DE7B0 then 0x4DC620, row vectors), angles truncated to whole degrees.
fn rotation(pitch: f32, yaw: f32) -> [[f32; 3]; 3] {
    let (sp, cp) = (sin(pitch as i32), cos(pitch as i32));
    let (sy, cy) = (sin(yaw as i32), cos(yaw as i32));
    // RotX rows (1,0,0) (0,c,s) (0,-s,c); RotY rows (c,0,-s) (0,1,0) (s,0,c).
    let rot_y = [[cy, 0.0, -sy], [0.0, 1.0, 0.0], [sy, 0.0, cy]];
    let rot_x = [[1.0, 0.0, 0.0], [0.0, cp, sp], [0.0, -sp, cp]];
    std::array::from_fn(|row| std::array::from_fn(|column| (0..3).map(|k| rot_x[row][k] * rot_y[k][column]).sum()))
}

fn transform(vector: [f32; 3], matrix: &[[f32; 3]; 3]) -> [f32; 3] {
    std::array::from_fn(|column| (0..3).map(|row| vector[row] * matrix[row][column]).sum())
}

/// Client offset (y down) to Korangar offset (y up).
pub fn to_world(offset: [f32; 3]) -> [f32; 3] {
    [offset[0], -offset[1], offset[2]]
}

/// A quad: corners top left, top right, bottom left, bottom right (client frame offsets) and their texture coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct Quad {
    pub corners: [[f32; 3]; 4],
    pub uv: [[f32; 2]; 4],
}

/// 0x6A9810 / 0x6AA920: segments every `step` degrees while the angle is <= 360 - step (0xD15C18), u advances 0.25 per segment
/// (0xD1D2F0) and wraps to 0 at 1.0 (0xD13B20).
fn band(step: f32, mut point: impl FnMut(f32, bool) -> [f32; 3]) -> Vec<Quad> {
    let mut quads = Vec::new();
    if step <= 0.0 {
        return quads;
    }
    let (mut angle, mut u) = (0.0f32, 0.0f32);
    while angle <= 360.0 - step {
        let next = angle + step;
        let u1 = u + 0.25;
        // Triangles (inner a0, inner a1, outer a0) and (outer a1, outer a0, inner a1): one quad, outer edge v = 0, inner v = 1.
        quads.push(Quad {
            corners: [point(angle, true), point(next, true), point(angle, false), point(next, false)],
            uv: [[u, 0.0], [u1, 0.0], [u, 1.0], [u1, 1.0]],
        });
        u = if u1 >= 1.0 { 0.0 } else { u1 };
        angle = next;
    }
    quads
}

/// The alpha envelope 0x6A5D10 (path [0x154] = [0x150] = 0, flag bit 7 clear).
#[derive(Clone, Debug)]
pub struct Envelope {
    pub age: i32,
    pub life: i32,
    pub alpha: f32,
    pub rate: f32,
    pub fade_start: i32,
    parent_faded: bool,
}

impl Envelope {
    pub fn new(life: i32, alpha: f32, fade_start: i32) -> Self {
        Self {
            age: 0,
            life,
            alpha,
            rate: 0.0,
            fade_start,
            parent_faded: false,
        }
    }

    /// One envelope step with the owning effect's life and step ([0x17C] / [0x178]).
    fn apply(&mut self, parent_life: i32, parent_step: i32) {
        // [0x15C]: a prim that outlives its effect fades over the effect's remaining ticks.
        if !self.parent_faded && self.life.saturating_sub(self.age) > parent_life.saturating_sub(parent_step).saturating_add(1) {
            self.parent_faded = true;
            let remaining = parent_life.saturating_sub(parent_step) as f32;
            self.rate = -self.alpha / remaining;
        }
        if self.age == self.fade_start {
            // [0x32C] fade multiplier stays 1.0 (ctor 0x68D510).
            self.rate = -(self.alpha / self.life.saturating_sub(self.age) as f32);
        }
        // [0x2D8] min 0, [0x2D4] max 255.
        self.alpha = (self.alpha + self.rate).max(0.0).min(255.0);
    }

    /// 0x693EEB: age++, the prim dies when its age passes its life.
    fn age(&mut self) -> bool {
        self.age = self.age.saturating_add(1);
        self.age <= self.life
    }

    pub fn alpha_byte(&self) -> u8 {
        self.alpha as u8
    }
}

/// Type 12 (update 0x6961C0, render 0x6A9810): a band between radius - size and radius, here with one trail record
/// (count [0x1F4] = 1).
#[derive(Clone, Debug)]
pub struct GroundRing {
    pub envelope: Envelope,
    pub pitch: f32,
    pub yaw: f32,
    pub radius: f32,
    pub speed: f32,
    pub accel: f32,
    pub switch_tick: i32,
    pub switch_accel: f32,
    pub switch_speed: f32,
    pub size: f32,
    /// [0x318]: min(size, radius) (flag [0x1DC] bit 0 clear).
    pub draw_size: f32,
}

impl GroundRing {
    pub fn new(def: &SpawnDef) -> Self {
        Self {
            envelope: Envelope::new(def.life, def.alpha, def.fade_start),
            pitch: def.pitch,
            yaw: def.yaw,
            radius: def.radius,
            speed: def.radius_speed,
            accel: def.radius_accel,
            switch_tick: def.switch_tick,
            switch_accel: def.switch_accel,
            switch_speed: def.switch_speed,
            size: def.size_a,
            draw_size: 1.0,
        }
    }

    /// One tick; false once the prim is dead.
    pub fn tick(&mut self, parent_life: i32, parent_step: i32) -> bool {
        // At the switch tick [0x200] the acceleration and the speed are replaced ([0x2A0], [0x29C]).
        let speed = if self.envelope.age == self.switch_tick {
            self.accel = self.switch_accel;
            self.switch_speed
        } else {
            self.speed
        };
        self.speed = self.accel + speed;
        self.radius += self.speed;
        self.draw_size = self.size.min(self.radius);
        self.envelope.apply(parent_life, parent_step);
        self.envelope.age()
    }

    /// 0x6A9810: 10 segments of 36 degrees ([0x288]), outer radius R, inner R - size, points (cos a r, sin a r, 0) * M.
    pub fn quads(&self) -> Vec<Quad> {
        let matrix = rotation(self.pitch, self.yaw);
        let (outer, inner) = (self.radius, self.radius - self.draw_size);
        band(36.0, |angle, is_outer| {
            let r = if is_outer { outer } else { inner };
            let a = angle as i32;
            transform([cos(a) * r, sin(a) * r, 0.0], &matrix)
        })
    }
}

/// Type 13 (update 0x696440, render 0x6AA920): a cone from a ring of size A on the base to a ring of size B at height `height`.
#[derive(Clone, Debug)]
pub struct Cone {
    pub envelope: Envelope,
    pub yaw: f32,
    pub size_a: f32,
    pub size_a_speed: f32,
    pub size_a_accel: f32,
    pub size_b: f32,
    pub size_b_speed: f32,
    pub size_b_accel: f32,
    pub height: f32,
}

impl Cone {
    pub fn new(def: &SpawnDef, step: i32, owner_facing: f32) -> Self {
        // Saturating: a modded table must not overflow (the shipped values are tiny).
        let life = def.life.saturating_add(def.life_per_step.saturating_mul(step));
        let mut yaw = def.yaw + def.yaw_per_step * step as f32;
        if def.yaw_from_owner {
            // 0x6DAF50: int(180 - facing), + 360 when negative, then + 20 * step.
            let base = (def.yaw - owner_facing) as i32;
            yaw = (if base < 0 { base + 360 } else { base }) as f32 + def.yaw_per_step * step as f32;
        }
        let fade_start = if def.fade_at_half_life { life - life / 2 } else { def.fade_start };
        Self {
            envelope: Envelope::new(life, def.alpha + def.alpha_per_step * step as f32, fade_start),
            yaw,
            size_a: def.size_a,
            size_a_speed: def.size_a_speed,
            size_a_accel: def.size_a_accel,
            size_b: def.size_b,
            size_b_speed: def.size_b_speed,
            size_b_accel: def.size_b_accel,
            height: def.height,
        }
    }

    pub fn tick(&mut self, parent_life: i32, parent_step: i32) -> bool {
        // The speeds change before the sizes ([0x300] += [0x308], [0x2FC] += [0x304], then [0x2F8] / [0x2F4] += speed).
        self.size_b_speed += self.size_b_accel;
        self.size_a_speed += self.size_a_accel;
        self.size_b += self.size_b_speed;
        self.size_a += self.size_a_speed;
        // The height [0x360] grows by [0x364] (0 here) up to [0x36C] = 100.
        self.height = self.height.min(100.0);
        self.envelope.apply(parent_life, parent_step);
        self.envelope.age()
    }

    /// 0x6AA920: the base ring (radius A, y 0, v 1) and the top ring (radius B, y -height, v 0), local (r cos a, y, r sin a) * M.
    pub fn quads(&self) -> Vec<Quad> {
        let matrix = rotation(0.0, self.yaw);
        band(36.0, |angle, is_top| {
            let a = angle as i32;
            let (r, y) = if is_top { (self.size_b, -self.height) } else { (self.size_a, 0.0) };
            transform([cos(a) * r, y, sin(a) * r], &matrix)
        })
    }
}

/// One drawn copy of a thrown item: the current one or an afterimage (blocks of 0xB4 bytes at 0x450 / 0x504 / 0x5B8 / 0x66C).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ThrowSlot {
    /// World position (Korangar frame, y up).
    pub position: [f32; 3],
    pub spin: i32,
    pub alpha: i32,
}

/// Type 53 (spawner 0x732EB0, update 0x6A4580, render 0x6B3CF0): an item icon that spins and flies in a sine arc to the target.
#[derive(Clone, Debug)]
pub struct Throw {
    pub count: i32,
    pub steps: i32,
    pub speed: f32,
    pub vertical_speed: f32,
    pub track_height: f32,
    pub direction: i32,
    pub slots: [ThrowSlot; 4],
    arc_height: f32,
    spin_per_tick: i32,
    fade_after: f32,
    fade_per_tick: i32,
    trail_alpha_drop: i32,
    trail_alpha_step: i32,
}

impl Throw {
    /// `start` and `target` are Korangar world positions (y up).
    pub fn new(def: &ThrowDef, start: [f32; 3], target: [f32; 3]) -> Self {
        let (dx, dz) = (target[0] - start[0], target[2] - start[2]);
        let distance = (dx * dx + dz * dz).sqrt();
        let speed = distance / def.speed_divisor;
        // [0x451]: the first i < 100 with i * speed > distance; none leaves 0 (progress is then infinite and the item fades).
        let steps = (0..def.max_steps).find(|&i| i as f32 * speed > distance).unwrap_or(0);
        // [0x404] = speed / distance * (target y - y), in Korangar's y up.
        let vertical_speed = if distance > 0.0 { speed / distance * (target[1] - start[1]) } else { 0.0 };
        // 0x6A47F2..0x6A48B2 at the first tick: the first whole degree whose cosine the x share reaches; z < 0 mirrors it.
        let (cos_share, sin_share) = if distance > 0.0 { (dx / distance, dz / distance) } else { (0.0, 0.0) };
        let direction = match (0..=180).find(|&degree| cos_share >= cos(degree)) {
            Some(degree) if sin_share < 0.0 => 360 - degree,
            Some(degree) => degree,
            None => 180,
        };
        let mut slots = [ThrowSlot::default(); 4];
        slots[0] = ThrowSlot {
            position: [start[0], start[1], start[2]],
            spin: 0,
            alpha: 255,
        };
        Self {
            count: 0,
            steps,
            speed,
            vertical_speed,
            // [0x488] = y - 8 (client y down) = 8 above the start.
            track_height: start[1] + def.start_height,
            direction,
            slots,
            arc_height: def.arc_height,
            spin_per_tick: def.spin_per_tick,
            fade_after: def.fade_after,
            fade_per_tick: def.fade_per_tick,
            trail_alpha_drop: def.trail_alpha_drop,
            trail_alpha_step: def.trail_alpha_step,
        }
    }

    /// One tick of 0x6A4580; false once nothing is visible any more.
    pub fn tick(&mut self) -> bool {
        self.count += 1;
        if self.count % 2 == 1 {
            // Every other tick the afterimages move down one slot (oldest first), each 25 more transparent.
            if self.count > 3 {
                self.slots[3] = ThrowSlot {
                    alpha: self.slots[2].alpha.saturating_sub(self.trail_alpha_step).max(0),
                    ..self.slots[2]
                };
            }
            if self.count > 2 {
                self.slots[2] = ThrowSlot {
                    alpha: self.slots[1].alpha.saturating_sub(self.trail_alpha_step).max(0),
                    ..self.slots[1]
                };
            }
            if self.count > 1 {
                self.slots[1] = ThrowSlot {
                    alpha: self.slots[0].alpha.saturating_sub(self.trail_alpha_drop).max(0),
                    ..self.slots[0]
                };
            }
        }
        self.slots[0].spin = self.slots[0].spin.saturating_add(self.spin_per_tick).rem_euclid(360);

        let progress = self.count as f32 / self.steps as f32;
        if progress > self.fade_after {
            self.slots[0].alpha = self.slots[0].alpha.saturating_sub(self.fade_per_tick).max(0);
            return self.slots.iter().any(|slot| slot.alpha > 0);
        }
        // 0x6A48FD: the height follows the straight line plus a sine arc of 180 degrees over the flight.
        self.track_height += self.vertical_speed;
        let arc = sin((progress.min(1.0) * 180.0) as i32);
        let slot = &mut self.slots[0];
        slot.position[1] = self.track_height + arc * self.arc_height;
        slot.position[0] += cos(self.direction) * self.speed;
        slot.position[2] += sin(self.direction) * self.speed;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::effect::prim::table::{PrimKind, table};

    fn spawn(kind: PrimKind) -> SpawnDef {
        table().effect(73).unwrap().spawns.iter().find(|spawn| spawn.kind == kind).unwrap().clone()
    }

    #[test]
    fn ground_ring_grows_switches_and_fades() {
        let mut ring = GroundRing::new(&spawn(PrimKind::GroundRing));
        // Tick 0: speed 0.7 - 0.7 / 30, radius 8 + that.
        assert!(ring.tick(250, 0));
        assert!((ring.speed - (0.7 - 0.7 / 30.0)).abs() < 1e-5);
        assert!((ring.radius - (8.0 + 0.7 - 0.7 / 30.0)).abs() < 1e-4);
        assert_eq!(ring.draw_size, 5.0);
        for step in 1..20 {
            assert!(ring.tick(250, step));
        }
        // Tick 20 (age 20): speed becomes 0 + 0.08 and stays.
        let radius = ring.radius;
        assert!(ring.tick(250, 20));
        assert!((ring.speed - 0.08).abs() < 1e-6);
        assert!((ring.radius - radius - 0.08).abs() < 1e-5);
        assert_eq!(ring.envelope.alpha, 45.0);
        for step in 21..35 {
            assert!(ring.tick(250, step));
        }
        // Age 35: alpha falls by 45 / (50 - 35) per tick.
        assert!(ring.tick(250, 35));
        assert!((ring.envelope.alpha - 42.0).abs() < 1e-4);
        let mut alive = true;
        let mut ticks = 36;
        while alive {
            alive = ring.tick(250, ticks);
            ticks += 1;
        }
        // The last update runs at age 50, then age 51 > life 50: gone after 51 ticks, transparent at the end.
        assert_eq!(ticks, 51);
        assert!(ring.envelope.alpha < 1.0);
        // 10 segments of 36 degrees, flat on the ground (pitch 90: y 0), outer radius = radius.
        let quads = ring.quads();
        assert_eq!(quads.len(), 10);
        assert!(quads.iter().all(|quad| quad.corners.iter().all(|corner| corner[1].abs() < 1e-4)));
        let outer = quads[0].corners[0];
        assert!(((outer[0] * outer[0] + outer[2] * outer[2]).sqrt() - ring.radius).abs() < 1e-3);
        assert_eq!(quads[3].uv[1][0], 1.0);
        assert_eq!(quads[4].uv[0][0], 0.0);
    }

    #[test]
    fn cone_grows_and_fades_from_half_life() {
        let def = spawn(PrimKind::Cone);
        let mut cone = Cone::new(&def, 0, 0.0);
        assert_eq!(cone.envelope.life, 20);
        assert_eq!(cone.envelope.fade_start, 10);
        assert_eq!(cone.envelope.alpha, 240.0);
        assert_eq!(cone.yaw, 180.0);
        assert!(cone.tick(250, 0));
        assert!((cone.size_a - 3.47).abs() < 1e-5);
        assert!((cone.size_b - 8.47).abs() < 1e-5);
        let second = Cone::new(&def, 5, 90.0);
        assert_eq!(second.envelope.life, 15);
        assert_eq!(second.envelope.fade_start, 8);
        assert_eq!(second.envelope.alpha, 205.0);
        assert_eq!(second.yaw, 190.0);
        let mut ticks = 1;
        while cone.tick(250, ticks) {
            ticks += 1;
        }
        assert_eq!(ticks, 20);
        assert!(cone.envelope.alpha < 1.0);
        // Top ring at height 3.5 (client y -3.5), base at 0.
        let quads = cone.quads();
        assert_eq!(quads.len(), 10);
        assert!(quads.iter().all(|quad| (quad.corners[0][1] + 3.5).abs() < 1e-5 && quad.corners[2][1] == 0.0));
    }

    #[test]
    fn extreme_modded_values_do_not_overflow() {
        let mut def = spawn(PrimKind::Cone);
        def.life = i32::MAX;
        def.life_per_step = i32::MAX;
        let mut cone = Cone::new(&def, i32::MAX, 0.0);
        for step in 0..3 {
            cone.tick(i32::MAX, step);
            cone.tick(i32::MIN, i32::MAX);
        }
        let mut ring = GroundRing::new(&spawn(PrimKind::GroundRing));
        ring.envelope.life = i32::MIN;
        ring.envelope.age = i32::MAX;
        ring.tick(i32::MIN, i32::MAX);
        let mut throw_def = table().throw.clone();
        throw_def.spin_per_tick = i32::MAX;
        throw_def.fade_per_tick = i32::MIN;
        throw_def.trail_alpha_drop = i32::MIN;
        throw_def.trail_alpha_step = i32::MIN;
        let mut throw = Throw::new(&throw_def, [0.0, 0.0, 0.0], [50.0, 0.0, 0.0]);
        for _ in 0..40 {
            throw.tick();
        }
        assert!((0..360).contains(&throw.slots[0].spin));
    }

    #[test]
    fn throw_arcs_to_the_target_then_fades() {
        let def = &table().throw;
        let mut throw = Throw::new(def, [0.0, 0.0, 0.0], [50.0, 0.0, 0.0]);
        assert_eq!(throw.direction, 0);
        assert!((throw.speed - 2.0).abs() < 1e-6);
        assert_eq!(throw.steps, 26);
        let mut highest = 0.0f32;
        for _ in 0..26 {
            assert!(throw.tick());
            highest = highest.max(throw.slots[0].position[1]);
        }
        // 26 ticks of 2 units: 52 along x; the arc tops out at 8 + 30.
        assert!((throw.slots[0].position[0] - 52.0).abs() < 1e-3);
        assert!((highest - 38.0).abs() < 0.2);
        assert_eq!(throw.slots[1].alpha, 105);
        assert_eq!(throw.slots[2].alpha, 80);
        assert_eq!(throw.slots[3].alpha, 55);
        // progress 27 / 26 <= 1.05 still moves; then it fades by 20 per tick.
        assert!(throw.tick());
        assert_eq!(throw.slots[0].alpha, 255);
        assert!(throw.tick());
        assert_eq!(throw.slots[0].alpha, 235);
        // Going the other way mirrors the angle.
        let back = Throw::new(def, [0.0, 0.0, 0.0], [0.0, 0.0, -10.0]);
        assert_eq!(back.direction, 270);
    }
}
