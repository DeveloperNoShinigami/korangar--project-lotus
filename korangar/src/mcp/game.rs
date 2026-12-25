//! Main-thread side of the MCP interface: runs [`Op`]s against the client.
//!
//! Actions are turned into the same [`InputEvent`]s that the interface emits
//! for a player's clicks (log in button, character slot, chat box, ground
//! click, NPC click, dialog buttons), so they go through Korangar's own logic
//! in `process_user_events`.

use korangar_networking::MessageColor;
use ragnarok_packets::{EntityId, TilePosition};
use serde_json::{Value, json};

use super::{InteractKind, MainCall, MainReply, Op};
use crate::Client;
use crate::input::InputEvent;
use crate::interface::windows::{LoginWindowStatePathExt, WindowClass};
use crate::loaders::ClientInfoPathExt;
use crate::state::character_slots::CharacterSlotsExt;
use crate::state::inventory::InventoryPathExt;
use crate::state::{ClientStatePathExt, SelectedServicePath, client_state, this_entity, this_player};
use crate::world::exe_table::Pick;
use crate::world::{Camera, Entity, EntityType};

pub(super) fn entity_type_name(entity_type: EntityType) -> &'static str {
    match entity_type {
        EntityType::Hidden => "hidden",
        EntityType::Monster => "monster",
        EntityType::Npc => "npc",
        EntityType::Player => "player",
        EntityType::Warp => "warp",
        EntityType::Other => "other",
    }
}

/// What the mouse does with an entity (pick class 0x75F780 / mouse handler 0x77BE70).
pub(super) fn pick_name(pick: Pick) -> &'static str {
    match pick {
        Pick::Warp => "warp",
        Pick::Talk => "talk",
        Pick::Attack => "attack",
        Pick::Player => "player",
        Pick::Pet => "pet",
        Pick::Summon { homunculus: true } => "homunculus",
        Pick::Summon { homunculus: false } => "summon",
        Pick::None => "none",
    }
}

pub(super) fn color_name(color: &MessageColor) -> String {
    match color {
        MessageColor::Rgb { red, green, blue } => format!("#{red:02x}{green:02x}{blue:02x}"),
        MessageColor::Broadcast => "broadcast".to_owned(),
        MessageColor::Server => "server".to_owned(),
        MessageColor::Error => "error".to_owned(),
        MessageColor::Information => "information".to_owned(),
    }
}

impl Client {
    /// Handles all pending MCP calls. Called once per frame from
    /// `update_and_render`, right before `process_user_events`, so queued
    /// input events are processed in the same frame.
    pub(crate) fn mcp_process_commands(&mut self) {
        let Some(mcp) = self.mcp.as_mut() else { return };
        let calls = mcp.take_calls();

        for MainCall { op, reply } in calls {
            if let Op::ClickScreen { x, y, button, double } = op {
                // Answered a few frames later, see `mcp_click_step`.
                self.mcp_start_click(x, y, button, double, reply);
                continue;
            }

            if let Op::WindowTree(tree) = op {
                // Answered after the next frame was rendered, see `mcp_after_frame`.
                self.mcp_window_tree_start(tree, reply);
                continue;
            }

            if let Op::Input(input) = op {
                // Applied frame by frame, see `mcp_input_step`.
                self.mcp_input_start(input, reply);
                continue;
            }

            if let Op::Screenshot { hide_interface, annotate } = op {
                // Answered after the next frame was rendered, see `mcp_after_frame`.
                self.graphics_engine.request_screenshot();
                if let Some(mcp) = self.mcp.as_mut() {
                    mcp.pending_screenshots.push(reply);
                    mcp.pending_annotate.push(annotate);
                    if hide_interface && mcp.restore_show_interface.is_none() {
                        mcp.restore_show_interface = Some(self.show_interface);
                        self.show_interface = false;
                    }
                }
                continue;
            }

            let result = self.mcp_run(op).map(MainReply::Json);
            let _ = reply.send(result);
        }

        self.mcp_click_step();
        self.mcp_input_step();
        self.mcp_auto_select_server();
    }

