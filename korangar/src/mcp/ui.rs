//! User interface side of the MCP dev interface: windows and what they show,
//! the camera, warps, clicking entities and screen pixels, character
//! deletion and slot switching.
//!
//! Like the other operations, these queue the same [`InputEvent`]s that the
//! interface and the keyboard shortcuts emit. `kg_click_screen` goes one step
//! lower: it feeds the mouse position and buttons into the input system, so
//! the client's own hit testing (window buttons, entity picker) decides what
//! is clicked.

use std::sync::mpsc::Sender;

use cgmath::{EuclideanSpace, Point3, Vector3};
use ragnarok_packets::{EntityId, TilePosition};
use serde_json::{Value, json};
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton};

use super::game::{entity_type_name, pick_name};
use super::{CameraAction, MainReply, Op, PendingClick, ScreenButton, WindowAction};
use crate::Client;
use crate::graphics::PickerTarget;
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::loaders::ClientInfoPathExt;
use crate::settings::InterfaceSettingsPathExt;
use crate::state::character_slots::CharacterSlotsExt;
use crate::state::hotbar::HotbarPathExt;
use crate::state::inventory::InventoryPathExt;
use crate::state::localization::LocalizationPathExt;
use crate::state::{ClientStatePathExt, client_state, this_entity};
use crate::world::exe_table::Pick;
use crate::world::{Camera, Entity, EntityType};

/// Frames between moving the mouse and pressing the button. The entity picker
/// result of a frame is read back from the GPU one or two frames later.
const CLICK_HOVER_FRAMES: u32 = 4;
/// Frames to wait after the last button release before answering.
const CLICK_SETTLE_FRAMES: u32 = 2;

/// A window that can be opened, closed and toggled by name.
struct WindowSpec {
    name: &'static str,
    class: WindowClass,
    /// The toggle event of the window's menu button or shortcut.
    event: fn() -> InputEvent,
    /// The window needs a character in the game world.
    in_game_only: bool,
}

const WINDOW_SPECS: &[WindowSpec] = &[
    WindowSpec { name: "loading", class: WindowClass::Loading, event: || InputEvent::ToggleLoadingWindow, in_game_only: false },
    WindowSpec { name: "wait", class: WindowClass::Wait, event: || InputEvent::ToggleWaitWindow, in_game_only: false },
    WindowSpec { name: "menu", class: WindowClass::Menu, event: || InputEvent::ToggleMenuWindow, in_game_only: true },
    WindowSpec { name: "inventory", class: WindowClass::Inventory, event: || InputEvent::ToggleInventoryWindow, in_game_only: true },
    WindowSpec { name: "equipment", class: WindowClass::Equipment, event: || InputEvent::ToggleEquipmentWindow, in_game_only: true },
    WindowSpec { name: "skill_tree", class: WindowClass::SkillTree, event: || InputEvent::ToggleSkillTreeWindow, in_game_only: true },
    WindowSpec { name: "emotes", class: WindowClass::EmotionList, event: || InputEvent::ToggleEmotionListWindow, in_game_only: true },
    WindowSpec { name: "stats", class: WindowClass::Stats, event: || InputEvent::ToggleStatsWindow, in_game_only: true },
    WindowSpec { name: "basic_info", class: WindowClass::BasicInfo, event: || InputEvent::ToggleBasicInfoWindow, in_game_only: true },
    WindowSpec { name: "friend_list", class: WindowClass::FriendList, event: || InputEvent::ToggleFriendListWindow, in_game_only: true },
    WindowSpec { name: "friend_options", class: WindowClass::FriendOptions, event: || InputEvent::Friends(crate::features::friends::FriendsInput::ToggleOptions), in_game_only: true },
    WindowSpec { name: "clan", class: WindowClass::Clan, event: || InputEvent::Clan(crate::features::clan::ClanInput::ToggleWindow), in_game_only: true },
    WindowSpec { name: "mercenary", class: WindowClass::Mercenary, event: || InputEvent::Mercenary(crate::features::mercenary::MercenaryInput::ToggleWindow), in_game_only: true },
    WindowSpec { name: "reputation", class: WindowClass::Reputation, event: || InputEvent::Reputation(crate::features::reputation::ReputationInput::ToggleWindow), in_game_only: true },
    WindowSpec { name: "game_settings", class: WindowClass::GameSettings, event: || InputEvent::ToggleGameSettingsWindow, in_game_only: false },
    WindowSpec { name: "shortcut_settings", class: WindowClass::ShortcutSettings, event: || InputEvent::Options(crate::features::options::OptionsInput::ToggleShortcutSettings), in_game_only: false },
    WindowSpec { name: "shortcut_list", class: WindowClass::ShortcutList, event: || InputEvent::Options(crate::features::options::OptionsInput::ToggleShortcutList), in_game_only: true },
    WindowSpec { name: "command_list", class: WindowClass::CommandList, event: || InputEvent::Options(crate::features::options::OptionsInput::ToggleCommandList), in_game_only: true },
    WindowSpec { name: "interface_settings", class: WindowClass::InterfaceSettings, event: || InputEvent::ToggleInterfaceSettingsWindow, in_game_only: false },
    WindowSpec { name: "graphics_settings", class: WindowClass::GraphicsSettings, event: || InputEvent::ToggleGraphicsSettingsWindow, in_game_only: false },
    WindowSpec { name: "audio_settings", class: WindowClass::AudioSettings, event: || InputEvent::ToggleAudioSettingsWindow, in_game_only: false },
    WindowSpec { name: "render_options", class: WindowClass::RenderOptions, event: || InputEvent::ToggleRenderOptionsWindow, in_game_only: false },
    WindowSpec { name: "client_state", class: WindowClass::ClientStateInspector, event: || InputEvent::ToggleClientStateInspectorWindow, in_game_only: false },
    WindowSpec { name: "maps", class: WindowClass::Maps, event: || InputEvent::ToggleMapsWindow, in_game_only: false },
    WindowSpec { name: "commands", class: WindowClass::Commands, event: || InputEvent::ToggleCommandsWindow, in_game_only: false },
    WindowSpec { name: "theme_inspector", class: WindowClass::ThemeInspector, event: || InputEvent::ToggleThemeInspectorWindow, in_game_only: false },
    WindowSpec { name: "profiler", class: WindowClass::Profiler, event: || InputEvent::ToggleProfilerWindow, in_game_only: false },
    WindowSpec { name: "packet_inspector", class: WindowClass::PacketInspector, event: || InputEvent::TogglePacketInspectorWindow, in_game_only: false },
    WindowSpec { name: "cache_statistics", class: WindowClass::CacheStatistics, event: || InputEvent::ToggleCacheStatisticsWindow, in_game_only: false },
];

