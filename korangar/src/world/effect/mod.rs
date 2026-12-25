mod prim;

use std::sync::Arc;

use cgmath::{Point3, Rad, Vector2, Vector3};
use korangar_collision::{Frustum, Sphere};
use korangar_container::Cacheable;
use ragnarok_formats::map::EffectSource;
use ragnarok_packets::EntityId;
use wgpu::BlendFactor;

pub use self::prim::{
    EmitterLabel, EmitterParams, ENHANCED_PARTICLES, PARTICLES, ParticleEmitter, PrimEffect, load as load_prim_effects, table as prim_table,
    to_world as client_to_world,
};
use crate::graphics::{Color, Texture};
use crate::renderer::EffectRenderer;
#[cfg(feature = "debug")]
use crate::renderer::MarkerRenderer;
#[cfg(feature = "debug")]
use crate::world::MarkerIdentifier;
use crate::world::{Camera, PointLightId, PointLightManager};

pub trait EffectBase {
    fn update(&mut self, entities: &[crate::world::Entity], delta_time: f32) -> bool;

    fn mark_for_deletion(&mut self);

    fn register_point_lights(&self, point_light_manager: &mut PointLightManager, camera: &dyn Camera);

    fn render(&self, renderer: &mut EffectRenderer, camera: &dyn Camera);

    /// The caster of a cast effect that the cancel packet 0x01B9 ends (the begin ring and the lock-on).
    fn cast_caster(&self) -> Option<EntityId> {
        None
    }

    /// The state of a cast effect for kg_combat.cast_effects.
    #[cfg(feature = "mcp")]
    fn mcp_cast(&self) -> Option<serde_json::Value> {
        None
    }
}

pub trait EffectSourceExt {
    fn offset(&mut self, offset: Vector3<f32>);

    #[cfg(feature = "debug")]
    fn render_marker(&self, renderer: &mut impl MarkerRenderer, camera: &dyn Camera, marker_identifier: MarkerIdentifier, hovered: bool);
}

impl EffectSourceExt for EffectSource {
    fn offset(&mut self, offset: Vector3<f32>) {
        self.position += offset;
    }

    #[cfg(feature = "debug")]
    fn render_marker(&self, renderer: &mut impl MarkerRenderer, camera: &dyn Camera, marker_identifier: MarkerIdentifier, hovered: bool) {
        renderer.render_marker(camera, marker_identifier, self.position, hovered);
    }
}

pub struct Effect {
    frames_per_second: usize,
    max_key: usize,
    layers: Vec<Layer>,
}

impl Effect {
    pub fn new(frames_per_second: usize, max_key: usize, layers: Vec<Layer>) -> Self {
        Self {
            frames_per_second,
            max_key,
            layers,
        }
    }
}

impl Effect {
    pub fn new_frame_timer(&self) -> FrameTimer {
        FrameTimer {
            total_timer: 0.0,
            frames_per_second: self.frames_per_second,
            max_key: self.max_key,
            current_frame: 0,
        }
    }

    /// The length of one play (`max_key` frames at `frames_per_second`).
    pub fn seconds(&self) -> f32 {
        self.max_key as f32 / self.frames_per_second.max(1) as f32
    }

    /// `aim`: (effect centre, scale per pixel) turns the whole STR (renderer `exe_str_aim`).
    /// `screen_offset`: `Some` draws with the exe STR placement (renderer `exe_str_corners`), `None` with the legacy one.
    pub fn render(
        &self,
        renderer: &mut EffectRenderer,
        camera: &dyn Camera,
        frame_timer: &FrameTimer,
        position: Point3<f32>,
        screen_offset: Option<Vector2<f32>>,
        aim: Option<(Point3<f32>, f32)>,
    ) {
        for layer in &self.layers {
            let Some(frame) = layer.interpolate_frame(frame_timer) else {
                continue;
            };

            if frame.texture_index >= layer.textures.len() {
                continue;
            }

            renderer.render_effect(
                camera,
                position,
                layer.textures[frame.texture_index].clone(),
                [
                    Vector2::new(frame.xy[0], frame.xy[4]),
                    Vector2::new(frame.xy[1], frame.xy[5]),
                    Vector2::new(frame.xy[3], frame.xy[7]),
                    Vector2::new(frame.xy[2], frame.xy[6]),
                ],
                [
                    Vector2::new(frame.uv[0] + frame.uv[2], frame.uv[3] + frame.uv[1]),
                    Vector2::new(frame.uv[0] + frame.uv[2], frame.uv[1]),
                    Vector2::new(frame.uv[0], frame.uv[1]),
                    Vector2::new(frame.uv[0], frame.uv[3] + frame.uv[1]),
                ],
                frame.offset,
                frame.angle,
                frame.color,
                frame.source_blend_factor,
                frame.destination_blend_factor,
                screen_offset,
                aim,
            );
        }
    }
}

