//! MCP tool for the effect registry (`kg_effect`) and the main-thread side of its operations.

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::state::{ClientStatePathExt, client_state, this_entity};

/// Operations of `kg_effect` that run on the main thread.
#[derive(Debug)]
pub enum EffectRegistryOp {
    Info { effect_id: u32 },
    Launch { effect_id: u32, entity_id: Option<u32>, source_id: Option<u32>, item: Option<i32> },
    /// The drawn / pending report of the ground skills and skill units (w3-e3-3).
    Coverage,
}

pub const TOOLS: &[ToolSpec] = &[ToolSpec {
    name: "kg_effect",
    title: "Effect registry",
    description: "Effect registry (CEffectMgr::Launch id table): op info (default) tells what an effect id is (class, STR path, the \
                  mineffect path, flags, bson delay / sound / position) and which file the current /mineffect setting loads; op launch \
                  starts the id on an entity (default: the player) like 0x01F3 does and queues a kg_events entry of type effect_registry; \
                  op coverage lists which ground skills and skill units are drawn or pending (effect_id is ignored).",
    read_only: false,
    schema: || {
        json!({ "type": "object", "properties": {
            "op": { "type": "string", "enum": ["info", "launch", "coverage"] },
            "effect_id": { "type": "integer" },
            "entity_id": { "type": "integer", "description": "launch: owner / target entity (default: the player)." },
            "source_id": { "type": "integer", "description": "launch: the caster of a thrown effect (default: the player)." },
            "item": { "type": "integer", "description": "launch: the extra argument of a thrown item (-1 = none; the potion colour of 299 / 541 / 914)." }
        }, "required": ["effect_id"] })
    },
}];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    if name != "kg_effect" {
        return None;
    }
    if args.string("op").as_deref() == Some("coverage") {
        return Some(call_json(context, Op::EffectRegistry(EffectRegistryOp::Coverage)).map(ToolResult::json));
    }
    let effect_id = match args.int("effect_id") {
        Ok(Some(id)) if id >= 0 => id as u32,
        Ok(_) => return Some(Err("effect_id is required".to_owned())),
        Err(error) => return Some(Err(error)),
    };
    let op = match args.string("op").as_deref().unwrap_or("info") {
        "info" => EffectRegistryOp::Info { effect_id },
        "launch" => {
            let entity_id = match args.int("entity_id") {
                Ok(entity_id) => entity_id.map(|id| id as u32),
                Err(error) => return Some(Err(error)),
            };
            let source_id = match args.int("source_id") {
                Ok(id) => id.map(|id| id as u32),
                Err(error) => return Some(Err(error)),
            };
            let item = match args.int("item") {
                Ok(item) => item.map(|item| item as i32),
                Err(error) => return Some(Err(error)),
            };
            EffectRegistryOp::Launch { effect_id, entity_id, source_id, item }
        }
        other => return Some(Err(format!("unknown op {other}"))),
    };
    Some(call_json(context, Op::EffectRegistry(op)).map(ToolResult::json))
}

impl Client {
    pub(crate) fn mcp_effect_registry_op(&mut self, op: EffectRegistryOp) -> Result<Value, String> {
        match op {
            EffectRegistryOp::Info { effect_id } => Ok(self.effect_registry_info(effect_id)),
            EffectRegistryOp::Coverage => Ok(self.old_effect_coverage()),
            EffectRegistryOp::Launch { effect_id, entity_id, source_id, item } => {
                self.mcp_require_in_game()?;
                let entity_id = match entity_id {
                    Some(id) => ragnarok_packets::EntityId(id),
                    None => self
                        .client_state
                        .try_follow(this_entity())
                        .map(|player| player.get_entity_id())
                        .ok_or("no player entity")?,
                };
                // The caster of a thrown effect defaults to the player; a one-place effect ignores it.
                let source = source_id.map(ragnarok_packets::EntityId);
                self.effect_registry_launch_from(source.or_else(|| self.client_state.try_follow(this_entity()).map(|player| player.get_entity_id())), entity_id, effect_id, item.unwrap_or(-1));
                let pending = self.client_state.follow(client_state().effect_registry()).pending.len();
                Ok(json!({ "launched": effect_id, "entity": entity_id.0, "delayed": pending, "effects": self.effect_holder.len() }))
            }
        }
    }
}
