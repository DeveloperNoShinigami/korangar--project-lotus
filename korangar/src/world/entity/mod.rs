pub mod cart;
pub mod equipment_folder;
pub mod exe_table;
pub mod facing;
mod granny;
mod look;
mod player_traits;

use std::string::String;
use std::sync::Arc;

use arrayvec::ArrayVec;
use cgmath::{EuclideanSpace, Point3, VectorSpace};
#[cfg(feature = "debug")]
use cgmath::Vector2;
use korangar_audio::{AudioEngine, SoundEffectKey};
#[cfg(feature = "debug")]
use korangar_debug::logging::Colorize;
use korangar_interface::element::StateElement;
use korangar_interface::window::{StateWindow, Window};
use korangar_networking::{EntityData, EntityLookData};
use ragnarok_packets::{
    AccountId, CharacterInformation, ClientTick, DisappearanceReason, EntityId, JobId, Sex, StatType, TilePosition,
    WorldPosition,
};
use rust_state::{Path, RustState, VecItem};
#[cfg(feature = "debug")]
use smallvec::smallvec_inline;
#[cfg(feature = "debug")]
use wgpu::BufferUsages;
use wgpu::{Device, Queue};

use self::granny::GrannyActor;
pub use self::look::*;
pub use self::player_traits::*;
#[cfg(feature = "debug")]
use crate::graphics::reduce_vertices;
#[cfg(feature = "debug")]
use crate::graphics::{BindlessSupport, DebugRectangleInstruction};
use crate::graphics::{EntityInstruction, ModelBatch, ModelInstruction, ScreenPosition, ScreenSize};
use crate::loaders::{GameFileLoader, GrannyModel};
#[cfg(feature = "debug")]
use crate::loaders::{GAT_TILE_SIZE, split_mesh_by_texture};
use crate::renderer::GameInterfaceRenderer;
#[cfg(feature = "debug")]
use crate::renderer::MarkerRenderer;
use crate::state::ClientState;
use crate::state::theme::{InterfaceThemeType, WorldTheme};
use crate::world::{
    ActionEvent, AnimationData, AnimationState, Camera, FadeDirection, FadeState, IsBabyJob, JobIdentity, Library, MAX_WALK_PATH_SIZE, Map,
    PathFinder,
};
#[cfg(feature = "debug")]
use crate::world::{MarkerIdentifier, SubMesh};
#[cfg(feature = "debug")]
use crate::{Buffer, Color, ModelVertex};

const SOUND_COOLDOWN_DURATION: u32 = 200;
const SPATIAL_SOUND_RANGE: f32 = 250.0;
const FADE_IN_DURATION_MS: u32 = 500;
const BABY_JOB_SCALE: f32 = 0.75;

#[derive(Clone)]
pub enum ResourceState<T> {
    Available(T),
    Unavailable,
    Requested,
}

impl<T> ResourceState<T> {
    pub fn as_option(&self) -> Option<&T> {
        match self {
            ResourceState::Available(value) => Some(value),
            _requested_or_unavailable => None,
        }
    }
}

#[derive(Clone, RustState, StateElement)]
pub struct Movement {
    #[hidden_element]
    steps: ArrayVec<Step, MAX_WALK_PATH_SIZE>,
    starting_timestamp: u32,
    #[cfg(feature = "debug")]
    #[hidden_element]
    pub pathing: Option<Pathing>,
}

impl Movement {
    pub fn new(steps: ArrayVec<Step, MAX_WALK_PATH_SIZE>, starting_timestamp: u32) -> Self {
        Self {
            steps,
            starting_timestamp,
            #[cfg(feature = "debug")]
            pathing: None,
        }
    }
}

#[cfg(feature = "debug")]
#[derive(Clone)]
pub struct Pathing {
    pub vertex_buffer: Arc<Buffer<ModelVertex>>,
    pub index_buffer: Arc<Buffer<u32>>,
    pub submeshes: Vec<SubMesh>,
}

#[derive(Copy, Clone)]
pub struct Step {
    arrival_position: TilePosition,
    arrival_timestamp: u32,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum EntityType {
    /// No body (CNpc 0x82B4E0): the box-only job 111 keeps a pick box; the no-body jobs are not kept at all.
    Hidden,
    Monster,
    Npc,
    Player,
    Warp,
    /// Neither NPC, monster nor player to the exe (homunculi, mercenaries): no talk, no attack.
    Other,
}

impl EntityType {
    /// The body the exe builds for an actor from its job and the object type of the appear packet; what the mouse does
    /// with it is [`Entity::pick`].
    pub fn new(job_id: JobId, object_type: u8) -> Self {
        exe_table::table().entity_type(job_id, object_type)
    }
}

#[derive(Copy, Clone, Default)]
pub struct SoundState {
    previous_key: Option<SoundEffectKey>,
    last_played_at: Option<ClientTick>,
}

impl SoundState {
    pub fn update(
        &mut self,
        audio_engine: &AudioEngine<GameFileLoader>,
        position: Point3<f32>,
        sound_effect_key: SoundEffectKey,
        client_tick: ClientTick,
    ) {
        let should_play = if Some(sound_effect_key) == self.previous_key
            && let Some(last_tick) = self.last_played_at
        {
            (client_tick.0.wrapping_sub(last_tick.0)) >= SOUND_COOLDOWN_DURATION
        } else {
            true
        };

        if should_play {
            audio_engine.play_spatial_sound_effect(sound_effect_key, position, SPATIAL_SOUND_RANGE);
            self.last_played_at = Some(client_tick);
            self.previous_key = Some(sound_effect_key);
        }
    }
}

#[derive(Clone, RustState, StateElement)]
pub struct Common {
    pub entity_id: EntityId,
    pub job_id: JobId,
    pub health_points: usize,
    pub maximum_health_points: usize,
    pub movement_speed: usize,
    /// Rotation in degrees as the exe keeps it (`[actor+0x4C]`, 0 south, 90 east), see [`facing`].
    pub rotation: f32,
    pub head_direction: usize,
    pub sex: Sex,
    /// Equipment view ids, palettes and option bits of the entity (R2).
    #[hidden_element]
    pub look: EntityLookData,

