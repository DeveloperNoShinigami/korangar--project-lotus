//! Network events of the pets: 0x019E (0x806100), 0x01A0 (0x8066E0), 0x01A2 (0x7D02C0), 0x01A3 (0x7BD8F0),
//! 0x01A4 (0x7B9D90), 0x01A6 (0x7CF660), 0x01AA (0x7CF780), 0x09FC (0x7CF930); dispatch table 0x7AAB40.

use korangar_loaders::FileLoader;
use korangar_networking::{InventoryItemDetails, MessageColor, PetsEvent};
use ragnarok_packets::{ClientTick, EntityId, ItemId};

use super::state::{PetAct, PetInfo, split_act};
use super::talk;
use crate::Client;
use crate::features::chat::ChatChannel;
use crate::features::items::windows::ItemPickKind;
use crate::interface::windows::WindowClass;
use crate::state::inventory::InventoryPathExt;
use crate::state::{ClientStatePathExt, client_state};
use crate::world::{ItemName, ItemNameKey};

/// The red of the evolution failure lines (0x7CF930 prints them in the window's red line).
const RED: MessageColor = MessageColor::Rgb { red: 255, green: 0, blue: 0 };
/// The exe's BGR colours: 0x1E1EF5 (missing food, 0x7BDB3B), 0xFFFF64 (fed, 0x7BDA59), 0x3232FF (hatred, 0x7B9E97), 0xFAFAFA (talk).
const FOOD_RED: MessageColor = MessageColor::Rgb { red: 0xF5, green: 0x1E, blue: 0x1E };
const FED: MessageColor = MessageColor::Rgb { red: 0x64, green: 0xFF, blue: 0xFF };
const HATRED: MessageColor = MessageColor::Rgb { red: 0xFF, green: 0x32, blue: 0x32 };
const TALK: MessageColor = MessageColor::Rgb { red: 0xFA, green: 0xFA, blue: 0xFA };

/// 0x01A4 state types (table 0x7BA0B0, rathena `e_changestate_pet`).
const STATE_INIT: u8 = 0;
const STATE_INTIMACY: u8 = 1;
const STATE_HUNGER: u8 = 2;
const STATE_ACCESSORY: u8 = 3;
const STATE_PERFORMANCE: u8 = 4;
const STATE_HAIR_STYLE: u8 = 5;
/// `UPDATE_EGG`: data 0 closes the info window (0x58), data 1 the egg list (0x5A).
const STATE_UPDATE_EGG: u8 = 6;

