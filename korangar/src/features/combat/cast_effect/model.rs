//! Pure models of the cast effect particles of kro_c1.exe: the rings of types 23 / 25 (update 0x695FC0 / 0x695A80) and 30
//! (0x69D740), the lock-on (0x698930) and the ground scope (0x8A00A0). Positions are raw world units (y up).

use super::table::{CastEffectTable, DiscDef, EffectDef, LockOnDef, RayDef};

/// 0x4DD5A0 sine table of the exe: degrees to radians with the exe's pi, sine in double precision.
pub fn sine(degree: i32) -> f32 {
    let radians = (degree as f32 / 180.0) * f32::from_bits(0x4049_0FD8);
    f64::from(radians).sin() as f32
}

pub fn cosine(degree: i32) -> f32 {
    let radians = (degree as f32 / 180.0) * f32::from_bits(0x4049_0FD8);
    f64::from(radians).cos() as f32
}

#[derive(Clone, Debug)]
struct Group {
    enabled: bool,
    alpha: i32,
    extent: i32,
    amplitude: f32,
    tick: i32,
    phase: i32,
    heights: [f32; 21],
    clamped: [bool; 21],
    tilt: i32,
    radius: f32,
}

/// One ring quad: previous inner, current inner, current outer, previous outer (offsets from the centre, y up) with its
/// texture coordinates and the group alpha.
#[derive(Clone, Debug)]
pub struct RingQuad {
    pub positions: [[f32; 3]; 4],
    pub uv: [[f32; 2]; 4],
    pub alpha: i32,
    /// The tick of the group, which selects the frame of an animated texture.
    pub tick: i32,
}

#[derive(Clone, Debug)]
pub struct Ring {
    kind: u32,
    mode_byte: u32,
    pub life: i32,
    pub age: i32,
    group3_cap: i32,
    group3_fade: i32,
    groups: [Group; 4],
}

impl Ring {
    /// `life` is the parent life in ticks (already raised to the minimum of the kind).
    pub fn new(table: &CastEffectTable, def: &EffectDef, life: i32) -> Self {
        let groups = if def.kind == 149 {
            // 0x6C6D40: four groups that start silent; the tilt differs per group, the radius is fixed.
            let amplitudes = def.amplitudes.clone().unwrap_or_else(|| vec![23.0; 4]);
            let tilts = def.tilts.clone().unwrap_or_else(|| vec![75, 63, 52, 40]);
            std::array::from_fn(|index| Group {
                enabled: true,
                alpha: 0,
                extent: 360,
                amplitude: amplitudes.get(index).copied().unwrap_or(23.0),
                tick: 0,
                phase: table.pulse_phases[index],
                heights: [0.0; 21],
                clamped: [false; 21],
                tilt: tilts.get(index).copied().unwrap_or(75),
                radius: def.radius.unwrap_or(4.3),
            })
        } else if def.kind == 30 || def.kind == 144 || def.kind == 139 {
            let amplitudes = def.amplitudes.as_ref().unwrap_or_else(|| {
                table
                    .pulse_amplitudes
                    .iter()
                    .find(|(mode, _)| *mode == def.mode_byte)
                    .map_or(&table.pulse_default_amplitudes, |(_, amplitudes)| amplitudes)
            });
            // 0x72D010: while the parent is short (<= 60 ticks) the groups start late and silent.
            let short = life <= 60;
            std::array::from_fn(|index| Group {
                enabled: true,
                alpha: if short { 0 } else { def.size + table.pulse_alpha_add[index] },
                extent: 360,
                amplitude: amplitudes.get(index).copied().unwrap_or(table.pulse_default_amplitudes[index]),
                tick: if short { -5 * index as i32 } else { 0 },
                phase: table.pulse_phases[index],
                heights: [0.0; 21],
                clamped: [false; 21],
                tilt: table.pulse_tilt,
                radius: table.pulse_radius,
            })
        } else {
            std::array::from_fn(|index| {
                let (alpha, extent, amplitude, radius, tilt, phase) = table.ring_groups[index];
                Group {
                    enabled: true,
                    alpha,
                    extent,
                    amplitude,
                    tick: 0,
                    phase,
                    heights: [0.0; 21],
                    clamped: [false; 21],
                    tilt,
                    radius,
                }
            })
        };
        let (_, group3_cap, group3_fade) = table
            .ring_group3
            .iter()
            .find(|(kind, ..)| *kind == def.kind)
            .copied()
            .unwrap_or((def.kind, 60, 2));
        Self {
            kind: def.kind,
            mode_byte: def.mode_byte,
            life,
            age: 0,
            group3_cap,
            group3_fade,
            groups,
        }
    }