    #[hidden_element]
    pub entity_type: EntityType,
    pub active_movement: Option<Movement>,
    pub animation_data: Option<Arc<AnimationData>>,
    pub tile_position: TilePosition,
    pub world_position: Point3<f32>,
    pub scale: f32,
    #[hidden_element]
    details: ResourceState<String>,
    #[hidden_element]
    animation_state: AnimationState,
    stopped_moving: bool,
    #[hidden_element]
    sound_state: SoundState,
    #[hidden_element]
    fade_state: FadeState,
    /// A `.gr2` job (`C3dGrannyGameActor`, factory `0x7778F9`).
    #[hidden_element]
    granny: Option<GrannyActor>,
    /// The job sprite name is a `.gr2` (`0x7778F9`), loaded or not.
    #[hidden_element]
    granny_job: bool,
}

fn is_granny_job(library: &Library, job_id: JobId) -> bool {
    library.get::<JobIdentity>(job_id).to_string().to_ascii_lowercase().contains(".gr2")
}

fn get_entity_part_files(library: &Library, entity_type: EntityType, job_id: JobId, sex: Sex, look: &EntityLookData) -> Vec<String> {
    match entity_type {
        EntityType::Player => player_part_files(library, job_id, sex, look),
        _ => vec![format!(
            "{}\\{}",
            exe_table::table().sprite_folder(job_id),
            library.get::<JobIdentity>(job_id).to_string()
        )],
    }
}

impl Common {
    /// Texture selected by the actual live world frame (no independent reload).
    #[cfg(feature = "mcp")]
    pub fn head_render(&self, camera: &dyn Camera) -> Option<(Arc<crate::graphics::Texture>, serde_json::Value)> {
        let animation = self.animation_data.as_ref()?;
        let head = animation.loaded_parts.iter().position(|part| part.starts_with("Head|"))?;
        let frame = animation.get_frame(&self.animation_state, self.sprite_direction(camera));
        let part = frame.frame_parts.iter().find(|part| part.animation_index == head)?;
        let texture = animation.animation_pair[head].sprites.textures.get(part.sprite_number)?.clone();
        let size = texture.get_size();
        let metadata = serde_json::json!({
            "file": animation.loaded_parts[head], "sprite_number": part.sprite_number,
            "width": size.width, "height": size.height, "texture_id": texture.get_id(),
            "probe_x": 16, "probe_y": 16,
        });
        Some((texture, metadata))
    }

    /// Camera-relative ACT action, motion and rendered placement of the
    /// player's falcon.
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub fn falcon_state(&self, camera: &dyn Camera) -> Option<crate::world::FalconState> {
        self.animation_data
            .as_ref()?
            .falcon_state(&self.animation_state, self.sprite_direction(camera))
    }

    /// Roles of the parts in the frame drawn now, back to front (dev interface; w3-f2-attack-look).
    #[cfg(feature = "mcp")]
    pub fn drawn_parts(&self, camera: &dyn Camera) -> Vec<String> {
        let Some(animation) = self.animation_data.as_ref() else {
            return Vec::new();
        };
        let mut roles: Vec<String> = Vec::new();
        for part in &animation.get_frame(&self.animation_state, self.sprite_direction(camera)).frame_parts {
            let role = animation.loaded_parts.get(part.animation_index).and_then(|part| part.split_once('|'));
            if let Some((role, _)) = role
                && roles.last().map(String::as_str) != Some(role)
            {
                roles.push(role.to_string());
            }
        }
        roles
    }

    /// The ACT direction the body is drawn with (0x74A760): from the rotation, the camera longitude and, for the
    /// bucket rule, the job and the current action.
    pub fn sprite_direction(&self, camera: &dyn Camera) -> usize {
        let centred = facing::centred(self.job_id.0 as u32, self.action() * 8);
        facing::sprite_direction(camera.longitude(), self.rotation, centred)
    }

    /// The ACT action being played (stand 0, walk 1, ..., attack 5 / 10 / 11, cast 12 for players).
    pub fn action(&self) -> usize {
        self.animation_state.action_base(self.entity_type)
    }

    pub fn new(
        library: &Library,
        entity_data: &EntityData,
        tile_position: TilePosition,
        world_position: Point3<f32>,
        client_tick: ClientTick,
    ) -> Self {
        let entity_id = entity_data.entity_id;
        let job_id = entity_data.job_id;
        let head_direction = entity_data.head_direction;
        // The appear packets carry the server direction; the packet reader turned it into the ACT direction (12 - d).
        let server_direction = (12 - u16::from(entity_data.position.direction)) as u8 & 7;
        let rotation = facing::server_rotation(server_direction);

        let movement_speed = entity_data.movement_speed as usize;
        let health_points = entity_data.health_points as usize;
        let maximum_health_points = entity_data.maximum_health_points as usize;
        let sex = entity_data.sex;

        let active_movement = None;
        let entity_type = EntityType::new(job_id, entity_data.look.object_type);

        let details = ResourceState::Unavailable;
        let animation_state = AnimationState::new(entity_type, client_tick);
        let scale = match library.get::<IsBabyJob>(job_id) {
            IsBabyJob(true) => BABY_JOB_SCALE,
            IsBabyJob(false) => 1.0,
        };

        Self {
            tile_position,
            world_position,
            entity_id,
            job_id,
            rotation,
            head_direction,
            sex,
            look: entity_data.look,
            active_movement,
            entity_type,
            movement_speed,
            health_points,
            maximum_health_points,
            animation_data: None,
            details,
            animation_state,
            stopped_moving: false,
            sound_state: SoundState::default(),
            fade_state: FadeState::new(FADE_IN_DURATION_MS, client_tick),
            scale,
            granny: None,
            granny_job: is_granny_job(library, job_id),
        }
    }

    pub fn get_entity_part_files(&self, library: &Library) -> Vec<String> {
        get_entity_part_files(library, self.entity_type, self.job_id, self.sex, &self.look)
    }

    /// Option bits (peco mount, ...) of the entity. The caller reloads the
    /// animation with `get_entity_part_files`.
    pub fn is_dead(&self) -> bool {
        self.animation_state.is_dead()
    }

    /// `V_MOTION` of the companion AI ([actor+0x70], the `SetState` value 0x75FDB0): MOTION_STAND 0, MOVE 1, ATTACK 2, DEAD 3,
    /// hurt 4, pickup 5, sit 6, skill 7. (The writers of 4 and of MOTION_ATTACK2 9 are computed values in the exe: unproven.)
    pub fn ai_motion(&self) -> i32 {
        let state = &self.animation_state;
        if state.is_dead() {
            3
        } else if state.is_attack() {
            2
        } else if state.is_casting() {
            7
        } else if state.is_sitting() {
            6
        } else if state.is_pickup() {
            5
        } else if state.is_hurt() {
            4
        } else if state.is_walking() || self.active_movement.is_some() {
            1
        } else {
            0
        }
    }

    pub fn is_death_animation_over(&self) -> bool {
        if let Some(granny) = self.granny.as_ref() {
            return self.is_dead() && granny.is_death_motion_over();
        }

        match self.animation_data.as_ref() {
            Some(animation_data) => self.is_dead() && animation_data.is_animation_over(&self.animation_state),
            None => false,
        }
    }

    pub fn is_fading(&self) -> bool {
        self.fade_state.is_fading()
    }

