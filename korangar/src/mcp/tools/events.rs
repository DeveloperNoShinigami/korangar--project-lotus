//! Cheap state for polling: `kg_get_state(compact=true)` and `kg_wait_state`.
//!
//! The full `kg_get_state` is several thousand tokens (every entity, the whole
//! inventory, window contents). Test scripts and agents mostly need "which phase,
//! where, how healthy, which windows, what is new in chat". [`compact_state`] is
//! that projection (the glue in `kg_get_state` calls it for `compact=true`), and
//! `kg_wait_state` polls it on the server side until a set of predicates holds,
//! so a script needs one round trip for "wait until in game / inventory has
//! the potions / the inventory window is open".
//!
//! (`kg_events` and `kg_wait_for` - the event log - already exist in `server.rs`;
//! the event kinds each feature adds come from the feature slices.)

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::mcp::Op;

/// Nearest entities listed by the compact state.
const COMPACT_ENTITIES: usize = 8;
/// Inventory entries listed by the compact state.
const COMPACT_INVENTORY: usize = 40;
/// Chat lines listed by the compact state.
const COMPACT_CHAT: usize = 5;

pub(in crate::mcp) const TOOLS: &[ToolSpec] = &[ToolSpec {
    name: "kg_wait_state",
    title: "Wait for state",
    description: "Polls the client state until every given predicate holds (or the timeout passes) and returns the compact state: \
                  phase (login, server_select, character_select, character_creation, loading_map, in_game), map, window_open / \
                  window_closed (window class, for example Inventory), inventory_has (item name or id) with min_quantity, \
                  hp_below / hp_above, dead, chat_contains (text in the last chat lines), dialog_open, entity_near (name part) \
                  with max_distance. Unlike kg_wait_for (events) it looks at the state now, so it also matches what already \
                  happened. Returns matched, waited_ms and, on a timeout, the predicates that did not hold.",
    read_only: true,
    schema: || {
        json!({ "type": "object", "properties": {
            "phase": { "type": "string", "description": "Wanted phase, for example in_game or character_select." },
            "map": { "type": "string", "description": "Wanted map name (case-insensitive), for example prontera." },
            "window_open": { "type": "string", "description": "Window class that must be open, for example Inventory." },
            "window_closed": { "type": "string", "description": "Window class that must not be open." },
            "inventory_has": { "type": ["string", "integer"], "description": "Item name (substring, case-insensitive) or item id that must be in the inventory." },
            "min_quantity": { "type": "integer", "description": "With inventory_has: minimum total amount (default 1)." },
            "hp_below": { "type": "integer", "description": "Player HP must be below this." },
            "hp_above": { "type": "integer", "description": "Player HP must be above this." },
            "dead": { "type": "boolean", "description": "Whether the player is dead (the respawn window is open)." },
            "chat_contains": { "type": "string", "description": "Text (case-insensitive) that must appear in the last 20 chat lines." },
            "dialog_open": { "type": "boolean", "description": "Whether an NPC dialog is open." },
            "entity_near": { "type": "string", "description": "Name part of an entity in sight." },
            "max_distance": { "type": "integer", "description": "With entity_near: maximum tile distance (default any)." },
            "timeout_seconds": { "type": "integer", "description": "Default 20, max 300." }
        }})
    },
}];

pub(in crate::mcp) fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    match name {
        "kg_wait_state" => Some(wait_state(args, context)),
        _ => None,
    }
}

/// One predicate: its description and whether it holds in a full state snapshot.
struct Predicate {
    name: String,
    holds: Box<dyn Fn(&Value) -> bool>,
}

fn lower(value: &Value) -> String {
    value.as_str().unwrap_or("").to_lowercase()
}