impl Cacheable for Effect {
    fn size(&self) -> usize {
        // We cache effects only by count.
        0
    }
}

pub struct Layer {
    textures: Vec<Arc<Texture>>,
    indices: Vec<Option<usize>>,
    frames: Vec<Frame>,
}

impl Layer {
    pub fn new(textures: Vec<Arc<Texture>>, indices: Vec<Option<usize>>, frames: Vec<Frame>) -> Self {
        Self { textures, indices, frames }
    }
}

impl Layer {
    fn interpolate_frame(&self, frame_timer: &FrameTimer) -> Option<Frame> {
        if let Some(frame_index) = self.indices[frame_timer.current_frame] {
            if let Some(next_frame) = self.frames.get(frame_index + 2) {
                Some(Self::interpolate(
                    &self.frames[frame_index],
                    next_frame,
                    frame_timer.current_frame,
                ))
            } else {
                Some(self.frames[frame_index].clone())
            }
        } else {
            None
        }
    }

    fn interpolate(first: &Frame, second: &Frame, frame_index: usize) -> Frame {
        let time = 1.0 / (second.frame_index - first.frame_index) as f32 * (frame_index - first.frame_index) as f32;
        let sub_mult = 1.0;

        // TODO: angle bias
        let angle = Self::ease_interpolate(first.angle.0, second.angle.0, time, 0.0, sub_mult);
        let color = (second.color - first.color) * time + first.color * sub_mult;

        let uv = (0..8)
            .map(|index| (second.uv[index] - first.uv[index]) * time + first.uv[index] * sub_mult)
            .next_chunk()
            .unwrap();

        // TODO: scale bias
        let xy = (0..8)
            .map(|index| Self::ease_interpolate(first.xy[index], second.xy[index], time, 0.0, sub_mult))
            .next_chunk()
            .unwrap();

        // TODO: additional logic for animation type 2 and 3
        let texture_index = first.texture_index;

        // TODO: bezier curves
        let offset_x = (second.offset.x - first.offset.x) * time + first.offset.x * sub_mult;
        let offset_y = (second.offset.y - first.offset.y) * time + first.offset.y * sub_mult;

        Frame {
            frame_index,
            frame_type: first.frame_type,
            offset: Vector2::new(offset_x, offset_y),
            uv,
            xy,
            texture_index,
            animation_type: first.animation_type,
            delay: first.delay,
            angle: Rad(angle),
            color,
            source_blend_factor: first.source_blend_factor,
            destination_blend_factor: first.destination_blend_factor,
            mt_present: first.mt_present,
        }
    }

    fn ease_interpolate(start_value: f32, end_value: f32, time: f32, bias: f32, sub_multiplier: f32) -> f32 {
        if bias > 0.0 {
            (end_value - start_value) * time.powf(1.0 + bias / 5.0) + start_value * sub_multiplier
        } else if bias < 0.0 {
            (end_value - start_value) * (1.0 - (1.0 - time).powf(-bias / 5.0 + 1.0)) + start_value * sub_multiplier
        } else {
            (end_value - start_value) * time + start_value * sub_multiplier
        }
    }
}

#[derive(Debug, Clone)]
pub struct Frame {
    frame_index: usize,
    frame_type: FrameType,
    offset: Vector2<f32>,
    uv: [f32; 8],
    xy: [f32; 8],
    texture_index: usize,
    animation_type: AnimationType,
    delay: f32,
    angle: Rad<f32>,
    color: Color,
    source_blend_factor: BlendFactor,
    destination_blend_factor: BlendFactor,
    mt_present: MultiTexturePresent,
}

