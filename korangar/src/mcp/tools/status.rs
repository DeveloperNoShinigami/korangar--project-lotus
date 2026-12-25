//! MCP tools of the status slice (R5): `kg_status_effects`, `kg_state_icon_table`.

use std::io::Cursor;

use image::{ImageFormat, ImageReader};
use korangar_loaders::FileLoader;
use ragnarok_packets::EntityId;
use serde_json::{Value, json};

use super::super::Op;
use super::super::efst;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::status::{
    BODY_STATE_NAMES, EntityStatus, HEALTH_STATE_NAMES, HIDDEN_OPTIONS, OPTION_NAMES, StatusStatePathExt, state_overheads,
};
use crate::state::{ClientStatePathExt, client_state};
use crate::world::StateIcon;

#[derive(Debug)]
pub enum StatusOp {
    /// Statuses of one entity (default: the own character).
    Effects { entity_id: Option<u32> },
    /// Loader check of the state icon tables and their TGA files.
    IconTable { decode: bool },
    /// 0x012A (no kind) or 0x0B35 (with kind): remove cart / riding option.
    RemoveOption { kind: Option<u8> },
}

pub const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "kg_status_effects",
        title: "Status effects",
        description: "Active status effects (EFST icons from 0x0983/0x0196/0x0984) of an entity with name, icon file, tooltip lines \
                      (stateiconinfo.lub, %s replaced by the remaining time), remaining_ms counting down, plus the 0x0229 body state \
                      (stone, freeze, ...), health states (poison, blind, ...) and option bits (hide, cloak, ...). Default entity: \
                      the own character.",
        read_only: true,
        schema: || {
            json!({ "type": "object", "properties": {
                "entity_id": { "type": "integer", "description": "Entity id (default: own character)." }
            }})
        },
    },
    ToolSpec {
        name: "kg_state_icon_table",
        title: "State icon table check",
        description: "Loader check of stateiconimginfo.lub / stateiconinfo.lub: number of icons, EFST names that efstids.lub does not \
                      define, and every icon TGA (data\\texture\\effect\\) that is missing or fails to decode.",
        read_only: true,
        schema: || {
            json!({ "type": "object", "properties": {
                "decode": { "type": "boolean", "description": "Decode every TGA, not only check that it exists (default true)." }
            }})
        },
    },
    ToolSpec {
        name: "kg_remove_option",
        title: "Remove cart / riding option",
        description: "Sends 0x012A CZ_REQ_CARTOFF (remove the riding/falcon/dragon/madogear option first, else the cart), or                       0x0B35 CZ_UNINSTALLATION when `kind` is given (same rAthena handler).",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "kind": { "type": "integer", "description": "0x0B35 InstallationKind; omit to send 0x012A." }
            }})
        },
    },
];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    Some(match name {
        "kg_status_effects" => (|| {
            let entity_id = args.int("entity_id")?.map(|id| id as u32);
            call_json(context, Op::Status(StatusOp::Effects { entity_id })).map(ToolResult::json)
        })(),
        "kg_state_icon_table" => (|| {
            let decode = args.bool("decode", true);
            call_json(context, Op::Status(StatusOp::IconTable { decode })).map(ToolResult::json)
        })(),
        "kg_remove_option" => (|| {
            let kind = args.int("kind")?.map(|kind| kind as u8);
            call_json(context, Op::Status(StatusOp::RemoveOption { kind })).map(ToolResult::json)
        })(),
        _ => return None,
    })
}

/// Formats milliseconds like the official tooltip time line ("1 m 5 s" style kept simple: minutes and seconds).
fn time_text(ms: u32) -> String {
    let seconds = ms / 1000;
    match seconds / 60 {
        0 => format!("{seconds} s"),
        minutes => format!("{minutes} m {} s", seconds % 60),
    }
}