fn predicates(args: &Args) -> Result<Vec<Predicate>, String> {
    let mut list: Vec<Predicate> = Vec::new();
    let mut add = |name: String, holds: Box<dyn Fn(&Value) -> bool>| list.push(Predicate { name, holds });

    if let Some(phase) = args.string("phase") {
        add(
            format!("phase={phase}"),
            Box::new(move |state| state["phase"].as_str() == Some(phase.as_str())),
        );
    }
    if let Some(map) = args.string("map") {
        let wanted = map.to_lowercase();
        add(
            format!("map={map}"),
            Box::new(move |state| lower(&state["map"]).trim_end_matches(".gat") == wanted.trim_end_matches(".gat")),
        );
    }
    if let Some(window) = args.string("window_open") {
        let wanted = window.to_lowercase();
        add(
            format!("window_open={window}"),
            Box::new(move |state| open_windows(state).iter().any(|open| *open == wanted)),
        );
    }
    if let Some(window) = args.string("window_closed") {
        let wanted = window.to_lowercase();
        add(
            format!("window_closed={window}"),
            Box::new(move |state| !open_windows(state).iter().any(|open| *open == wanted)),
        );
    }
    if let Some(item) = args.string("inventory_has") {
        let minimum = args.int("min_quantity")?.unwrap_or(1).max(1);
        let wanted = item.to_lowercase();
        let by_id = item.trim().parse::<u64>().ok();
        add(
            format!("inventory_has={item} (min {minimum})"),
            Box::new(move |state| {
                let total: i64 = state["inventory"]
                    .as_array()
                    .map(|items| {
                        items
                            .iter()
                            .filter(|entry| match by_id {
                                Some(id) => entry["item_id"].as_u64() == Some(id),
                                None => lower(&entry["name"]).contains(&wanted),
                            })
                            .map(|entry| entry["amount"].as_i64().unwrap_or(1))
                            .sum()
                    })
                    .unwrap_or(0);
                total >= minimum
            }),
        );
    }
    if let Some(limit) = args.int("hp_below")? {
        add(
            format!("hp_below={limit}"),
            Box::new(move |state| state["player"]["hp"].as_i64().is_some_and(|hp| hp < limit)),
        );
    }
    if let Some(limit) = args.int("hp_above")? {
        add(
            format!("hp_above={limit}"),
            Box::new(move |state| state["player"]["hp"].as_i64().is_some_and(|hp| hp > limit)),
        );
    }
    if let Some(Value::Bool(dead)) = args.0.get("dead") {
        let dead = *dead;
        add(
            format!("dead={dead}"),
            Box::new(move |state| state["player"]["dead"].as_bool().unwrap_or(false) == dead),
        );
    }
    if let Some(text) = args.string("chat_contains") {
        let wanted = text.to_lowercase();
        add(
            format!("chat_contains={text}"),
            Box::new(move |state| {
                state["chat"]
                    .as_array()
                    .is_some_and(|lines| lines.iter().any(|line| lower(&line["text"]).contains(&wanted)))
            }),
        );
    }
    if let Some(Value::Bool(open)) = args.0.get("dialog_open") {
        let open = *open;
        add(format!("dialog_open={open}"), Box::new(move |state| state["dialog"].is_object() == open));
    }
    if let Some(name) = args.string("entity_near") {
        let wanted = name.to_lowercase();
        let max_distance = args.int("max_distance")?;
        add(
            format!("entity_near={name}"),
            Box::new(move |state| {
                state["entities"].as_array().is_some_and(|entities| {
                    entities.iter().any(|entity| {
                        lower(&entity["name"]).contains(&wanted)
                            && max_distance.is_none_or(|limit| entity["distance"].as_i64().is_some_and(|distance| distance <= limit))
                    })
                })
            }),
        );
    }
    Ok(list)
}

fn open_windows(state: &Value) -> Vec<String> {
    state["open_windows"]
        .as_array()
        .map(|windows| windows.iter().map(lower).collect())
        .unwrap_or_default()
}