/// Window names accepted by `kg_toggle_window`.
pub fn window_names() -> Vec<&'static str> {
    WINDOW_SPECS.iter().map(|spec| spec.name).collect()
}

fn normalize_name(name: &str) -> String {
    name.trim().to_lowercase().replace(['-', ' '], "_")
}

impl Client {
    pub(super) fn mcp_run_ui(&mut self, op: Op) -> Result<Value, String> {
        match op {
            Op::ShowMessage { message } => {
                self.interface.open_window(crate::interface::windows::ErrorWindow::new(message));
                Ok(json!({ "class": "Error", "opened": true }))
            }
            Op::Window { window, action } => {
                let key = normalize_name(&window);
                let spec = WINDOW_SPECS
                    .iter()
                    .find(|spec| spec.name == key)
                    .ok_or_else(|| format!("Unknown window '{window}'. Known windows: {}", window_names().join(", ")))?;
                if spec.in_game_only {
                    self.mcp_require_in_game()?;
                }

                let was_open = self.interface.is_window_with_class_open(spec.class);
                let queue = match action {
                    WindowAction::Open => !was_open,
                    WindowAction::Close => was_open,
                    WindowAction::Toggle => true,
                };
                if queue {
                    self.input_event_buffer.push((spec.event)());
                }
                Ok(json!({ "window": spec.name, "class": format!("{:?}", spec.class), "was_open": was_open, "queued": queue }))
            }
            Op::CloseTopWindow => {
                let before = self.mcp_open_window_names();
                self.input_event_buffer.push(InputEvent::CloseTopWindow);
                Ok(json!({ "queued": "close_top_window", "open_before": before }))
            }
            Op::Interface { visible } => {
                self.show_interface = visible.unwrap_or(!self.show_interface);
                Ok(json!({ "show_interface": self.show_interface }))
            }
            Op::Camera(action) => {
                if self.mcp_phase() != "in_game" {
                    return Err(format!("The player camera is only used in game (phase: {}).", self.mcp_phase()));
                }
                match action {
                    CameraAction::Get => {}
                    CameraAction::Zoom(amount) => self.input_event_buffer.push(InputEvent::ZoomCamera { zoom_factor: amount }),
                    // `RotateCamera` is in mouse units: 0.005 rad per unit.
                    CameraAction::Rotate(degrees) => self.input_event_buffer.push(InputEvent::RotateCamera {
                        rotation: degrees.to_radians() / 0.005,
                    }),
                    CameraAction::Reset => self.input_event_buffer.push(InputEvent::ResetCameraRotation),
                    CameraAction::Follow(entity_id) => {
                        if let Some(wanted) = entity_id
                            && !self
                                .client_state
                                .follow(client_state().entities())
                                .iter()
                                .any(|entity| entity.get_entity_id().0 == wanted)
                        {
                            return Err(format!("No entity with id {wanted} is in sight."));
                        }
                        if let Some(mcp) = self.mcp.as_mut() {
                            mcp.follow = entity_id;
                            mcp.follow_name = None;
                        }
                    }
                    CameraAction::FollowName(name) => {
                        if let Some(mcp) = self.mcp.as_mut() {
                            mcp.follow = None;
                            mcp.follow_name = name.map(|name| name.to_lowercase());
                        }
                    }
                    CameraAction::Watch(names) => {
                        if let Some(mcp) = self.mcp.as_mut() {
                            mcp.watch = names;
                        }
                    }
                    CameraAction::Set { distance, angle } => {
                        if let Some(distance) = distance {
                            self.player_camera.mcp_set_distance(distance);
                        }
                        if let Some(angle) = angle {
                            self.player_camera.mcp_set_angle_degrees(angle);
                        }
                    }
                }
                Ok(self.mcp_camera_json())
            }
            Op::UseWarp { entity_id } => {
                self.mcp_require_in_game()?;
                let player_position = self.client_state.try_follow(this_entity()).map(Entity::get_tile_position);

                let warps: Vec<(EntityId, TilePosition)> = self
                    .client_state
                    .follow(client_state().entities())
                    .iter()
                    .skip(1)
                    .filter(|entity| entity.get_entity_type() == EntityType::Warp)
                    .map(|entity| (entity.get_entity_id(), entity.get_tile_position()))
                    .collect();

                let distance = |position: TilePosition| {
                    player_position
                        .map(|player| player.x.abs_diff(position.x).max(player.y.abs_diff(position.y)))
                        .unwrap_or(u16::MAX)
                };

                let (warp_id, warp_position) = match entity_id {
                    Some(wanted) => warps
                        .iter()
                        .find(|(id, _)| id.0 == wanted)
                        .copied()
                        .ok_or_else(|| format!("No warp with id {wanted} is in sight (entities of type warp in kg_get_state)."))?,
                    None => warps
                        .iter()
                        .min_by_key(|(_, position)| distance(*position))
                        .copied()
                        .ok_or_else(|| "No warp is in sight.".to_owned())?,
                };

                self.input_event_buffer.push(InputEvent::PlayerInteract { entity_id: warp_id });
                Ok(json!({
                    "queued": "use_warp",
                    "warp": { "id": warp_id.0, "position": { "x": warp_position.x, "y": warp_position.y }, "distance": distance(warp_position) },
                }))
            }
            Op::ClickEntity { entity_id } => {
                self.mcp_require_in_game()?;
                let id = EntityId(entity_id);

                // The mouse picks ground items and entities from the same picker.
                if self
                    .client_state
                    .follow(client_state().ground_items())
                    .iter()
                    .any(|item| item.entity_id == id)
                {
                    self.input_event_buffer.push(InputEvent::PickUpItem { entity_id: id });
                    return Ok(json!({ "queued": "click_entity", "entity_type": "ground_item", "action": "pick up" }));
                }

                let (kind, pick) = self
                    .client_state
                    .follow(client_state().entities())
                    .iter()
                    .find(|entity| entity.get_entity_id() == id)
                    .map(|entity| (entity.get_entity_type(), entity.pick()))
                    .ok_or_else(|| format!("No entity or ground item with id {entity_id} is in sight."))?;

                let action = match pick {
                    Pick::Talk => "talk",
                    Pick::Attack => "attack",
                    Pick::Warp => "walk into the warp",
                    Pick::Player => "none (this client has no click action for players)",
                    Pick::Summon { .. } => "attack only on a PvP / GvG / property-16 map, with PK mode or Shift (class 4)",
                    Pick::Pet | Pick::None => "none",
                };
                self.input_event_buffer.push(InputEvent::PlayerInteract { entity_id: id });
                Ok(json!({ "queued": "click_entity", "entity_type": entity_type_name(kind), "pick": pick_name(pick), "action": action }))
            }
            Op::TargetPlayer { entity_id, name } => {
                self.mcp_require_in_game()?;

                if entity_id.is_none() && name.is_none() {
                    if let Some(mcp) = self.mcp.as_mut() {
                        mcp.target = None;
                    }
                    return Ok(json!({ "target": null }));
                }

                let players: Vec<(u32, Option<String>)> = self
                    .client_state
                    .follow(client_state().entities())
                    .iter()
                    .skip(1)
                    .filter(|entity| entity.get_entity_type() == EntityType::Player)
                    .map(|entity| (entity.get_entity_id().0, entity.get_details().cloned()))
                    .collect();

                let found = match (entity_id, &name) {
                    (Some(wanted), _) => players.iter().find(|(id, _)| *id == wanted),
                    (None, Some(wanted)) => {
                        let wanted = wanted.trim().to_lowercase();
                        players
                            .iter()
                            .find(|(_, name)| name.as_ref().is_some_and(|name| name.to_lowercase() == wanted))
                            .or_else(|| {
                                players
                                    .iter()
                                    .find(|(_, name)| name.as_ref().is_some_and(|name| name.to_lowercase().contains(&wanted)))
                            })
                    }
                    (None, None) => None,
                };

                let Some((id, _)) = found else {
                    let names: Vec<String> = players
                        .iter()
                        .map(|(id, name)| format!("{} ({id})", name.as_deref().unwrap_or("?")))
                        .collect();
                    return Err(format!("No such player in sight. Players in sight: {}", names.join(", ")));
                };

                let id = *id;
                if let Some(mcp) = self.mcp.as_mut() {
                    mcp.target = Some(id);
                }
                Ok(json!({ "target": self.mcp_target_json() }))
            }
            Op::DeleteCharacter { slot } => {
                if self.mcp_phase() != "character_select" {
                    return Err(format!("Not in character selection (phase: {}).", self.mcp_phase()));
                }
                let (character_id, name) = self
                    .client_state
                    .try_follow(client_state().character_slots().in_slot(slot))
                    .map(|character| (character.character_id, character.name.clone()))
                    .ok_or_else(|| format!("There is no character in slot {slot}."))?;
                if self.client_state.follow(client_state().currently_deleting()).is_some() {
                    return Err("A character deletion is already waiting for the server.".to_owned());
                }
                self.input_event_buffer.push(InputEvent::DeleteCharacter {
                    character_id,
                    email: "a@a.com".to_owned(),
                });
                Ok(json!({ "queued": "delete_character", "slot": slot, "name": name }))
            }
            Op::SwitchSlot { from, to } => {
                if self.mcp_phase() != "character_select" {
                    return Err(format!("Not in character selection (phase: {}).", self.mcp_phase()));
                }
                let slot_count = self.client_state.follow(client_state().character_slots()).get_slot_count();
                if from >= slot_count || to >= slot_count {
                    return Err(format!("Slots must be below {slot_count}."));
                }
                if from == to {
                    return Err("Both slots are the same.".to_owned());
                }
                if self
                    .client_state
                    .try_follow(client_state().character_slots().in_slot(from))
                    .is_none()
                {
                    return Err(format!("There is no character in slot {from}."));
                }
                self.input_event_buffer.push(InputEvent::SwitchCharacterSlot {
                    origin_slot: from,
                    destination_slot: to,
                });
                Ok(json!({ "queued": "switch_slot", "from": from, "to": to }))
            }
            other => Err(format!("Unknown operation {other:?}.")),
        }
    }