    pub(crate) fn mcp_render_head_probe(&self) {
        let Some(id) = self.mcp.as_ref().and_then(|mcp| mcp.head_probe) else {
            return;
        };
        let entities = self.client_state.follow(client_state().entities());
        let Some(entity) = entities.iter().find(|entity| entity.get_entity_id().0 == id) else {
            return;
        };
        let common = match entity {
            Entity::Player(player) => player.get_common(),
            Entity::Npc(npc) => npc.get_common(),
        };
        if let Some((texture, _)) = common.head_render(&self.player_camera) {
            self.interface_renderer.render_head_probe(texture);
        }
    }

    /// Called after every frame: delivers screenshots and updates the window
    /// title status.
    pub(crate) fn mcp_after_frame(&mut self) {
        self.mcp_window_tree_finish();

        let plates = match self.mcp.as_ref().is_some_and(|mcp| mcp.pending_annotate.contains(&true)) {
            true => self.mcp_plates(),
            false => Vec::new(),
        };
        let Some(mcp) = self.mcp.as_mut() else { return };
        mcp.frames += 1;

        if !mcp.pending_screenshots.is_empty()
            && let Some(result) = self.graphics_engine.take_screenshot()
        {
            let mut annotate = std::mem::take(&mut mcp.pending_annotate).into_iter();
            for reply in mcp.pending_screenshots.drain(..) {
                let mut result = result.clone();
                if annotate.next().unwrap_or(false)
                    && let Ok(image) = result.as_mut()
                {
                    super::tools::viewer::burn_plates(image, &plates);
                }
                let _ = reply.send(result.map(MainReply::Image));
            }
            if let Some(show_interface) = mcp.restore_show_interface.take() {
                self.show_interface = show_interface;
            }
        }

        if let Some(title) = mcp.title_update()
            && let Some(window) = self.window.as_ref()
        {
            window.set_title(&title);
        }
    }

    /// After `kg_login`, pick the first character server as soon as the server
    /// list is shown (what a player would click next).
    fn mcp_auto_select_server(&mut self) {
        let Some(mcp) = self.mcp.as_mut() else { return };
        if !mcp.auto_select_server || !self.interface.is_window_with_class_open(WindowClass::SelectServer) {
            return;
        }

        if let Some(server) = self.client_state.follow(client_state().character_servers()).first().cloned() {
            mcp.auto_select_server = false;
            self.input_event_buffer.push(InputEvent::SelectServer {
                character_server_information: server,
            });
        }
    }

    pub(super) fn mcp_phase(&self) -> &'static str {
        if self.client_state.try_follow(this_player()).is_some() {
            return match self.map.is_some() {
                true => "in_game",
                false => "loading_map",
            };
        }

        let is_open = |class| self.interface.is_window_with_class_open(class);

