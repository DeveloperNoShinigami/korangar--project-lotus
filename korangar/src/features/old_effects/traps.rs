//! Trap models and trap trigger effects (w3-e3-6-traps; kro_c1.exe 2022, facts: work\phase2\exe-facts\old-effects.md section 10).
//!
//! * Unit appears (CSkill message 0x2D, SendMsg 0x8A18F0): the trap cases call 0x8A39A0 with the model name of 0x89B890 (unit id ->
//!   `외부소품\트랩0x.rsm`, `event\3차트랩_*.rsm`, `effect\*\*.rsm2`). 0x8A39A0 loads it through the resource manager (0x5032B0 ->
//!   0x500D00 -> RSM class 0x64AC40 / RSM2 class 0x64ACC0), keeps it in the unit's [+0x3FC], puts it at the unit position
//!   ([+0x10 .. +0x18], no offset, no rotation), scale 1.0 (vt+0x28), and adds it to the world render list (0x65CA20). The unit finish
//!   0x89BA10 / 0x89BA20 takes it out and frees it, so the model lives from unit appear to unit disappear.
//! * The trap fires when the server changes the look of the unit to "used trap" (0x8C): `clif_changetraplook` sends the base look
//!   (0x01D7 type 0). CSkill message 0x2F (0x8A1CBA) stores the new id as the unit's job ([+0x260], 0x75F300), and for job 0x8C the
//!   code at 0x8A1CDD launches the effect stored at unit appear in [+0x404] (new system 0x96ACA0 first, else the old launch
//!   0x74BF80 on the unit), when it is not -1.
//!
//! The registry here is the pure part (unit -> model path / trigger effect / position); the GPU part loads the model through the
//! existing `ModelLoader` into buffers of its own (the map keeps only its own objects in its shared buffers) and emits the
//! `ModelInstruction`s of Korangar's model pass.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use cgmath::Point3;
use ragnarok_formats::transform::Transform;
use ragnarok_packets::EntityId;
use wgpu::{BufferUsages, Device, Queue};

use super::units::UnitDef;
use crate::Camera;
use crate::graphics::{Buffer, ModelBatch, ModelInstruction, ModelVertex, TextureSet};
use crate::loaders::{ModelLoader, TextureLoader, TextureSetBuilder, VideoLoader};
use crate::world::Model;

/// The look (job) id a fired trap gets: 0x8C = UNT_USED_TRAPS (0x8A1CC9 `sub eax, 0x80`, `sub eax, 0xC`).
pub const USED_TRAPS: u32 = 0x8C;

/// One loaded trap model with the GPU buffers of its own.
pub struct TrapModel {
    model: Model,
    vertex_buffer: Arc<Buffer<ModelVertex>>,
    index_buffer: Arc<Buffer<u32>>,
    texture_set: Arc<TextureSet>,
}

/// A skill unit that has a trap model and / or a trigger effect (CSkill [+0x3FC] model, [+0x404] effect, [+0x260] job).
pub struct TrapUnit {
    pub unit_id: u32,
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub model_path: Option<String>,
    pub trigger_effect: Option<u32>,
    pub position: Point3<f32>,
    /// The unit job [+0x260]: the wire unit id, changed by message 0x2F.
    pub job: u32,
    /// The loaded model; `None` when the unit has no model or it could not be loaded (reported, nothing drawn).
    pub model: Option<Arc<TrapModel>>,
    /// Frames in which the model was put into the model pass (live test evidence).
    pub frames_drawn: AtomicU32,
}

/// The trap-bearing skill units by entity id.
#[derive(Default)]
pub struct TrapRegistry {
    units: HashMap<u32, TrapUnit>,
}

impl TrapRegistry {
    /// Message 0x2D: a unit appears. Only units with a trap model or a trigger effect are kept. `model` is the loaded model.
    pub fn appear(&mut self, entity: EntityId, def: &UnitDef, position: Point3<f32>, model: Option<Arc<TrapModel>>) -> Option<&TrapUnit> {
        if def.model.is_none() && def.trigger_effect.is_none() {
            return None;
        }
        let unit = TrapUnit {
            unit_id: def.id,
            model_path: def.model.clone(),
            trigger_effect: def.trigger_effect,
            position,
            job: def.id,
            model,
            frames_drawn: AtomicU32::new(0),
        };
        self.units.insert(entity.0, unit);
        self.units.get(&entity.0)
    }

    /// The unit finish 0x89BA10: the model leaves the render list and is freed.
    pub fn remove(&mut self, entity: EntityId) -> bool {
        self.units.remove(&entity.0).is_some()
    }

    pub fn clear(&mut self) {
        self.units.clear();
    }