    /// Class names of the open windows (windows without a class are listed as
    /// `unclassified`), back to front.
    pub(super) fn mcp_open_window_names(&self) -> Vec<String> {
        self.interface
            .windows_info()
            .into_iter()
            .map(|(class, _, _)| class.map(|class| format!("{class:?}")).unwrap_or_else(|| "unclassified".to_owned()))
            .collect()
    }

    pub(super) fn mcp_camera_json(&self) -> Value {
        let (distance, desired_distance) = self.player_camera.mcp_distance();
        let (angle, desired_angle) = self.player_camera.mcp_angle_degrees();
        let focus = self.player_camera.focus_point();
        json!({
            "distance": { "current": distance, "desired": desired_distance, "min": 150.0, "max": 500.0, "default": 400.0 },
            "angle_degrees": { "current": angle, "desired": desired_angle, "default": 180.0 },
            "focus": { "x": focus.x, "y": focus.y, "z": focus.z },
            "following": self.mcp.as_ref().and_then(|mcp| mcp.follow),
            "following_name": self.mcp.as_ref().and_then(|mcp| mcp.follow_name.clone()),
            "watching": self.mcp.as_ref().map(|mcp| mcp.watch.clone()).unwrap_or_default(),
            // What the camera targets right now (null while the followed entity is out of sight, e.g. after a map change).
            "target": self.mcp_followed_entity().map(|entity| {
                let tile = entity.get_tile_position();
                json!({ "id": entity.get_entity_id().0, "name": super::tools::viewer::plate_name(entity), "x": tile.x, "y": tile.y })
            }),
        })
    }

    /// Where the camera looks while `kg_follow_entity` / `kg_watch` / `kg_camera follow` is active (`None`: the player, the
    /// game as before). Watched players win (the camera also zooms to keep them all in frame), then the followed entity
    /// by id, then by name; the entity list is rebuilt on a map change, so the player is found again when it shows up.
    pub(crate) fn mcp_camera_focus(&mut self) -> Option<Point3<f32>> {
        let mcp = self.mcp.as_ref()?;
        if mcp.follow.is_none() && mcp.follow_name.is_none() && mcp.watch.is_empty() {
            return None;
        }
        let entities = self.client_state.follow(client_state().entities());

        let watched: Vec<Point3<f32>> = match mcp.watch.is_empty() {
            true => Vec::new(),
            false => entities
                .iter()
                .filter(|entity| super::tools::viewer::lower_name(entity).is_some_and(|name| mcp.watch.contains(&name)))
                .map(Entity::get_position)
                .collect(),
        };
        if !watched.is_empty() {
            let count = watched.len() as f32;
            let sum = watched.iter().fold(Vector3::new(0.0, 0.0, 0.0), |sum, point| sum + point.to_vec());
            let center = Point3::from_vec(sum / count);
            let spread = watched.iter().map(|point| (point.x - center.x).abs().max((point.z - center.z).abs())).fold(0.0, f32::max);
            // ponytail: linear fit from a live check (default distance 400 frames about 40 tiles); retune if bots stand far apart.
            self.player_camera.mcp_set_distance(200.0 + spread * 2.0);
            return Some(center);
        }

        self.mcp_followed_entity().map(Entity::get_position)
    }