    pub fn update(&mut self, audio_engine: &AudioEngine<GameFileLoader>, map: &Map, camera: &dyn Camera, client_tick: ClientTick) {
        self.update_movement(map, client_tick);
        self.animation_state.update(client_tick);

        if self.fade_state.is_fading() && self.fade_state.is_done_fading_in(client_tick) {
            self.fade_state = FadeState::Opaque;
        }

        if let Some(animation_data) = self.animation_data.as_ref() {
            if animation_data.is_animation_over(&self.animation_state)
                && (self.animation_state.is_attack() || self.animation_state.is_pickup())
            {
                // 0x83A3B1: a player's attack2 ends in the ready stance, where the weapon and shield stay drawn; mounted
                // players have none (0x83A181). Attack3, pick-up and monster attacks end in the stand.
                match self.animation_state.ends_in_ready() && !is_mounted(self.job_id, self.look.options) {
                    true => self.animation_state.ready(self.entity_type, client_tick),
                    false => self.animation_state.idle(self.entity_type, client_tick),
                }
            }

            let frame = animation_data.get_frame(&self.animation_state, self.sprite_direction(camera));

            match frame.event {
                Some(ActionEvent::Sound { key }) => {
                    self.sound_state.update(audio_engine, self.world_position, key, client_tick);
                }
                Some(ActionEvent::Attack) => {
                    // TODO: NHA What do we need to do at this event? Other
                    //       clients are playing the attackers weapon attack
                    //       sound using this event.
                }
                None | Some(ActionEvent::Unknown) => { /* Nothing to do */ }
            }
        }
    }

    fn update_movement(&mut self, map: &Map, client_tick: ClientTick) {
        self.stopped_moving = false;

        if let Some(active_movement) = self.active_movement.take() {
            let last_step = active_movement.steps.last().unwrap();

            if client_tick.0 > last_step.arrival_timestamp {
                self.set_position(map, last_step.arrival_position, client_tick);
                self.stopped_moving = true;
            } else {
                let mut last_step_index = 0;
                while active_movement.steps[last_step_index + 1].arrival_timestamp < client_tick.0 {
                    last_step_index += 1;
                }

                let last_step = active_movement.steps[last_step_index];
                let next_step = active_movement.steps[last_step_index + 1];

                self.tile_position = next_step.arrival_position;

                let Some(last_step_position) = map.get_world_position(last_step.arrival_position) else {
                    self.active_movement = active_movement.into();
                    return;
                };
                let Some(next_step_position) = map.get_world_position(next_step.arrival_position) else {
                    self.active_movement = active_movement.into();
                    return;
                };

                // The exe turns a walking actor along its movement (atan2 of the position change, 0x74EC6F-0x74ECD8).
                if let Some(rotation) = facing::turn(last_step_position, next_step_position) {
                    self.rotation = rotation;
                }

                let clamped_tick = u32::max(last_step.arrival_timestamp, client_tick.0);
                let total = next_step.arrival_timestamp - last_step.arrival_timestamp;
                let offset = clamped_tick - last_step.arrival_timestamp;

                let movement_elapsed = (1.0 / total as f32) * offset as f32;
                let position = last_step_position.to_vec().lerp(next_step_position.to_vec(), movement_elapsed);

                self.world_position = Point3::from_vec(position);
                self.active_movement = active_movement.into();
            }
        }
    }

    fn set_position(&mut self, map: &Map, position: TilePosition, client_tick: ClientTick) {
        let Some(world_position) = map.get_world_position(position) else {
            #[cfg(feature = "debug")]
            korangar_debug::logging::print_debug!("[{}] entity position is out of map bounds", "error".red());
            return;
        };

        self.tile_position = position;
        self.world_position = world_position;
        self.active_movement = None;
        self.animation_state.idle(self.entity_type, client_tick);
    }

    pub fn move_from_to(
        &mut self,
        map: &Map,
        path_finder: &mut PathFinder,
        start: TilePosition,
        goal: TilePosition,
        starting_timestamp: ClientTick,
    ) {
        if let Some(path) = path_finder.find_walkable_path(map, start, goal) {
            if path.len() <= 1 {
                return;
            }

            let mut last_timestamp = starting_timestamp.0;
            let mut last_position: Option<TilePosition> = None;

            let steps: ArrayVec<Step, MAX_WALK_PATH_SIZE> = path
                .iter()
                .map(|&step| {
                    if let Some(position) = last_position {
                        const DIAGONAL_MULTIPLIER: f32 = 1.4;

                        let speed = match position.x == step.x || position.y == step.y {
                            // `true` means we are moving orthogonally
                            true => self.movement_speed as u32,
                            // `false` means we are moving diagonally
                            false => (self.movement_speed as f32 * DIAGONAL_MULTIPLIER) as u32,
                        };

                        let arrival_position = step;
                        let arrival_timestamp = last_timestamp + speed;

                        last_timestamp = arrival_timestamp;
                        last_position = Some(arrival_position);

                        Step {
                            arrival_position,
                            arrival_timestamp,
                        }
                    } else {
                        last_position = Some(start);

                        Step {
                            arrival_position: start,
                            arrival_timestamp: last_timestamp,
                        }
                    }
                })
                .collect();

            // If there is only a single step the player is already on the correct tile.
            if steps.len() > 1 {
                self.active_movement = Movement::new(steps, starting_timestamp.0).into();

                if !self.animation_state.is_walking() {
                    self.animation_state.walk(self.entity_type, self.movement_speed, starting_timestamp);
                }
            }
        }
    }

