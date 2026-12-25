//! ENHANCED STAND-INS, NOT EXE PARITY. These are new visuals for the registry classes whose exe renderers are not decoded:
//! 1555 CEvilLandEffect, 1080 CCloudKillEffect, 1088 CRectUpEffect and 1276 CSevereRainStorm.
//! They follow the user's rule "effects: function first, visuals may enhance". Launch timing, owner, position, item, the
//! retry and the wav stay exe-exact (skill_units.ron, old_effects/units.rs). Area and life stay server-exact:
//! - the zone covers the cells the server unit damages, `unit->range` around its cell (rAthena skill.cpp:12457);
//! - the zone lives from the unit's appear until its removal. Every stand-in is tagged with its server unit, owner-0
//!   launches included, so `remove_unit` ends it (the exe effect of an owner-0 launch has its own, undecoded, life).
//! Only the picture is new. It is built on the existing hosts from the textures the exe names: a ground zone of ground
//! quads drawn under the sprites, so a player standing in it stays visible, an edge band on the outer edge of the damage
//! area, and particle emitters.
//! The rows are `standins` in `data\korangar\exe\registry_classes.ron`. The exe decode stays a later parity item
//! (`work\phase2\exe-facts\old-effects.md` section 15). They are not enhanced_effects.ron rows: a stand-in is the only image
//! of its id, so the "Enhanced effects" switch does not turn it off.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use cgmath::Point3;
use serde::Deserialize;

use crate::graphics::{Color, Texture};
use crate::renderer::EffectRenderer;
use crate::world::{Camera, ENHANCED_PARTICLES, EffectBase, EmitterLabel, EmitterParams, Entity, ParticleEmitter, PointLightManager};

/// World units per ground cell.
const CELL: f32 = 5.0;
/// Height of the zone over the launch point, so it does not z-fight the ground.
// ponytail: one flat plane at the launch height; per-corner terrain heights if a stand-in lands on a slope
const ZONE_LIFT: f32 = 0.15;
const PER_EMITTER_CAP: usize = 256;