        if is_open(WindowClass::CharacterCreation) {
            "character_creation"
        } else if is_open(WindowClass::CharacterSelection) {
            "character_select"
        } else if is_open(WindowClass::SelectServer) {
            "server_select"
        } else if is_open(WindowClass::Login) {
            "login"
        } else {
            "transition"
        }
    }

    pub(super) fn mcp_require_in_game(&self) -> Result<(), String> {
        match self.mcp_phase() {
            "in_game" => Ok(()),
            phase => Err(format!("Not in game (phase: {phase}).")),
        }
    }

    fn mcp_run(&mut self, op: Op) -> Result<Value, String> {
        match op {
            Op::State {
                chat_lines,
                windows,
                head_probe,
            } => {
                if let Some(id) = head_probe {
                    self.mcp.as_mut().ok_or("MCP unavailable")?.head_probe = (id != 0).then_some(id);
                }
                Ok(self.mcp_state(chat_lines, windows))
            }
            Op::Login {
                username,
                password,
                service,
                auto_select_server,
            } => {
                if !self.interface.is_window_with_class_open(WindowClass::Login) {
                    return Err(format!("The login window is not open (phase: {}).", self.mcp_phase()));
                }

                let services = self.client_state.follow(client_state().client_info().services());
                let service_id = match service {
                    Some(wanted) => services
                        .iter()
                        .find(|service| {
                            service
                                .display_name
                                .as_deref()
                                .is_some_and(|name| name.eq_ignore_ascii_case(&wanted))
                                || format!("{}:{}", service.address, service.port) == wanted
                        })
                        .map(|service| service.service_id())
                        .ok_or_else(|| {
                            let available: Vec<String> = services
                                .iter()
                                .map(|service| {
                                    format!(
                                        "{} ({}:{})",
                                        service.display_name.as_deref().unwrap_or("?"),
                                        service.address,
                                        service.port
                                    )
                                })
                                .collect();
                            format!("Unknown service '{wanted}'. Available: {}", available.join(", "))
                        })?,
                    None => *self.client_state.follow(client_state().login_window().selected_service()),
                };

                // Fill in the login window like a user would, then press "Log in".
                *self.client_state.follow_mut(client_state().login_window().selected_service()) = service_id;
                let selected_service_path = SelectedServicePath::new(client_state().login_window(), client_state().login_settings());
                let settings = self.client_state.follow_mut(selected_service_path);
                settings.username = username.clone();
                settings.password = password.clone();

                if let Some(mcp) = self.mcp.as_mut() {
                    mcp.auto_select_server = auto_select_server;
                }

                self.input_event_buffer.push(InputEvent::LogIn {
                    service_id,
                    username,
                    password,
                });

                Ok(json!({ "queued": "login" }))
            }
            Op::SelectServer { index } => {
                if !self.interface.is_window_with_class_open(WindowClass::SelectServer) {
                    return Err(format!("The server selection is not open (phase: {}).", self.mcp_phase()));
                }
                let server = self
                    .client_state
                    .follow(client_state().character_servers())
                    .get(index)
                    .cloned()
                    .ok_or_else(|| format!("There is no character server with index {index}."))?;
                self.input_event_buffer.push(InputEvent::SelectServer {
                    character_server_information: server,
                });
                Ok(json!({ "queued": "select_server" }))
            }
            Op::CreateCharacter {
                slot,
                name,
                female,
                doram,
                hair_style,
                hair_color,
            } => {
                if !matches!(self.mcp_phase(), "character_select" | "character_creation") {
                    return Err(format!("Not in character selection (phase: {}).", self.mcp_phase()));
                }
                let slot_count = self.client_state.follow(client_state().character_slots()).get_slot_count();
                if slot >= slot_count {
                    return Err(format!("Slot {slot} does not exist (there are {slot_count} slots)."));
                }
                if self
                    .client_state
                    .try_follow(client_state().character_slots().in_slot(slot))
                    .is_some()
                {
                    return Err(format!("Slot {slot} is not empty."));
                }
                if name.is_empty() || name.len() > 23 {
                    return Err("The character name must be 1 to 23 bytes long.".to_owned());
                }
                let styles = if doram { 6 } else { 23 };
                if !(1..=styles).contains(&hair_style) || hair_color > 8 {
                    return Err(format!("The hair style must be 1 to {styles} and the hair colour 0 to 8."));
                }
                self.input_event_buffer.push(InputEvent::CreateCharacter {
                    slot,
                    name,
                    female,
                    doram,
                    hair_style,
                    hair_color,
                });
                Ok(json!({ "queued": "create_character" }))
            }
            Op::SelectCharacter { slot } => {
                if self.mcp_phase() != "character_select" {
                    return Err(format!("Not in character selection (phase: {}).", self.mcp_phase()));
                }
                if self
                    .client_state
                    .try_follow(client_state().character_slots().in_slot(slot))
                    .is_none()
                {
                    return Err(format!("There is no character in slot {slot}."));
                }
                // Send the selection exactly once; see `character_select_pending`.
                if let Some(mcp) = self.mcp.as_mut() {
                    if mcp
                        .character_select_pending
                        .is_some_and(|since| since.elapsed() < std::time::Duration::from_secs(20))
                    {
                        return Err("A character selection is already waiting for the server; poll kg_get_state.".to_owned());
                    }
                    mcp.character_select_pending = Some(std::time::Instant::now());
                }
                self.input_event_buffer.push(InputEvent::SelectCharacter { slot });
                Ok(json!({ "queued": "select_character" }))
            }
            Op::Chat { text } => {
                self.mcp_require_in_game()?;
                if text.trim().is_empty() {
                    return Err("The chat text is empty.".to_owned());
                }
                self.input_event_buffer.push(InputEvent::SendMessage { text });
                Ok(json!({ "queued": "chat" }))
            }
            Op::MoveTo { x, y } => {
                self.mcp_require_in_game()?;
                self.input_event_buffer.push(InputEvent::PlayerMove {
                    destination: TilePosition { x, y },
                });
                Ok(json!({ "queued": "move" }))
            }
            Op::Interact { entity_id, expect } => {
                self.mcp_require_in_game()?;
                let entity_id = EntityId(entity_id);
                let (entity_type, pick) = self
                    .client_state
                    .follow(client_state().entities())
                    .iter()
                    .find(|entity| entity.get_entity_id() == entity_id)
                    .map(|entity| (entity.get_entity_type(), entity.pick()))
                    .ok_or_else(|| format!("No entity with id {} is in sight.", entity_id.0))?;

                // What a click does decides it (talk / attack), not the body.
                let accepted = match expect {
                    InteractKind::Npc => pick == Pick::Talk,
                    InteractKind::Monster => pick == Pick::Attack,
                };
                if !accepted {
                    return Err(format!(
                        "Entity {} is a {} (click: {}), not a {}.",
                        entity_id.0,
                        entity_type_name(entity_type),
                        pick_name(pick),
                        if expect == InteractKind::Npc { "npc" } else { "monster" }
                    ));
                }

                self.input_event_buffer.push(InputEvent::PlayerInteract { entity_id });
                Ok(json!({ "queued": "interact", "entity_type": entity_type_name(entity_type), "pick": pick_name(pick) }))
            }
            Op::PickUp { entity_id } => {
                self.mcp_require_in_game()?;
                let entity_id = EntityId(entity_id);
                if !self
                    .client_state
                    .follow(client_state().ground_items())
                    .iter()
                    .any(|item| item.entity_id == entity_id)
                {
                    return Err(format!("No ground item with id {} is in sight.", entity_id.0));
                }
                self.input_event_buffer.push(InputEvent::PickUpItem { entity_id });
                Ok(json!({ "queued": "pick_up" }))
            }
            Op::DialogNext | Op::DialogChoose { .. } | Op::DialogClose => {
                if !self.interface.is_window_with_class_open(WindowClass::Dialog) {
                    return Err("No NPC dialog is open.".to_owned());
                }
                let dialog = self.mcp.as_ref().map(|mcp| mcp.dialog.clone()).unwrap_or_default();
                let npc_id = EntityId(dialog.npc_id);

                let event = match op {
                    Op::DialogNext if dialog.has_next => InputEvent::NextDialog { npc_id },
                    Op::DialogNext => return Err("The dialog has no Next button.".to_owned()),
                    Op::DialogClose if dialog.has_close => InputEvent::CloseDialog { npc_id },
                    Op::DialogClose => return Err("The dialog has no Close button.".to_owned()),
                    Op::DialogChoose { option } if option == -1 && !dialog.choices.is_empty() => {
                        InputEvent::ChooseDialogOption { npc_id, option }
                    }
                    Op::DialogChoose { option } if option >= 1 && (option as usize) <= dialog.choices.len() => {
                        InputEvent::ChooseDialogOption { npc_id, option }
                    }
                    Op::DialogChoose { .. } => {
                        return Err(format!("Invalid choice. The dialog offers: {:?}", dialog.choices));
                    }
                    _ => unreachable!(),
                };

                // The buttons are consumed by the answer, like in the UI.
                if let Some(mcp) = self.mcp.as_mut() {
                    mcp.dialog.has_next = false;
                    mcp.dialog.choices.clear();
                    if matches!(event, InputEvent::CloseDialog { .. }) {
                        mcp.dialog.reset();
                    }
                }

                self.input_event_buffer.push(event);
                Ok(json!({ "queued": "dialog" }))
            }
            Op::Respawn => {
                if !self.interface.is_window_with_class_open(WindowClass::Respawn) {
                    return Err("The respawn window is not open (the character is not dead).".to_owned());
                }
                self.input_event_buffer.push(InputEvent::Respawn);
                Ok(json!({ "queued": "respawn" }))
            }
            Op::LogOut => {
                self.mcp_require_in_game()?;
                // Same event as the "Log out" button of the menu window.
                self.input_event_buffer.push(InputEvent::LogOut);
                Ok(json!({ "queued": "log_out" }))
            }
            Op::LogOutCharacter => {
                if self.mcp_phase() != "character_select" {
                    return Err(format!("Not in character selection (phase: {}).", self.mcp_phase()));
                }
                // Same event as the "Log out" button of the character selection.
                self.input_event_buffer.push(InputEvent::LogOutCharacter);
                Ok(json!({ "queued": "log_out_character" }))
            }
            Op::Screenshot { .. } | Op::WindowTree(_) | Op::Input(_) => unreachable!("handled in mcp_process_commands"),
            // Operations of the feature slices (see plan.md section 2.1).
            // @@FEATURE-OP-DISPATCH-BEGIN (generated by work/phase2/tools/wt/regen-registrations.ps1 - do not edit)
            Op::Achievements(op) => self.mcp_achievements_op(op),
            Op::Attendance(op) => self.mcp_attendance_op(op),
            Op::Bank(op) => self.mcp_bank_op(op),
            Op::BgInstanceGm(op) => self.mcp_bg_instance_gm_op(op),
            Op::Cart(op) => self.mcp_cart_op(op),
            Op::CashShop(op) => self.mcp_cash_shop_op(op),
            Op::CharServer(op) => self.mcp_char_server_op(op),
            Op::Talk(op) => self.mcp_chat_op(op),
            Op::Chatroom(op) => self.mcp_chatroom_op(op),
            Op::Clan(op) => self.mcp_clan_op(op),
            Op::Combat(op) => self.mcp_combat_op(op),
            Op::CompanionAi(op) => self.mcp_companion_ai_op(op),
            Op::EffectRegistry(op) => self.mcp_effect_registry_op(op),
            Op::Friends(op) => self.mcp_friends_op(op),
            Op::Guild(op) => self.mcp_guild_op(op),
            Op::Homunculus(op) => self.mcp_homunculus_op(op),
            Op::Items(op) => self.mcp_items_op(op),
            Op::Mercenary(op) => self.mcp_mercenary_op(op),
            Op::Minimap(op) => self.mcp_minimap_op(op),
            Op::Npc(op) => self.mcp_npc_op(op),
            Op::Options(op) => self.mcp_options_op(op),
            Op::PacketGaps(op) => self.mcp_packet_gaps_op(op),
            Op::Party(op) => self.mcp_party_op(op),
            Op::Pets(op) => self.mcp_pets_op(op),
            Op::PlayerMenu(op) => self.mcp_player_menu_op(op),
            Op::Quest(op) => self.mcp_quest_op(op),
            Op::Refine(op) => self.mcp_refine_op(op),
            Op::Reputation(op) => self.mcp_reputation_op(op),
            Op::Rodex(op) => self.mcp_rodex_op(op),
            Op::Roulette(op) => self.mcp_roulette_op(op),
            Op::SearchStore(op) => self.mcp_search_store_op(op),
            Op::Status(op) => self.mcp_status_op(op),
            Op::Storage(op) => self.mcp_storage_op(op),
            Op::Stylist(op) => self.mcp_stylist_op(op),
            Op::Trade(op) => self.mcp_trade_op(op),
            Op::Vending(op) => self.mcp_vending_op(op),
            // @@FEATURE-OP-DISPATCH-END
            other => self.mcp_run_feature(other),
        }
    }

    fn mcp_state(&mut self, chat_lines: usize, include_windows: bool) -> Value {
        let phase = self.mcp_phase();

        // Ask the server for the names of entities we have not hovered yet (the
        // same request the client sends when the mouse is over an entity).
        if phase == "in_game" {
            for entity in self.client_state.follow_mut(client_state().entities()).iter_mut().skip(1) {
                if entity.are_details_unavailable() && self.networking_system.entity_details(entity.get_entity_id()).is_ok() {
                    entity.set_details_requested();
                }
            }
        }

        let mcp = self.mcp.as_ref();
        let dialog_open = self.interface.is_window_with_class_open(WindowClass::Dialog);

        let open_windows: Vec<String> = self.mcp_open_window_names();

        let selected_service_path = SelectedServicePath::new(client_state().login_window(), client_state().login_settings());
        let account = Some(self.client_state.follow(selected_service_path).username.clone()).filter(|name| !name.is_empty());

        // Expose selection separately from the original account-provider label drawn in
        // the combo.
        let selected_service_index = self
            .client_state
            .follow(client_state().client_info().services())
            .iter()
            .position(|service| service.service_id() == *self.client_state.follow(client_state().login_window().selected_service()));

        let services: Vec<Value> = self
            .client_state
            .follow(client_state().client_info().services())
            .iter()
            .map(|service| {
                json!({
                    "name": service.display_name,
                    "address": format!("{}:{}", service.address, service.port),
                })
            })
            .collect();

        let character_servers: Vec<Value> = self
            .client_state
            .follow(client_state().character_servers())
            .iter()
            .enumerate()
            .map(|(index, server)| json!({ "index": index, "name": server.server_name, "users": server.user_count }))
            .collect();

        let character_slots = self.mcp_character_slots_json();

        let player = self.client_state.try_follow(this_player()).map(|player| {
            let common = player.get_common();
            json!({
                "name": self.client_state.follow(client_state().player_name()),
                "entity_id": common.entity_id.0,
                "job_id": common.job_id.0,
                "look": look_json(&common.look),
                "sprite_parts": common.animation_data.as_ref().map(|animation| animation.animation_pair.len()),
                "body_sprite": body_sprite(common.animation_data.as_deref()),
                "loaded_parts": loaded_parts(common.animation_data.as_deref()),
                "position": { "x": common.tile_position.x, "y": common.tile_position.y },
                "direction": crate::world::facing::server_direction(common.rotation),
                "rotation": common.rotation,
                "sprite_direction": common.sprite_direction(&self.player_camera),
                "action": common.action(),
                "drawn_parts": common.drawn_parts(&self.player_camera),
                "camera_direction": self.player_camera.camera_direction(),
                    "movement_speed": common.movement_speed,
                "falcon": common.falcon_state(&self.player_camera).map(|state| json!(state)),
                "head_render": common.head_render(&self.player_camera).map(|(_, metadata)| metadata),
                "moving": common.active_movement.is_some(),
                "dead": self.interface.is_window_with_class_open(WindowClass::Respawn),
                "hp": common.health_points,
                "max_hp": common.maximum_health_points,
                "sp": player.spell_points,
                "max_sp": player.maximum_spell_points,
                "base_level": player.base_level,
                "job_level": player.job_level,
                "stat_points": player.stat_points,
                "skill_points": player.skill_points,
            })
        });

        let player_position = self.client_state.try_follow(this_entity()).map(Entity::get_tile_position);
        let distance =
            |position: TilePosition| player_position.map(|player| player.x.abs_diff(position.x).max(player.y.abs_diff(position.y)));

        let entities: Vec<Value> = self
            .client_state
            .follow(client_state().entities())
            .iter()
            .skip(1)
            .map(|entity| {
                let common = match entity {
                    Entity::Player(player) => player.get_common(),
                    Entity::Npc(npc) => npc.get_common(),
                };
                let position = common.tile_position;
                // NPCs and warps have no HP; the client stores `usize::MAX` for them.
                let health = |value: usize| (value != usize::MAX).then_some(value);
                json!({
                    "id": common.entity_id.0,
                    "owner": self.pets_owner(common.entity_id.0),
                    "type": entity_type_name(common.entity_type),
                    "pick": pick_name(entity.pick()),
                    "name": entity.get_details(),
                    "job_id": common.job_id.0,
                    "look": look_json(&common.look),
                    "sprite_parts": common.animation_data.as_ref().map(|animation| animation.animation_pair.len()),
                    "body_sprite": body_sprite(common.animation_data.as_deref()),
                    // True when the body sprite file is missing: the actor then has no animation data and draws nothing.
                    "sprite_fallback": common
                        .get_entity_part_files(&self.library)
                        .first()
                        .is_some_and(|body| !self.sprite_loader.exists(&format!("{body}.spr"))),
                    "loaded_parts": loaded_parts(common.animation_data.as_deref()),
                    "direction": crate::world::facing::server_direction(common.rotation),
                    "rotation": common.rotation,
                    "sprite_direction": common.sprite_direction(&self.player_camera),
                    "action": common.action(),
                    "drawn_parts": common.drawn_parts(&self.player_camera),
                    "granny_model": common.granny_model_name(),
                    "camera_direction": self.player_camera.camera_direction(),
                    "movement_speed": common.movement_speed,
                    "falcon": common.falcon_state(&self.player_camera).map(|state| json!(state)),
                "head_render": common.head_render(&self.player_camera).map(|(_, metadata)| metadata),
                    "hit_box": self.entity_hit_box(entity),
                    "position": { "x": position.x, "y": position.y },
                    "distance": distance(position),
                    "hp": health(common.health_points),
                    "max_hp": health(common.maximum_health_points),
                })
            })
            .collect();

        let ground_items: Vec<Value> = self
            .client_state
            .follow(client_state().ground_items())
            .iter()
            .map(|item| {
                json!({
                    "id": item.entity_id.0,
                    "item_id": item.item_id.0,
                    "quantity": item.quantity,
                    "position": { "x": item.tile_position.x, "y": item.tile_position.y },
                    "distance": distance(item.tile_position),
                })
            })
            .collect();

        let inventory: Vec<Value> = self
            .client_state
            .follow(client_state().inventory().items())
            .iter()
            .map(super::features::item_json)
            .collect();

        let chat_messages = self.client_state.follow(client_state().chat_messages());
        let chat: Vec<Value> = chat_messages
            .iter()
            .skip(chat_messages.len().saturating_sub(chat_lines))
            .map(|message| json!({ "text": message.text, "color": color_name(&message.color), "channel": message.channel.name() }))
            .collect();

        let dialog_active = dialog_open || self.mcp_npc_dialog_active();
        let dialog = mcp.filter(|_| dialog_active).map(|mcp| {
            let mut dialog = json!({
                "npc_id": mcp.dialog.npc_id,
                "text": mcp.dialog.text,
                "has_next": mcp.dialog.has_next,
                "has_close": mcp.dialog.has_close,
                "choices": mcp.dialog.choices,
            });
            self.mcp_npc_dialog_fields(&mut dialog);
            dialog
        });

        let last_error = mcp
            .and_then(|mcp| mcp.last_error.as_ref())
            .map(|(sequence, message)| json!({ "sequence": sequence, "message": message }));

        json!({
            "phase": phase,
            "frames": mcp.map(|mcp| mcp.frames),
            "account": account,
            "services": services,
            "selected_service_index": selected_service_index,
            "character_servers": character_servers,
            "character_slots": character_slots,
            "map": mcp.and_then(|mcp| mcp.map_name.clone()),
            "player": player,
            "entities": entities,
            "nearby_players": self.mcp_nearby_players_json(),
            "ground_items": ground_items,
            "inventory": inventory,
            "equipment": self.mcp_equipment_json(),
            "stats": self.mcp_stats_json(),
            "status_effects": self.mcp_status_effects_json(),
            "friends": self.mcp_friends_json(),
            "pets": self.mcp_pets_json(),
            "char_server": self.mcp_char_server_json(),
            "party": self.mcp_party_json(),
            "audio": self.mcp_audio_json(),
            "talk": self.mcp_talk_json(),
            "items": self.mcp_items_json(),
            "combat": self.mcp_combat_json(),
            "guild": self.mcp_guild_json(),
            "shop": self.mcp_shop_json(),
            "homunculus": self.mcp_homunculus_json(),
            "emotes": mcp.map(|mcp| {
                mcp.emotes
                    .iter()
                    .map(|(sequence, entity_id, emotion)| {
                        json!({
                            "sequence": sequence,
                            "entity_id": entity_id,
                            "emotion": emotion,
                            "name": super::features::emotion_name(*emotion),
                        })
                    })
                    .collect::<Vec<Value>>()
            }),
            "chat_total": chat_messages.len(),
            "chat": chat,
            "open_windows": open_windows,
            "ui": self.mcp_ui_json(include_windows),
            "mcp_write_roots": super::write_roots().iter().map(|root| root.display().to_string()).collect::<Vec<String>>(),
            "dialog": dialog,
            "npc": self.mcp_npc_json(),
            "last_error": last_error,
            // Incoming packets the client could not parse (dev + debug build). After one of
            // these the client drops the rest of the received data, so the session can stall.
            "packet_problems": super::packet_problems(),
            // Packets without handler that were stepped over by length (the session keeps working).
            "packet_skips": super::packet_skips(),
            "connected": {
                "login_server": self.networking_system.is_login_server_connected(),
                "character_server": self.networking_system.is_character_server_connected(),
                "map_server": self.networking_system.is_map_server_connected(),
            },
        })
    }
}