impl Client {
    /// JSON of the statuses of one entity (also used by the status icon column tests).
    pub(crate) fn mcp_entity_status_json(&self, entity_id: u32, status: Option<&EntityStatus>) -> Value {
        let default = EntityStatus::default();
        let status = status.unwrap_or(&default);
        let effects: Vec<Value> = status
            .effects
            .iter()
            .map(|effect| {
                let icon = self.library.get::<StateIcon>(effect.index);
                let remaining = effect.remaining_now();
                let tooltip: Vec<Value> = icon
                    .description
                    .iter()
                    .map(|(text, color)| {
                        let text = match remaining {
                            Some(ms) => text.replace("%s", &time_text(ms)),
                            None => text.clone(),
                        };
                        json!({ "text": text, "color": color })
                    })
                    .collect();
                json!({
                    "index": effect.index,
                    "name": efst::efst_name(effect.index),
                    "icon": (!icon.image.is_empty()).then(|| format!("effect\\{}", icon.image)),
                    "priority": icon.priority,
                    "has_time_limit": icon.has_time_limit,
                    "duration_ms": (effect.duration_ms != 0).then_some(effect.duration_ms),
                    "remaining_ms": remaining,
                    "tooltip": tooltip,
                })
            })
            .collect();
        let health: Vec<&str> = HEALTH_STATE_NAMES
            .iter()
            .filter(|(bit, _)| status.health_state & bit != 0)
            .map(|(_, name)| *name)
            .collect();
        let options: Vec<&str> = OPTION_NAMES
            .iter()
            .filter(|(bit, _)| status.options & bit != 0)
            .map(|(_, name)| *name)
            .collect();
        json!({
            "entity_id": entity_id,
            "effects": effects,
            "body_state": BODY_STATE_NAMES.get(status.body_state as usize).copied().unwrap_or("unknown"),
            "body_state_code": status.body_state,
            "health_states": health,
            "health_state_code": status.health_state,
            "options": options,
            "options_code": status.options,
            "hidden": status.options & HIDDEN_OPTIONS != 0,
            "sprite_tint": self.status_tint(EntityId(entity_id)).map(|c| [c.red, c.green, c.blue]),
            // Animation time of the entity (ms since its action started); it stands still while stone/frozen.
            "animation_ms": self
                .client_state
                .follow(client_state().entities())
                .iter()
                .find(|entity| entity.get_entity_id().0 == entity_id)
                .map(|entity| entity.animation_time()),
            // Over-head message effects drawn for the body/health state (sprite, action, alpha, height, place).
            "overheads": state_overheads(status.body_state, status.health_state)
                .into_iter()
                .map(|(sprite, action, alpha, height, place)| {
                    json!({ "sprite": format!("{sprite}.spr"), "action": action, "alpha": alpha, "height": height, "place": format!("{place:?}").to_lowercase() })
                })
                .collect::<Vec<_>>(),
            "casts_cancelled": status.casts_cancelled,
        })
    }

    pub(crate) fn mcp_status_op(&mut self, op: StatusOp) -> Result<Value, String> {
        match op {
            StatusOp::Effects { entity_id } => {
                let entity_id = match entity_id {
                    Some(id) => id,
                    None => self.mcp_own_entity_id().ok_or("Not in game.")?.0,
                };
                let entities = self.client_state.follow(client_state().status().entities());
                Ok(self.mcp_entity_status_json(entity_id, entities.get(&entity_id)))
            }
            StatusOp::RemoveOption { kind } => {
                let sent = match kind {
                    Some(kind) => self.networking_system.uninstall_option(kind).map(|_| "0x0B35"),
                    None => self.networking_system.remove_option().map(|_| "0x012A"),
                };
                sent.map(|packet| json!({ "sent": packet })).map_err(|_| "Not connected.".to_owned())
            }
            StatusOp::IconTable { decode } => {
                let table = self.library.state_icons();
                let mut images: Vec<&str> = table.icons.values().map(|icon| icon.image.as_str()).filter(|i| !i.is_empty()).collect();
                images.sort_unstable_by_key(|image| image.to_ascii_lowercase());
                images.dedup_by_key(|image| image.to_ascii_lowercase());
                let mut missing = Vec::new();
                let mut undecodable = Vec::new();
                for image in &images {
                    let path = format!("data\\texture\\effect\\{image}");
                    match self.game_file_loader.get(&path) {
                        Err(_) => missing.push(path),
                        Ok(bytes) if decode => {
                            if ImageReader::with_format(Cursor::new(bytes), ImageFormat::Tga).decode().is_err() {
                                undecodable.push(path);
                            }
                        }
                        Ok(_) => {}
                    }
                }
                Ok(json!({
                    "ids": table.icons.len(),
                    "ids_with_image": table.icons.values().filter(|icon| !icon.image.is_empty()).count(),
                    "ids_with_description": table.icons.values().filter(|icon| !icon.description.is_empty()).count(),
                    "distinct_images": images.len(),
                    "unresolved_ids": table.unresolved,
                    "missing_images": missing,
                    "undecodable_images": undecodable,
                    "decoded": decode,
                }))
            }
        }
    }
}