    /// One 16 ms tick. Returns false when the particle is over.
    pub fn turn(&mut self, mode: u32) -> bool {
        if self.age >= self.life {
            return false;
        }
        if self.kind == 30 || self.kind == 144 || self.kind == 139 {
            self.turn_pulse();
        } else if self.kind == 149 {
            self.turn_bubble();
        } else {
            self.turn_ring(mode);
        }
        self.age += 1;
        true
    }

    /// 0x695FC0 / 0x695A80.
    fn turn_ring(&mut self, mode: u32) {
        let (life, cap3, fade3) = (self.life, self.group3_cap, self.group3_fade);
        for (index, group) in self.groups.iter_mut().enumerate() {
            if !group.enabled || (mode == 3 && index < 3) {
                continue;
            }
            group.tick += 1;
            if index < 3 {
                group.phase += index as i32 + 3;
            }
            if group.phase >= 360 {
                group.phase -= 360;
            }
            if group.tick >= life - 40 {
                group.alpha = (group.alpha - if index < 3 { 5 } else { fade3 }).max(0);
            } else if group.tick < 20 {
                group.alpha += if index < 3 { 10 } else { 8 };
                group.alpha = group.alpha.min(if index < 3 { 180 } else { cap3 });
            }
            for sample in 0..21 {
                if group.clamped[sample] {
                    continue;
                }
                let base = group.amplitude * sine(sample as i32 * 9);
                if group.tick <= 90 {
                    group.heights[sample] = base * sine(group.tick);
                }
                if group.heights[sample] > base {
                    group.heights[sample] = base;
                    group.clamped[sample] = true;
                }
                if group.heights[sample] < 0.0 {
                    group.heights[sample] = 0.0;
                }
            }
            // Type 25 group 3 breathes once it has reached its height (0x695A80).
            if self.kind == 25 && index == 3 {
                for sample in 0..21 {
                    if group.clamped[sample] {
                        let base = group.amplitude * sine(sample as i32 * 9);
                        group.heights[sample] = base * 0.55 + base * 0.45 * sine(group.tick.rem_euclid(360));
                        if group.heights[sample] < 0.0 {
                            group.heights[sample] = 0.0;
                        }
                    }
                }
            }
        }
    }

    /// 0x69D740.
    /// 0x6C6D40: the bubble ring (type 149): the phase advances 3 degrees per tick, the alpha rises 3 per tick up to 100 during the
    /// first 30 ticks and falls 2 per tick in the last 46; the heights are those of the pulse.
    fn turn_bubble(&mut self) {
        let life = self.life;
        for (index, group) in self.groups.iter_mut().enumerate() {
            group.tick += 1;
            if group.tick <= 0 {
                continue;
            }
            group.phase += 3;
            if group.phase >= 360 {
                group.phase -= 360;
            }
            if group.tick < 30 {
                group.alpha = (group.alpha + 3).min(100);
            }
            if group.tick > life - 46 {
                group.alpha = (group.alpha - 2).max(0);
            }
            let offset = match index {
                0 => group.tick,
                1 => group.tick + 90,
                2 => (group.tick + 90) * 2,
                _ => (group.tick + 135) * 2,
            };
            let rem = offset.rem_euclid(360);
            for sample in 0..21 {
                group.heights[sample] = group.amplitude + group.amplitude * sine(sample as i32 * 9) * 0.3 * sine(rem);
            }
        }
    }