/// Look of an entity (equipment view ids, palettes, option bits) for
/// `kg_get_state`.
fn look_json(look: &korangar_networking::EntityLookData) -> Value {
    json!({
        "hair_style": look.hair_style,
        "hair_color": look.hair_color,
        "clothes_color": look.clothes_color,
        "weapon": look.weapon,
        "shield": look.shield,
        "head_bottom": look.head_bottom,
        "head_top": look.head_top,
        "head_mid": look.head_middle,
        "robe": look.robe,
        "body_style": look.body_style,
        "options": look.options,
        "cart": look.cart,
        "object_type": look.object_type,
        "pk_mode": look.pk_mode,
    })
}

/// Body sprite file that was loaded (the mount sprite when the entity rides
/// one), `None` until the animation loaded.
fn body_sprite(animation: Option<&crate::world::AnimationData>) -> Option<String> {
    animation?
        .loaded_parts
        .first()
        .and_then(|part| part.split_once('|'))
        .map(|(_, path)| path.to_string())
}

/// `Role|file` of every loaded part (body, head, headgear, weapon, slash,
/// shield, robe, cart, falcon), so the mount, the companions and the equipment
/// of a look can be asserted.
fn loaded_parts(animation: Option<&crate::world::AnimationData>) -> Value {
    json!(animation.map(|animation| animation.loaded_parts.clone()).unwrap_or_default())
}
