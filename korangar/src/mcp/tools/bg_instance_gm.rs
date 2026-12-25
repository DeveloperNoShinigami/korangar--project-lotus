//! MCP tools of the battleground / instance / GM package (w4-r27-bg-instance-gm): `kg_bg` (queue, leave, status, accept),
//! `kg_instance` (status, destroy) and `kg_gm` (state, and the sender of every GM / query packet of the package).

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::state::{ClientStatePathExt, client_state};
use ragnarok_packets::TilePosition;

#[derive(Debug)]
pub enum BgInstanceGmOp {
    BgStatus,
    BgQueue { queue_type: u16, battleground: String },
    BgLeave { battleground: String },
    BgAccept { accept: bool, battleground: String, game_name: String },
    BgPoll { battleground: String },
    InstanceStatus,
    InstanceDestroy,
    GmState,
    /// `action` is one of the GM / query commands, `text` / `number` / `x` / `y` its arguments.
    GmSend { action: String, text: String, number: i64, x: i64, y: i64 },
}

pub const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "kg_bg",
        title: "Battleground queue",
        description: "Battleground queue: action status (queue entry, scores, team, emblems), queue (0x08D7 with queue_type 1 solo / 2 party / \
                      4 guild and battleground name), leave (0x08DA), poll (0x090A, asks the queue position), accept (0x08E0 with accept \
                      true/false, battleground and game_name of the ready battle).",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "action": { "type": "string", "enum": ["status", "queue", "leave", "poll", "accept"] },
                "battleground": { "type": "string" }, "queue_type": { "type": "integer" },
                "game_name": { "type": "string" }, "accept": { "type": "boolean" }
            }, "required": ["action"] })
        },
    },
    ToolSpec {
        name: "kg_instance",
        title: "Memorial dungeon",
        description: "Memorial dungeon (instance) state of the party from 0x02CB / 0x02CD / 0x02CE (action status), or destroy it \
                      with 0x02CF command 0 (action destroy).",
        read_only: false,
        schema: || json!({ "type": "object", "properties": { "action": { "type": "string", "enum": ["status", "destroy"] } }, "required": ["action"] }),
    },
    ToolSpec {
        name: "kg_gm",
        title: "GM and query packets",
        description: "action state: answers received (user count, pvp info, names, check, players in range, map info notice, changed cells, \
                      family state, pvp counters, map_type). Senders: who (0x00C1), pvpinfo (0x020F), killall, changemaptype (x, y, \
                      number 0/1), hide, shift/remove/recall/recall_account/rc/check/itemmonster (text = name), \
                      recall_sso/remove_sso/accountname (number = account id), range (x, y, number = radius, 0x0A6C), \
                      adopt_answer (number = account id, x = char id, y = 1 accept), feel (number = place). Macro reporter window 0x11E: macro_open (the ZC_UI_OPEN type 3 path), macro_mode (number 0 character / 1 range), macro_active (toggle), macro_pick (number = account id of the clicked actor, or x / y = the clicked cell), macro_ok (btn_ok), macro_yes (the confirm), macro_remove (number = account id); state has macro {rows, mode, active, radius, open}. GM senders are answered \
                      only for accounts with the matching permission.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "action": { "type": "string" }, "text": { "type": "string" }, "number": { "type": "integer" },
                "x": { "type": "integer" }, "y": { "type": "integer" }
            }, "required": ["action"] })
        },
    },
];