    #[cfg(feature = "debug")]
    fn pathing_texture_coordinates(steps: &[Step], step: Vector2<usize>, index: usize) -> ([Vector2<f32>; 4], i32) {
        if steps.len() - 1 == index {
            return (
                [
                    Vector2::new(0.0, 1.0),
                    Vector2::new(1.0, 1.0),
                    Vector2::new(0.0, 0.0),
                    Vector2::new(1.0, 0.0),
                ],
                0,
            );
        }

        let arrival_position = steps[index + 1].arrival_position;
        let delta = Vector2::new(
            arrival_position.x as isize - step.x as isize,
            arrival_position.y as isize - step.y as isize,
        );

        match delta {
            Vector2 { x: 1, y: 0 } => (
                [
                    Vector2::new(0.0, 0.0),
                    Vector2::new(1.0, 0.0),
                    Vector2::new(0.0, 1.0),
                    Vector2::new(1.0, 1.0),
                ],
                1,
            ),
            Vector2 { x: -1, y: 0 } => (
                [
                    Vector2::new(1.0, 0.0),
                    Vector2::new(0.0, 0.0),
                    Vector2::new(1.0, 1.0),
                    Vector2::new(0.0, 1.0),
                ],
                1,
            ),
            Vector2 { x: 0, y: 1 } => (
                [
                    Vector2::new(0.0, 0.0),
                    Vector2::new(0.0, 1.0),
                    Vector2::new(1.0, 0.0),
                    Vector2::new(1.0, 1.0),
                ],
                1,
            ),
            Vector2 { x: 0, y: -1 } => (
                [
                    Vector2::new(1.0, 0.0),
                    Vector2::new(1.0, 1.0),
                    Vector2::new(0.0, 0.0),
                    Vector2::new(0.0, 1.0),
                ],
                1,
            ),
            Vector2 { x: 1, y: 1 } => (
                [
                    Vector2::new(0.0, 1.0),
                    Vector2::new(0.0, 0.0),
                    Vector2::new(1.0, 1.0),
                    Vector2::new(1.0, 0.0),
                ],
                2,
            ),
            Vector2 { x: -1, y: 1 } => (
                [
                    Vector2::new(0.0, 0.0),
                    Vector2::new(0.0, 1.0),
                    Vector2::new(1.0, 0.0),
                    Vector2::new(1.0, 1.0),
                ],
                2,
            ),
            Vector2 { x: 1, y: -1 } => (
                [
                    Vector2::new(1.0, 1.0),
                    Vector2::new(1.0, 0.0),
                    Vector2::new(0.0, 1.0),
                    Vector2::new(0.0, 0.0),
                ],
                2,
            ),
            Vector2 { x: -1, y: -1 } => (
                [
                    Vector2::new(1.0, 0.0),
                    Vector2::new(1.0, 1.0),
                    Vector2::new(0.0, 0.0),
                    Vector2::new(0.0, 1.0),
                ],
                2,
            ),
            _other => panic!("incorrent pathing"),
        }
    }

    #[cfg(feature = "debug")]
    pub fn generate_pathing_mesh(&mut self, device: &Device, queue: &Queue, bindless_support: BindlessSupport, map: &Map) {
        use crate::{Color, NativeModelVertex};

        const PATHING_MESH_OFFSET: f32 = 0.95;

        let mut pathing_native_vertices = Vec::new();

        let Some(active_movement) = self.active_movement.as_mut() else {
            return;
        };

        let mesh_color = match self.entity_type {
            EntityType::Player => Color::rgb_u8(25, 250, 225),
            EntityType::Npc => Color::rgb_u8(170, 250, 25),
            EntityType::Monster => Color::rgb_u8(250, 100, 25),
            _ => Color::WHITE,
        };

        for (index, Step { arrival_position, .. }) in active_movement.steps.iter().copied().enumerate() {
            let Some(tile) = map.get_tile(arrival_position) else {
                korangar_debug::logging::print_debug!("[{}] movement is out of map bounds", "error".red());
                continue;
            };

            let offset = Vector2::new(
                arrival_position.x as f32 * GAT_TILE_SIZE,
                arrival_position.y as f32 * GAT_TILE_SIZE,
            );

            let first_position = Point3::new(offset.x, tile.southwest_corner_height + PATHING_MESH_OFFSET, offset.y);
            let second_position = Point3::new(
                offset.x + GAT_TILE_SIZE,
                tile.southeast_corner_height + PATHING_MESH_OFFSET,
                offset.y,
            );
            let third_position = Point3::new(
                offset.x,
                tile.northwest_corner_height + PATHING_MESH_OFFSET,
                offset.y + GAT_TILE_SIZE,
            );
            let fourth_position = Point3::new(
                offset.x + GAT_TILE_SIZE,
                tile.northeast_corner_height + PATHING_MESH_OFFSET,
                offset.y + GAT_TILE_SIZE,
            );

            let first_normal = NativeModelVertex::calculate_normal(first_position, second_position, third_position);
            let second_normal = NativeModelVertex::calculate_normal(third_position, second_position, fourth_position);

            let (texture_coordinates, texture_index) = Self::pathing_texture_coordinates(
                &active_movement.steps,
                Vector2::new(arrival_position.x as usize, arrival_position.y as usize),
                index,
            );

            if let Some(first_normal) = first_normal {
                pathing_native_vertices.push(NativeModelVertex::new(
                    first_position,
                    first_normal,
                    texture_coordinates[0],
                    texture_index,
                    mesh_color,
                    0.0,
                    smallvec_inline![0; 3],
                ));
                pathing_native_vertices.push(NativeModelVertex::new(
                    second_position,
                    first_normal,
                    texture_coordinates[1],
                    texture_index,
                    mesh_color,
                    0.0,
                    smallvec_inline![0; 3],
                ));
                pathing_native_vertices.push(NativeModelVertex::new(
                    third_position,
                    first_normal,
                    texture_coordinates[2],
                    texture_index,
                    mesh_color,
                    0.0,
                    smallvec_inline![0; 3],
                ));
            }

            if let Some(second_normal) = second_normal {
                pathing_native_vertices.push(NativeModelVertex::new(
                    third_position,
                    second_normal,
                    texture_coordinates[2],
                    texture_index,
                    mesh_color,
                    0.0,
                    smallvec_inline![0; 3],
                ));
                pathing_native_vertices.push(NativeModelVertex::new(
                    second_position,
                    second_normal,
                    texture_coordinates[1],
                    texture_index,
                    mesh_color,
                    0.0,
                    smallvec_inline![0; 3],
                ));
                pathing_native_vertices.push(NativeModelVertex::new(
                    fourth_position,
                    second_normal,
                    texture_coordinates[3],
                    texture_index,
                    mesh_color,
                    0.0,
                    smallvec_inline![0; 3],
                ));
            }
        }

        let pathing_vertices = NativeModelVertex::convert_to_model_vertices(pathing_native_vertices, None);
        let (pathing_vertices, mut pathing_indices) = reduce_vertices(&pathing_vertices);

        let submeshes = match bindless_support {
            BindlessSupport::Full | BindlessSupport::Limited => {
                vec![SubMesh {
                    index_offset: 0,
                    index_count: pathing_indices.len() as u32,
                    base_vertex: 0,
                    texture_index: 0,
                    transparent: true,
                }]
            }
            BindlessSupport::None => split_mesh_by_texture(&pathing_vertices, &mut pathing_indices, None, None, None),
        };

        if let Some(pathing) = active_movement.pathing.as_mut() {
            pathing.vertex_buffer.write_exact(queue, pathing_vertices.as_slice());
            pathing.submeshes = submeshes;
        } else {
            let pathing_vertex_buffer = Arc::new(Buffer::with_data(
                device,
                queue,
                "pathing vertex buffer",
                BufferUsages::VERTEX | BufferUsages::COPY_DST,
                &pathing_vertices,
            ));

            let pathing_index_buffer = Arc::new(Buffer::with_data(
                device,
                queue,
                "pathing index buffer",
                BufferUsages::INDEX | BufferUsages::COPY_DST,
                &pathing_indices,
            ));

            active_movement.pathing = Some(Pathing {
                vertex_buffer: pathing_vertex_buffer,
                index_buffer: pathing_index_buffer,
                submeshes,
            });
        }
    }