    fn turn_pulse(&mut self) {
        let (life, restart_tilt, step) = if self.mode_byte == 22 { (self.life, 0x40, 5) } else { (self.life, 0x4A, 10) };
        for (index, group) in self.groups.iter_mut().enumerate() {
            group.tick += 1;
            if group.tick <= 0 {
                continue;
            }
            group.radius += 0.07;
            group.tilt -= 1;
            if group.tilt < 10 {
                group.tilt = 10;
                group.alpha = 0;
            }
            if group.radius >= 4.0 {
                group.alpha -= 3;
                if group.alpha <= 0 {
                    group.alpha = 0;
                    if group.tick < life - 30 {
                        group.radius = 3.37;
                        group.tilt = restart_tilt;
                    }
                }
            } else {
                group.alpha += step;
            }
            let offset = match index {
                0 => group.tick,
                1 => group.tick + 90,
                2 => (group.tick + 90) * 2,
                _ => (group.tick + 135) * 2,
            };
            let rem = offset.rem_euclid(360);
            for sample in 0..21 {
                group.heights[sample] = group.amplitude + group.amplitude * sine(sample as i32 * 9) * 0.3 * sine(rem);
            }
        }
    }

    /// 0x6A9210: the quads of the current state.
    pub fn quads(&self) -> Vec<RingQuad> {
        let mut quads = Vec::new();
        for group in self.groups.iter().filter(|group| group.enabled && group.extent > 0 && group.alpha > 0) {
            let stride = group.extent / 20;
            if stride <= 0 {
                continue;
            }
            let mut previous = [[0.0f32; 3]; 2];
            // The exe steps the arc until it passes the extent while the sample index stops at 20 (0x6A9210), so an arc of 315
            // degrees draws its last segment twice.
            let (mut step, mut sample) = (0, 0usize);
            while step <= group.extent {
                let mut angle = (group.phase + step) % 360;
                if group.extent == 360 && sample == 20 {
                    angle = group.phase;
                }
                let (cos, sin) = (cosine(angle), sine(angle));
                // 0x6CB3BE: the bubble ring breathes with the sine of its phase.
                let radius = if self.kind == 149 { group.radius + sine(group.phase) } else { group.radius };
                let (base_x, base_z) = (radius * cos, radius * sin);
                let extrusion = cosine(group.tilt) * group.heights[sample];
                let height = sine(group.tilt) * group.heights[sample];
                let current = [[base_x, 0.0, base_z], [extrusion * cos + base_x, height, extrusion * sin + base_z]];
                if sample > 0 {
                    let segment = (sample - 1) as f32;
                    let (u0, u1) = (segment / 21.0, (segment + 1.0) / 21.0);
                    quads.push(RingQuad {
                        positions: [previous[0], current[0], current[1], previous[1]],
                        uv: [[u0, 1.0], [u1, 1.0], [u1, 0.0], [u0, 0.0]],
                        alpha: group.alpha,
                        tick: group.tick,
                    });
                }
                previous = current;
                sample = (sample + 1).min(20);
                step += stride;
            }
        }
        quads
    }

    #[cfg(test)]
    pub fn alphas(&self) -> [i32; 4] {
        std::array::from_fn(|index| self.groups[index].alpha)
    }
}

/// One of the two EF_LOCKON particles (type 15, 0x698930).
#[derive(Clone, Debug)]
pub struct LockOn {
    pub tick: u32,
    pub angle: f32,
    pub half: f32,
    size_delta: f32,
    pub rgb: [i32; 3],
    hold: u32,
}

impl LockOn {
    pub fn new(def: &LockOnDef, angle: f32) -> Self {
        Self {
            tick: 0,
            angle,
            half: def.half_size,
            size_delta: -1.0,
            rgb: [def.rgb.0, def.rgb.1, def.rgb.2],
            hold: 0,
        }
    }

    pub fn step(&mut self, def: &LockOnDef) {
        if self.tick == def.shrink_until_age {
            self.size_delta = 0.0;
            self.half = def.small_half_size;
        }
        self.half += self.size_delta;
        self.angle += def.yaw_step;
        // 0x69913A: the green and blue channels fall 15 per tick, wrap at 254 and rest 20 ticks there.
        let advance = if self.rgb.contains(&254) {
            self.hold += 1;
            if self.hold == 20 {
                self.hold = 0;
                true
            } else {
                false
            }
        } else {
            true
        };
        if advance {
            self.rgb[1] -= 15;
            self.rgb[2] -= 15;
        }
        for channel in &mut self.rgb {
            if *channel > 254 {
                *channel = 0;
            } else if *channel < 0 {
                *channel = 254;
            }
        }
        self.tick += 1;
    }