    /// Message 0x2F: the unit job changes. Returns the effect to launch (0x8A1CDD: job 0x8C and [+0x404] != -1) and where.
    pub fn look_changed(&mut self, entity: EntityId, job: u32) -> Option<(u32, Point3<f32>)> {
        let unit = self.units.get_mut(&entity.0)?;
        unit.job = job;
        (job == USED_TRAPS).then_some(()).and(unit.trigger_effect).map(|effect| (effect, unit.position))
    }

    pub fn get(&self, entity: EntityId) -> Option<&TrapUnit> {
        self.units.get(&entity.0)
    }

    pub fn iter(&self) -> impl Iterator<Item = (EntityId, &TrapUnit)> {
        self.units.iter().map(|(entity, unit)| (EntityId(*entity), unit))
    }
}

/// Loads trap models and owns the registry of the live trap units (a field of the client).
pub struct TrapModels {
    model_loader: Arc<ModelLoader>,
    texture_loader: Arc<TextureLoader>,
    video_loader: Arc<VideoLoader>,
    device: Device,
    queue: Queue,
    cache: HashMap<String, Option<Arc<TrapModel>>>,
    pub registry: TrapRegistry,
}

impl TrapModels {
    pub fn new(
        model_loader: Arc<ModelLoader>,
        texture_loader: Arc<TextureLoader>,
        video_loader: Arc<VideoLoader>,
        device: Device,
        queue: Queue,
    ) -> Self {
        Self { model_loader, texture_loader, video_loader, device, queue, cache: HashMap::new(), registry: TrapRegistry::default() }
    }

    /// The model of `path` (below `data\model\`, as the exe's resource manager 0x500D00 opens it), loaded once. `None`: it could not
    /// be loaded (the loader has reported it once). The map objects' fallback model of unsupported versions is not substituted.
    pub fn load(&mut self, path: &str) -> Option<Arc<TrapModel>> {
        if let Some(cached) = self.cache.get(path) {
            return cached.clone();
        }
        let mut builder = TextureSetBuilder::new(self.texture_loader.clone(), self.video_loader.clone(), format!("trap {path}"));
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        let loaded = self.model_loader.load(&mut builder, &mut vertices, &mut indices, path, false).ok().map(|model| {
            let vertex_buffer = Arc::new(Buffer::with_data(
                &self.device,
                &self.queue,
                format!("trap {path} vertices"),
                BufferUsages::COPY_DST | BufferUsages::VERTEX,
                &vertices,
            ));
            let index_buffer = Arc::new(Buffer::with_data(
                &self.device,
                &self.queue,
                format!("trap {path} indices"),
                BufferUsages::COPY_DST | BufferUsages::INDEX,
                &indices,
            ));
            // trap textures are plain bitmaps: the videos of the builder are not kept
            let (texture_set, _videos) = builder.build();
            Arc::new(TrapModel { model, vertex_buffer, index_buffer, texture_set: Arc::new(texture_set) })
        });
        self.cache.insert(path.to_owned(), loaded.clone());
        loaded
    }

    /// The world render list (0x65CA20): every live trap model at its unit position, scale 1.0, no rotation.
    pub fn render(&self, instructions: &mut Vec<ModelInstruction>, batches: &mut Vec<ModelBatch>, animation_timer_ms: f32, camera: &dyn Camera) {
        for (_, unit) in self.registry.iter() {
            let Some(model) = unit.model.as_ref() else { continue };
            let offset = instructions.len();
            model.model.render_geometry(instructions, &Transform::position(unit.position), animation_timer_ms, camera);
            let count = instructions.len() - offset;
            if count == 0 {
                continue;
            }
            unit.frames_drawn.fetch_add(1, Ordering::Relaxed);
            batches.push(ModelBatch {
                offset,
                count,
                texture_set: model.texture_set.clone(),
                vertex_buffer: model.vertex_buffer.clone(),
                index_buffer: model.index_buffer.clone(),
            });
        }
    }
}

/// The trigger effect (0x74BF80 on the unit actor) lives on its own: rAthena removes the used trap ~1.5 s after the look
/// change, and only the unit's kept appear effect ends with the unit, so the launch is not tied to the unit.
pub(super) fn trigger_launch() -> super::Launch {
    super::Launch::default()
}

#[cfg(test)]
mod tests {
    use super::super::units::table;
    use super::*;

