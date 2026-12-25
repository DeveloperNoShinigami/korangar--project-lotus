//! Network events of NPC scripts (w2-r07-npc).

use std::time::Instant;

use korangar_networking::{MessageColor, NpcEvent};
use ragnarok_packets::{ClientTick, ImageLocation, JobId};

use super::state::{NpcCutin, NpcInputRequest, NpcProgress, NpcStatePathExt};
use crate::interface::windows::DialogWindow;
use crate::state::{ClientStatePathExt, client_state};
use crate::Client;
use crate::state::ChatMessage;

/// Name of a client UI of 0x0AE2 for the "not supported" line (rAthena `out_ui_type`).
fn ui_name(ui_type: u8) -> &'static str {
    match ui_type {
        0 => "Bank",
        1 => "Stylist",
        2 => "Captcha",
        3 => "Macro",
        5 => "Tip",
        6 => "Quest",
        7 => "Attendance",
        8 => "Enchant Grade",
        10 => "Enchant",
        _ => "Unknown",
    }
}

impl Client {
    #[cfg(feature = "mcp")]
    fn npc_mcp_event(&self, kind: &str, data: serde_json::Value) {
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event(kind, data);
        }
    }

    fn npc_chat(&mut self, text: String, color: MessageColor) {
        self.client_state
            .follow_mut(client_state().chat_messages())
            .push(ChatMessage::new(text, color));
    }

    /// Handles one `NetworkEvent::Npc`.
    pub(crate) fn handle_npc_event(&mut self, event: NpcEvent, _client_tick: ClientTick) {
        macro_rules! mcp_event {
            ($kind:expr, $($json:tt)+) => {
                #[cfg(feature = "mcp")]
                self.npc_mcp_event($kind, serde_json::json!($($json)+));
            };
        }

        match event {
            NpcEvent::InputRequested { npc_id, kind } => {
                mcp_event!("npc_input", { "npc_id": npc_id.0, "kind": format!("{kind:?}").to_lowercase() });
                *self.client_state.follow_mut(client_state().npc().input()) = Some(NpcInputRequest { npc_id, kind });
                // The input box belongs to the dialog of this NPC: make sure the dialog knows it.
                self.client_state.follow_mut(client_state().dialog_window()).initialize(npc_id);
            }
            NpcEvent::Cutin { image_name, location } => {
                let location = match location {
                    ImageLocation::BottomLeft => Some(0),
                    ImageLocation::BottomMiddle => Some(1),
                    ImageLocation::BottomRight => Some(2),
                    ImageLocation::MiddleFloating => Some(3),
                    ImageLocation::MiddleColorless => Some(4),
                    ImageLocation::ClearAll => None,
                };
                mcp_event!("npc_cutin", { "image": image_name, "location": location });
                // rAthena sends an empty name with 255 to remove the image; an empty name alone also removes it.
                *self.client_state.follow_mut(client_state().npc().cutin()) = match location {
                    Some(location) if !image_name.is_empty() => Some(NpcCutin { image_name, location }),
                    _ => None,
                };
            }
            NpcEvent::Progress { color, seconds } => {
                mcp_event!("npc_progress", { "color": color, "seconds": seconds });
                *self.client_state.follow_mut(client_state().npc().progress()) = Some(NpcProgress {
                    entity_id: None,
                    color,
                    seconds,
                    started: Instant::now(),
                });
            }
            NpcEvent::ProgressCancel => {
                mcp_event!("npc_progress_cancel", {});
                *self.client_state.follow_mut(client_state().npc().progress()) = None;
            }
            NpcEvent::UnitProgress { entity_id, color, seconds } => {
                mcp_event!("npc_unit_progress", { "entity_id": entity_id.0, "color": color, "seconds": seconds });
                let list = self.client_state.follow_mut(client_state().npc().unit_progress());
                list.retain(|progress| progress.entity_id != Some(entity_id));
                if seconds > 0 {
                    list.push(NpcProgress {
                        entity_id: Some(entity_id),
                        color,
                        seconds,
                        started: Instant::now(),
                    });
                }
            }
            NpcEvent::Talkbox { entity_id, message } => {
                mcp_event!("npc_talkbox", { "entity_id": entity_id.0, "text": message });
                *self.client_state.follow_mut(client_state().npc().talkbox()) = Some((entity_id, message));
            }
            NpcEvent::SpriteChange {
                entity_id,
                change_type,
                class,
            } => {
                mcp_event!("npc_sprite_change", { "entity_id": entity_id.0, "change_type": change_type, "class": class });
                // Only type 0 (the class) exists for NPCs.
                if change_type == 0
                    && let Some(entity) = self
                        .client_state
                        .follow_mut(client_state().entities())
                        .iter_mut()
                        .find(|entity| entity.get_entity_id() == entity_id)
                {
                    entity.set_job(&self.library, JobId(class as u16));
                    if let Some(animation_data) = self.async_loader.request_animation_data_load(
                        entity.get_entity_id(),
                        entity.get_entity_type(),
                        entity.get_entity_part_files(&self.library),
                    ) {
                        entity.set_animation_data(animation_data);
                    }
                }
            }
            NpcEvent::ShowDigit { digit_type, value } => {
                mcp_event!("npc_digit", { "digit_type": digit_type, "value": value });
                *self.client_state.follow_mut(client_state().npc().digit()) = Some((digit_type, value));
            }
            NpcEvent::PlayBgm { name } => {
                mcp_event!("npc_bgm", { "name": name });
                *self.client_state.follow_mut(client_state().npc().bgm()) = Some(name);
            }
            NpcEvent::ShowScript { entity_id, message } => {
                mcp_event!("npc_show_script", { "entity_id": entity_id.0, "text": message });
                *self.client_state.follow_mut(client_state().npc().show_script()) = Some((entity_id, message));
            }
            NpcEvent::ClearDialog { npc_id } => {
                mcp_event!("npc_clear_dialog", { "npc_id": npc_id.0 });
                self.client_state.follow_mut(client_state().dialog_window()).initialize(npc_id).end();
                self.interface.open_window(DialogWindow::new(client_state().dialog_window()));
            }
            NpcEvent::DynamicNpcResult { result } => {
                mcp_event!("npc_dynamic_result", { "result": result });
                *self.client_state.follow_mut(client_state().npc().dynamic_npc_result()) = Some(result);
            }
            NpcEvent::ServerMove { map_name, x, y, ip, port } => {
                mcp_event!("npc_server_move", { "map": map_name, "x": x, "y": y, "ip": ip.0, "port": port });
                // ponytail: no map server switch in the client yet (single map server setups never send this).
                self.npc_chat(
                    format!(
                        "Moving to {map_name} ({x}, {y}) on map server {}.{}.{}.{}:{port} is not supported yet.",
                        ip.0[0], ip.0[1], ip.0[2], ip.0[3]
                    ),
                    MessageColor::Error,
                );
            }
            NpcEvent::UiOpen { ui_type, data } => {
                mcp_event!("npc_ui_open", { "ui_type": ui_type, "data": data, "name": ui_name(ui_type) });
                *self.client_state.follow_mut(client_state().npc().last_ui_open()) = Some((ui_type, data));
                *self.client_state.follow_mut(client_state().npc().ui_open_count()) += 1;
                // w4-r23-cash-bank-misc: 0 bank (0x09B6), 1 stylist, 7 attendance; w4-r22-refine-enchant: 8 grade enchant (0x0B59 flow), 10 enchant with the client lua group.
                match ui_type {
                    0 => self.bank_request_open(),
                    1 => self.stylist_open_window(),
                    // w4-r27-bg-instance-gm: 3 macro reporter (MakeWindow 0x11E).
                    3 => self.open_macro_window(),
                    7 => self.attendance_open_window(u32::try_from(data).unwrap_or(0)),
                    8 => self.open_grade_window(),
                    10 => self.open_enchant_window(data),
                    _ => self.npc_chat(format!("The {} window is not supported yet.", ui_name(ui_type)), MessageColor::Information),
                }
            }
            NpcEvent::TextAlign { align } => {
                *self.client_state.follow_mut(client_state().npc().text_align()) = align;
            }
            NpcEvent::MarketOpened { items } => {
                mcp_event!("npc_market", { "items": items.len() });
                *self.client_state.follow_mut(client_state().npc().market()) = items;
                *self.client_state.follow_mut(client_state().npc().market_open()) = true;
            }
            NpcEvent::BarterOpened { items } => {
                mcp_event!("npc_barter", { "items": items.len(), "extended": false });
                *self.client_state.follow_mut(client_state().npc().barter()) = items;
                *self.client_state.follow_mut(client_state().npc().barter_open()) = true;
            }
            NpcEvent::ExpandedBarterOpened { items } => {
                mcp_event!("npc_barter", { "items": items.len(), "extended": true });
                *self.client_state.follow_mut(client_state().npc().expanded_barter()) = items;
                *self.client_state.follow_mut(client_state().npc().expanded_barter_open()) = true;
            }
        }

        self.npc_windows_sync();
    }

    /// Per frame: sends 0x02F1 when the own progress bar is full (the server checks the time itself).
    pub(crate) fn npc_tick(&mut self) {
        let done = self
            .client_state
            .follow(client_state().npc().progress())
            .as_ref()
            .is_some_and(|progress| progress.fraction() >= 1.0);

        // Bars over entities just expire.
        self.client_state
            .follow_mut(client_state().npc().unit_progress())
            .retain(|progress| progress.fraction() < 1.0);

        if done {
            *self.client_state.follow_mut(client_state().npc().progress()) = None;
            *self.client_state.follow_mut(client_state().npc().progress_done_count()) += 1;
            let _ = self.networking_system.progress_bar_done();
            #[cfg(feature = "mcp")]
            self.npc_mcp_event("npc_progress_done", serde_json::json!({}));
            self.npc_windows_sync();
        }
    }
}