const GM_ACTIONS: &[&str] = &[
    "who", "pvpinfo", "killall", "changemaptype", "hide", "shift", "remove", "recall", "recall_account", "rc", "check", "itemmonster",
    "recall_sso", "remove_sso", "accountname", "range", "adopt_answer", "feel", "cell", "macro_open", "macro_mode", "macro_active", "macro_pick",
    "macro_ok", "macro_yes", "macro_remove",
];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    let op = (|| {
        Ok(match name {
            "kg_bg" => {
                let battleground = args.string("battleground").unwrap_or_default();
                match args.required_string("action")?.as_str() {
                    "status" => BgInstanceGmOp::BgStatus,
                    "queue" => BgInstanceGmOp::BgQueue {
                        queue_type: args.int("queue_type")?.unwrap_or(1).clamp(0, 0xFFFF) as u16,
                        battleground,
                    },
                    "leave" => BgInstanceGmOp::BgLeave { battleground },
                    "poll" => BgInstanceGmOp::BgPoll { battleground },
                    "accept" => BgInstanceGmOp::BgAccept {
                        accept: args.bool("accept", true),
                        battleground,
                        game_name: args.string("game_name").unwrap_or_default(),
                    },
                    other => return Err(format!("Unknown action '{other}'.")),
                }
            }
            "kg_instance" => match args.required_string("action")?.as_str() {
                "status" => BgInstanceGmOp::InstanceStatus,
                "destroy" => BgInstanceGmOp::InstanceDestroy,
                other => return Err(format!("Unknown action '{other}'.")),
            },
            "kg_gm" => {
                let action = args.required_string("action")?;
                if action == "state" {
                    BgInstanceGmOp::GmState
                } else if GM_ACTIONS.contains(&action.as_str()) {
                    BgInstanceGmOp::GmSend {
                        action,
                        text: args.string("text").unwrap_or_default(),
                        number: args.int("number")?.unwrap_or(0),
                        x: args.int("x")?.unwrap_or(0),
                        y: args.int("y")?.unwrap_or(0),
                    }
                } else {
                    return Err(format!("Unknown action '{action}'."));
                }
            }
            _ => return Err(String::new()),
        })
    })();
    let op = match op {
        Ok(op) => op,
        Err(error) if error.is_empty() => return None,
        Err(error) => return Some(Err(error)),
    };
    Some(call_json(context, Op::BgInstanceGm(op)).map(ToolResult::json))
}

impl Client {
    fn mcp_bg_instance_gm_json(&self, section: &str) -> Value {
        let state = self.client_state.follow(client_state().bg_instance_gm());
        let queue = state.queue.as_ref().map(|entry| {
            json!({ "battleground": entry.battleground, "position": entry.position, "ready_game": entry.ready_game })
        });
        let instance = state.instance.as_ref().map(|instance| {
            json!({ "name": instance.name, "waiting": instance.waiting, "limit_time": instance.limit_time, "idle_time": instance.idle_time })
        });
        match section {
            "bg" => json!({
                "queue": queue,
                "score": state.score.map(|(lion, eagle)| json!({ "lion": lion, "eagle": eagle })),
                "queue_view": state.queue_view.as_ref().map(|(name, persons, position)| json!({ "name": name, "persons": persons, "position": position })),
                "team": state.team.iter().map(|(id, mate)| json!({ "account_id": id, "name": mate.name, "job": mate.job, "x": mate.x, "y": mate.y })).collect::<Vec<_>>(),
                "emblems": state.emblems.iter().map(|(id, bg)| (id.to_string(), json!(bg))).collect::<serde_json::Map<_, _>>(),
                "battlefield_hp": state.battlefield_hp.iter().map(|(id, (hp, max))| (id.to_string(), json!([hp, max]))).collect::<serde_json::Map<_, _>>(),
            }),
            "instance" => json!({ "instance": instance, "notify": state.instance_notify }),
            _ => json!({
                "user_count": state.user_count,
                "pvp_info": state.pvp_info.map(|(won, lost, points)| json!({ "won": won, "lost": lost, "points": points })),
                "pvp": state.pvp.iter().map(|(id, (rank, count))| (id.to_string(), json!({ "rank": rank, "count": count }))).collect::<serde_json::Map<_, _>>(),
                "account_names": state.account_names.iter().map(|(id, name)| (id.to_string(), json!(name))).collect::<serde_json::Map<_, _>>(),
                "character_names": state.character_names.iter().map(|(id, name)| (id.to_string(), json!(name))).collect::<serde_json::Map<_, _>>(),
                "players_in_range": state.players_in_range,
                "macro": json!({
                    "rows": state.macro_rows, "mode": state.macro_mode, "active": state.macro_active, "radius": state.macro_radius,
                    "open": self.interface.is_window_with_class_open(crate::interface::windows::WindowClass::BgMacro),
                }),
                "check": state.check.as_ref().map(|(stats, values)| json!({ "stats": stats, "values": values })),
                "last_kick_ack": state.last_kick_ack,
                "map_info_notice": state.map_info_notice,
                "changed_cells": state.changed_cells,
                "partner": state.partner,
                "pending_marriage": state.pending_marriage,
                "pending_adoption": state.pending_adoption,
                "feel_level": state.feel_level,
                "map_type": self.client_state.follow(client_state().cart()).map_type,
            }),
        }
    }

