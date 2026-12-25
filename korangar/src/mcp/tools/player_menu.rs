//! MCP tool for the player right-click menu (`kg_player_menu`) and the main-thread side of its operation.

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::interface::windows::{ChatWindowStatePathExt, WindowClass};
use crate::loaders::ClientInfoPathExt;
use crate::state::{ClientStatePathExt, client_state};

/// Operations of the player menu tool that run on the main thread.
#[derive(Debug)]
pub enum PlayerMenuOp {
    /// The open menu's rows, the viewed equipment and the GM prohibit records; the test seams (status 672 of one
    /// player, the world flag, the own account in the clientinfo GM lists) run first.
    State {
        unknown_name: Option<(u32, bool)>,
        unknown_name_map: Option<bool>,
        gm_aid: Option<bool>,
        gm_yellow: Option<bool>,
    },
}

pub const TOOLS: &[ToolSpec] = &[ToolSpec {
    name: "kg_player_menu",
    title: "Player menu state",
    description: "State of the player right-click menu (open, target account id and name, rows with command id and label; \
                  null rows are separators), of the viewed equipment window (name, tab, worn item ids, the doll the exe feeds), \
                  of the chat block list and align box, the GM gates and the masked-name flags. Open the menu with kg_mouse \
                  down / up button right on a player, pick a row with a left click. Test seam for what the server cannot send \
                  (rathena has no status for EFST 672): unknown_name_entity + unknown_name feed the same hook as the status \
                  packet 0x0983, unknown_name_map sets the world flag +0x48 that 0x01D6 types 5 / 6 / 0x13 set; gm_aid / \
                  gm_yellow put the own account into (or take it out of) the <aid> / <yellow> lists of the sclientinfo.xml \
                  services, which the GM rows read (0xB05DA0 / 0xB05DE0).",
    read_only: false,
    schema: || {
        json!({ "type": "object", "properties": {
            "unknown_name_entity": { "type": "integer", "description": "Account id of a player in view whose EFST 672 (UNKNOWN_NAME) is set or cleared." },
            "unknown_name": { "type": "boolean", "description": "With unknown_name_entity: status on (default true) or off." },
            "unknown_name_map": { "type": "boolean", "description": "Set or clear the world flag +0x48 (names are masked on this map)." },
            "gm_aid": { "type": "boolean", "description": "Own account in the <aid> list of every service (GM menu rows) or not." },
            "gm_yellow": { "type": "boolean", "description": "Own account in the <yellow> list of every service or not." },
        }})
    },
}];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    Some(match name {
        "kg_player_menu" => {
            let op = PlayerMenuOp::State {
                unknown_name: match args.int("unknown_name_entity") {
                    Ok(entity) => entity.map(|entity| (entity as u32, args.bool("unknown_name", true))),
                    Err(error) => return Some(Err(error)),
                },
                unknown_name_map: args.0.get("unknown_name_map").map(|_| args.bool("unknown_name_map", false)),
                gm_aid: args.0.get("gm_aid").map(|_| args.bool("gm_aid", false)),
                gm_yellow: args.0.get("gm_yellow").map(|_| args.bool("gm_yellow", false)),
            };
            call_json(context, Op::PlayerMenu(op)).map(ToolResult::json)
        }
        _ => return None,
    })
}