    /// The entity `kg_camera follow` / `kg_follow_entity` points at: by id, else by name (`None` while out of sight).
    pub(crate) fn mcp_followed_entity(&self) -> Option<&Entity> {
        let mcp = self.mcp.as_ref()?;
        let entities = self.client_state.follow(client_state().entities());
        mcp.follow
            .and_then(|id| entities.iter().find(|entity| entity.get_entity_id().0 == id))
            .or_else(|| {
                let wanted = mcp.follow_name.as_ref()?;
                entities.iter().find(|entity| super::tools::viewer::lower_name(entity).as_ref() == Some(wanted))
            })
    }

    /// The player chosen with `kg_target_player`, dropped when out of sight.
    pub(super) fn mcp_target_json(&mut self) -> Value {
        let Some(target) = self.mcp.as_ref().and_then(|mcp| mcp.target) else {
            return Value::Null;
        };

        let player_position = self.client_state.try_follow(this_entity()).map(Entity::get_tile_position);
        let found = self
            .client_state
            .follow(client_state().entities())
            .iter()
            .skip(1)
            .find(|entity| entity.get_entity_id().0 == target)
            .map(|entity| {
                let position = entity.get_tile_position();
                json!({
                    "id": target,
                    "name": entity.get_details(),
                    "position": { "x": position.x, "y": position.y },
                    "distance": player_position.map(|player| player.x.abs_diff(position.x).max(player.y.abs_diff(position.y))),
                })
            });

        if found.is_none()
            && let Some(mcp) = self.mcp.as_mut()
        {
            mcp.target = None;
        }
        found.unwrap_or(Value::Null)
    }

    /// Describes what the picker found under the mouse.
    fn mcp_describe_pick(&self, target: PickerTarget) -> Value {
        match target {
            PickerTarget::Nothing => json!({ "type": "nothing" }),
            PickerTarget::Tile { x, y } => json!({ "type": "tile", "x": x, "y": y }),
            PickerTarget::Entity(id) => {
                if let Some(item) = self
                    .client_state
                    .follow(client_state().ground_items())
                    .iter()
                    .find(|item| item.entity_id == id)
                {
                    return json!({ "type": "ground_item", "id": id.0, "item_id": item.item_id.0, "quantity": item.quantity });
                }
                match self
                    .client_state
                    .follow(client_state().entities())
                    .iter()
                    .find(|entity| entity.get_entity_id() == id)
                {
                    Some(entity) => {
                        let position = entity.get_tile_position();
                        json!({
                            "type": entity_type_name(entity.get_entity_type()),
                            "pick": pick_name(entity.pick()),
                            "id": id.0,
                            "name": entity.get_details(),
                            "position": { "x": position.x, "y": position.y },
                        })
                    }
                    None => json!({ "type": "entity", "id": id.0 }),
                }
            }
            PickerTarget::Marker(_) => json!({ "type": "marker" }),
        }
    }

    /// What the mouse pointed at in the last frame.
    pub(super) fn mcp_hover_json(&self) -> Value {
        let Some((position, target, interface_hovered)) = self.mcp.as_ref().and_then(|mcp| mcp.last_hover) else {
            return Value::Null;
        };
        json!({
            "x": position.left,
            "y": position.top,
            "interface_hovered": interface_hovered,
            "target": self.mcp_describe_pick(target),
            "cursor": format!("{:?}", self.mouse_cursor.state()),
            "label": super::hover_label(),
        })
    }

    /// Starts a `kg_click_screen`: moves the mouse now, presses the button a few
    /// frames later (see [`Self::mcp_click_step`]).
    pub(crate) fn mcp_start_click(
        &mut self,
        x: f32,
        y: f32,
        button: ScreenButton,
        double: bool,
        reply: Sender<Result<MainReply, String>>,
    ) {
        if let Some(size) = self.window.as_ref().map(|window| window.inner_size())
            && (x < 0.0 || y < 0.0 || x >= size.width as f32 || y >= size.height as f32)
        {
            let _ = reply.send(Err(format!("({x}, {y}) is outside the {}x{} window.", size.width, size.height)));
            return;
        }

        let Some(mcp) = self.mcp.as_mut() else {
            let _ = reply.send(Err("MCP is not running.".to_owned()));
            return;
        };
        if mcp.pending_click.is_some() {
            let _ = reply.send(Err("Another kg_click_screen is still running.".to_owned()));
            return;
        }
        mcp.pending_click = Some(PendingClick {
            reply,
            button,
            double,
            step: 0,
            wait_frames: CLICK_HOVER_FRAMES,
            hover: None,
            clicked: false,
            diag_start: self.input_system.diag,
            press_frame: None,
        });

        self.input_system
            .update_mouse_position(PhysicalPosition::new(f64::from(x), f64::from(y)));
    }