    /// The middle of the drawn quad (mean of its corners), relative to the particle position: the lock-on spins in place.
    #[cfg_attr(not(any(feature = "mcp", test)), allow(dead_code))]
    pub fn centre(&self, def: &LockOnDef) -> [f32; 3] {
        let corners = self.corners(def);
        [0, 1, 2].map(|axis| corners.iter().map(|corner| corner[axis]).sum::<f32>() / 4.0)
    }

    /// The quad on the ground plane: roll 90, yaw trunc(angle). Corner order for the texture coordinates (0,0) (1,0) (0,1) (1,1).
    pub fn corners(&self, def: &LockOnDef) -> [[f32; 3]; 4] {
        let yaw = self.angle as i32;
        let (sy, cy) = (sine(yaw), cosine(yaw));
        let roll = def.roll as i32;
        let (sr, cr) = (sine(roll), cosine(roll));
        let row2 = [-sr * cy, cr, sr * sy];
        let row3 = [sy, 0.0, cy];
        let (w, h) = (self.half, self.half);
        [(-h, w), (-h, -w), (h, w), (h, -w)].map(|(y, z)| [row2[0] * y + row3[0] * z, -(row2[1] * y + row3[1] * z), row2[2] * y + row3[2] * z])
    }
}

/// The point, in cells from the first cell of the (cells x cells) area, that the scope texture spins about: the centre of the area.
/// An integer half (`cells / 2`) puts it half a cell off for odd sizes, so the circle orbits the target instead of spinning on it.
pub fn scope_pivot(cells: i32) -> f32 {
    cells as f32 / 2.0
}

/// The ground scope texture coordinates of the corner (a, b) in cell units (0x8A00A0).
pub fn scope_uv(angle: f32, cells: i32, a: f32, b: f32) -> [f32; 2] {
    let (s, c) = (angle.sin(), angle.cos());
    let h = scope_pivot(cells);
    let n = cells as f32;
    [(b * s + a * c + h) / n, (b * c - a * s + h) / n]
}

/// Where the texture centre lies, as a cell offset from the area centre (the inverse of `scope_uv`): (0, 0) at every angle.
pub fn scope_texture_centre(angle: f32, cells: i32) -> [f32; 2] {
    let (s, c) = (angle.sin(), angle.cos());
    let p = 0.5 * cells as f32 - scope_pivot(cells);
    [p * c - p * s, p * s + p * c]
}

/// 0x6A5D10: the alpha of a screen particle. `alpha` rises by `rate` per tick up to `max`; at the tick `fade_start` the rate becomes
/// -(alpha / (life - tick)) so it reaches 0 at the end. The particle lives until its age is past `life` (0x693EEB).
#[derive(Clone, Debug)]
pub struct Envelope {
    pub age: i32,
    pub life: i32,
    fade_start: i32,
    pub alpha: f32,
    rate: f32,
    max: f32,
}

impl Envelope {
    pub fn new(life: i32, fade_start: i32, rate: f32, max: f32) -> Self {
        Self {
            age: 0,
            life,
            fade_start,
            alpha: 0.0,
            rate,
            max,
        }
    }

    /// Runs the alpha part of one tick, then ages. Returns false when the particle is over.
    fn tick(&mut self) -> bool {
        if self.age == self.fade_start && self.life > self.age {
            self.rate = -(self.alpha / (self.life - self.age) as f32);
        }
        self.alpha = (self.alpha + self.rate).max(0.0).min(self.max);
        self.age += 1;
        self.age <= self.life
    }
}

/// `(rand % modulus + add) / divisor` of 0x6D8C9B.
pub fn roll(spec: (u32, u32, f32), random: u32) -> f32 {
    ((random % spec.0.max(1)) as f32 + spec.1 as f32) / spec.2
}

/// The disc of EF_BASH (type 4): fixed size, only the alpha moves.
#[derive(Clone, Debug)]
pub struct Disc {
    pub envelope: Envelope,
}

impl Disc {
    pub fn new(def: &DiscDef) -> Self {
        Self {
            envelope: Envelope::new(def.life, def.fade_start, def.rate, def.max_alpha),
        }
    }

    pub fn tick(&mut self) -> bool {
        self.envelope.tick()
    }

