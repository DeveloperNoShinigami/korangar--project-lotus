//! A Granny job actor (`C3dGrannyGameActor`, vtable `0xD32128`): motion
//! controls, the model clock, CPU skinning and the model instructions.

use std::sync::Arc;

use cgmath::{Matrix4, Point3, Rad, Vector3};
use ragnarok_formats::granny::pose::{DeformedVertex, MotionControl, composite_pose, deform, local_pose};
use ragnarok_packets::ClientTick;
use wgpu::{BufferUsages, Device, Queue};

use crate::graphics::{ModelBatch, ModelInstruction};
use crate::loaders::GrannyModel;
use crate::world::SubMesh;
use crate::{Buffer, Color, ModelVertex};

/// `Render` (`0x762F20`) adds twice the elapsed seconds to the model clock
/// (`fadd st0, st0` at `0x762F63`).
const CLOCK_SCALE: f32 = 2.0;
const STAND: usize = 0;
const ATTACK: usize = 2;
const DEAD: usize = 3;
/// `0x7644B0`: every actor but the flag is drawn at x - 2, z - 2
/// (`0xD13F30`).
const ACTOR_OFFSET: f32 = 2.0;
/// Alpha test `>= 0xCF` against the actor alpha (`0x4E9B80`): a fading
/// model vanishes instead of fading.
const ALPHA_REFERENCE: f32 = 207.0 / 255.0;

#[derive(Clone)]
struct Buffers {
    vertex_buffer: Arc<Buffer<ModelVertex>>,
    index_buffer: Arc<Buffer<u32>>,
    submeshes: Vec<SubMesh>,
}

#[derive(Clone)]
pub struct GrannyActor {
    model: Arc<GrannyModel>,
    is_flag: bool,
    /// Active controls by motion; `SetAction` (`0x764F10`) frees them all.
    controls: Vec<(usize, MotionControl)>,
    /// Current motion (`[0x524]`).
    motion: usize,
    /// The last action seen: motion and start tick.
    action: Option<(usize, u32)>,
    /// `SetAction` resets the model clock (`[0x50C]`).
    clock_start: ClientTick,
    buffers: Option<Buffers>,
    deformed: Vec<DeformedVertex>,
}

impl GrannyActor {
    pub fn new(model: Arc<GrannyModel>, job_id: u16, client_tick: ClientTick) -> Self {
        Self {
            is_flag: job_id == model.flag_job,
            model,
            controls: Vec::new(),
            motion: STAND,
            action: None,
            clock_start: client_tick,
            buffers: None,
            deformed: Vec::new(),
        }
    }

    /// `SetAction` (`0x764F10`): frees every control, resets the clock and
    /// plays the motion (`0x9FF1F0`). Stand and move loop; attack, dead and
    /// damage play once.
    fn set_action(&mut self, motion: usize, client_tick: ClientTick) {
        self.controls.clear();
        self.motion = motion;
        self.clock_start = client_tick;
        self.play(motion, if motion <= 1 { 0 } else { 1 });
    }

    fn play(&mut self, motion: usize, loop_count: i32) {
        if let Some(Some(file)) = self.model.motions.get(motion) {
            let duration = file.file.animations[0].duration;
            self.controls.push((motion, MotionControl::new(duration, 0.0, loop_count)));
        }
    }

    pub fn model_name(&self) -> &str {
        &self.model.name
    }

    /// Whether the dead motion has played (immediately without one).
    pub fn is_death_motion_over(&self) -> bool {
        self.motion == DEAD && self.controls.iter().all(|(_, control)| control.duration_left() <= 0.0)
    }

