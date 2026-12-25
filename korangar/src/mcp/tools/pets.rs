//! MCP tool for the pets (`kg_pet`): the pet commands go through the same input events as the pet menu and the
//! windows.

use ragnarok_packets::InventoryIndex;
use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::pets::PetsInput;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// Operations of the pet tool that run on the main thread.
#[derive(Debug)]
pub enum PetsOp {
    State,
    Input(PetsInput),
    /// The feed command with the MSI 601 question answered yes (the menu row plus its yes button).
    Feed,
}

pub const TOOLS: &[ToolSpec] = &[ToolSpec {
    name: "kg_pet",
    title: "Pet",
    description: "Pets through the original messages. action: state (default) | catch (entity_id: 0x019F, normally after \
                  the taming item started 0x019E) | select_egg (index: inventory index of the egg, default the first of \
                  the egg list, 0x01A7) | info (0x01A1 0, opens the info window) | feed (0x01A1 1 after the yes of MSI \
                  601) | perform (0x01A1 2) | return (0x01A1 3, back to the egg) | unequip (0x01A1 4) | rename (name, \
                  0x01A5) | act (data, 0x01A9) | evolve (egg_item_id, items: [{index, amount}], 0x09FB) | close (the \
                  info window). Returns the pet state.",
    read_only: false,
    schema: || {
        json!({ "type": "object", "properties": {
            "action": { "type": "string", "enum": ["state", "catch", "select_egg", "info", "feed", "perform", "return", "unequip", "rename", "act", "evolve", "close"] },
            "entity_id": { "type": "integer" },
            "index": { "type": "integer" },
            "name": { "type": "string" },
            "data": { "type": "integer" },
            "egg_item_id": { "type": "integer" },
            "items": { "type": "array", "items": { "type": "object", "properties": {
                "index": { "type": "integer" }, "amount": { "type": "integer" } } } }
        }})
    },
}];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    if name != "kg_pet" {
        return None;
    }
    Some((|| {
        let op = match args.string("action").as_deref().unwrap_or("state") {
            "state" => PetsOp::State,
            "catch" => PetsOp::Input(PetsInput::TryCapture {
                entity_id: args.required_int("entity_id")?.max(0) as u32,
            }),
            "select_egg" => {
                // Without an index the first egg of the list answers.
                let index = match args.int("index")? {
                    Some(index) => index.clamp(0, i64::from(u16::MAX)) as u16,
                    None => {
                        let state = call_json(context, Op::Pets(PetsOp::State))?;
                        state
                            .pointer("/eggs/0")
                            .and_then(Value::as_u64)
                            .ok_or_else(|| "No egg list is known (use the egg first).".to_owned())? as u16
                    }
                };
                PetsOp::Input(PetsInput::SelectEgg { index: InventoryIndex(index) })
            }
            "info" => PetsOp::Input(PetsInput::Command { command: 0 }),
            "feed" => PetsOp::Feed,
            "perform" => PetsOp::Input(PetsInput::Command { command: 2 }),
            "return" => PetsOp::Input(PetsInput::Command { command: 3 }),
            "unequip" => PetsOp::Input(PetsInput::Command { command: 4 }),
            "rename" => PetsOp::Input(PetsInput::Rename {
                name: args.required_string("name")?,
            }),
            "act" => PetsOp::Input(PetsInput::Act {
                data: args.required_int("data")?.max(0) as u32,
            }),
            "evolve" => {
                let items = args
                    .0
                    .get("items")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|item| {
                                Some((
                                    InventoryIndex(item.get("index")?.as_u64()? as u16),
                                    item.get("amount").and_then(Value::as_u64).unwrap_or(1) as u16,
                                ))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                PetsOp::Input(PetsInput::Evolve {
                    egg_item_id: args.required_int("egg_item_id")?.max(0) as u32,
                    items,
                })
            }
            "close" => PetsOp::Input(PetsInput::CloseInfo),
            other => return Err(format!("Unknown action '{other}'.")),
        };
        call_json(context, Op::Pets(op)).map(ToolResult::json)
    })())
}

impl Client {
    /// The pet state as the windows and the packets left it (`kg_pet`, `kg_get_state.pets`).
    pub(crate) fn mcp_pets_json(&self) -> Value {
        let pets = self.client_state.follow(client_state().pets());
        let open = |class| self.interface.is_window_with_class_open(class);
        json!({
            "windows": {
                "info": open(WindowClass::PetInfo),
                "feed_confirm": open(WindowClass::PetFeedConfirm),
                "egg_list": open(WindowClass::ItemPick),
            },
            "taming": pets.taming_active(),
            "entity_id": pets.entity_id,
            "present": self.pets_is_own_pet(pets.entity_id),
            "info": pets.info.as_ref().map(|info| json!({
                "name": info.name, "renamed": info.renamed, "level": info.level, "hunger": info.hunger,
                "intimacy": info.intimacy, "accessory": info.accessory, "job": info.job,
            })),
            "eggs": pets.eggs.iter().map(|index| index.0).collect::<Vec<_>>(),
            "capture": pets.capture,
            "feed": pets.feed.map(|(success, item_id)| json!({ "success": success, "item_id": item_id })),
            "evolution": pets.evolution,
            "hair_style": pets.hair_style,
            "performance": pets.performance,
            "emote_spawned": pets.emote_spawned,
            "talk": pets.talk,
            "act": pets.act.map(|(entity_id, data)| json!({ "entity_id": entity_id, "data": data })),
        })
    }

    pub(crate) fn mcp_pets_op(&mut self, op: PetsOp) -> Result<Value, String> {
        match op {
            PetsOp::State => {}
            PetsOp::Input(input) => self.handle_pets_input(input),
            PetsOp::Feed => {
                self.handle_pets_input(PetsInput::Command { command: 1 });
                self.handle_pets_input(PetsInput::FeedConfirm { accept: true });
            }
        }
        Ok(self.mcp_pets_json())
    }
}