    /// Advances the running `kg_click_screen` by one frame: hover, press,
    /// release (twice for a double click), wait, answer.
    pub(crate) fn mcp_click_step(&mut self) {
        let Some(mut click) = self.mcp.as_mut().and_then(|mcp| mcp.pending_click.take()) else {
            return;
        };

        if click.wait_frames > 0 {
            click.wait_frames -= 1;
            self.mcp_keep_click(click);
            return;
        }

        let mouse_button = match click.button {
            ScreenButton::Right => MouseButton::Right,
            _ => MouseButton::Left,
        };

        match click.step {
            // The mouse has been over the pixel for a few frames, so the picker result is current.
            0 => {
                click.hover = Some(self.mcp_hover_json());
                if click.button == ScreenButton::None {
                    click.step = 4;
                } else {
                    self.input_system.update_mouse_buttons(mouse_button, ElementState::Pressed);
                    click.clicked = true;
                    click.step = 1;
                }
            }
            1 => {
                self.input_system.update_mouse_buttons(mouse_button, ElementState::Released);
                if click.double {
                    click.step = 2;
                } else {
                    click.step = 4;
                    click.wait_frames = CLICK_SETTLE_FRAMES;
                }
            }
            2 => {
                self.input_system.update_mouse_buttons(mouse_button, ElementState::Pressed);
                click.step = 3;
            }
            3 => {
                self.input_system.update_mouse_buttons(mouse_button, ElementState::Released);
                click.step = 4;
                click.wait_frames = CLICK_SETTLE_FRAMES;
            }
            _ => {
                let answer = json!({
                    "clicked": click.clicked,
                    "button": match click.button { ScreenButton::None => "none", ScreenButton::Left => "left", ScreenButton::Right => "right" },
                    "double": click.double && click.clicked,
                    "hover": click.hover,
                    "click_diag": {
                        "press_frame": click.press_frame,
                        "clicks_reported": self.input_system.diag.clicks_reported - click.diag_start.clicks_reported,
                        "os_cursor_moves": self.input_system.diag.os_cursor_moves - click.diag_start.os_cursor_moves,
                        "focus_losses": self.input_system.diag.focus_losses - click.diag_start.focus_losses,
                        "presses_eaten_by_reset": self.input_system.diag.presses_eaten_by_reset - click.diag_start.presses_eaten_by_reset,
                    },
                    "windows": self.mcp_open_window_names(),
                });
                let _ = click.reply.send(Ok(MainReply::Json(answer)));
                return;
            }
        }

        self.mcp_keep_click(click);
    }

    fn mcp_keep_click(&mut self, click: PendingClick) {
        if let Some(mcp) = self.mcp.as_mut() {
            mcp.pending_click = Some(click);
        }
    }