    pub fn render(&self, instructions: &mut Vec<EntityInstruction>, camera: &dyn Camera, add_to_picker: bool, client_tick: ClientTick) {
        if let Some(animation_data) = self.animation_data.as_ref() {
            animation_data.render(
                instructions,
                camera,
                add_to_picker,
                self.entity_id,
                self.world_position,
                &self.animation_state,
                self.sprite_direction(camera),
                self.fade_state.calculate_alpha(client_tick),
                self.scale,
            );
        }
    }

    /// Name of the Granny model drawn for this entity.
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub fn granny_model_name(&self) -> Option<&str> {
        self.granny.as_ref().map(GrannyActor::model_name)
    }

    pub fn update_granny(&mut self, device: &Device, queue: &Queue, client_tick: ClientTick) {
        if let Some(granny) = self.granny.as_mut() {
            granny.update(device, queue, self.animation_state.granny_motion(), client_tick);
        }
    }

    pub fn render_granny(
        &self,
        model_instructions: &mut Vec<ModelInstruction>,
        model_batches: &mut Vec<ModelBatch>,
        client_tick: ClientTick,
    ) {
        if let Some(granny) = self.granny.as_ref() {
            granny.render(
                model_instructions,
                model_batches,
                self.world_position,
                self.rotation,
                self.fade_state.calculate_alpha(client_tick),
            );
        }
    }

    #[cfg(feature = "debug")]
    pub fn render_debug(&self, instructions: &mut Vec<DebugRectangleInstruction>, camera: &dyn Camera) {
        if let Some(animation_data) = self.animation_data.as_ref() {
            animation_data.render_debug(
                instructions,
                camera,
                self.world_position,
                &self.animation_state,
                self.sprite_direction(camera),
                Color::rgb_u8(255, 0, 0),
                Color::rgb_u8(0, 255, 0),
                self.scale,
            );
        }
    }

    #[cfg(feature = "debug")]
    pub fn render_marker(
        &self,
        renderer: &mut impl MarkerRenderer,
        camera: &dyn Camera,
        marker_identifier: MarkerIdentifier,
        hovered: bool,
    ) {
        renderer.render_marker(camera, marker_identifier, self.world_position, hovered);
    }
}

#[derive(Clone, RustState, StateWindow)]
pub struct Player {
    common: Common,
    pub hair_id: usize,
    pub spell_points: usize,
    pub activity_points: usize,
    pub maximum_spell_points: usize,
    pub maximum_activity_points: usize,
    pub base_level: usize,
    pub job_level: usize,
    pub stat_points: u32,
    pub strength: i32,
    pub bonus_strength: i32,
    pub strength_stat_points_cost: u8,
    pub agility: i32,
    pub bonus_agility: i32,
    pub agility_stat_points_cost: u8,
    pub vitality: i32,
    pub bonus_vitality: i32,
    pub vitality_stat_points_cost: u8,
    pub intelligence: i32,
    pub bonus_intelligence: i32,
    pub intelligence_stat_points_cost: u8,
    pub dexterity: i32,
    pub bonus_dexterity: i32,
    pub dexterity_stat_points_cost: u8,
    pub luck: i32,
    pub bonus_luck: i32,
    pub luck_stat_points_cost: u8,
    pub attack_speed: u32,
    pub skill_points: u32,
    pub name: String,
    pub base_experience: u64,
    pub next_base_experience: u64,
    pub job_experience: u64,
    pub next_job_experience: u64,
    pub weight: u32,
    pub maximum_weight: u32,
    pub zeny: u32,
    pub attack1: u32,
    pub attack2: u32,
    pub magic_attack1: u32,
    pub magic_attack2: u32,
    pub hit: u32,
    pub flee1: u32,
    pub flee2: u32,
    pub defense1: u32,
    pub defense2: u32,
    pub magic_defense1: u32,
    pub magic_defense2: u32,
    pub critical: u32,
    /// POW..CRT, the trait points and the derived trait values (4th jobs), see [PlayerTraits].
    #[hidden_element]
    pub traits: PlayerTraits,
}

impl Player {
    /// This function creates the player entity free-floating in the
    /// "void". When a new map is loaded on map change, the server sends
    /// the correct position we need to position the player to.
    pub fn new(library: &Library, account_id: AccountId, character_information: &CharacterInformation, client_tick: ClientTick) -> Self {
        let hair_id = character_information.head as usize;
        let spell_points = character_information.spell_points as usize;
        let activity_points = 0;
        let maximum_spell_points = character_information.maximum_spell_points as usize;
        let maximum_activity_points = 0;
        let base_level = character_information.base_level as usize;
        let job_level = character_information.job_level as usize;
        let stat_points = character_information.stat_points as u32;

        let entity_data = EntityData::from_character(account_id, character_information, WorldPosition::origin());
        let tile_position = TilePosition::new(0, 0);
        let position = Point3::origin();

        let mut common = Common::new(library, &entity_data, tile_position, position, client_tick);
        // Player's own character should not fade in.
        common.fade_state = FadeState::Opaque;

        Self {
            common,
            hair_id,
            spell_points,
            activity_points,
            maximum_spell_points,
            maximum_activity_points,
            base_level,
            job_level,
            stat_points,
            strength: character_information.strength as i32,
            bonus_strength: 0,
            strength_stat_points_cost: 0,
            agility: character_information.agility as i32,
            bonus_agility: 0,
            agility_stat_points_cost: 0,
            vitality: character_information.vitality as i32,
            bonus_vitality: 0,
            vitality_stat_points_cost: 0,
            intelligence: character_information.intelligence as i32,
            bonus_intelligence: 0,
            intelligence_stat_points_cost: 0,
            dexterity: character_information.dexterity as i32,
            bonus_dexterity: 0,
            dexterity_stat_points_cost: 0,
            luck: character_information.luck as i32,
            bonus_luck: 0,
            luck_stat_points_cost: 0,
            attack_speed: 0,
            skill_points: 0,
            name: character_information.name.clone(),
            base_experience: character_information.experience.max(0) as u64,
            next_base_experience: 0,
            job_experience: character_information.job_experience.max(0) as u64,
            next_job_experience: 0,
            weight: 0,
            maximum_weight: 0,
            zeny: character_information.money.max(0) as u32,
            attack1: 0,
            attack2: 0,
            magic_attack1: 0,
            magic_attack2: 0,
            hit: 0,
            flee1: 0,
            flee2: 0,
            defense1: 0,
            defense2: 0,
            magic_defense1: 0,
            magic_defense2: 0,
            critical: 0,
            traits: PlayerTraits::default(),
        }
    }

    pub fn get_common(&self) -> &Common {
        &self.common
    }