#[derive(Debug, Clone, Deserialize)]
pub struct Rim {
    /// Below `data\texture`. The texture's bottom row (v = 1) lies on the outer edge.
    pub texture: String,
    pub color: (u8, u8, u8, u8),
    /// Band width in world units.
    pub width: f32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Zone {
    /// Below `data\texture`. The whole texture is stretched over the zone.
    pub texture: String,
    /// N x N cells: cells -N/2 .. N - N/2 - 1 around the launch cell (the cell order of the exe's 0x94BE50 loop).
    pub cells: u32,
    /// N = the launch `item` + 1 (= 2 * unit range + 1) when the launch carries one (Evil Land: item = 2 * range, 0x89DEE1).
    #[serde(default)]
    pub cells_from_item: bool,
    /// The touching zones of one id (the units of one cast) draw as one area: one fill and one outer edge.
    #[serde(default)]
    pub merge: bool,
    pub color: (u8, u8, u8, u8),
    #[serde(default)]
    pub rim: Option<Rim>,
}

impl Zone {
    /// The zone side in cells for a launch `item` (-1 = none).
    pub fn cells_for(&self, item: i32) -> u32 {
        match self.cells_from_item && item > 0 {
            true => item as u32 + 1,
            false => self.cells,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct StandInEmitter {
    /// Below `data\texture`.
    #[serde(default)]
    pub textures: Vec<String>,
    /// Below `data\sprite`. The frames are used as textures when `textures` is empty.
    #[serde(default)]
    pub sprites: Vec<String>,
    /// Emitting steps (16 ms) of one run. The emitter starts again for as long as the stand-in lives.
    pub steps: u32,
    pub params: EmitterParams,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StandInDef {
    pub id: u32,
    #[serde(default)]
    pub zone: Option<Zone>,
    #[serde(default)]
    pub emitters: Vec<StandInEmitter>,
    /// Own life in ms. None: until the server unit's removal ends it.
    #[serde(default)]
    pub life_ms: Option<u32>,
    /// Zone fade in, and fade out before `life_ms`.
    #[serde(default)]
    pub fade_ms: u32,
}

/// (x0, z0, x1, z1) in world units.
type Rect = [f32; 4];

impl StandInDef {
    /// The rectangle of `cells` x `cells` cells around `base` (the launch cell centre).
    pub fn zone_area(cells: u32, base: Point3<f32>) -> Rect {
        let low = CELL * 0.5 + (cells / 2) as f32 * CELL;
        let (x, z) = (base.x - low, base.z - low);
        [x, z, x + cells as f32 * CELL, z + cells as f32 * CELL]
    }

    /// Zone alpha factor at `age_ms`.
    pub fn fade(&self, age_ms: f32) -> f32 {
        if self.fade_ms == 0 {
            return 1.0;
        }
        let fade = self.fade_ms as f32;
        let fade_in = age_ms / fade;
        let fade_out = self.life_ms.map_or(1.0, |life| (life as f32 - age_ms) / fade);
        fade_in.min(fade_out).clamp(0.0, 1.0)
    }
}

/// Live merged zones: (id, serial, rect).
static MERGED: Mutex<Vec<(u32, u64, Rect)>> = Mutex::new(Vec::new());
static SERIAL: AtomicU64 = AtomicU64::new(1);

fn touches(a: &Rect, b: &Rect) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

/// The area `serial` draws: the bounding box of the zones of its id that touch it (transitively), when `serial` is the oldest
/// of them; None when another member draws it.
// ponytail: O(n^2) over the live merged zones and a bounding box; exact for one cast's square layout, an L-shaped overlap of
// two casts would be over-covered
fn merged_area(list: &[(u32, u64, Rect)], id: u32, serial: u64) -> Option<Rect> {
    let start = list.iter().position(|entry| entry.0 == id && entry.1 == serial)?;
    let mut group = vec![start];
    let mut next = 0;
    while next < group.len() {
        let rect = list[group[next]].2;
        for (index, entry) in list.iter().enumerate() {
            if entry.0 == id && !group.contains(&index) && touches(&rect, &entry.2) {
                group.push(index);
            }
        }
        next += 1;
    }
    if group.iter().any(|&index| list[index].1 < serial) {
        return None;
    }
    Some(group.iter().fold(list[start].2, |area, &index| {
        let rect = list[index].2;
        [area[0].min(rect[0]), area[1].min(rect[1]), area[2].max(rect[2]), area[3].max(rect[3])]
    }))
}

/// The loaded textures of one emitter row (sprite frames flagged).
pub struct EmitterTextures {
    pub textures: Vec<Arc<Texture>>,
    pub sprite_frames: bool,
}

pub struct StandInEffect {
    def: StandInDef,
    base: Point3<f32>,
    rect: Option<Rect>,
    serial: u64,
    zone: Option<(Arc<Texture>, Option<Arc<Texture>>)>,
    textures: Vec<EmitterTextures>,
    emitters: Vec<Option<ParticleEmitter>>,
    age_ms: f32,
    deleted: bool,
}

impl StandInEffect {
    /// `item`: the launch's third argument (-1 = none); `zone`: the zone and rim textures; `textures`: one entry per
    /// `def.emitters` row.
    pub fn new(def: StandInDef, base: Point3<f32>, item: i32, zone: Option<(Arc<Texture>, Option<Arc<Texture>>)>, textures: Vec<EmitterTextures>) -> Self {
        let rect = def.zone.as_ref().map(|zone| StandInDef::zone_area(zone.cells_for(item), base));
        let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
        if let (Some(rect), true) = (rect, def.zone.as_ref().is_some_and(|zone| zone.merge))
            && let Ok(mut list) = MERGED.lock()
        {
            list.push((def.id, serial, rect));
        }
        let mut this = Self { emitters: Vec::new(), def, base, rect, serial, zone, textures, age_ms: 0.0, deleted: false };
        this.emitters = (0..this.def.emitters.len()).map(|index| this.emitter(index)).collect();
        this
    }

    fn emitter(&self, index: usize) -> Option<ParticleEmitter> {
        let row = &self.def.emitters[index];
        let textures = self.textures.get(index).filter(|loaded| !loaded.textures.is_empty())?;
        let label = EmitterLabel {
            effect_id: self.def.id,
            preset: format!("standin:{}", self.def.id),
            sprites: row.sprites.clone(),
            ..EmitterLabel::default()
        };
        let emitter = ParticleEmitter::new(row.params.clone(), textures.textures.clone(), None, self.base, row.steps, PER_EMITTER_CAP, &ENHANCED_PARTICLES, label);
        Some(if textures.sprite_frames { emitter.with_sprite_frames() } else { emitter })
    }

    fn alive(&self) -> bool {
        !self.deleted && self.def.life_ms.is_none_or(|life| self.age_ms < life as f32)
    }

    /// The area this effect draws: its own zone, or for a merged zone the group's area when it is the group's oldest member.
    fn drawn_area(&self) -> Option<Rect> {
        let rect = self.rect?;
        match self.def.zone.as_ref().is_some_and(|zone| zone.merge) {
            true => MERGED.lock().ok().and_then(|list| merged_area(&list, self.def.id, self.serial)),
            false => Some(rect),
        }
    }

    fn render_zone(&self, renderer: &mut EffectRenderer) {
        let (Some(zone), Some((fill, rim_texture)), Some([x, z, x1, z1])) = (&self.def.zone, &self.zone, self.drawn_area()) else { return };
        let fade = self.def.fade(self.age_ms);
        let color = |(r, g, b, a): (u8, u8, u8, u8)| Color::rgba_u8(r, g, b, (f32::from(a) * fade) as u8);
        let y = self.base.y + ZONE_LIFT;
        let point = |px: f32, pz: f32| Point3::new(px, y, pz);
        renderer.render_ground_quad([point(x, z1), point(x1, z1), point(x, z), point(x1, z)], fill, color(zone.color));
        if let (Some(rim), Some(texture)) = (&zone.rim, rim_texture) {
            let w = rim.width.clamp(0.0, (x1 - x).min(z1 - z) * 0.5);
            let rim_color = color(rim.color);
            // [inner a, inner b, outer a, outer b]: v = 1 (bottom row) on the outer edge
            for corners in [
                [point(x + w, z1 - w), point(x1 - w, z1 - w), point(x, z1), point(x1, z1)],
                [point(x + w, z + w), point(x1 - w, z + w), point(x, z), point(x1, z)],
                [point(x + w, z + w), point(x + w, z1 - w), point(x, z), point(x, z1)],
                [point(x1 - w, z + w), point(x1 - w, z1 - w), point(x1, z), point(x1, z1)],
            ] {
                renderer.render_ground_quad(corners, texture, rim_color);
            }
        }
    }
}

impl Drop for StandInEffect {
    fn drop(&mut self) {
        if let Ok(mut list) = MERGED.lock() {
            list.retain(|entry| entry.1 != self.serial);
        }
    }
}

impl EffectBase for StandInEffect {
    fn update(&mut self, entities: &[Entity], delta_time: f32) -> bool {
        if delta_time.is_finite() && delta_time > 0.0 {
            self.age_ms += delta_time * 1000.0;
        }
        if !self.alive() {
            return false;
        }
        for index in 0..self.emitters.len() {
            let running = self.emitters[index].as_mut().is_some_and(|emitter| emitter.update(entities, delta_time));
            if !running {
                self.emitters[index] = self.emitter(index);
            }
        }
        true
    }

    fn mark_for_deletion(&mut self) {
        self.deleted = true;
    }

    /// `zone`: this unit's damage area (x0, z0, x1, z1); `drawn`: the area it draws (a merged group's area, or null when another
    /// member of the group draws it).
    #[cfg(feature = "mcp")]
    fn mcp_cast(&self) -> Option<serde_json::Value> {
        Some(serde_json::json!({
            "kind": "standin", "enhanced_stand_in": true, "effect_id": self.def.id, "age_ms": self.age_ms,
            "position": [self.base.x, self.base.y, self.base.z], "zone": self.rect, "drawn": self.drawn_area(),
            "emitters": self.emitters.iter().flatten().count(),
        }))
    }

    fn register_point_lights(&self, _: &mut PointLightManager, _: &dyn Camera) {}

    fn render(&self, renderer: &mut EffectRenderer, camera: &dyn Camera) {
        if !self.alive() {
            return;
        }
        self.render_zone(renderer);
        for emitter in self.emitters.iter().flatten() {
            emitter.render(renderer, camera);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(id: u32) -> StandInDef {
        super::super::ribbon::original().standins.into_iter().find(|row| row.id == id).expect("stand-in row")
    }

    fn run(effect: &mut StandInEffect, ms: u32) -> bool {
        let mut alive = true;
        for _ in 0..ms / 16 {
            alive = effect.update(&[], 0.016);
        }
        alive
    }

    #[test]
    fn every_pending_class_has_a_stand_in_with_a_readable_zone() {
        for id in [1555, 1080, 1088, 1276] {
            let def = def(id);
            let zone = def.zone.as_ref().expect("zone");
            assert!(zone.cells > 0 && zone.color.3 > 0, "{id}: a visible zone");
            assert!(zone.rim.as_ref().is_some_and(|rim| rim.width > 0.0 && rim.color.3 > 0), "{id}: an edge band");
            // the flat emitters stay under the sprites like the zone (exe ground depth rule)
            assert!(def.emitters.iter().all(|row| !row.params.flat || row.params.flat_depth), "{id}");
        }
        assert!(!def(1276).emitters.is_empty() && !def(1080).emitters.is_empty() && !def(1088).emitters.is_empty());
    }

    #[test]
    fn zone_sizes_are_the_server_damage_areas() {
        // rAthena unit range r damages (2r + 1)^2 cells around the unit cell (skill.cpp:12457)
        let cells = |id: u32, item: i32| def(id).zone.expect("zone").cells_for(item);
        assert_eq!(cells(1080, -1), 7, "SO_CLOUD_KILL Unit Range 3");
        assert_eq!(cells(1276, -1), 11, "WM_SEVERE_RAINSTORM Unit Range 5");
        assert_eq!(cells(1088, -1), 3, "EL_POWER_OF_GAIA Layout 1");
        // NPC_EVILLAND: item = 2 * Unit Range Size (5 at lv 1-9, 13 at lv 10)
        assert_eq!(cells(1555, 10), 11);
        assert_eq!(cells(1555, 26), 27);
    }

    #[test]
    fn zone_cells_centre_on_the_launch_cell() {
        let base = Point3::new(1287.5, 0.0, 1222.5);
        assert_eq!(StandInDef::zone_area(1, base), [1285.0, 1220.0, 1290.0, 1225.0]);
        assert_eq!(StandInDef::zone_area(7, base), [1270.0, 1205.0, 1305.0, 1240.0]);
        // even: cells -N/2 .. N/2 - 1 (0x94BE50)
        assert_eq!(StandInDef::zone_area(4, base), [1275.0, 1210.0, 1295.0, 1230.0]);
    }

    #[test]
    fn evil_land_units_draw_one_area_with_one_outer_edge() {
        // nine units of one cast (Layout 1, 3 x 3 cells around 100, 100), item 10: the union is 13 x 13 cells
        let mut list = Vec::new();
        let mut serial = 100;
        for dx in -1..=1 {
            for dz in -1..=1 {
                let base = Point3::new(100.0 * 5.0 + 2.5 + dx as f32 * 5.0, 0.0, 100.0 * 5.0 + 2.5 + dz as f32 * 5.0);
                list.push((1555, serial, StandInDef::zone_area(def(1555).zone.expect("zone").cells_for(10), base)));
                serial += 1;
            }
        }
        let area = merged_area(&list, 1555, 100).expect("the oldest unit draws");
        assert_eq!(((area[2] - area[0]) / CELL, (area[3] - area[1]) / CELL), (13.0, 13.0));
        assert!((101..109).all(|serial| merged_area(&list, 1555, serial).is_none()), "the others draw nothing");
        // the oldest leaves: the next one draws the rest
        list.remove(0);
        assert!(merged_area(&list, 1555, 101).is_some());
        // another id never merges
        assert!(merged_area(&list, 1080, 101).is_none());
    }

    #[test]
    fn every_stand_in_lives_until_its_server_unit_goes() {
        for id in [1555, 1080, 1088, 1276] {
            let mut effect = StandInEffect::new(def(id), Point3::new(0.0, 0.0, 0.0), -1, None, Vec::new());
            assert!(effect.def.life_ms.is_none(), "{id}: no own life");
            assert!(run(&mut effect, 60_000), "{id}");
            effect.mark_for_deletion();
            assert!(!effect.update(&[], 0.016), "{id}: the unit removal ends it");
        }
    }

    #[test]
    fn zone_fades_in_and_out() {
        let def = StandInDef { id: 1, zone: None, emitters: Vec::new(), life_ms: Some(1000), fade_ms: 200 };
        assert_eq!(def.fade(0.0), 0.0);
        assert_eq!(def.fade(100.0), 0.5);
        assert_eq!(def.fade(500.0), 1.0);
        assert_eq!(def.fade(900.0), 0.5);
        assert_eq!(def.fade(1200.0), 0.0);
        let forever = StandInDef { life_ms: None, ..def };
        assert_eq!(forever.fade(1e9), 1.0);
    }
}
