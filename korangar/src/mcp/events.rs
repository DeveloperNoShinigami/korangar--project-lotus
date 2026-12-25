//! Event log of the MCP dev interface (`kg_events`, `kg_wait_for`).
//!
//! The main thread records what the server tells the client (damage, deaths,
//! level-ups, items, map changes, chat, ...) from the same network events that
//! drive the game. The MCP threads read the log without involving the main
//! thread, so waiting for an event never depends on the frame loop.

use std::collections::VecDeque;
use std::time::Instant;

use serde_json::{Map, Value, json};

/// How many events are kept. Older ones are dropped; `kg_events` reports the
/// oldest sequence number still available.
const MAX_EVENTS: usize = 2000;

/// All event types that can be recorded, for the tool descriptions and for
/// validating `types` filters.
pub const EVENT_TYPES: &[&str] = &[
    "damage",
    "heal",
    "death",
    "player_died",
    "respawned",
    "level_up",
    // w3-r11-guild (features/guild/network.rs)
    "guild_created",
    "guild_invite",
    "guild_invite_result",
    "guild_ally_request",
    "guild_ally_result",
    "guild_hostile_result",
    "guild_disbanded",
    "guild_member_left",
    "guild_member_expelled",
    "guild_notice",
    "guild_chat",
    "guild_belong",
    "guild_info",
    "guild_members",
    "guild_emblem",
    "guild_position_text",
    "guild_castle_investment",
    "guild_skill_up",
    "guild_skill_use",
    "guild_skill_scroll",
    // w3-r15-chatroom (features/chatroom/network.rs)
    "chat_room_line",
    "chat_room_entered",
    "chat_room_sound",
    "chat_room_created",
    "chat_room_sign",
    "chat_room_join_failed",
    "chat_room_left",
    "chat_room_role",
    "exp_gain",
    "stat_change",
    "item_gained",
    "item_added",
    "item_removed",
    "ground_item",
    "ground_item_removed",
    "map_change",
    "server_message",
    "npc_dialog",
    "shop_result",
    "skill_failed",
    "skill_fail",
    "skill_cast",
    "cooldown",
    "stop_move",
    "direction",
    "sit",
    "mvp",
    "knockback",
    "recovery",
    "action_failure",
    "autorun_skill",
    "devotion",
    "blade_stop",
    "star_skill",
    "equip_damaged",
    "counter",
    "skill_select",
    "autospell_list",
    "summon_hp",
    "skill_message",
    // w3-f15-packet-gaps (features/packet_gaps/network.rs)
    "packet_gap",
    "server_sound",
    // w3-f8-skill-sounds (features/skill_sounds/mod.rs)
    "skill_sound_queued",
    "skill_sound",
    "skill_effect",
    "status_change",
    "entity_appeared",
    "entity_left",
    "emote",
    "friend_request",
    "friend_added",
    "friend_removed",
    // chat feature (w2-r08-chat)
    "chat",
    "whisper_received",
    "whisper_result",
    "ignore_result",
    "ignore_all_result",
    "ignore_list",
    "msg",
    "font",
    "manner",
    "manner_given",
    "attack_failed",
    "job_change",
    "sprite_look",
    "error",
    "disconnected",
    "logged_out",
    "character_list",
    "character_created",
    "character_deleted",
    "slot_switched",
    "wait_box",
    "loading_window",
    // w2-r07-npc
    "npc_input",
    "npc_cutin",
    "npc_progress",
    "npc_progress_cancel",
    "npc_progress_done",
    "npc_unit_progress",
    "npc_talkbox",
    "npc_sprite_change",
    "npc_digit",
    "npc_bgm",
    "npc_show_script",
    "npc_clear_dialog",
    "npc_dynamic_result",
    "npc_server_move",
    "npc_ui_open",
    "npc_market",
    "npc_barter",
    // w2-r03-items (features/items/network.rs)
    "item_used",
    "item_identified",
    "identify_list",
    "composition_list",
    "card_compounded",
    "merge_list",
    "items_merged",
    "item_list_window",
    "inventory_expansion",
    "equip_switch",
    "take_off_all",
    "ammunition_equipped",
    "weight_limit",
    "read_book",
    // w3-r10-party (features/party/network.rs)
    "party_created",
    "party_invite",
    "party_invite_result",
    "party_member_added",
    "party_member_removed",
    "party_list",
    "party_options",
    "party_leader",
    // w3-r14-cart-vending (features/cart, features/vending, features/search_store)
    "cart_add_failed",
    "cart_added",
    "cart_count",
    "cart_items",
    "cart_off",
    "cart_removed",
    "cart_select",
    "vending_buy",
    "vending_buy_result",
    "vending_list",
    "vending_make_ok",
    "vending_my_list",
    "vending_open_result",
    "vending_open_store",
    "vending_sign",
    "vending_sign_click",
    "vending_sign_removed",
    "vending_sold",
    "buying_buyer_failed",
    "buying_item_delete",
    "buying_list",
    "buying_my_list",
    "buying_open",
    "buying_open_failed",
    "buying_sell",
    "buying_seller_failed",
    "buying_update",
    "search_store_find",
    "search_store_results",
    // w4-r19-pets (features/pets)
    "pet_capture_start",
    "pet_capture_result",
    "pet_info",
    "pet_feed",
    "pet_state",
    "pet_egg_list",
    "pet_act",
    "pet_evolution",
    // w3-r14-cart-vending fix round 1
    "cart_guild_storage",
    "cart_map_blocked",
    "merchant_store_load",
    "merchant_store_loaded",
    "merchant_store_applied",
    "merchant_store_save",
    "merchant_store_saved",
    "reopen_result",
    "store_actor_removed",
    "timed_list",
    "timed_buying_list",
    "timed_store_close",
    "vending_location_mode",
    "vending_location_pick",
    "vending_make_cancel",
    "vending_make_chat_room",
    "vending_question",
    "vending_reopen",
    "buying_reopen",
    "vending_sign_request",
    "vending_sign_right_click",
    // w3-u2-player-menu (features/player_menu)
    "player_menu",
    "player_menu_command",
    "equipment_view",
    // w3-e1-effect-registry (features/effect_registry)
    "effect_registry",
    // w3-e3-1-old-effect-host (features/old_effects)
    "old_effect",
    // w3-e3-2-particle-presets (features/old_effects)
    "old_prim",
    // w3-e3-7-enhanced-particles (features/enhanced_effects)
    "enhanced_effect",
    // w3-e3-8-bolt-projectiles (features/enhanced_effects)
    "enhanced_projectile",
    // w3-e3-3-ground-units (features/old_effects)
    "old_ground",
    "old_unit",
    "old_trap",
    // w5-fix-6-pending-new-engine (features/old_effects)
    "old_new_launch",
];