    /// Localized window title, where the client has one.
    fn mcp_window_title(&self, class: WindowClass) -> Option<String> {
        macro_rules! localized {
            ($method:ident) => {
                Some(self.client_state.follow(client_state().localization().$method()).clone())
            };
        }

        match class {
            WindowClass::AudioSettings => localized!(audio_settings_window_title),
            WindowClass::BasicInfo => Some("Basic Information".to_owned()),
            WindowClass::Buy => Some("Buy".to_owned()),
            WindowClass::NpcChoice => Some("NPC menu".to_owned()),
            WindowClass::NpcInput => Some("NPC input".to_owned()),
            WindowClass::NpcCutin => Some("Cutin".to_owned()),
            WindowClass::NpcProgress => Some("Progress".to_owned()),
            WindowClass::BuyCart | WindowClass::SellCart => Some("Cart".to_owned()),
            WindowClass::BuyOrSell => Some("Buy or sell".to_owned()),
            WindowClass::Chat => localized!(chat_window_title),
            WindowClass::CharacterCreation => localized!(create_character_window_title),
            WindowClass::CharacterSelection => Some("Select Character".to_owned()),
            WindowClass::Dialog => localized!(dialog_window_title),
            WindowClass::EmotionList => Some("Emoji List".to_owned()),
            WindowClass::ShortcutSettings => Some("Shortcut Settings".to_owned()),
            WindowClass::ShortcutList => Some("Shortcut List".to_owned()),
            WindowClass::CommandList => Some("Command List".to_owned()),
            WindowClass::GameSettings => localized!(game_settings_window_title),
            WindowClass::InterfaceSettings => localized!(interface_settings_window_title),
            WindowClass::GraphicsSettings => Some("Graphics Settings".to_owned()),
            WindowClass::Hotbar => localized!(hotbar_window_title),
            WindowClass::Inventory => localized!(inventory_window_title),
            WindowClass::Equipment => Some("Equipment".to_owned()),
            WindowClass::Guild => Some("Guild".to_owned()),
            WindowClass::GuildAccept | WindowClass::GuildAllyAccept | WindowClass::GuildMessage => Some("message".to_owned()),
            WindowClass::GuildHelper => Some("Guild helper".to_owned()),
            WindowClass::GuildTip => Some("Guild tip".to_owned()),
            WindowClass::GuildSkillInfo => Some("Skill info".to_owned()),
            WindowClass::GuildCreate | WindowClass::GuildDisband => Some("Guild name".to_owned()),
            WindowClass::Wait => Some("Please wait".to_owned()),
            WindowClass::Error => localized!(error_window_title),
            WindowClass::InputBox => Some("Input box".to_owned()),
            WindowClass::ChangeName => Some("Change name".to_owned()),
            WindowClass::Pincode => Some("Second password".to_owned()),
            WindowClass::AccessibleMaps => Some("Select Service:".to_owned()),
            WindowClass::Loading => Some("Loading".to_owned()),
            WindowClass::SkillTree => localized!(skill_tree_window_title),
            WindowClass::Stats => localized!(stats_window_title),
            WindowClass::FriendList => Some("Friend".to_owned()),
            WindowClass::FriendRequest => Some("message".to_owned()),
            WindowClass::FriendConfirm => Some("Message".to_owned()),
            WindowClass::FriendOptions => Some("Friend Setup".to_owned()),
            WindowClass::Clan => Some("Clan Info".to_owned()),
            WindowClass::Mercenary => Some("Mercenary".to_owned()),
            WindowClass::MercenarySkills => Some("Mercenary skills".to_owned()),
            WindowClass::MercenaryConfirm => Some("Message".to_owned()),
            WindowClass::Reputation => Some("Reputation".to_owned()),
            WindowClass::Achievement => Some("Achievement Challenges".to_owned()),
            WindowClass::BgInstance => Some("Memorial Dungeon".to_owned()),
            WindowClass::BgQueue => Some("Standby position".to_owned()),
            WindowClass::BgReady => Some("Battlefield position request".to_owned()),
            WindowClass::BgMacro => Some("Macro reporter".to_owned()),
            WindowClass::BgMacroConfirm => Some("Message".to_owned()),
            WindowClass::Party => Some("Party".to_owned()),
            WindowClass::PartySetup => Some("Party Setup".to_owned()),
            WindowClass::PartyInvite => Some("Party Invitation".to_owned()),
            WindowClass::PartyAccept => Some("message".to_owned()),
            WindowClass::PartyConfirm => Some("Message".to_owned()),
            WindowClass::PartyMenu => Some("Party member menu".to_owned()),
            WindowClass::PartyBookingList => Some("Party Booking List".to_owned()),
            WindowClass::PartyRecruit => Some("Party Recruitment".to_owned()),
            WindowClass::PartyBooking => Some("Recruit party members".to_owned()),
            WindowClass::PartyBookingEdit => Some("Job List".to_owned()),
            WindowClass::PartyBookingHelp => Some("Party recruitment related command".to_owned()),
            WindowClass::PartyAgency => Some("Adventurer's Agency List".to_owned()),
            WindowClass::PartyRegister => Some("Registration for Party".to_owned()),
            WindowClass::PartyApply => Some("Party application".to_owned()),
            WindowClass::PartyJoinRequest => Some("Party join request".to_owned()),
            WindowClass::Whisper => Some("Whisper".to_owned()),
            WindowClass::Attendance => Some("Attendance".to_owned()),
            WindowClass::Bank => Some("Bank".to_owned()),
            WindowClass::CashShop | WindowClass::CashShopSale => Some("Cash Shop".to_owned()),
            WindowClass::Roulette => Some("Roulette".to_owned()),
            WindowClass::Stylist => Some("Style".to_owned()),
            WindowClass::BattleOptions => Some("Battle Message Window".to_owned()),
            WindowClass::SubChat => Some("Chat".to_owned()),
            WindowClass::ItemPick => Some("Item list".to_owned()),
            WindowClass::ItemInfo => Some("Item info".to_owned()),
            WindowClass::ItemConfirm => Some("Item confirm".to_owned()),
            WindowClass::ItemParamChange => Some("ATK/DEF".to_owned()),
            WindowClass::Exchange | WindowClass::ExchangeAccept => Some("Trade".to_owned()),
            WindowClass::ExchangeQuantity => Some("Trade amount".to_owned()),
            WindowClass::ChatRoomMake => Some("Create Chat Room".to_owned()),
            WindowClass::ChatRoomChange => Some("Room Setup".to_owned()),
            WindowClass::ChatRoom => Some("Chat room".to_owned()),
            WindowClass::ChatRoomPassword => Some("Chat room password".to_owned()),
            WindowClass::ChatRoomMenu => Some("Chat room member menu".to_owned()),
            WindowClass::Quest | WindowClass::QuestDetail => Some("Quest information".to_owned()),
            WindowClass::QuestDisplay => Some("Quest display".to_owned()),
            WindowClass::QuestNotify => Some("New quest".to_owned()),
            WindowClass::Tipbox => Some("TIPBOX".to_owned()),
            WindowClass::MinimapZoom => Some("Minimap".to_owned()),
            WindowClass::MinimapBig => Some("Big minimap".to_owned()),
            WindowClass::MinimapMemo => Some("Memo".to_owned()),
            WindowClass::MinimapMemoDelete => Some("Delete memo".to_owned()),
            WindowClass::Refining => Some("Refine".to_owned()),
            WindowClass::GradeEnchant => Some("Grade enchant".to_owned()),
            WindowClass::Enchant => Some("Enchant".to_owned()),
            WindowClass::ItemReform => Some("Item reform".to_owned()),
            WindowClass::Laphine => Some("Laphine synthesis".to_owned()),
            WindowClass::LaphineUpgrade => Some("Laphine upgrade".to_owned()),
            WindowClass::RefineList => Some("Item list".to_owned()),
            WindowClass::ChooseWarp => Some("Warp list".to_owned()),
            WindowClass::WorldMap => Some("World map".to_owned()),
            WindowClass::Navigation => Some("Navigation".to_owned()),
            WindowClass::NavigationCancel => Some("Cancel navigation".to_owned()),
            WindowClass::NavigationHelp => Some("Navigation help".to_owned()),
            WindowClass::NavigationIcon => Some("Navigation icon".to_owned()),
            WindowClass::NavigationRoute => Some("Navigation route".to_owned()),
            WindowClass::Storage => Some("Storage".to_owned()),
            WindowClass::StorageQuantity => Some("Storage amount".to_owned()),
            WindowClass::StorageFilterItem => Some("Storage: Item".to_owned()),
            WindowClass::StorageFilterCash => Some("Storage: Cash".to_owned()),
            WindowClass::StorageFilterArmor => Some("Storage: Armor".to_owned()),
            WindowClass::StorageFilterWeapon => Some("Storage: Weapon".to_owned()),
            WindowClass::StorageFilterCostume => Some("Storage: Costume".to_owned()),
            WindowClass::StorageFilterAmmo => Some("Storage: Ammo".to_owned()),
            WindowClass::StorageFilterCard => Some("Storage: Card".to_owned()),
            WindowClass::StorageFilterEtc => Some("Storage: Etc".to_owned()),
            WindowClass::StorageLog => Some("Guild storage log".to_owned()),
            WindowClass::Cart => Some("Cart Items".to_owned()),
            WindowClass::CartQuantity => Some("Cart amount".to_owned()),
            WindowClass::Homunculus => Some("Homunculus".to_owned()),
            WindowClass::HomunculusSkill => Some("Homunculus skills".to_owned()),
            WindowClass::HomunculusConfirm => Some("Homunculus question".to_owned()),
            WindowClass::SelectCart => Some("Select cart".to_owned()),
            WindowClass::VendShopMake => Some("Opening a stall".to_owned()),
            WindowClass::VendMirror => Some("Vending items".to_owned()),
            WindowClass::VendShop => Some("Merchant Shop".to_owned()),
            WindowClass::VendPurchase => Some("Buying Items".to_owned()),
            WindowClass::VendMyShop => Some("My Shop".to_owned()),
            WindowClass::VendConfirm => Some("Confirm Deal".to_owned()),
            WindowClass::VendLog => Some("Vending history".to_owned()),
            WindowClass::VendQuantity => Some("Vending amount".to_owned()),
            WindowClass::VendQuestion => Some("Message".to_owned()),
            WindowClass::SearchStore => Some("Search Store".to_owned()),
            WindowClass::SearchStoreQuestion => Some("Message".to_owned()),
            WindowClass::PetInfo => Some("Pet Info".to_owned()),
            WindowClass::PetFeedConfirm => Some("Message".to_owned()),
            WindowClass::RodexIcon => Some("Mail icon".to_owned()),
            WindowClass::RodexInbox => Some("Mailbox".to_owned()),
            WindowClass::RodexCompose => Some("Write mail".to_owned()),
            WindowClass::RodexContents => Some("Read mail".to_owned()),
            WindowClass::RodexQuantity => Some("Mail amount".to_owned()),
            WindowClass::ViewEquipment => Some("Equipment view".to_owned()),
            WindowClass::PlayerMenuAlign => Some("Align".to_owned()),
            WindowClass::ProhibitList => Some("Chat block list".to_owned()),
            WindowClass::Login => localized!(log_in_window_title),
            WindowClass::Menu => localized!(menu_window_title),
            WindowClass::Respawn => localized!(respawn_window_title),
            WindowClass::SelectServer => localized!(server_selection_window_title),
            WindowClass::Sell => Some("Sell".to_owned()),
            WindowClass::Maps => Some("Maps".to_owned()),
            WindowClass::ClientStateInspector => Some("Client state inspector".to_owned()),
            WindowClass::PacketInspector => Some("Packet Inspector".to_owned()),
            WindowClass::RenderOptions => Some("Render Options".to_owned()),
            WindowClass::Commands => Some("Commands".to_owned()),
            WindowClass::ThemeInspector => Some("Theme inspector".to_owned()),
            WindowClass::Profiler => Some("Profiler".to_owned()),
            WindowClass::CacheStatistics => Some("Cache statistics".to_owned()),
        }
    }