impl Frame {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        frame_index: usize,
        frame_type: FrameType,
        offset: Vector2<f32>,
        uv: [f32; 8],
        xy: [f32; 8],
        texture_index: usize,
        animation_type: AnimationType,
        delay: f32,
        angle: Rad<f32>,
        color: Color,
        source_blend_factor: BlendFactor,
        destination_blend_factor: BlendFactor,
        mt_present: MultiTexturePresent,
    ) -> Self {
        Self {
            frame_index,
            frame_type,
            offset,
            uv,
            xy,
            texture_index,
            animation_type,
            delay,
            angle,
            color,
            source_blend_factor,
            destination_blend_factor,
            mt_present,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum AnimationType {
    Type0,
    Type1,
    Type2,
    Type3,
}

#[derive(Debug, Clone, Copy)]
pub enum FrameType {
    Basic,
    Morphing,
}

#[derive(Debug, Clone, Copy)]
pub enum MultiTexturePresent {
    None,
}

pub struct FrameTimer {
    total_timer: f32,
    frames_per_second: usize,
    max_key: usize,
    current_frame: usize,
}

impl FrameTimer {
    pub fn update(&mut self, delta_time: f32) -> bool {
        self.total_timer += delta_time;
        self.current_frame = (self.total_timer / (1.0 / self.frames_per_second as f32)) as usize;

        if self.current_frame >= self.max_key {
            // TODO: better wrapping
            self.total_timer = 0.0;
            self.current_frame = 0;
            return false;
        }

        true
    }
}

pub enum EffectCenter {
    Entity(EntityId, Point3<f32>),
    Position(Point3<f32>),
}

impl EffectCenter {
    fn to_position(&self) -> Point3<f32> {
        match self {
            EffectCenter::Entity(_, position) | EffectCenter::Position(position) => *position,
        }
    }
}

pub struct EffectWithLight {
    effect: Arc<Effect>,
    frame_timer: FrameTimer,
    center: EffectCenter,
    effect_offset: Vector3<f32>,
    point_light_id: PointLightId,
    light_offset: Vector3<f32>,
    light_color: Color,
    light_intensity: f32,
    repeating: bool,
    screen_offset: Option<Vector2<f32>>,
    current_light_intensity: f32,
    gets_deleted: bool,
}

impl EffectWithLight {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        effect: Arc<Effect>,
        frame_timer: FrameTimer,
        center: EffectCenter,
        effect_offset: Vector3<f32>,
        point_light_id: PointLightId,
        light_offset: Vector3<f32>,
        light_color: Color,
        light_intensity: f32,
        repeating: bool,
    ) -> Self {
        Self {
            effect,
            frame_timer,
            center,
            effect_offset,
            point_light_id,
            light_offset,
            light_color,
            light_intensity,
            repeating,
            screen_offset: None,
            current_light_intensity: 0.0,
            gets_deleted: false,
        }
    }

    /// Draws the STR the way the exe does: from the projected owner plus this offset in window pixels (STR_PLAY 0x7023E0
    /// passes (0, -80) by default), layers scaled like the sprites around (320, 240). The world `effect_offset` should be 0.
    pub fn with_screen_offset(mut self, screen_offset: Vector2<f32>) -> Self {
        self.screen_offset = Some(screen_offset);
        self
    }
}

impl EffectBase for EffectWithLight {
    fn update(&mut self, entities: &[crate::world::Entity], delta_time: f32) -> bool {
        const FADE_SPEED: f32 = 5.0;

        if let EffectCenter::Entity(entity_id, position) = &mut self.center
            && let Some(entity) = entities.iter().find(|entity| entity.get_entity_id() == *entity_id)
        {
            let new_position = entity.get_position();
            *position = new_position;
        }

        if !self.gets_deleted && !self.frame_timer.update(delta_time) && !self.repeating {
            self.gets_deleted = true;
        }

        let (target, clamping_function): (f32, fn(f32, f32) -> f32) = match self.gets_deleted {
            true => (0.0, f32::max),
            false => (self.light_intensity, f32::min),
        };

        self.current_light_intensity += (target - self.current_light_intensity) * FADE_SPEED * delta_time;
        self.current_light_intensity = clamping_function(self.current_light_intensity, target);

        !self.gets_deleted || self.current_light_intensity > 0.1
    }

    fn mark_for_deletion(&mut self) {
        self.gets_deleted = true;
    }

    fn register_point_lights(&self, point_light_manager: &mut PointLightManager, camera: &dyn Camera) {
        let frustum = Frustum::new(camera.view_projection_matrix(), true);

        let light_position = self.center.to_position() + self.light_offset;

        if frustum.intersects_sphere(&Sphere::new(light_position, self.current_light_intensity)) {
            point_light_manager.register_fading(
                self.point_light_id,
                light_position,
                self.light_color,
                self.current_light_intensity,
                self.light_intensity,
            )
        }
    }

    fn render(&self, renderer: &mut EffectRenderer, camera: &dyn Camera) {
        if !self.gets_deleted {
            self.effect.render(
                renderer,
                camera,
                &self.frame_timer,
                self.center.to_position() + self.effect_offset,
                self.screen_offset,
                None,
            );
        }
    }
}

#[derive(Default)]
pub struct EffectHolder {
    effects: Vec<(Box<dyn EffectBase + Send + Sync>, Option<EntityId>, u32)>,
}

impl EffectHolder {
    pub fn add_effect(&mut self, effect: Box<dyn EffectBase + Send + Sync>) {
        self.effects.push((effect, None, 0));
    }

    pub fn add_unit(&mut self, effect: Box<dyn EffectBase + Send + Sync>, entity_id: EntityId) {
        self.effects.push((effect, Some(entity_id), 0));
    }

    /// An effect of an entity with a tag (the registry effect id), so that a later launch of the same id sees it.
    pub fn add_tagged(&mut self, effect: Box<dyn EffectBase + Send + Sync>, entity_id: EntityId, tag: u32) {
        self.effects.push((effect, Some(entity_id), tag));
    }

    pub fn remove_tagged(&mut self, removed_entity_id: EntityId, removed_tag: u32) {
        self.effects
            .iter_mut()
            .filter(|(_, entity_id, tag)| *tag == removed_tag && entity_id.is_some_and(|entity_id| entity_id == removed_entity_id))
            .for_each(|(effect, ..)| effect.mark_for_deletion());
    }

    /// Every (owner, tag) of the tagged effects: one scan for any number of lookups.
    pub fn tagged_groups(&self) -> std::collections::HashSet<(EntityId, u32)> {
        self.effects.iter().filter_map(|(_, entity_id, tag)| entity_id.map(|entity_id| (entity_id, *tag))).collect()
    }

    pub fn has_tagged(&self, owner: EntityId, tag: u32) -> bool {
        self.effects.iter().any(|(_, entity_id, t)| *t == tag && *entity_id == Some(owner))
    }

    pub fn remove_unit(&mut self, removed_entity_id: EntityId) {
        self.effects
            .iter_mut()
            .filter(|(_, entity_id, _)| entity_id.is_some_and(|entity_id| entity_id == removed_entity_id))
            .for_each(|(effect, ..)| effect.mark_for_deletion());
    }

    /// 0x7BAC20 (cancel, 0x01B9): ends the begin ring and the lock-on of a caster.
    pub fn cancel_cast(&mut self, caster: EntityId) {
        self.effects
            .iter_mut()
            .filter(|(effect, ..)| effect.cast_caster() == Some(caster))
            .for_each(|(effect, ..)| effect.mark_for_deletion());
    }

    #[cfg(feature = "mcp")]
    pub fn mcp_cast_effects(&self) -> Vec<serde_json::Value> {
        self.effects.iter().filter_map(|(effect, ..)| effect.mcp_cast()).collect()
    }

    #[cfg(feature = "mcp")]
    pub fn len(&self) -> usize {
        self.effects.len()
    }

    pub fn clear(&mut self) {
        self.effects.clear();
    }

    pub fn update(&mut self, entities: &[crate::world::Entity], delta_time: f32) {
        self.effects.retain_mut(|(effect, ..)| effect.update(entities, delta_time));
    }

    pub fn register_point_lights(&self, point_light_manager: &mut PointLightManager, camera: &dyn Camera) {
        self.effects
            .iter()
            .for_each(|(effect, ..)| effect.register_point_lights(point_light_manager, camera));
    }

    pub fn render(&self, renderer: &mut EffectRenderer, camera: &dyn Camera) {
        self.effects.iter().for_each(|(effect, ..)| effect.render(renderer, camera));
    }
}
