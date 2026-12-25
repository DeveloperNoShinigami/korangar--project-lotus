//! Network events of the packet gaps (kro_c1.exe dispatcher 0x7A0570, table 0x7AAB40, index = header - 0x73).

use std::time::{Duration, Instant};

use cgmath::Point3;
use korangar_networking::{CombatEvent, MessageColor, PacketGapsEvent};
use ragnarok_packets::{ClientTick, EntityId, StatType};

use super::state::{PacketGapsStatePathExt, SoundLoop};
use crate::Client;
use crate::features::chat::ChatChannel;
use crate::features::skill_sounds::Place;
use crate::graphics::Color;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state, this_player};
use crate::world::DamageNumber;

/// COLORREF 0xFF / 0xFFFF00 of the exe's chat lines (0x642FB0 colour argument).
const RED: MessageColor = MessageColor::Rgb { red: 255, green: 0, blue: 0 };
const CYAN: MessageColor = MessageColor::Rgb { red: 0, green: 255, blue: 255 };

/// The result lines of 0x00CA (0x7CF030): (result, msgstringtable id, red). Other results show nothing.
const BUY_RESULTS: [(u8, u32, bool); 10] = [
    (0, 0x36, false),
    (1, 0x37, true),
    (2, 0x38, true),
    (3, 0xDD, true),
    (9, 0x794, true),
    (10, 0xB65, false),
    (11, 0xDE2, true),
    (12, 0xDE3, false),
    (13, 0xDE5, true),
    (14, 0xDE4, true),
];

/// Hearing range of a server sound: the exe passes 250 (0xFA) and 40 (0x28) to the 3D wave player (0x7D4B12).
const SOUND_RANGE: f32 = 250.0;
/// msgstringtable 502, the red line of a refused quit (0x018B result 1).
const QUIT_REFUSED_MSG: u32 = 502;
/// The effect numbers of 0x0284 that show a number over the actor (0x7F0210): (effect, ARGB colour).
const EFFECT_NUMBERS: [(u32, [u8; 3]); 10] = [
    (0x14B, [0, 255, 0]),
    (0x14C, [0, 0, 255]),
    (0x291, [0, 255, 0]),
    (0x292, [0, 0, 255]),
    (0x293, [255, 0, 0]),
    (0x294, [255, 0, 255]),
    (0x295, [0, 0, 0]),
    (0x296, [255, 255, 255]),
    (0x297, [255, 255, 0]),
    (0x298, [255, 85, 177]),
];
/// The manner parameter of 0x01AB (rAthena SP_MANNER, compared at 0x7CE219).
const PARAM_MANNER: u16 = 4;
/// Skill unit classes with a trap model: 0x8B..=0x99 and 0x5174..=0x5177 (0x7D44F2, 0x7D452B).
fn is_trap_class(unit_id: u32) -> bool {
    (0x8B..=0x99).contains(&unit_id) || (0x5174..=0x5177).contains(&unit_id)
}