    /// The data a window shows, from the same client state that feeds it.
    fn mcp_window_content(&mut self, class: WindowClass) -> Value {
        match class {
            WindowClass::Inventory => json!({
                "items": self
                    .client_state
                    .follow(client_state().inventory().items())
                    .iter()
                    .map(super::features::item_json)
                    .collect::<Vec<Value>>(),
            }),
            WindowClass::Equipment => self.mcp_equipment_json(),
            WindowClass::ItemPick | WindowClass::ItemInfo | WindowClass::ItemConfirm | WindowClass::ItemParamChange => self.mcp_items_json(),
            WindowClass::Guild
            | WindowClass::GuildAccept
            | WindowClass::GuildAllyAccept
            | WindowClass::GuildHelper
            | WindowClass::GuildTip
            | WindowClass::GuildCreate
            | WindowClass::GuildDisband
            | WindowClass::GuildMessage => self.mcp_guild_json(),
            WindowClass::SkillTree => self.mcp_skills_json(),
            WindowClass::Stats => self.mcp_stats_json(),
            WindowClass::FriendList | WindowClass::FriendRequest | WindowClass::FriendConfirm | WindowClass::FriendOptions => self.mcp_friends_json(),
            WindowClass::Clan => self.mcp_clan_json(),
            WindowClass::Mercenary | WindowClass::MercenarySkills | WindowClass::MercenaryConfirm => self.mcp_mercenary_json(),
            WindowClass::Party | WindowClass::PartySetup | WindowClass::PartyInvite | WindowClass::PartyAccept | WindowClass::PartyConfirm | WindowClass::PartyMenu => self.mcp_party_json(),
            WindowClass::Exchange | WindowClass::ExchangeAccept | WindowClass::ExchangeQuantity => self.mcp_trade_json(),
            WindowClass::ChatRoomMake | WindowClass::ChatRoomChange | WindowClass::ChatRoom | WindowClass::ChatRoomPassword | WindowClass::ChatRoomMenu => self.mcp_chatroom_json(),
            WindowClass::Quest | WindowClass::QuestDetail | WindowClass::QuestDisplay | WindowClass::QuestNotify | WindowClass::Tipbox => self.mcp_quest_json(),
            WindowClass::MinimapZoom
            | WindowClass::MinimapBig
            | WindowClass::MinimapMemo
            | WindowClass::MinimapMemoDelete
            | WindowClass::ChooseWarp
            | WindowClass::WorldMap
            | WindowClass::Navigation
            | WindowClass::NavigationCancel
            | WindowClass::NavigationHelp
            | WindowClass::NavigationIcon
            | WindowClass::NavigationRoute => self.mcp_minimap_json(),
            WindowClass::Storage
            | WindowClass::StorageQuantity
            | WindowClass::StorageLog
            | WindowClass::StorageFilterItem
            | WindowClass::StorageFilterCash
            | WindowClass::StorageFilterArmor
            | WindowClass::StorageFilterWeapon
            | WindowClass::StorageFilterCostume
            | WindowClass::StorageFilterAmmo
            | WindowClass::StorageFilterCard
            | WindowClass::StorageFilterEtc => self.mcp_storage_json(),
            WindowClass::Cart | WindowClass::CartQuantity | WindowClass::SelectCart => self.mcp_cart_json(),
            WindowClass::Homunculus | WindowClass::HomunculusSkill | WindowClass::HomunculusConfirm => self.mcp_homunculus_json(),
            WindowClass::VendShopMake
            | WindowClass::VendMirror
            | WindowClass::VendShop
            | WindowClass::VendPurchase
            | WindowClass::VendMyShop
            | WindowClass::VendConfirm
            | WindowClass::VendLog
            | WindowClass::VendQuantity
            | WindowClass::VendQuestion => self.mcp_vending_json(),
            WindowClass::SearchStore | WindowClass::SearchStoreQuestion => self.mcp_search_store_json(),
            WindowClass::PetInfo | WindowClass::PetFeedConfirm => self.mcp_pets_json(),
            WindowClass::RodexIcon | WindowClass::RodexInbox | WindowClass::RodexCompose | WindowClass::RodexContents | WindowClass::RodexQuantity => {
                self.mcp_rodex_json()
            }
            WindowClass::Buy | WindowClass::BuyCart | WindowClass::Sell | WindowClass::SellCart | WindowClass::BuyOrSell => self.mcp_shop_json(),
            WindowClass::Dialog => match self.mcp.as_ref() {
                Some(mcp) => json!({
                    "npc_id": mcp.dialog.npc_id,
                    "text": mcp.dialog.text,
                    "has_next": mcp.dialog.has_next,
                    "has_close": mcp.dialog.has_close,
                    "choices": mcp.dialog.choices,
                }),
                None => Value::Null,
            },
            WindowClass::Chat => {
                let messages = self.client_state.follow(client_state().chat_messages());
                json!({
                    "total": messages.len(),
                    "last": messages
                        .iter()
                        .skip(messages.len().saturating_sub(30))
                        .map(|message| json!({ "text": message.text, "color": super::game::color_name(&message.color) }))
                        .collect::<Vec<Value>>(),
                })
            }
            WindowClass::Whisper => {
                use crate::features::chat::TalkStatePathExt;
                let whispers = self.client_state.follow(client_state().chat().whispers());
                json!({
                    "conversations": whispers
                        .iter()
                        .map(|conversation| json!({
                            "name": conversation.name,
                            "open": conversation.open,
                            "lines": conversation.lines.iter().map(|line| json!({ "text": line.text, "own": line.own })).collect::<Vec<Value>>(),
                        }))
                        .collect::<Vec<Value>>(),
                })
            }
            WindowClass::BattleOptions => {
                let window = self.client_state.follow(client_state().chat_window());
                let tab = window.option_tab();
                json!({
                    "tab": tab.map(|tab| tab.name.clone()),
                    "categories": tab.map_or(0, |tab| tab.categories),
                    "selected": window.option_row,
                    "scroll": window.option_scroll,
                })
            }
            WindowClass::SubChat => {
                let window = self.client_state.follow(client_state().chat_window());
                json!({ "detached": window.detached.iter().map(|detached| json!({ "id": detached.id, "tab": detached.tab.name, "scroll": detached.scroll })).collect::<Vec<Value>>() })
            }
            WindowClass::Hotbar => json!({ "slots": self.mcp_hotbar_json() }),
            WindowClass::CharacterSelection | WindowClass::CharacterCreation => json!({
                "slots": self.mcp_character_slots_json(),
                "switch_request": self.client_state.follow(client_state().switch_request()),
                "currently_deleting": self.client_state.follow(client_state().currently_deleting()).map(|id| id.0),
            }),
            WindowClass::SelectServer => json!({
                "servers": self
                    .client_state
                    .follow(client_state().character_servers())
                    .iter()
                    .enumerate()
                    .map(|(index, server)| json!({ "index": index, "name": server.server_name, "users": server.user_count }))
                    .collect::<Vec<Value>>(),
            }),
            WindowClass::Login => {
                let services: Vec<Value> = self
                    .client_state
                    .follow(client_state().client_info().services())
                    .iter()
                    .map(|service| json!({ "name": service.display_name, "address": format!("{}:{}", service.address, service.port) }))
                    .collect();
                json!({ "services": services })
            }
            WindowClass::Menu => {
                let text = |value: &String| Value::String(value.clone());
                let localization = client_state().localization();
                json!({
                    "buttons": [
                        text(self.client_state.follow(localization.game_settings_button_text())),
                        text(self.client_state.follow(localization.interface_settings_button_text())),
                        text(self.client_state.follow(localization.graphics_settings_button_text())),
                        text(self.client_state.follow(localization.audio_settings_button_text())),
                        "Render options", "Map inspector", "Client state inspector", "Maps", "Commands",
                        "Theme inspector", "Profiler", "Packet inspector", "Cache statistics",
                        text(self.client_state.follow(localization.log_out_button_text())),
                        text(self.client_state.follow(localization.exit_button_text())),
                    ],
                })
            }
            WindowClass::Respawn => json!({ "button": self.client_state.follow(client_state().localization().respawn_button_text()) }),
            WindowClass::GameSettings | WindowClass::ShortcutSettings | WindowClass::ShortcutList | WindowClass::CommandList => self.mcp_options_json(),
            WindowClass::AudioSettings => serde_json::to_value(self.client_state.follow(client_state().audio_settings())).unwrap_or(Value::Null),
            WindowClass::InterfaceSettings => {
                serde_json::to_value(self.client_state.follow(client_state().interface_settings())).unwrap_or(Value::Null)
            }
            WindowClass::GraphicsSettings => {
                serde_json::to_value(self.client_state.follow(client_state().graphics_settings())).unwrap_or(Value::Null)
            }
            // Inspector windows show internal client data; open them and use kg_screenshot.
            _ => Value::Null,
        }
    }