pub struct EventLog {
    started: Instant,
    next_sequence: u64,
    events: VecDeque<Value>,
}

impl Default for EventLog {
    fn default() -> Self {
        Self {
            started: Instant::now(),
            next_sequence: 1,
            events: VecDeque::new(),
        }
    }
}

impl EventLog {
    /// Records an event. `data` must be a JSON object; its fields are merged
    /// into the event next to `seq`, `t_ms` and `type`.
    pub fn push(&mut self, kind: &str, data: Value) {
        let mut event = Map::new();
        event.insert("seq".to_owned(), json!(self.next_sequence));
        event.insert("t_ms".to_owned(), json!(self.started.elapsed().as_millis() as u64));
        event.insert("type".to_owned(), json!(kind));
        if let Value::Object(fields) = data {
            event.extend(fields);
        }
        self.next_sequence += 1;

        if self.events.len() >= MAX_EVENTS {
            self.events.pop_front();
        }
        self.events.push_back(Value::Object(event));
    }

    /// Sequence number of the most recent event (0 when there is none yet).
    pub fn latest_sequence(&self) -> u64 {
        self.next_sequence - 1
    }

    /// Sequence number of the oldest event that is still kept.
    pub fn oldest_sequence(&self) -> u64 {
        self.events
            .front()
            .and_then(|event| event["seq"].as_u64())
            .unwrap_or(self.next_sequence)
    }

    /// Events newer than `since` whose type is in `types` (all when empty) and
    /// that match every `(field, value)` pair of `filters` (string compare for
    /// text, exact compare otherwise) and contain `contains` (case-insensitive,
    /// in the event's JSON text). Returns at most `limit` events, oldest first.
    pub fn query(&self, since: u64, types: &[String], filters: &[(String, Value)], contains: Option<&str>, limit: usize) -> Vec<Value> {
        let contains = contains.map(str::to_lowercase);
        self.events
            .iter()
            .filter(|event| event["seq"].as_u64().unwrap_or(0) > since)
            .filter(|event| types.is_empty() || event["type"].as_str().is_some_and(|kind| types.iter().any(|wanted| wanted == kind)))
            .filter(|event| {
                filters.iter().all(|(field, value)| {
                    // `target.name` reads the nested field.
                    let actual = event.pointer(&format!("/{}", field.replace('.', "/"))).unwrap_or(&Value::Null);
                    field_matches(actual, value)
                })
            })
            .filter(|event| {
                contains
                    .as_ref()
                    .is_none_or(|needle| event.to_string().to_lowercase().contains(needle.as_str()))
            })
            .take(limit)
            .cloned()
            .collect()
    }
}

fn field_matches(actual: &Value, wanted: &Value) -> bool {
    match (actual, wanted) {
        (Value::String(actual), Value::String(wanted)) => actual.eq_ignore_ascii_case(wanted),
        (Value::Number(actual), Value::String(wanted)) => actual.to_string() == *wanted,
        (actual, wanted) => actual == wanted,
    }
}