impl Client {
    /// Handles one `NetworkEvent::PacketGaps`.
    pub(crate) fn handle_packet_gaps_event(&mut self, event: PacketGapsEvent, client_tick: ClientTick) {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event("packet_gap", serde_json::json!({ "event": format!("{event:?}") }));
        }
        match event {
            PacketGapsEvent::NpcBuyResult { result } => self.packet_gaps_buy_result(result),
            PacketGapsEvent::StatUpAck { stat_type, success, value } => self.packet_gaps_stat_up(stat_type, success, value),
            PacketGapsEvent::QuitAnswer { accepted } => self.packet_gaps_quit_answer(accepted),
            PacketGapsEvent::ActorParameter { entity_id, param, value } => {
                if param == PARAM_MANNER {
                    // The value is a signed 32 bit manner (a negative one mutes).
                    self.client_state.follow_mut(client_state().packet_gaps().manner()).insert(entity_id.0, value as i32);
                }
            }
            PacketGapsEvent::SkillUnitTrigger { entity_id } => self.packet_gaps_unit_trigger(entity_id),
            PacketGapsEvent::Sound { name, action, term, entity_id } => self.packet_gaps_sound(name, action, term, entity_id),
            PacketGapsEvent::EffectWithValue { entity_id, effect_id, value } => self.packet_gaps_effect_value(entity_id, effect_id, value),
            PacketGapsEvent::ActorSnap { entity_id, position } => {
                // 0x7FAE70: actor message 0x90 with the cell; the actor stands on it (the cell of a stop, 0x0088).
                self.handle_combat_event(CombatEvent::StopMove { entity_id, position }, client_tick);
            }
            PacketGapsEvent::RemoveEffect { entity_id, effect_id } => self.packet_gaps_remove_effect(entity_id, effect_id),
        }
    }

    /// 0x00CA (0x7A34AC -> 0x7CF030): a result line in the chat window, then the shop windows 0x16 / 0x17 close.
    fn packet_gaps_buy_result(&mut self, result: u8) {
        if let Some(&(_, id, red)) = BUY_RESULTS.iter().find(|(known, ..)| *known == result) {
            self.show_chat_window();
            let text = self.msg_text(id);
            self.talk_line(text, if red { RED } else { CYAN }, ChatChannel::System, 0x00CA);
        }
        self.client_state.follow_mut(client_state().buy_cart()).clear();
        self.client_state.follow_mut(client_state().sell_cart()).clear();
        for class in [WindowClass::Buy, WindowClass::BuyCart, WindowClass::Sell, WindowClass::SellCart] {
            self.interface.close_window_with_class(class);
        }
    }

    /// 0x00BC (0x7A302C -> 0x7D7560): a failed answer changes nothing; a successful one stores the byte in the cell of the
    /// stat (types 13..=18 are STR to LUK) and refreshes the status window.
    fn packet_gaps_stat_up(&mut self, stat_type: u16, success: bool, value: u8) {
        // Every 0x00BC answers the one request in flight (0x7D7563 clears [this+0x2E4]).
        self.networking_system.stat_up_answered();
        if !success {
            return;
        }
        let Some(player) = self.client_state.try_follow_mut(this_player()) else { return };
        let value = i32::from(value);
        let stat = match stat_type {
            13 => StatType::Strength(value, player.bonus_strength),
            14 => StatType::Agility(value, player.bonus_agility),
            15 => StatType::Vitality(value, player.bonus_vitality),
            16 => StatType::Intelligence(value, player.bonus_intelligence),
            17 => StatType::Dexterity(value, player.bonus_dexterity),
            18 => StatType::Luck(value, player.bonus_luck),
            // 0x7D7560 only takes the types 13..=55; the trait ack (219 ~ 224) just clears the in-flight flag, the value comes
            // with 0x0141 (w4-r28-traits).
            // ponytail: the exe has cells for the types 41..=55 too (jump table 0x7D7778); rAthena only sends 13..=18.
            _ => return,
        };
        player.update_stat(stat);
    }

    /// 0x018B (0x7A841D): accepted -> the socket closes and the program quits (mode message 2); refused -> the red line
    /// of msgstringtable 502.
    fn packet_gaps_quit_answer(&mut self, accepted: bool) {
        if accepted {
            self.networking_system.disconnect_from_map_server();
            crate::SHUTDOWN_SIGNAL.store(true, std::sync::atomic::Ordering::SeqCst);
            return;
        }
        self.show_chat_window();
        let text = self.msg_text(QUIT_REFUSED_MSG);
        self.talk_line(text, RED, ChatChannel::System, 0x018B);
    }

    /// 0x01AC (0x7D44D0): actor message 0x77 to a trap class unit; the unit springs once ([+0xA1]). Class 0x94 launches
    /// effect 0x91 at its position.
    fn packet_gaps_unit_trigger(&mut self, entity_id: EntityId) {
        let Some(unit_id) = self.trap_models.registry.get(entity_id).map(|unit| unit.unit_id).filter(|id| is_trap_class(*id)) else {
            return;
        };
        if !self.client_state.follow_mut(client_state().packet_gaps().triggered()).insert(entity_id.0) {
            return;
        }
        if unit_id == 0x94 {
            self.old_effect_launch(0x91, Place::Entity(entity_id));
        }
    }

    /// 0x01D3 (0x7D4820): 0 plays once at the actor (the listener's own place when the actor is not known), 1 adds a loop
    /// that replays every `term` ms, 2 removes the loops of that name.
    fn packet_gaps_sound(&mut self, name: String, action: u8, term: u32, entity_id: EntityId) {
        match action {
            0 => self.packet_gaps_play(&name, entity_id),
            1 => {
                let term = Duration::from_millis(u64::from(term));
                let loops = self.client_state.follow_mut(client_state().packet_gaps().sound_loops());
                loops.push(SoundLoop { name, entity_id, term, next: Instant::now() + term });
            }
            2 => self.client_state.follow_mut(client_state().packet_gaps().sound_loops()).retain(|entry| entry.name != name),
            _ => {}
        }
    }

    fn packet_gaps_play(&mut self, name: &str, entity_id: EntityId) {
        let key = self.audio_engine.load(name);
        let position = self.packet_gaps_position(entity_id);
        match position {
            Some(position) => self.audio_engine.play_spatial_sound_effect(key, position, SOUND_RANGE),
            None => self.audio_engine.play_sound_effect(key),
        }
        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event(
                "server_sound",
                serde_json::json!({ "name": name, "entity": entity_id.0, "spatial": position.is_some() }),
            );
        }
    }

    fn packet_gaps_position(&self, entity_id: EntityId) -> Option<Point3<f32>> {
        self.client_state
            .follow(client_state().entities())
            .iter()
            .find(|entity| entity.get_entity_id() == entity_id)
            .map(|entity| entity.get_position())
    }

    /// Replays the sound loops whose time has come (every frame).
    pub(crate) fn packet_gaps_update(&mut self) {
        let now = Instant::now();
        let loops = self.client_state.follow_mut(client_state().packet_gaps().sound_loops());
        if loops.is_empty() {
            return;
        }
        let mut due = Vec::new();
        for entry in loops.iter_mut().filter(|entry| entry.next <= now) {
            // A zero term would replay every frame: the next time is at least one frame away.
            entry.next = now + entry.term.max(Duration::from_millis(1));
            due.push((entry.name.clone(), entry.entity_id));
        }
        for (name, entity_id) in due {
            self.packet_gaps_play(&name, entity_id);
        }
    }

    /// 0x0284 (0x7FF730 -> 0x7F0210): the actor is looked up (the own character through [0x113520C]); the effects 0x14B / 0x14C
    /// of the own character first add the value to the HP / SP cell; 0x14B, 0x14C and 0x291..=0x298 show the value as a
    /// number (actor message 0x58) in their colour; then the effect launches (new system 0x96ACA0, else the old one 0x74BF80).
    fn packet_gaps_effect_value(&mut self, entity_id: EntityId, effect_id: u32, value: u32) {
        let Some(position) = self.packet_gaps_position(entity_id) else { return };
        let own = self.client_state.try_follow(crate::state::this_entity()).is_some_and(|player| player.get_entity_id() == entity_id);
        if own && let Some(player) = self.client_state.try_follow_mut(this_player()) {
            match effect_id {
                0x14B => {
                    let health = player.get_common().health_points as u32;
                    player.update_stat(StatType::HealthPoints(health.wrapping_add(value)));
                }
                0x14C => {
                    let spell_points = player.spell_points as u32;
                    player.update_stat(StatType::SpellPoints(spell_points.wrapping_add(value)));
                }
                _ => {}
            }
        }
        if let Some((_, [red, green, blue])) = EFFECT_NUMBERS.iter().find(|(id, _)| *id == effect_id) {
            let number = DamageNumber::new(position, (value as i32).to_string(), false).tint(Color::rgb_u8(*red, *green, *blue));
            self.particle_holder.spawn_particle(Box::new(number));
        }
        match crate::features::effect_registry::is_registered(effect_id) {
            true => self.effect_registry_launch(entity_id, effect_id),
            false => self.old_effect_launch(effect_id, Place::Entity(entity_id)),
        }
    }

    /// 0x0B0D: the effect `effect_id` of the actor ends: the registry effects tagged with it leave the holder and the
    /// old-engine hosts of that id on the actor end.
    fn packet_gaps_remove_effect(&mut self, entity_id: EntityId, effect_id: u32) {
        self.effect_holder.remove_tagged(entity_id, effect_id);
        self.old_effect_remove(entity_id, effect_id);
    }
}