    pub fn get_common_mut(&mut self) -> &mut Common {
        &mut self.common
    }

    pub fn update_stat(&mut self, stat_type: StatType) {
        match stat_type {
            StatType::MaximumHealthPoints(value) => self.common.maximum_health_points = value as usize,
            StatType::MaximumSpellPoints(value) => self.maximum_spell_points = value as usize,
            StatType::HealthPoints(value) => self.common.health_points = value as usize,
            StatType::SpellPoints(value) => self.spell_points = value as usize,
            StatType::ActivityPoints(value) => self.activity_points = value as usize,
            StatType::MaximumActivityPoints(value) => self.maximum_activity_points = value as usize,
            StatType::MovementSpeed(value) => self.common.movement_speed = value as usize,
            StatType::BaseLevel(value) => self.base_level = value as usize,
            StatType::JobLevel(value) => self.job_level = value as usize,
            StatType::StatPoints(stat_points) => self.stat_points = stat_points,
            StatType::Strength(base, bonus) => {
                self.strength = base;
                self.bonus_strength = bonus;
            }
            StatType::Agility(base, bonus) => {
                self.agility = base;
                self.bonus_agility = bonus;
            }
            StatType::Vitality(base, bonus) => {
                self.vitality = base;
                self.bonus_vitality = bonus;
            }
            StatType::Intelligence(base, bonus) => {
                self.intelligence = base;
                self.bonus_intelligence = bonus;
            }
            StatType::Dexterity(base, bonus) => {
                self.dexterity = base;
                self.bonus_dexterity = bonus;
            }
            StatType::Luck(base, bonus) => {
                self.luck = base;
                self.bonus_luck = bonus;
            }
            StatType::StrengthStatPointCost(cost) => self.strength_stat_points_cost = cost,
            StatType::AgilityStatPointCost(cost) => self.agility_stat_points_cost = cost,
            StatType::VitalityStatPointCost(cost) => self.vitality_stat_points_cost = cost,
            StatType::IntelligenceStatPointCost(cost) => self.intelligence_stat_points_cost = cost,
            StatType::DexterityStatPointCost(cost) => self.dexterity_stat_points_cost = cost,
            StatType::LuckStatPointCost(cost) => self.luck_stat_points_cost = cost,
            StatType::AttackSpeed(attack_speed) => self.attack_speed = attack_speed,
            StatType::SkillPoints(skill_points) => self.skill_points = skill_points,
            StatType::BaseExperience(value) => self.base_experience = value,
            StatType::NextBaseExperience(value) => self.next_base_experience = value,
            StatType::JobExperience(value) => self.job_experience = value,
            StatType::NextJobExperience(value) => self.next_job_experience = value,
            StatType::Weight(value) => self.weight = value,
            StatType::MaximumWeight(value) => self.maximum_weight = value,
            StatType::Zeny(value) => self.zeny = value,
            StatType::Attack1(value) => self.attack1 = value,
            StatType::Attack2(value) => self.attack2 = value,
            StatType::MagicAttack1(value) => self.magic_attack1 = value,
            StatType::MagicAttack2(value) => self.magic_attack2 = value,
            StatType::Hit(value) => self.hit = value,
            StatType::Flee1(value) => self.flee1 = value,
            StatType::Flee2(value) => self.flee2 = value,
            StatType::Defense1(value) => self.defense1 = value,
            StatType::Defense2(value) => self.defense2 = value,
            StatType::MagicDefense1(value) => self.magic_defense1 = value,
            StatType::MagicDefense2(value) => self.magic_defense2 = value,
            StatType::Critical(value) => self.critical = value,
            // The trait stats, their costs and derived values (w4-r28-traits).
            other => {
                self.traits.update(&other);
            }
        }
    }

    pub fn render_status(&self, renderer: &GameInterfaceRenderer, camera: &dyn Camera, theme: &WorldTheme, window_size: ScreenSize) {
        let clip_space_position = camera.view_projection_matrix() * self.common.world_position.to_homogeneous();
        let screen_position = camera.clip_to_screen_space(clip_space_position);
        let final_position = ScreenPosition {
            left: screen_position.x * window_size.width,
            top: screen_position.y * window_size.height + 5.0,
        };

        let bar_width = theme.status_bar.player_bar_width;
        let gap = theme.status_bar.gap;
        let total_height =
            theme.status_bar.health_height + theme.status_bar.spell_point_height + theme.status_bar.activity_point_height + gap * 2.0;

        let mut offset = 0.0;

        let background_position = final_position - theme.status_bar.border_size - ScreenSize::only_width(bar_width / 2.0);

        let background_size = ScreenSize {
            width: bar_width,
            height: total_height,
        } + theme.status_bar.border_size * 2.0;

        renderer.render_rectangle(background_position, background_size, theme.status_bar.background_color);

        renderer.render_bar(
            final_position,
            ScreenSize {
                width: bar_width,
                height: theme.status_bar.health_height,
            },
            theme.status_bar.player_health_color,
            self.common.maximum_health_points as f32,
            self.common.health_points as f32,
        );

        offset += gap + theme.status_bar.health_height;

        renderer.render_bar(
            final_position + ScreenPosition::only_top(offset),
            ScreenSize {
                width: bar_width,
                height: theme.status_bar.spell_point_height,
            },
            theme.status_bar.spell_point_color,
            self.maximum_spell_points as f32,
            self.spell_points as f32,
        );

        offset += gap + theme.status_bar.spell_point_height;

        renderer.render_bar(
            final_position + ScreenPosition::only_top(offset),
            ScreenSize {
                width: bar_width,
                height: theme.status_bar.activity_point_height,
            },
            theme.status_bar.activity_point_color,
            self.maximum_activity_points as f32,
            self.activity_points as f32,
        );
    }

    pub fn get_entity_part_files(&self, library: &Library) -> Vec<String> {
        self.get_common().get_entity_part_files(library)
    }
}

#[derive(Clone, RustState, StateWindow)]
pub struct Npc {
    common: Common,
}

impl Npc {
    pub fn new(
        library: &Library,
        map: &Map,
        path_finder: &mut PathFinder,
        entity_data: EntityData,
        client_tick: ClientTick,
    ) -> Option<Self> {
        let Some(position) = map.get_world_position(entity_data.position.tile_position()) else {
            #[cfg(feature = "debug")]
            korangar_debug::logging::print_debug!(
                "[{}] NPC with id {:?} is out of map bounds",
                "error".red(),
                entity_data.entity_id
            );
            return None;
        };

        let mut common = Common::new(
            library,
            &entity_data,
            entity_data.position.tile_position(),
            position,
            client_tick,
        );

        if let Some(destination) = entity_data.destination {
            common.move_from_to(
                map,
                path_finder,
                entity_data.position.tile_position(),
                destination.tile_position(),
                client_tick,
            );
        }

        Some(Self { common })
    }