    /// 0x6A6090: `segments` quads (top left, top right, bottom left, bottom right in pixels, y down) with their texture coordinates.
    pub fn quads(&self, def: &DiscDef) -> Vec<([[f32; 2]; 4], [[f32; 2]; 4])> {
        let point = |degree: f32, radius: f32| [radius * sine(degree as i32), -radius * cosine(degree as i32)];
        let mut quads = Vec::new();
        let mut u = 0.0_f32;
        for segment in 0..def.segments {
            let (a0, a1) = (segment as f32 * def.step, (segment + 1) as f32 * def.step);
            let (inner0, inner1) = (point(a0, def.inner), point(a1, def.inner));
            let (outer0, outer1) = (point(a0, def.radius), point(a1, def.radius));
            let next = u + def.u_step;
            quads.push(([inner0, inner1, outer0, outer1], [[u, 1.0], [next, 1.0], [u, 0.0], [next, 0.0]]));
            // 0x6A6382: the texture coordinate wraps back to 0 once it reaches 1.
            u = if next < 1.0 { next } else { 0.0 };
        }
        quads
    }
}

/// One ray of EF_BASH (type 3, update 0x68E803): a thin triangle that grows and spins.
#[derive(Clone, Debug)]
pub struct Ray {
    pub envelope: Envelope,
    angle: f32,
    half_width: f32,
    spin: f32,
    spin_decay: f32,
    pub length: f32,
    growth: f32,
}

impl Ray {
    /// `random` are the five rolls of the ray: angle, half width, spin, length, growth.
    pub fn new(def: &RayDef, random: [u32; 5]) -> Self {
        let spin = roll(def.spin, random[2]);
        Self {
            envelope: Envelope::new(def.life, def.fade_start, def.rate, def.max_alpha),
            angle: roll(def.angle, random[0]),
            half_width: roll(def.half_width, random[1]),
            spin,
            // 0x33C = (spin / life) / spin_decay
            spin_decay: spin / def.life as f32 / def.spin_decay,
            length: roll(def.length, random[3]),
            growth: roll(def.growth, random[4]),
        }
    }

    pub fn tick(&mut self) -> bool {
        self.spin += self.spin_decay;
        self.angle += self.spin;
        self.length += self.growth;
        self.envelope.tick()
    }

