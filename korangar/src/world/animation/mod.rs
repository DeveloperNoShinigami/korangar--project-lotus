use std::sync::Arc;

/// Milliseconds per ACT interval unit (ACT Editor: interval 4 = 100 ms;
/// official walk interval 4 shows 100 ms).
pub const ACT_INTERVAL_MS: f32 = 25.0;

use cgmath::{Array, Matrix4, Point3, Transform, Vector2, Vector3, Zero};
use korangar_container::Cacheable;
use korangar_interface::element::StateElement;
use ragnarok_packets::{ClientTick, EntityId};
use rust_state::RustState;

#[cfg(feature = "debug")]
use crate::graphics::DebugRectangleInstruction;
use crate::graphics::{Color, EntityInstruction};
use crate::loaders::Sprite;
use crate::world::{ActionEvent, Actions, Camera, EntityType, PartRole};

const TILE_SIZE: f32 = 10.0;
const SPRITE_SCALE: f32 = 1.4;
/// World units of one sprite pixel: the exe draws STR layers at this scale too (0x4EB130 = focal * oow / 7, used by the
/// actor sprites and the STR renders 0x7031C0 / 0x983458).
pub const WORLD_UNITS_PER_SPRITE_PIXEL: f32 = SPRITE_SCALE / TILE_SIZE;
const PICKUP_ANIMATION_FACTOR: f32 = 25.0;

#[allow(dead_code)]
#[derive(Copy, Clone, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Debug)]
enum AnimationActionType {
    Attack1,
    Attack2,
    Attack3,
    Die,
    Freeze1,
    Freeze2,
    Hurt,
    #[default]
    Idle,
    Pickup,
    ReadyFight,
    Sit,
    Skill,
    Special,
    Walk,
}