    pub fn get_common(&self) -> &Common {
        &self.common
    }

    pub fn get_common_mut(&mut self) -> &mut Common {
        &mut self.common
    }

    pub fn render_status(&self, renderer: &GameInterfaceRenderer, camera: &dyn Camera, theme: &WorldTheme, window_size: ScreenSize) {
        if self.common.entity_type != EntityType::Monster {
            return;
        }

        let clip_space_position = camera.view_projection_matrix() * self.common.world_position.to_homogeneous();
        let screen_position = camera.clip_to_screen_space(clip_space_position);
        let final_position = ScreenPosition {
            left: screen_position.x * window_size.width,
            top: screen_position.y * window_size.height + 5.0,
        };

        let bar_width = theme.status_bar.enemy_bar_width;

        renderer.render_rectangle(
            final_position - theme.status_bar.border_size - ScreenSize::only_width(bar_width / 2.0),
            ScreenSize {
                width: bar_width,
                height: theme.status_bar.enemy_health_height,
            } + (theme.status_bar.border_size * 2.0),
            theme.status_bar.background_color,
        );

        renderer.render_bar(
            final_position,
            ScreenSize {
                width: bar_width,
                height: theme.status_bar.enemy_health_height,
            },
            theme.status_bar.enemy_health_color,
            self.common.maximum_health_points as f32,
            self.common.health_points as f32,
        );
    }
}

#[derive(Clone, StateElement)]
pub enum Entity {
    Player(Player),
    Npc(Npc),
}

impl Entity {
    pub fn get_common(&self) -> &Common {
        match self {
            Self::Player(player) => player.get_common(),
            Self::Npc(npc) => npc.get_common(),
        }
    }

    pub fn get_common_mut(&mut self) -> &mut Common {
        match self {
            Self::Player(player) => player.get_common_mut(),
            Self::Npc(npc) => npc.get_common_mut(),
        }
    }

    pub fn get_entity_id(&self) -> EntityId {
        self.get_common().entity_id
    }

    pub fn get_job_id(&self) -> JobId {
        self.get_common().job_id
    }

    pub fn get_entity_type(&self) -> EntityType {
        self.get_common().entity_type
    }

    /// What the mouse does with this actor (pick class 0x75F780, mouse handler 0x77BE70).
    pub fn pick(&self) -> exe_table::Pick {
        let common = self.get_common();
        exe_table::table().pick(common.job_id, common.look.object_type)
    }

    /// Hover name colour (0x76EA70).
    pub fn name_color(&self) -> crate::Color {
        let common = self.get_common();
        exe_table::table().name_color(common.job_id, common.look.object_type)
    }

    /// PK mode of the appear packet (isPKModeON, actor+0x2CC): class-4 clicks attack.
    pub fn pk_mode(&self) -> bool {
        self.get_common().look.pk_mode
    }

    pub fn is_death_animation_over(&self) -> bool {
        self.get_common().is_death_animation_over()
    }

    pub fn is_fading(&self) -> bool {
        self.get_common().is_fading()
    }

    pub fn fade_out(&mut self, reason: DisappearanceReason, client_tick: ClientTick) {
        const DIED_FADE_DURATION_MS: u32 = 2000;

        let fade_state = &mut self.get_common_mut().fade_state;

        let fade_duration = match reason {
            DisappearanceReason::OutOfSight => FADE_IN_DURATION_MS,
            DisappearanceReason::Died => DIED_FADE_DURATION_MS,
            _ => FADE_IN_DURATION_MS,
        };

        let current_alpha = fade_state.calculate_alpha(client_tick);
        *fade_state = FadeState::from_alpha(current_alpha, FadeDirection::Out, client_tick, fade_duration);
    }

    pub fn inherit_fade_state(&mut self, previous_entity: &Entity, client_tick: ClientTick) {
        let fade_state = &mut self.get_common_mut().fade_state;
        let previous_fade_state = previous_entity.get_common().fade_state;

        *fade_state = match previous_fade_state {
            FadeState::Opaque => FadeState::Opaque,
            FadeState::Fading { .. } => {
                let alpha = previous_fade_state.calculate_alpha(client_tick);
                FadeState::from_alpha(alpha, FadeDirection::In, client_tick, FADE_IN_DURATION_MS)
            }
        };
    }

    pub fn should_be_removed(&self, client_tick: ClientTick) -> bool {
        self.get_common().fade_state.is_done_fading_out(client_tick)
    }

    pub fn are_details_unavailable(&self) -> bool {
        match &self.get_common().details {
            ResourceState::Unavailable => true,
            _requested_or_available => false,
        }
    }

    pub fn set_job(&mut self, library: &Library, job_id: JobId) {
        let scale = match library.get::<IsBabyJob>(job_id) {
            IsBabyJob(true) => BABY_JOB_SCALE,
            IsBabyJob(false) => 1.0,
        };

        let common = self.get_common_mut();
        common.job_id = job_id;
        common.scale = scale;
        common.granny_job = is_granny_job(library, job_id);
    }

    pub fn set_hair(&mut self, hair_id: usize) {
        if let Self::Player(player) = self {
            player.hair_id = hair_id
        }
        self.get_common_mut().look.hair_style = hair_id as u16;
    }

    pub fn set_animation_data(&mut self, animation_data: Arc<AnimationData>) {
        self.get_common_mut().animation_data = Some(animation_data)
    }

    pub fn set_granny_model(&mut self, model: Arc<GrannyModel>, client_tick: ClientTick) {
        let common = self.get_common_mut();
        common.granny = Some(GrannyActor::new(model, common.job_id.0, client_tick));
    }

    pub fn get_entity_part_files(&self, library: &Library) -> Vec<String> {
        match self {
            Self::Player(player) => player.get_entity_part_files(library),
            Self::Npc(npc) => npc.get_common().get_entity_part_files(library),
        }
    }

    pub fn set_details_requested(&mut self) {
        self.get_common_mut().details = ResourceState::Requested;
    }

    pub fn set_details(&mut self, details: String) {
        self.get_common_mut().details = ResourceState::Available(details);
    }

    pub fn get_details(&self) -> Option<&String> {
        self.get_common().details.as_option()
    }

    pub fn get_tile_position(&self) -> TilePosition {
        self.get_common().tile_position
    }

    pub fn get_position(&self) -> Point3<f32> {
        self.get_common().world_position
    }

    /// ACT direction the body is drawn with from this camera (0x74A760).
    pub fn get_sprite_direction(&self, camera: &dyn Camera) -> usize {
        self.get_common().sprite_direction(camera)
    }

    pub fn hold_animation(&mut self, client_tick: ClientTick) {
        self.get_common_mut().animation_state.hold(client_tick);
    }

    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub fn animation_time(&self) -> u32 {
        self.get_common().animation_state.time()
    }