fn wait_state(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let predicates = predicates(args)?;
    if predicates.is_empty() {
        return Err("Give at least one predicate (phase, map, window_open, inventory_has, ...).".to_owned());
    }
    let timeout = Duration::from_secs(args.int("timeout_seconds")?.unwrap_or(20).clamp(0, 300) as u64);
    let start = Instant::now();
    loop {
        // Chat tail of 20 lines is enough for chat_contains; windows contents are not needed.
        let state = call_json(context, Op::State { chat_lines: 20, windows: false, head_probe: None })?;
        let failed: Vec<&str> = predicates
            .iter()
            .filter(|predicate| !(predicate.holds)(&state))
            .map(|predicate| predicate.name.as_str())
            .collect();
        if failed.is_empty() || start.elapsed() >= timeout {
            return Ok(ToolResult::json(json!({
                "matched": failed.is_empty(),
                "waited_ms": start.elapsed().as_millis() as u64,
                "unmet": failed,
                "state": compact_state(&state),
            })));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The small state projection used by `kg_get_state(compact=true)` and `kg_wait_state`.
pub(in crate::mcp) fn compact_state(state: &Value) -> Value {
    let mut entities: Vec<&Value> = state["entities"].as_array().map(|list| list.iter().collect()).unwrap_or_default();
    let mut by_type = serde_json::Map::new();
    for entity in &entities {
        let kind = entity["type"].as_str().unwrap_or("unknown").to_owned();
        let count = by_type.get(&kind).and_then(Value::as_u64).unwrap_or(0) + 1;
        by_type.insert(kind, json!(count));
    }
    entities.sort_by_key(|entity| entity["distance"].as_u64().unwrap_or(u64::MAX));
    let nearest: Vec<Value> = entities
        .iter()
        .take(COMPACT_ENTITIES)
        .map(|entity| {
            json!({
                "id": entity["id"], "type": entity["type"], "name": entity["name"],
                "x": entity["position"]["x"], "y": entity["position"]["y"], "distance": entity["distance"],
            })
        })
        .collect();

    let inventory: Vec<Value> = state["inventory"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .take(COMPACT_INVENTORY)
                .map(|item| {
                    json!([item["index"], item["item_id"], item["name"], item["amount"], item["equipped"]])
                })
                .collect()
        })
        .unwrap_or_default();

    let chat: Vec<Value> = state["chat"]
        .as_array()
        .map(|lines| {
            lines
                .iter()
                .skip(lines.len().saturating_sub(COMPACT_CHAT))
                .map(|line| line["text"].clone())
                .collect()
        })
        .unwrap_or_default();

    let player = &state["player"];
    let slots: Vec<Value> = state["character_slots"]
        .as_array()
        .map(|slots| {
            slots
                .iter()
                .map(|slot| match slot["character"].as_object() {
                    Some(character) => json!({
                        "slot": slot["slot"], "name": character.get("name"), "base_level": character.get("base_level"),
                        "job_id": character.get("job_id"), "map": character.get("map"),
                    }),
                    None => json!({ "slot": slot["slot"], "name": null }),
                })
                .collect()
        })
        .unwrap_or_default();

    let mut compact = json!({
        "phase": state["phase"],
        "frames": state["frames"],
        "account": state["account"],
        "map": state["map"],
        "player": if player.is_null() {
            Value::Null
        } else {
            json!({
                "name": player["name"], "x": player["position"]["x"], "y": player["position"]["y"], "moving": player["moving"],
                "dead": player["dead"], "hp": player["hp"], "max_hp": player["max_hp"], "sp": player["sp"], "max_sp": player["max_sp"],
                "base_level": player["base_level"], "job_level": player["job_level"], "job_id": player["job_id"],
                "zeny": state["stats"]["zeny"],
            })
        },
        "open_windows": state["open_windows"],
        "entities": { "count": entities.len(), "by_type": by_type, "nearest": nearest },
        "ground_items": state["ground_items"].as_array().map(Vec::len).unwrap_or(0),
        "inventory": { "count": state["inventory"].as_array().map(Vec::len).unwrap_or(0), "items": inventory, "columns": ["index", "item_id", "name", "amount", "equipped"] },
        "chat_total": state["chat_total"],
        "chat_tail": chat,
        "dialog": if state["dialog"].is_object() {
            json!({ "npc_id": state["dialog"]["npc_id"], "choices": state["dialog"]["choices"], "has_next": state["dialog"]["has_next"], "has_close": state["dialog"]["has_close"] })
        } else {
            Value::Null
        },
        "connected": state["connected"],
        "last_error": state["last_error"],
        "packet_problems": state["packet_problems"],
    });
    if state["phase"] == "character_select" || state["phase"] == "character_creation" {
        compact["character_slots"] = json!(slots);
    }
    if !state["character_servers"].is_null() && state["phase"] == "server_select" {
        compact["character_servers"] = state["character_servers"].clone();
    }
    compact
}