impl AnimationActionType {
    pub fn action_base_offset(&self, entity_type: EntityType) -> usize {
        match entity_type {
            EntityType::Hidden | EntityType::Player => match self {
                AnimationActionType::Idle => 0,
                AnimationActionType::Walk => 1,
                AnimationActionType::Sit => 2,
                AnimationActionType::Pickup => 3,
                AnimationActionType::ReadyFight => 4,
                AnimationActionType::Attack1 => 5,
                AnimationActionType::Hurt => 6,
                AnimationActionType::Freeze1 => 7,
                AnimationActionType::Die => 8,
                AnimationActionType::Freeze2 => 9,
                AnimationActionType::Attack2 => 10,
                AnimationActionType::Attack3 => 11,
                AnimationActionType::Skill => 12,
                _ => 0,
            },
            EntityType::Npc | EntityType::Monster | EntityType::Other => match self {
                AnimationActionType::Idle => 0,
                AnimationActionType::Walk => 1,
                AnimationActionType::Attack1 => 2,
                AnimationActionType::Hurt => 3,
                AnimationActionType::Die => 4,
                _ => 0,
            },
            EntityType::Warp => 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct AnimationState {
    action_type: AnimationActionType,
    action_base_offset: usize,
    start_time: ClientTick,
    time: u32,
    duration: Option<u32>,
    factor: Option<f32>,
    looping: bool,
}

impl AnimationState {
    pub fn new(entity_type: EntityType, start_time: ClientTick) -> Self {
        let action_type = AnimationActionType::Idle;
        Self {
            action_type,
            action_base_offset: action_type.action_base_offset(entity_type),
            start_time,
            time: 0,
            duration: None,
            factor: None,
            looping: true,
        }
    }

    pub fn idle(&mut self, entity_type: EntityType, client_tick: ClientTick) {
        self.action_type = AnimationActionType::Idle;
        self.action_base_offset = self.action_type.action_base_offset(entity_type);
        self.start_time = client_tick;
        self.duration = None;
        self.factor = None;
        self.looping = true;
    }

    /// Basic attack: a player plays attack2 (action 10) or attack3 (action 11) by job / weapon (`facing::attack3`,
    /// 0x83A5AC; a critical does not change it), monsters and NPCs their attack (action 2, 0x82CE0F).
    pub fn attack(&mut self, entity_type: EntityType, attack_duration: u32, attack3: bool, client_tick: ClientTick) {
        self.action_type = match entity_type {
            EntityType::Player | EntityType::Hidden if attack3 => AnimationActionType::Attack3,
            EntityType::Player | EntityType::Hidden => AnimationActionType::Attack2,
            _ => AnimationActionType::Attack1,
        };
        self.action_base_offset = self.action_type.action_base_offset(entity_type);
        self.start_time = client_tick;
        self.duration = Some(attack_duration);
        self.factor = None;
        self.looping = false;
    }

    /// Ready stance (players, action 4): looping until the next state (0x83A3DC; no timeout, 0x74F134).
    pub fn ready(&mut self, entity_type: EntityType, client_tick: ClientTick) {
        self.action_type = AnimationActionType::ReadyFight;
        self.action_base_offset = self.action_type.action_base_offset(entity_type);
        self.start_time = client_tick;
        self.duration = None;
        self.factor = None;
        self.looping = true;
    }

    /// 0x83A3B1: attack2 ends in the ready stance (old state 2), attack3 and the rest in the stand.
    pub fn ends_in_ready(&self) -> bool {
        self.action_type == AnimationActionType::Attack2
    }

    pub fn pickup(&mut self, entity_type: EntityType, client_tick: ClientTick) {
        self.action_type = AnimationActionType::Pickup;
        self.action_base_offset = self.action_type.action_base_offset(entity_type);
        self.start_time = client_tick;
        self.duration = None;
        self.factor = Some(PICKUP_ANIMATION_FACTOR);
        self.looping = false;
    }

    pub fn walk(&mut self, entity_type: EntityType, movement_speed: usize, client_tick: ClientTick) {
        self.action_type = AnimationActionType::Walk;
        self.action_base_offset = self.action_type.action_base_offset(entity_type);
        self.start_time = client_tick;
        self.duration = None;
        self.factor = Some(movement_speed as f32 * 100.0 / 150.0 / 5.0);
        self.looping = true;
    }

    pub fn dead(&mut self, entity_type: EntityType, client_tick: ClientTick) {
        self.action_type = AnimationActionType::Die;
        self.action_base_offset = self.action_type.action_base_offset(entity_type);
        self.start_time = client_tick;
        self.duration = None;
        self.factor = None;
        self.looping = false;
    }

    /// Sitting pose (players only; w2-r04-combat).
    pub fn sit(&mut self, entity_type: EntityType, client_tick: ClientTick) {
        self.action_type = AnimationActionType::Sit;
        self.action_base_offset = self.action_type.action_base_offset(entity_type);
        self.start_time = client_tick;
        self.duration = None;
        self.factor = None;
        self.looping = false;
    }

    /// Casting pose for `duration` ms (players only; w2-r04-combat).
    pub fn cast(&mut self, entity_type: EntityType, duration: u32, client_tick: ClientTick) {
        self.action_type = AnimationActionType::Skill;
        self.action_base_offset = self.action_type.action_base_offset(entity_type);
        self.start_time = client_tick;
        self.duration = Some(duration.max(1));
        self.factor = None;
        self.looping = false;
    }

    /// ACT action of the current state (the exe's `[actor+0x34]` is this times 8).
    pub fn action_base(&self, entity_type: EntityType) -> usize {
        self.action_type.action_base_offset(entity_type)
    }

    pub fn is_sitting(&self) -> bool {
        self.action_type == AnimationActionType::Sit
    }

    pub fn is_attack(&self) -> bool {
        matches!(
            self.action_type,
            AnimationActionType::Attack1 | AnimationActionType::Attack2 | AnimationActionType::Attack3
        )
    }

    pub fn is_pickup(&self) -> bool {
        self.action_type == AnimationActionType::Pickup
    }

    pub fn is_casting(&self) -> bool {
        self.action_type == AnimationActionType::Skill
    }

    pub fn is_hurt(&self) -> bool {
        self.action_type == AnimationActionType::Hurt
    }

    pub fn is_walking(&self) -> bool {
        self.action_type == AnimationActionType::Walk
    }

    pub fn is_dead(&self) -> bool {
        self.action_type == AnimationActionType::Die
    }

    /// Granny motion (stand, move, attack, dead, damage) of the action and
    /// its start. The exe's action to motion table (`0x765038`) is
    /// unproven; this is the motion named by the action.
    pub fn granny_motion(&self) -> (usize, ClientTick) {
        let motion = match self.action_type {
            AnimationActionType::Walk => 1,
            AnimationActionType::Attack1 | AnimationActionType::Attack2 | AnimationActionType::Attack3 => 2,
            AnimationActionType::Die => 3,
            AnimationActionType::Hurt => 4,
            _ => 0,
        };
        (motion, self.start_time)
    }

    pub fn update(&mut self, client_tick: ClientTick) {
        self.time = client_tick.0.wrapping_sub(self.start_time.0);
    }

    /// Keeps the animation time where it is on the next `update` (stone/freeze: actor +0x9D/+0x9E stop the frame
    /// advance at 0x0074E39D).
    pub fn hold(&mut self, client_tick: ClientTick) {
        self.start_time = ClientTick(client_tick.0.wrapping_sub(self.time));
    }

    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub fn time(&self) -> u32 {
        self.time
    }
}

#[derive(RustState, Clone, StateElement)]
pub struct AnimationData {
    pub animation_pair: Vec<AnimationPair>,
    pub animations: Vec<Animation>,
    pub delays: Vec<f32>,
    #[hidden_element]
    pub entity_type: EntityType,
    /// `Role|file` of every part that was loaded (the file is the candidate
    /// that exists), for the MCP state.
    #[hidden_element]
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub loaded_parts: Vec<String>,
    /// The player idle animation plays its frames (a companion sprite, the
    /// falcon, beats its wings while the body keeps its still pose).
    /// Without this the idle of a player is frame 0.
    #[hidden_element]
    pub animated_idle: bool,
}

/// The companion selected by the same camera-relative action/frame calculation
/// as rendering.
#[derive(serde::Serialize)]
pub struct FalconState {
    pub action: usize,
    pub motion: usize,
    pub sprite_number: usize,
    pub walking: bool,
    pub direction: usize,
    pub elapsed_ms: u32,
    pub frame_ms: f32,
    pub body_motion: usize,
    pub body_motions: usize,
    pub motions: usize,
    pub interval_ms: f32,
    pub body_anchor: [i32; 2],
    pub sprite_offset: [i32; 2],
    pub offset: [i32; 2],
}

impl Cacheable for AnimationData {
    fn size(&self) -> usize {
        // We cache animations only by count.
        0
    }
}

#[derive(RustState, Clone, StateElement)]
pub struct AnimationPair {
    pub sprites: Arc<Sprite>,
    pub actions: Arc<Actions>,
}

#[derive(RustState, Clone, StateElement)]
pub struct Animation {
    #[hidden_element]
    pub frames: Vec<AnimationFrame>,
}

#[derive(Clone)]
pub struct AnimationFrame {
    pub event: Option<ActionEvent>,
    pub offset: Vector2<i32>,
    pub top_left: Vector2<i32>,
    pub size: Vector2<i32>,
    pub frame_parts: Vec<AnimationFramePart>,
    #[cfg(feature = "debug")]
    pub horizontal_matrix: Matrix4<f32>,
    #[cfg(feature = "debug")]
    pub vertical_matrix: Matrix4<f32>,
}

#[derive(Clone)]
pub struct AnimationFramePart {
    pub animation_index: usize,
    pub sprite_number: usize,
    pub offset: Vector2<i32>,
    pub size: Vector2<i32>,
    pub mirror: bool,
    pub angle: f32,
    pub color: Color,
    pub affine_matrix: Matrix4<f32>,
}

impl Default for AnimationFramePart {
    fn default() -> AnimationFramePart {
        AnimationFramePart {
            animation_index: usize::MAX,
            sprite_number: usize::MAX,
            offset: Vector2::<i32>::zero(),
            size: Vector2::<i32>::zero(),
            mirror: Default::default(),
            angle: Default::default(),
            color: Default::default(),
            affine_matrix: Matrix4::<f32>::zero(),
        }
    }
}

impl AnimationData {
    pub fn is_animation_over(&self, animation_state: &AnimationState) -> bool {
        let animation_action_index = animation_state.action_type.action_base_offset(self.entity_type) * 8;

        let delay_index = animation_action_index % self.delays.len();
        let animation_index = animation_action_index % self.animations.len();

        let delay = self.delays[delay_index];
        let animation = &self.animations[animation_index];

        let factor = animation_state
            .factor
            .map(|factor| delay * factor)
            .unwrap_or_else(|| delay * ACT_INTERVAL_MS);

        let frame_time = animation_state
            .duration
            .map(|duration| animation_state.time * animation.frames.len() as u32 / duration.max(1))
            .unwrap_or_else(|| (animation_state.time as f32 / factor) as u32);

        frame_time as usize > animation.frames.len()
    }

    /// The action and the frame index of the animation at `animation_state`
    /// facing `direction` (0 to 7, already including the camera direction).
    fn frame_position(&self, animation_state: &AnimationState, direction: usize) -> (usize, usize) {
        let animation_action_index = animation_state.action_type.action_base_offset(self.entity_type) * 8 + direction;

        let delay_index = animation_action_index % self.delays.len();
        let animation_index = animation_action_index % self.animations.len();

        let delay = self.delays[delay_index];
        let animation = &self.animations[animation_index];

        let factor = animation_state
            .factor
            .map(|factor| delay * factor)
            .unwrap_or_else(|| delay * ACT_INTERVAL_MS);

        let frame_time = animation_state
            .duration
            .map(|duration| animation_state.time * animation.frames.len() as u32 / duration.max(1))
            .unwrap_or_else(|| (animation_state.time as f32 / factor) as u32);

        let frame_index = match animation_state.looping {
            true => frame_time as usize % animation.frames.len(),
            false => (frame_time as usize).min(animation.frames.len().saturating_sub(1)),
        };

        // Remove Doridori animation from Player
        let frame_index =
            match self.entity_type == EntityType::Player && animation_state.action_type == AnimationActionType::Idle && !self.animated_idle
            {
                true => 0,
                false => frame_index,
            };

        (animation_index, frame_index)
    }

    /// The frame for an ACT direction that already includes the camera (see `Common::sprite_direction`).
    pub fn get_frame(&self, animation_state: &AnimationState, direction: usize) -> &AnimationFrame {
        let (animation_index, frame_index) = self.frame_position(animation_state, direction & 7);
        &self.animations[animation_index].frames[frame_index]
    }

    /// Report the ACT motion and placement used by the rendered,
    /// camera-relative falcon.
    pub fn falcon_state(&self, animation_state: &AnimationState, direction: usize) -> Option<FalconState> {
        let part = self.loaded_parts.iter().position(|part| part.starts_with("Falcon|"))?;
        let pair = self.animation_pair.get(part)?;
        let direction = direction & 7;
        let (action_index, frame_index) = self.frame_position(animation_state, direction);
        let body_motions = self.animations.get(action_index)?.frames.len();
        let (action, motion) =
            PartRole::Falcon.companion_action(action_index, frame_index, body_motions, pair.actions.actions.len(), |action| {
                pair.actions.actions.get(action).map_or(1, |action| action.motions.len())
            })?;
        let walking = animation_state.is_walking();
        let body_motion = if action_index < 8 { 0 } else { frame_index };
        let anchor = self
            .animation_pair
            .first()?
            .actions
            .actions
            .get(action_index)?
            .motions
            .get(body_motion)?
            .attach_points
            .first()
            .map(|point| point.position)
            .unwrap_or_else(Vector2::zero);
        let sprite_offset = pair
            .actions
            .actions
            .get(action)?
            .motions
            .get(motion)?
            .sprite_clips
            .first()?
            .position;
        // Read the offset retained by the merged frame that rendering consumes;
        // recomputing anchor + ACT offset here would hide a placement regression.
        let drawn = self
            .animations
            .get(action_index)?
            .frames
            .get(frame_index)?
            .frame_parts
            .iter()
            .find(|frame| frame.animation_index == part)?;
        let offset = drawn.offset;
        let delay = self.delays[action_index % self.delays.len()];
        Some(FalconState {
            action,
            motion,
            sprite_number: drawn.sprite_number,
            walking,
            direction,
            elapsed_ms: animation_state.time,
            frame_ms: delay * animation_state.factor.unwrap_or(ACT_INTERVAL_MS),
            body_motion: frame_index,
            body_motions,
            motions: pair.actions.actions[action].motions.len(),
            interval_ms: pair.actions.delays[action] * ACT_INTERVAL_MS,
            body_anchor: [anchor.x, anchor.y],
            sprite_offset: [sprite_offset.x, sprite_offset.y],
            offset: [offset.x, offset.y],
        })
    }

    pub fn calculate_world_matrix(
        &self,
        camera: &dyn Camera,
        frame: &AnimationFrame,
        entity_position: Point3<f32>,
        scale: f32,
    ) -> Matrix4<f32> {
        // Offset the image to below the ground by frame.offset.y.
        // Add 0.5 to change from center of pixel to the lower border of pixel
        let origin_y = -frame.offset.y as f32 + 0.5;
        // TODO - TBD : Change the entity z coordinate to 0.0.
        // Add 1.0 in z-coordinate, because the entity is at point with z = 1.0.
        // The operation is performed beforehand to correctly rotate the billboard.
        let origin = Point3::new(0.0, origin_y, 0.0) * SPRITE_SCALE / TILE_SIZE + Vector3::unit_z();
        let size = Vector2::new(frame.size.x as f32, frame.size.y as f32) * (SPRITE_SCALE / TILE_SIZE) * scale;
        camera.billboard_matrix(entity_position, origin, size)
    }

    pub fn get_texture_coordinates(&self) -> (Vector2<f32>, Vector2<f32>) {
        let cell_count = Vector2::new(1, 1);
        let cell_position = Vector2::new(0, 0);
        let texture_size = Vector2::new(1.0 / cell_count.x as f32, 1.0 / cell_count.y as f32);
        let texture_position = Vector2::new(texture_size.x * cell_position.x as f32, texture_size.y * cell_position.y as f32);
        (texture_size, texture_position)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &self,
        instructions: &mut Vec<EntityInstruction>,
        camera: &dyn Camera,
        add_to_picker: bool,
        entity_id: EntityId,
        entity_position: Point3<f32>,
        animation_state: &AnimationState,
        direction: usize,
        fade_alpha: f32,
        scale: f32,
    ) {
        let frame = self.get_frame(animation_state, direction);
        let world_matrix = self.calculate_world_matrix(camera, frame, entity_position, scale);

        for (index, frame_part) in frame.frame_parts.iter().enumerate() {
            let animation_index = frame_part.animation_index;
            if animation_index == usize::MAX {
                continue;
            }
            let sprite_number = frame_part.sprite_number;
            let texture = &self.animation_pair[animation_index].sprites.textures[sprite_number];

            let frame_size = Vector2::new(frame.size.x as f32, frame.size.y as f32);

            let (texture_size, texture_position) = self.get_texture_coordinates();
            let (depth_offset, curvature) = camera.calculate_depth_offset_and_curvature(&world_matrix, SPRITE_SCALE, SPRITE_SCALE);

            let position = world_matrix.transform_point(Point3::from_value(0.0));
            let distance = camera.distance_to(position);
            let color = frame_part.color * fade_alpha;

            instructions.push(EntityInstruction {
                world: world_matrix,
                frame_part_transform: frame_part.affine_matrix,
                texture_position,
                texture_size,
                frame_size,
                depth_offset,
                extra_depth_offset: 0.005 * index as f32,
                curvature,
                color,
                mirror: frame_part.mirror,
                entity_id,
                add_to_picker,
                texture: texture.clone(),
                distance,
            });
        }
    }

    #[cfg(feature = "debug")]
    #[allow(clippy::too_many_arguments)]
    pub fn render_debug(
        &self,
        instructions: &mut Vec<DebugRectangleInstruction>,
        camera: &dyn Camera,
        entity_position: Point3<f32>,
        animation_state: &AnimationState,
        direction: usize,
        color_external: Color,
        color_internal: Color,
        scale: f32,
    ) {
        let frame = self.get_frame(animation_state, direction);
        let world_matrix = self.calculate_world_matrix(camera, frame, entity_position, scale);
        instructions.push(DebugRectangleInstruction {
            world: world_matrix,
            color: color_external,
        });
        instructions.push(DebugRectangleInstruction {
            world: world_matrix * frame.horizontal_matrix,
            color: color_external,
        });
        instructions.push(DebugRectangleInstruction {
            world: world_matrix * frame.vertical_matrix,
            color: color_external,
        });

        for frame_part in frame.frame_parts.iter() {
            instructions.push(DebugRectangleInstruction {
                world: world_matrix * frame_part.affine_matrix,
                color: color_internal,
            });
        }
    }
}