    /// Clock, pose and skinning of one frame (`0xA04EC0`, `0xA04A70`).
    pub fn update(&mut self, device: &Device, queue: &Queue, action: (usize, ClientTick), client_tick: ClientTick) {
        if self.action != Some((action.0, action.1.0)) {
            self.action = Some((action.0, action.1.0));
            self.set_action(action.0, action.1);
        }

        let clock = CLOCK_SCALE * client_tick.0.wrapping_sub(self.clock_start.0) as f32 / 1000.0;
        self.controls.iter_mut().for_each(|(_, control)| control.set_clock(clock));

        // 0x762F8C: back to stand once the attack is over; the finished
        // attack control stays and the clock is not reset.
        let attack_over = self
            .controls
            .iter()
            .any(|(motion, control)| *motion == ATTACK && control.duration_left() <= 0.0);
        if self.motion == ATTACK && attack_over {
            self.motion = STAND;
            self.play(STAND, 0);
            if let Some((_, control)) = self.controls.last_mut() {
                control.set_clock(clock);
            }
        }

        let model = &self.model;
        let skeleton = &model.file.skeletons[model.skeleton];
        let controls: Vec<_> = self
            .controls
            .iter()
            .filter_map(|(motion, control)| {
                let motion = model.motions[*motion].as_ref()?;
                Some((&motion.file.animations[0], &motion.binding, control))
            })
            .collect();
        let composites = composite_pose(skeleton, &local_pose(skeleton, &controls));

        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        let mut submeshes = Vec::new();
        for mesh in &model.meshes {
            // The flag's emblem plane needs a guild emblem (0x913F30).
            if self.is_flag && mesh.binding_index == model.emblem_mesh {
                continue;
            }
            let source = &model.file.meshes[mesh.mesh];
            deform(&source.vertices, &mesh.to_bone_indices, &composites, &mut self.deformed);

            let base_vertex = vertices.len() as i32;
            let index_offset = indices.len() as u32;
            vertices.extend(self.deformed.iter().map(|vertex| ModelVertex {
                position: vertex.position,
                normal: vertex.normal,
                texture_coordinates: vertex.texture_coordinates,
                color: [Color::WHITE.red, Color::WHITE.green, Color::WHITE.blue],
                texture_index: mesh.texture_index,
                wind_affinity: 0.0,
            }));
            // Drawn with culling off: both windings.
            for triangle in source.indices.chunks_exact(3) {
                if triangle.iter().all(|index| (*index as usize) < source.vertices.len()) {
                    indices.extend_from_slice(triangle);
                    indices.extend([triangle[2], triangle[1], triangle[0]]);
                }
            }
            submeshes.push(SubMesh {
                index_offset,
                index_count: indices.len() as u32 - index_offset,
                base_vertex,
                texture_index: mesh.texture_index,
                transparent: false,
            });
        }

        match self.buffers.as_ref() {
            Some(buffers) => buffers.vertex_buffer.write_exact(queue, &vertices),
            None if !vertices.is_empty() => {
                self.buffers = Some(Buffers {
                    vertex_buffer: Arc::new(Buffer::with_data(
                        device,
                        queue,
                        "granny vertex buffer",
                        BufferUsages::VERTEX | BufferUsages::COPY_DST,
                        &vertices,
                    )),
                    index_buffer: Arc::new(Buffer::with_data(
                        device,
                        queue,
                        "granny index buffer",
                        BufferUsages::INDEX | BufferUsages::COPY_DST,
                        &indices,
                    )),
                    submeshes,
                })
            }
            None => {}
        }
    }

    /// Model origin in the world: the flag at the actor position (`0x763B66`),
    /// every other actor at x - 2, z - 2 (`0x7644B0`).
    pub fn origin(&self, position: Point3<f32>) -> Point3<f32> {
        match self.is_flag {
            true => position,
            false => position + Vector3::new(-ACTOR_OFFSET, 0.0, -ACTOR_OFFSET),
        }
    }

    /// World matrix of `0x763B66` / `0x7644B0` (row vectors RotX * RotY * T)
    /// in Korangar's space (RO with y negated).
    pub fn render(
        &self,
        model_instructions: &mut Vec<ModelInstruction>,
        model_batches: &mut Vec<ModelBatch>,
        position: Point3<f32>,
        rotation: f32,
        alpha: f32,
    ) {
        let Some(buffers) = self.buffers.as_ref() else {
            return;
        };
        if alpha < ALPHA_REFERENCE {
            return;
        }

        // The exe turns the model by the actor rotation in degrees ([actor+0x4C], (direction + 4) * 45 for a server direction).
        let direction = -rotation.to_radians();
        let model_matrix = Matrix4::from_translation(self.origin(position).to_homogeneous().truncate())
            * Matrix4::from_nonuniform_scale(1.0, -1.0, 1.0)
            * Matrix4::from_angle_y(Rad(direction))
            * Matrix4::from_angle_x(Rad(self.model.rotation_x));

        let batch_offset = model_instructions.len();
        model_instructions.extend(buffers.submeshes.iter().map(|mesh| ModelInstruction {
            model_matrix,
            index_offset: mesh.index_offset,
            index_count: mesh.index_count,
            base_vertex: mesh.base_vertex,
            texture_index: mesh.texture_index,
            distance: f32::MAX,
            transparent: false,
        }));
        model_batches.push(ModelBatch {
            offset: batch_offset,
            count: buffers.submeshes.len(),
            texture_set: self.model.texture_set.clone(),
            vertex_buffer: buffers.vertex_buffer.clone(),
            index_buffer: buffers.index_buffer.clone(),
        });
    }
}