    /// 0x6A63D0 / 0x6ADE48: the two far corners (pixels from the centre, y down); the exe truncates the angles to whole degrees.
    pub fn corners(&self) -> [[f32; 2]; 2] {
        let point = |degree: f32| [self.length * sine(degree as i32), -self.length * cosine(degree as i32)];
        [point(self.angle - self.half_width), point(self.angle + self.half_width)]
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::combat::cast_effect::table::table;

    fn ring(id: u32, which: usize, life: i32) -> Ring {
        let table = table();
        let def = table.effects.iter().filter(|def| def.id == id).nth(which).unwrap();
        Ring::new(table, def, life)
    }

    #[test]
    fn ring_group_clock_and_alpha_caps() {
        // The oracle of the decoded type 23: after the first tick group 3 is capped at 60, the other groups rise by 10.
        let mut ring = ring(55, 0, 100);
        assert!(ring.turn(1));
        assert_eq!(ring.alphas(), [180, 180, 180, 60]);
        for _ in 1..60 {
            ring.turn(1);
        }
        assert_eq!(ring.alphas()[3], 58);
        for _ in 60..100 {
            ring.turn(1);
        }
        assert_eq!(ring.alphas()[3], 0);
        assert!(!ring.turn(1));
    }

    #[test]
    fn ring_quads_cover_the_full_arc() {
        let mut ring = ring(55, 0, 100);
        ring.turn(1);
        // Three arcs of 315 degrees draw 21 quads (the last segment twice), the full circle 20: 83 like the decoded type 23.
        assert_eq!(ring.quads().len(), 83);
    }

    #[test]
    fn pulse_restarts_after_fading_out() {
        let mut pulse = ring(12, 0, 100);
        let first = pulse.alphas();
        assert_eq!(first, [180, 135, 90, 45]);
        for _ in 0..70 {
            pulse.turn(8);
        }
        // Group 0 faded to nothing (radius >= 4 and alpha <= 0) and restarted at radius 3.37.
        assert!(pulse.alphas()[0] < 180);
        assert!(pulse.alphas()[0] >= 0);
    }

    #[test]
    fn lock_on_matches_the_decoded_particle() {
        let def = &table().lock_on;
        let mut particles = [LockOn::new(def, def.yaw[0]), LockOn::new(def, def.yaw[1])];
        for _ in 0..20 {
            for particle in &mut particles {
                particle.step(def);
            }
        }
        assert_eq!((particles[0].half, particles[0].angle), (10.0, 90.0));
        assert_eq!(particles[1].angle, 135.0);
        let mut single = LockOn::new(def, 0.0);
        single.step(def);
        assert_eq!(single.rgb, [250, 135, 135]);
        for _ in 1..10 {
            single.step(def);
        }
        assert_eq!(single.rgb, [250, 0, 0]);
        single.step(def);
        assert_eq!(single.rgb, [250, 254, 254]);
        let points = LockOn::new(def, 0.0).corners(def);
        assert_eq!(points.map(|v| [v[0], v[2]]), [[30.0, 30.0], [30.0, -30.0], [-30.0, 30.0], [-30.0, -30.0]]);
    }

    #[test]
    fn bash_rays_and_disc_follow_the_alpha_envelope() {
        let table = table();
        let mut disc = Disc::new(&table.bash.disc);
        let mut alpha = Vec::new();
        while disc.tick() {
            alpha.push(disc.envelope.alpha);
        }
        // Rises 28.3 per tick to 170, fades from tick 30; the update of age 40 ends the particle (0x693EEB), so 40 frames are drawn.
        assert_eq!(alpha.len(), 40);
        assert!((alpha[0] - 28.333334).abs() < 0.01 && alpha[10] == 170.0 && alpha[29] == 170.0);
        assert!(alpha[39] < 20.0 && alpha[35] < alpha[30]);
        assert_eq!(disc.quads(&table.bash.disc).len(), 10);
        // A ray: the rolls decide the angle, width, spin, length and growth; it grows every tick.
        let mut ray = Ray::new(&table.bash.ray, [100, 0, 0, 0, 0]);
        let length = ray.length;
        ray.tick();
        assert!(ray.length > length && ray.envelope.alpha == 20.0);
        let [a, b] = ray.corners();
        assert!(a != b);
    }

    #[test]
    fn scope_uv_is_centred_at_zero_angle() {
        // Corner (a, b) is measured from the centre of the area (cell index - cells / 2): the centre maps to the middle of the texture.
        assert_eq!(scope_uv(0.0, 5, 0.0, 0.0), [0.5, 0.5]);
        assert_eq!(scope_uv(0.0, 5, -2.5, -2.5), [0.0, 0.0]);
    }

    #[test]
    fn lock_on_centre_stays_on_the_target_while_spinning() {
        let def = &table().lock_on;
        let mut particle = LockOn::new(def, def.yaw[0]);
        for _ in 0..80 {
            let centre = particle.centre(def);
            assert!(centre[0].abs() < 1e-3 && centre[2].abs() < 1e-3 && centre[1].abs() < 1e-3, "lock-on centre {centre:?} at angle {}", particle.angle);
            particle.step(def);
        }
    }

    #[test]
    fn scope_centre_stays_fixed_while_spinning() {
        // The circle spins in place: the area centre keeps the texture centre at every angle, odd and even sizes; the corners stay on a circle.
        for cells in [1, 2, 3, 4, 5, 6, 7, 9, 12] {
            for step in 0..64 {
                let angle = step as f32 * 0.37;
                let [u, v] = scope_uv(angle, cells, 0.0, 0.0);
                assert!((u - 0.5).abs() < 1e-5 && (v - 0.5).abs() < 1e-5, "cells {cells} angle {angle}: centre moved to ({u}, {v})");
                let c = scope_pivot(cells);
                let [cu, cv] = scope_uv(angle, cells, c, c);
                let radius = ((cu - 0.5).powi(2) + (cv - 0.5).powi(2)).sqrt();
                assert!((radius - 0.5 * 2f32.sqrt()).abs() < 1e-4, "cells {cells} angle {angle}: corner radius {radius}");
            }
        }
    }
}