    fn mcp_hotbar_json(&self) -> Vec<Value> {
        self.client_state
            .follow(client_state().hotbar().skills())
            .iter()
            .enumerate()
            .map(|(slot, skill)| {
                json!({
                    "slot": slot,
                    "skill": skill.as_ref().map(|skill| json!({ "skill_id": skill.skill_id.0, "name": skill.skill_name, "level": skill.maximum_level.0 })),
                })
            })
            .collect()
    }

    pub(super) fn mcp_character_slots_json(&self) -> Vec<Value> {
        let slot_count = self.client_state.follow(client_state().character_slots()).get_slot_count();
        (0..slot_count)
            .map(|slot| {
                let character = self
                    .client_state
                    .try_follow(client_state().character_slots().in_slot(slot))
                    .map(|character| {
                        json!({
                            "name": character.name,
                            "character_id": character.character_id.0,
                            "base_level": character.base_level,
                            "job_level": character.job_level,
                            "job_id": character.job_id.0,
                            "hair_style": character.head,
                            "hair_color": character.hair_color,
                            "sex": format!("{:?}", character.sex),
                            "map": character.map_name.trim_end_matches(".gat"),
                        })
                    });
                json!({ "slot": slot, "character": character })
            })
            .collect()
    }

    /// Everything about the interface for `kg_get_state`: screen, open windows
    /// with their contents, mouse, camera, hotbar and target.
    pub(super) fn mcp_ui_json(&mut self, with_content: bool) -> Value {
        let scaling = self.client_state.follow(client_state().interface_settings().scaling()).get_factor();
        let size = self.window.as_ref().map(|window| window.inner_size());

        let infos = self.interface.windows_info();
        let count = infos.len();
        let windows: Vec<Value> = infos
            .into_iter()
            .enumerate()
            .map(|(index, (class, id, area))| {
                let (title, content) = match class {
                    Some(class) => (self.mcp_window_title(class), if with_content { self.mcp_window_content(class) } else { Value::Null }),
                    None => (None, Value::Null),
                };
                json!({
                    "class": class.map(|class| format!("{class:?}")),
                    "id": id,
                    "title": title,
                    "top": index + 1 == count,
                    "rect": {
                        "x": (area.left * scaling).round(),
                        "y": (area.top * scaling).round(),
                        "width": (area.width * scaling).round(),
                        "height": (area.height * scaling).round(),
                    },
                    "content": content,
                })
            })
            .collect();

        let in_game = self.mcp_phase() == "in_game";
        json!({
            "screen": {
                "width": size.map(|size| size.width),
                "height": size.map(|size| size.height),
                "interface_scaling": scaling,
                "show_interface": self.show_interface,
            },
            "windows": windows,
            "mouse": self.mcp_hover_json(),
            "camera": if in_game { self.mcp_camera_json() } else { Value::Null },
            "hotbar": if in_game { Value::Array(self.mcp_hotbar_json()) } else { Value::Null },
            "hotbar_rows": {
                "active_row": self.client_state.follow(client_state().hotbar()).active_row_index(),
                "visible_rows": self.client_state.follow(client_state().hotbar()).visible_row_count(),
            },
            "target": self.mcp_target_json(),
            "errors": self.mcp.as_ref().map(|mcp| {
                mcp.recent_errors
                    .iter()
                    .map(|(sequence, message)| json!({ "sequence": sequence, "message": message }))
                    .collect::<Vec<Value>>()
            }),
        })
    }
}