impl Client {
    pub(crate) fn mcp_player_menu_op(&mut self, op: PlayerMenuOp) -> Result<Value, String> {
        match op {
            PlayerMenuOp::State { unknown_name, unknown_name_map, gm_aid, gm_yellow } => {
                if let Some((entity_id, on)) = unknown_name {
                    // The hook of the status packets (EFST 672), as lib.rs calls it for a NetworkEvent::StatusChange.
                    self.player_menu_status_change(entity_id, 672, on);
                }
                if let Some(on) = unknown_name_map {
                    self.client_state.follow_mut(client_state().guild()).unknown_name_map = on;
                }
                // The lists the sclientinfo.xml loader fills; the shipped file has none, so the GM rows need this seam.
                let own_id = self.own_account_id() as i32;
                for service in self.client_state.follow_mut(client_state().client_info().services()).iter_mut() {
                    for (flag, list) in [(gm_aid, &mut service.game_master_accounts), (gm_yellow, &mut service.game_master_yellow_ids)] {
                        let Some(on) = flag else { continue };
                        list.retain(|account| account.account_id != Some(own_id));
                        if on {
                            list.push(Default::default());
                            if let Some(account) = list.last_mut() {
                                account.account_id = Some(own_id);
                            }
                        }
                    }
                }
                let state = self.client_state.follow(client_state().player_menu());
                let guild = self.client_state.follow(client_state().guild());
                let rows: Vec<Value> = state
                    .rows
                    .iter()
                    .map(|row| row.map_or(Value::Null, |command| json!({ "command": format!("{command:?}"), "id": command.id() })))
                    .collect();
                let viewed: Vec<u32> = state.viewed_items.iter().map(|item| item.item_id.0).collect();
                let prohibit: Vec<Value> = state
                    .prohibit
                    .iter()
                    .map(|record| {
                        json!({
                            "gid": record.gid, "actor_id": record.actor_id, "value": record.value, "date": record.date,
                            "time": record.time, "target_name": record.target_name, "server_name": record.server_name,
                        })
                    })
                    .collect();
                // The doll of the active tab: the slot sprites the exe feeds the constructor (no weapon, no shield).
                let doll = state.viewed_key.map(|key| {
                    json!({
                        "job": key.job, "female": key.female, "hair_style": key.look.hair_style, "top": key.look.head_top,
                        "middle": key.look.head_middle, "lower": key.look.head_bottom, "robe": key.look.robe,
                        "weapon": key.look.weapon, "shield": key.look.shield,
                    })
                });
                // The players the menu knows (account id, character id, level): players only, cleared on a map change.
                let known: Vec<Value> = state
                    .entities
                    .iter()
                    .map(|(account_id, (character_id, level))| json!({ "account_id": account_id, "character_id": character_id, "level": level }))
                    .collect();
                let own = self.own_account_id();
                Ok(json!({
                    "known_players": known,
                    "open": !state.rows.is_empty() && self.interface.is_window_with_class_open(WindowClass::PartyMenu),
                    "target": state.target,
                    "target_name": state.target_name,
                    "rows": rows,
                    "prohibit": prohibit,
                    "prohibit_list": {
                        "open": self.interface.is_window_with_class_open(WindowClass::ProhibitList),
                        "target": state.prohibit_target,
                        "popup": state.prohibit_popup,
                    },
                    // The clientinfo gates of the GM rows: own account in <aid> (0xB05DA0) / <yellow> (0xB05DE0).
                    "gm": { "account": own, "aid": self.player_menu_gm(own, false), "yellow": self.player_menu_gm(own, true) },
                    // Players carrying EFST_UNKNOWN_NAME (actor +0x2FC) and the two world flags of the masked-name test.
                    "unknown_name": state.unknown_name.iter().copied().collect::<Vec<u32>>(),
                    "world_flags": { "unknown_name_map": guild.unknown_name_map, "emblem_map": guild.emblem_map },
                    "align_open": self.interface.is_window_with_class_open(WindowClass::PlayerMenuAlign),
                    "align": { "text": state.align_text, "kind": state.align_kind },
                    // The chat input line (the Copy GID row writes into it).
                    "chat_input": self.client_state.follow(client_state().chat_window().current_text()),
                    "viewed": {
                        "open": self.interface.is_window_with_class_open(WindowClass::ViewEquipment),
                        "name": state.viewed_name,
                        "tab": state.viewed_tab,
                        "items": viewed,
                        "doll": doll,
                    },
                }))
            }
        }
    }
}