    pub(crate) fn mcp_bg_instance_gm_op(&mut self, op: BgInstanceGmOp) -> Result<Value, String> {
        let sent = |result: Result<(), korangar_networking::NotConnectedError>| {
            result.map(|()| json!({ "sent": true })).map_err(|_| "Not connected to the map server.".to_owned())
        };
        if let BgInstanceGmOp::GmSend { action, number, x, y, .. } = &op {
            use crate::features::bg_instance_gm::BgInstanceGmInput as I;
            let input = match action.as_str() {
                "macro_open" => {
                    self.open_macro_window();
                    return Ok(json!({ "sent": true }));
                }
                "macro_mode" => Some(I::MacroMode(*number as u8)),
                "macro_active" => Some(I::MacroActive),
                "macro_pick" if *number != 0 => Some(I::MacroPick { entity: Some(*number as u32), tile: None }),
                "macro_pick" => Some(I::MacroPick { entity: None, tile: Some((*x as u16, *y as u16)) }),
                "macro_ok" => Some(I::MacroOk),
                "macro_yes" => Some(I::MacroConfirm(true)),
                "macro_remove" => Some(I::MacroRemove(*number as u32)),
                _ => None,
            };
            if let Some(input) = input {
                self.handle_bg_instance_gm_input(input);
                return Ok(json!({ "sent": true, "macro": self.mcp_bg_instance_gm_json("gm")["macro"].clone(), "entities": self.client_state.follow(client_state().entities()).iter().map(|entity| entity.get_entity_id().0).collect::<Vec<_>>() }));
            }
        }
        let network = &mut self.networking_system;
        match op {
            BgInstanceGmOp::BgStatus => Ok(self.mcp_bg_instance_gm_json("bg")),
            BgInstanceGmOp::InstanceStatus => Ok(self.mcp_bg_instance_gm_json("instance")),
            BgInstanceGmOp::GmState => Ok(self.mcp_bg_instance_gm_json("gm")),
            BgInstanceGmOp::BgQueue { queue_type, battleground } => sent(network.bg_queue_apply(queue_type, battleground)),
            BgInstanceGmOp::BgLeave { battleground } => sent(network.bg_queue_cancel(battleground)),
            BgInstanceGmOp::BgPoll { battleground } => sent(network.bg_queue_state(battleground)),
            BgInstanceGmOp::BgAccept { accept, battleground, game_name } => sent(network.bg_queue_begin_ack(accept as u8, battleground, game_name)),
            BgInstanceGmOp::InstanceDestroy => sent(network.destroy_instance(crate::features::bg_instance_gm::DESTROY_INSTANCE_COMMAND)),
            BgInstanceGmOp::GmSend { action, text, number, x, y } => {
                if action == "cell" {
                    // Reads the walkability of cell (x, y) of the loaded map (0x0192 changes it).
                    let walkable = self.map.as_ref().map(|map| crate::world::Traversable::is_walkable(map.as_ref(), TilePosition { x: x as u16, y: y as u16 }));
                    return Ok(json!({ "walkable": walkable }));
                }
                let id = number as u32;
                let position = TilePosition { x: x as u16, y: y as u16 };
                sent(match action.as_str() {
                    "who" => network.request_user_count(),
                    "pvpinfo" => network.request_pvp_info(0, 0),
                    "killall" => network.gm_kick_all(),
                    "changemaptype" => network.gm_change_map_type(position, number as u16),
                    "hide" => network.gm_hide(),
                    "shift" => network.gm_shift(text),
                    "remove" => network.gm_remove(text),
                    "recall" => network.gm_recall(text),
                    "recall_account" => network.gm_recall_by_account(text),
                    "rc" => network.gm_rc(text),
                    "check" => network.gm_check(text),
                    "itemmonster" => network.gm_item_monster(text),
                    "recall_sso" => network.gm_recall_sso(id),
                    "remove_sso" => network.gm_remove_sso(id),
                    "accountname" => network.gm_request_account_name(id),
                    "range" => network.request_players_in_range(position, number as i8),
                    "adopt_answer" => network.adopt_answer(id, x as u32, y != 0),
                    "feel" => network.feel_save_ok(number as u8),
                    _ => return Err(format!("Unknown action '{action}'.")),
                })
            }
        }
    }
}