    fn def(id: u32) -> &'static UnitDef {
        table().unit(id).unwrap_or_else(|| panic!("unit {id:#x}"))
    }

    fn at() -> Point3<f32> {
        Point3::new(10.0, -2.0, 30.0)
    }

    #[test]
    fn trap_units_map_to_the_exe_models() {
        // 0x89B890 (byte table 0x89B9B0, jump table 0x89B960) -> the model name, decoded into skill_units.ron.
        let expect = [
            (0x8F, "외부소품\\트랩03_3.rsm"),
            (0x90, "외부소품\\트랩02.rsm"),
            (0x91, "외부소품\\트랩01.rsm"),
            (0x93, "외부소품\\트랩03.rsm"),
            (0x94, "외부소품\\트랩03_6.rsm"),
            (0x95, "외부소품\\트랩03_4.rsm"),
            (0x96, "외부소품\\트랩03_5.rsm"),
            (0x97, "외부소품\\트랩03_2.rsm"),
            (0x98, "외부소품\\트랩04.rsm"),
            (0x99, "외부소품\\트랩05.rsm"),
            (0xD2, "event\\3차트랩_변화01.rsm"),
            (0xE5, "event\\3차트랩_가시01.rsm"),
            (0x5174, "effect\\deepblindtrap\\deep_trap.rsm2"),
            (0x5177, "effect\\flametrap\\fla_trap.rsm2"),
        ];
        for (id, path) in expect {
            assert_eq!(def(id).model.as_deref(), Some(path), "unit {id:#x}");
        }
        // 23 units carry a model; Venom Dust (0x92), hidden / used traps (0x89, 0x8A, 0x8C) have none.
        assert_eq!(table().units.iter().filter(|unit| unit.model.is_some()).count(), 23);
        for id in [0x92, 0x89, 0x8A, 0x8C] {
            assert!(def(id).model.is_none(), "unit {id:#x}");
        }
    }

    #[test]
    fn a_trap_unit_is_registered_until_it_disappears() {
        let mut registry = TrapRegistry::default();
        let entity = EntityId(77);
        assert!(registry.appear(entity, def(0x91), at(), None).is_some());
        assert_eq!(registry.get(entity).map(|unit| (unit.unit_id, unit.model_path.clone())), Some((0x91, Some("외부소품\\트랩01.rsm".to_owned()))));
        // 0x8A39A0: no offset, no rotation: the model sits at the unit position.
        assert_eq!(registry.get(entity).unwrap().position, at());
        assert!(registry.remove(entity));
        assert!(registry.get(entity).is_none());
        assert!(!registry.remove(entity));
        // A unit with neither a model nor a trigger effect (Safety Wall) is not tracked.
        assert!(registry.appear(EntityId(78), def(0x7E), at(), None).is_none());
    }

    #[test]
    fn the_trigger_effect_launches_on_each_used_trap_look() {
        let mut registry = TrapRegistry::default();
        let entity = EntityId(5);
        // Blast Mine (0x8F): [+0x404] = 106 (EF_BLASTMINEBOMB).
        registry.appear(entity, def(0x8F), at(), None);
        // Another look (not 0x8C) only stores the job.
        assert_eq!(registry.look_changed(entity, 0x91), None);
        assert_eq!(registry.get(entity).unwrap().job, 0x91);
        // 0x8A1CC9 job - 0x80 - 0xC == 0 -> 0x8A1CDD: launch [+0x404] at the unit.
        assert_eq!(registry.look_changed(entity, USED_TRAPS), Some((106, at())));
        // The exe does not de-duplicate: a second 0x8C look launches again.
        assert_eq!(registry.look_changed(entity, USED_TRAPS), Some((106, at())));
        // An unknown entity does nothing.
        assert_eq!(registry.look_changed(EntityId(6), USED_TRAPS), None);
        // Ankle Snare has a model but no [+0x404] (-1): nothing to launch.
        registry.appear(EntityId(7), def(0x91), at(), None);
        assert_eq!(registry.look_changed(EntityId(7), USED_TRAPS), None);
    }

    #[test]
    fn the_trigger_effect_is_not_tied_to_the_unit() {
        // old_unit_removed ends only hosts whose `unit` is the removed entity; the trigger keeps its own life.
        assert_eq!(trigger_launch().unit, None);
        assert!(!trigger_launch().keep_alive);
    }

    #[test]
    fn hunter_trap_trigger_effects_are_the_exe_ids() {
        // [+0x404] stored by message 0x2D (extract_units / skill_units.ron `trigger_effect`).
        for (unit, effect) in [(0x8F, 106), (0x95, 139), (0x96, 99), (0x97, 108), (0x98, 107)] {
            assert_eq!(def(unit).trigger_effect, Some(effect), "unit {unit:#x}");
        }
        for unit in [0x90, 0x91, 0x93, 0x94, 0x99] {
            assert_eq!(def(unit).trigger_effect, None, "unit {unit:#x}");
        }
    }
}