    pub fn set_position(&mut self, map: &Map, position: TilePosition, client_tick: ClientTick) {
        self.get_common_mut().set_position(map, position, client_tick);
    }

    pub fn set_dead(&mut self, client_tick: ClientTick) {
        let entity_type = self.get_entity_type();
        self.get_common_mut().animation_state.dead(entity_type, client_tick);
    }

    pub fn set_idle(&mut self, client_tick: ClientTick) {
        let entity_type = self.get_entity_type();
        self.get_common_mut().animation_state.idle(entity_type, client_tick);
    }

    pub fn set_pickup(&mut self, client_tick: ClientTick) {
        let entity_type = self.get_entity_type();
        self.get_common_mut().animation_state.pickup(entity_type, client_tick);
    }

    /// 0x748960: turns toward a world point (the target's current position); no change on the same point.
    pub fn turn_toward(&mut self, target_position: Point3<f32>) {
        let common = self.get_common_mut();
        if let Some(rotation) = facing::turn(common.world_position, target_position) {
            common.rotation = rotation;
        }
    }

    /// Basic attack motion (0x7654A0 -> SetState(2)); a player's attack2 / attack3 comes from its job, sex and weapon.
    pub fn set_attack(&mut self, library: &Library, attack_duration: u32, client_tick: ClientTick) {
        let entity_type = self.get_entity_type();
        let common = self.get_common_mut();
        let attack3 = matches!(entity_type, EntityType::Player | EntityType::Hidden) && {
            let job = mounted_job(common.job_id, common.look.options).0 as u32;
            let sex = u8::from(matches!(common.sex, Sex::Male));
            // ponytail: the client tick stands in for the exe's rand() of the random jobs.
            facing::attack3(job, sex, weapon_type(library, &common.look), client_tick.0)
        };
        common.animation_state.attack(entity_type, attack_duration, attack3, client_tick);
    }

    /// w2-r04-combat: sit down (players), cast pose, facing and sitting query.
    pub fn set_sitting(&mut self, client_tick: ClientTick) {
        let entity_type = self.get_entity_type();
        self.get_common_mut().animation_state.sit(entity_type, client_tick);
    }

    pub fn set_casting(&mut self, duration: u32, client_tick: ClientTick) {
        let entity_type = self.get_entity_type();
        if matches!(entity_type, EntityType::Player | EntityType::Hidden) {
            self.get_common_mut().animation_state.cast(entity_type, duration, client_tick);
        }
    }

    /// Body direction in server numbering (0 north, 2 west, 4 south, 6 east): rotation `(direction + 4) * 45` (0x7A1841).
    pub fn set_server_direction(&mut self, direction: u8, head_direction: usize) {
        let common = self.get_common_mut();
        common.rotation = facing::server_rotation(direction);
        common.head_direction = head_direction;
    }

    /// Body direction (server numbering, nearest to the rotation) and head direction.
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub fn get_facing(&self) -> (u8, usize) {
        let common = self.get_common();
        (facing::server_direction(common.rotation), common.head_direction)
    }

    /// The actor rotation in degrees (exe [actor+0x4C]).
    pub fn get_rotation(&self) -> f32 {
        self.get_common().rotation
    }

    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub fn is_sitting(&self) -> bool {
        self.get_common().animation_state.is_sitting()
    }

    pub fn stopped_moving(&self) -> bool {
        self.get_common().stopped_moving
    }

    pub fn stop_movement(&mut self) {
        self.get_common_mut().active_movement = None;
    }

    pub fn update_health(&mut self, health_points: usize, maximum_health_points: usize) {
        let common = self.get_common_mut();
        common.health_points = health_points;
        common.maximum_health_points = maximum_health_points;
    }

    pub fn update(&mut self, audio_engine: &AudioEngine<GameFileLoader>, map: &Map, camera: &dyn Camera, client_tick: ClientTick) {
        self.get_common_mut().update(audio_engine, map, camera, client_tick);
    }

    pub fn move_from_to(
        &mut self,
        map: &Map,
        path_finder: &mut PathFinder,
        from: TilePosition,
        to: TilePosition,
        starting_timestamp: ClientTick,
    ) {
        self.get_common_mut().move_from_to(map, path_finder, from, to, starting_timestamp);
    }

    #[cfg(feature = "debug")]
    pub fn generate_pathing_mesh(&mut self, device: &Device, queue: &Queue, bindless_support: BindlessSupport, map: &Map) {
        self.get_common_mut().generate_pathing_mesh(device, queue, bindless_support, map);
    }

    pub fn render(&self, instructions: &mut Vec<EntityInstruction>, camera: &dyn Camera, add_to_picker: bool, client_tick: ClientTick) {
        self.get_common().render(instructions, camera, add_to_picker, client_tick);
    }

    #[cfg(feature = "debug")]
    pub fn render_debug(&self, instructions: &mut Vec<DebugRectangleInstruction>, camera: &dyn Camera) {
        self.get_common().render_debug(instructions, camera);
    }

    #[cfg(feature = "debug")]
    pub fn get_pathing(&self) -> Option<&Pathing> {
        self.get_common()
            .active_movement
            .as_ref()
            .and_then(|movement| movement.pathing.as_ref())
    }

    #[cfg(feature = "debug")]
    pub fn render_marker(
        &self,
        renderer: &mut impl MarkerRenderer,
        camera: &dyn Camera,
        marker_identifier: MarkerIdentifier,
        hovered: bool,
    ) {
        self.get_common().render_marker(renderer, camera, marker_identifier, hovered);
    }

    pub fn render_status(&self, renderer: &GameInterfaceRenderer, camera: &dyn Camera, theme: &WorldTheme, window_size: ScreenSize) {
        match self {
            Self::Player(player) => player.render_status(renderer, camera, theme, window_size),
            Self::Npc(npc) => npc.render_status(renderer, camera, theme, window_size),
        }
    }
}

impl VecItem for Entity {
    type Id = EntityId;

    fn get_id(&self) -> Self::Id {
        self.get_entity_id()
    }
}

// TODO: Derive this
impl StateWindow<ClientState> for Entity {
    fn to_window<'a>(_self_path: impl Path<ClientState, Self>) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        window! {
            title: "Entity",
            theme: InterfaceThemeType::InGame,
            closable: true,
            // TODO: This is gonna be a bit hacky but we want to have this save path possibly be
            // None and dispaly a message if the entity disappeared.
            elements: (),
        }
    }

    fn to_window_mut<'a>(_self_path: impl Path<ClientState, Self>) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        window! {
            title: "Entity",
            theme: InterfaceThemeType::InGame,
            closable: true,
            // TODO: This is gonna be a bit hacky but we want to have this save path possibly be
            // None and dispaly a message if the entity disappeared.
            elements: (),
        }
    }
}