impl Client {
    #[cfg(feature = "mcp")]
    fn pets_event(&self, name: &str, data: serde_json::Value) {
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event(name, data);
        }
    }

    /// Handles one `NetworkEvent::Pets`.
    pub(crate) fn handle_pets_event(&mut self, event: PetsEvent, client_tick: ClientTick) {
        match event {
            // 0x806100: the taming mode (+0x400 = 2, +0x404 = 10000 ms): the next click on a monster sends 0x019F.
            PetsEvent::CaptureStart => {
                let pets = self.client_state.follow_mut(client_state().pets());
                pets.taming = true;
                pets.taming_since = Some(std::time::Instant::now());
                #[cfg(feature = "mcp")]
                self.pets_event("pet_capture_start", serde_json::json!({}));
            }
            // 0x8066E0: the mode ends, the result is shown by the monster's own disappearance and the egg.
            PetsEvent::CaptureResult { success } => {
                let state = self.client_state.follow_mut(client_state().pets());
                state.taming = false;
                state.capture = Some(success);
                #[cfg(feature = "mcp")]
                self.pets_event("pet_capture_result", serde_json::json!({ "success": success }));
            }
            PetsEvent::Property {
                name,
                renamed,
                level,
                hunger,
                intimacy,
                accessory,
                job,
            } => {
                let info = PetInfo {
                    name,
                    renamed,
                    level,
                    hunger,
                    intimacy,
                    accessory,
                    job,
                };
                #[cfg(feature = "mcp")]
                self.pets_event(
                    "pet_info",
                    serde_json::json!({ "name": info.name, "level": level, "hunger": hunger, "intimacy": intimacy, "job": job }),
                );
                // 0x7D02C0 only stores the values (the open window reads them); the window opens from the menu row.
                self.client_state.follow_mut(client_state().pets()).info = Some(info);
            }
            // 0x7BD8F0: success prints MSI 2578 (colour 0xFFFF64) with the food's name and the amount left, failure
            // MSI 591 (0x1E1EF5, red).
            PetsEvent::FeedResult { success, item_id } => {
                self.client_state.follow_mut(client_state().pets()).feed = Some((success, item_id));
                let name = self
                    .library
                    .get::<ItemName>(ItemNameKey {
                        item_id: ItemId(item_id),
                        is_identified: true,
                    })
                    .to_string();
                if success {
                    let left: u32 = self
                        .client_state
                        .follow(client_state().inventory().items())
                        .iter()
                        .filter(|item| item.item_id == ItemId(item_id))
                        .map(|item| match &item.details {
                            InventoryItemDetails::Regular { amount, .. } => u32::from(*amount),
                            InventoryItemDetails::Equippable { .. } => 1,
                        })
                        .sum();
                    let text = self.msg_text(2578).replacen("%s", &name, 1).replacen("%d", &left.to_string(), 1);
                    self.talk_line(text, FED, ChatChannel::System, 0x01A3);
                } else {
                    self.pets_missing_food_lines(&name);
                }
                #[cfg(feature = "mcp")]
                self.pets_event("pet_feed", serde_json::json!({ "success": success, "item_id": item_id }));
            }
            PetsEvent::State { state, entity_id, data } => {
                let pets = self.client_state.follow_mut(client_state().pets());
                let mut hatred = false;
                match state {
                    STATE_INIT => pets.entity_id = entity_id.0,
                    STATE_INTIMACY => {
                        if let Some(info) = pets.info.as_mut() {
                            info.intimacy = data as u16;
                            // 0x7B9E5C: the pet of class 4050 .. 4052 below intimacy 100 and hunger 30 (MSI 1188).
                            hatred = data < 100 && info.hunger < 30;
                        }
                    }
                    STATE_HUNGER => {
                        if let Some(info) = pets.info.as_mut() {
                            info.hunger = data as u16;
                        }
                    }
                    STATE_ACCESSORY => {
                        if let Some(info) = pets.info.as_mut() {
                            info.accessory = data as u16;
                        }
                    }
                    STATE_PERFORMANCE => pets.performance = data,
                    STATE_HAIR_STYLE => pets.hair_style = data,
                    STATE_UPDATE_EGG => match data {
                        // 0x7B9F8D: the pet info is cleared (0x87F780) and the window closed.
                        0 => {
                            pets.info = None;
                            self.interface.close_window_with_class(WindowClass::PetInfo);
                        }
                        1 => self.interface.close_window_with_class(WindowClass::ItemPick),
                        _ => {}
                    },
                    _ => {}
                }
                // 0x7B9E2B: only for a player of job 4050 .. 4052 (0x8539E0 is the own job).
                let own_job = self.client_state.follow(client_state().entities()).first().map(|entity| entity.get_common().job_id.0);
                if hatred && own_job.is_some_and(|job| (4050..=4052).contains(&job)) {
                    let text = self.msg_text(1188);
                    self.talk_line(text, HATRED, ChatChannel::System, 0x01A4);
                }
                #[cfg(feature = "mcp")]
                self.pets_event(
                    "pet_state",
                    serde_json::json!({ "state": state, "entity_id": entity_id.0, "data": data }),
                );
            }
            // 0x7CF660: the egg list opens the pick list of the inventory's eggs.
            PetsEvent::EggList { eggs } => {
                self.client_state.follow_mut(client_state().pets()).eggs = eggs.clone();
                if !eggs.is_empty() {
                    self.items_open_pick_window(ItemPickKind::PetEgg, &eggs);
                }
                #[cfg(feature = "mcp")]
                self.pets_event("pet_egg_list", serde_json::json!({ "count": eggs.len() }));
            }
            // 0x7CF780: `data % 10 == 2` is the emotion `data / 10` above the pet, otherwise the talk lookup 0x878480
            // (a line of pettalktable.xml as a chat line, colour 0xFAFAFA).
            PetsEvent::Act { entity_id, data } => {
                self.client_state.follow_mut(client_state().pets()).act = Some((entity_id.0, data));
                let (emote, talk) = match split_act(data) {
                    PetAct::Emotion(emotion) => (Some(self.pets_show_emotion(entity_id, emotion)), None),
                    PetAct::Talk { class, act, hunger, male } => (None, self.pets_talk(entity_id, class, act, hunger, male, client_tick.0 as usize)),
                };
                let pets = self.client_state.follow_mut(client_state().pets());
                pets.emote_spawned = emote;
                pets.talk = talk.clone();
                #[cfg(feature = "mcp")]
                self.pets_event(
                    "pet_act",
                    serde_json::json!({ "entity_id": entity_id.0, "data": data, "emote_spawned": emote, "talk": talk }),
                );
            }
            // 0x7CF930: 0 .. 5 are the red lines MSI 2571 .. 2576, 6 the success.
            PetsEvent::EvolutionResult { result } => {
                self.client_state.follow_mut(client_state().pets()).evolution = Some(result);
                if result <= 5 {
                    let text = self.msg_text(2571 + result);
                    self.talk_line(text, RED, ChatChannel::System, 0x09FC);
                }
                #[cfg(feature = "mcp")]
                self.pets_event("pet_evolution", serde_json::json!({ "result": result }));
            }
        }
    }

    /// MSI 591 in red on chat channels 1 and 0x13 (0x7BDB3B / 0x7BDB65, 0x7920AF).
    pub(super) fn pets_missing_food_lines(&mut self, name: &str) {
        let text = self.msg_text(591).replacen("%s", name, 1);
        self.talk_line(text.clone(), FOOD_RED, ChatChannel::System, 0x01A3);
        self.talk_line(text, FOOD_RED, ChatChannel::Combat, 0x01A3);
    }

    /// The emotion bubble over `entity_id` (the same particle as 0x00C0); true when it was spawned.
    fn pets_show_emotion(&mut self, entity_id: EntityId, emotion: u32) -> bool {
        if let Some(entity) = self
            .client_state
            .follow(client_state().entities())
            .iter()
            .find(|entity| entity.get_entity_id() == entity_id)
            && let Ok(sprite) = self.sprite_loader.get_or_load("이팩트\\emotion.spr")
            && let Ok(actions) = self.action_loader.get_or_load("이팩트\\emotion.act")
        {
            self.particle_holder.spawn_particle(Box::new(crate::world::Emote::new(
                entity.get_position(),
                sprite,
                actions,
                emotion as usize,
            )));
            return true;
        }
        false
    }

    /// The pet talk lookup 0x878480: one line of `data\pettalktable.xml` for the pet class, act and hunger level (female
    /// words for a female owner), printed as "<pet name> : <text>" in 0xFAFAFA, only when the pet is in view (0x7CF7AA).
    /// The over-head speech text (actor message 7) belongs to the chat slice and is not drawn.
    fn pets_talk(&mut self, entity_id: EntityId, class: u32, act: u32, hunger: u32, male: bool, seed: usize) -> Option<String> {
        let entity_name = self
            .client_state
            .follow(client_state().entities())
            .iter()
            .find(|entity| entity.get_entity_id() == entity_id)
            .map(|entity| entity.get_details().cloned().unwrap_or_default())?;
        let own = self.client_state.follow(client_state().pets());
        // The exe takes the actor's name and the own pet name only when that is empty (0x878810).
        let name = match entity_name.is_empty() && own.entity_id == entity_id.0 {
            true => own.info.as_ref().map(|info| info.name.clone()).unwrap_or(entity_name),
            false => entity_name,
        };
        let bytes = self.game_file_loader.get("data\\pettalktable.xml").ok()?;
        let lines = talk::talk_lines(&talk::decode_table(&bytes), class, hunger, act);
        let line = lines.get(seed % lines.len().max(1))?;
        let line = match male {
            true => line.clone(),
            false => talk::female(line),
        };
        if line.is_empty() {
            return None;
        }
        let text = format!("{name} : {line}");
        self.talk_line(text.clone(), TALK, ChatChannel::System, 0x01AA);
        Some(text)
    }
}