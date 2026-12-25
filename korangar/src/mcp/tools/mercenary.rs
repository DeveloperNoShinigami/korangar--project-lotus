//! MCP tools for the mercenary (`kg_mercenary`) and the elemental (`kg_elemental`) and the main-thread side of their operations.

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::mercenary::MercenaryInput;
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// Operations of `kg_mercenary` / `kg_elemental` that run on the main thread.
#[derive(Debug)]
pub enum MercenaryOp {
    State,
    Window,
    Skills,
    Info,
    Dismiss { confirm: bool },
    /// A click on a row of the skill window, the arrows of the selected row and btn_use.
    SelectSkill { index: usize },
    SkillLevel { delta: i8 },
    UseSkill,
    /// The world click after use_skill: casts on the entity, `cancel` is the right click.
    SkillClick { entity: u32, cancel: bool },
    Elemental,
}

pub const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "kg_mercenary",
        title: "Mercenary",
        description: "Mercenary state and actions. op: state (default: the record of 0x029B / 0x02A2, skills of 0x029D, window flags), \
                      window (toggle the mercenary window, Ctrl+R), skills (toggle the skill window), info (C2S 0x029F {1}), \
                      dismiss {confirm} (opens the dismiss question; confirm true answers OK: C2S 0x029F {2}), \
                      select_skill {index} (click on a row of the skill window), skill_level {delta} (the arrows of the selected row), \
                      use_skill (btn_use), skill_click {entity, cancel} (the world click of a waiting skill; cancel = right click).",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "op": { "type": "string", "enum": ["state", "window", "skills", "info", "dismiss", "select_skill", "skill_level", "use_skill", "skill_click"] },
                "confirm": { "type": "boolean" },
                "index": { "type": "integer" },
                "delta": { "type": "integer" },
                "entity": { "type": "integer" }
            }})
        },
    },
    ToolSpec {
        name: "kg_elemental",
        title: "Elemental",
        description: "The elemental record of 0x081D / 0x081E (id, hp, sp). The exe has no elemental window.",
        read_only: true,
        schema: || json!({ "type": "object", "properties": {} }),
    },
];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    let op = match name {
        "kg_elemental" => MercenaryOp::Elemental,
        "kg_mercenary" => match args.string("op").as_deref().unwrap_or("state") {
            "state" => MercenaryOp::State,
            "window" => MercenaryOp::Window,
            "skills" => MercenaryOp::Skills,
            "info" => MercenaryOp::Info,
            "dismiss" => MercenaryOp::Dismiss {
                confirm: args.bool("confirm", false),
            },
            "select_skill" => match args.int("index") {
                Ok(index) => MercenaryOp::SelectSkill {
                    index: index.map_or(0, |index| index.max(0) as usize),
                },
                Err(error) => return Some(Err(error)),
            },
            "skill_level" => match args.int("delta") {
                Ok(delta) => MercenaryOp::SkillLevel {
                    delta: delta.map_or(1, |delta| delta.clamp(-1, 1) as i8),
                },
                Err(error) => return Some(Err(error)),
            },
            "use_skill" => MercenaryOp::UseSkill,
            "skill_click" => match args.int("entity") {
                Ok(entity) => MercenaryOp::SkillClick {
                    entity: entity.map_or(0, |entity| entity.max(0) as u32),
                    cancel: args.bool("cancel", false),
                },
                Err(error) => return Some(Err(error)),
            },
            other => return Some(Err(format!("unknown op {other}"))),
        },
        _ => return None,
    };
    Some(call_json(context, Op::Mercenary(op)).map(ToolResult::json))
}

impl Client {
    pub(crate) fn mcp_mercenary_json(&self) -> Value {
        let m = self.client_state.follow(client_state().mercenary());
        json!({
            "active": m.active, "id": m.entity_id, "name": m.name, "level": m.level,
            "attack": m.attack, "magic_attack": m.magic_attack, "hit": m.hit, "critical": m.critical,
            "defense": m.defense, "magic_defense": m.magic_defense, "flee": m.flee, "attack_speed": m.attack_speed,
            "hp": m.health_points, "max_hp": m.maximum_health_points, "sp": m.spell_points, "max_sp": m.maximum_spell_points,
            "expire_time": m.expire_time, "faith": m.faith, "calls": m.calls, "kills": m.kills, "attack_range": m.attack_range,
            "skills": m.skills.iter().map(|s| json!({ "id": s.id, "kind": s.kind, "level": s.level, "chosen": s.chosen_level(), "sp": s.spell_points, "name": s.name, "icon": s.icon.is_some(), "selectable": s.selectable })).collect::<Vec<_>>(),
            "skill_selected": m.skill_selected,
            "skill_target": m.skill_target.map(|(id, level, kind)| json!({ "id": id, "level": level, "kind": kind })),
            "window_open": self.interface.is_window_with_class_open(WindowClass::Mercenary),
            "skills_open": self.interface.is_window_with_class_open(WindowClass::MercenarySkills),
            "confirm_open": self.interface.is_window_with_class_open(WindowClass::MercenaryConfirm),
        })
    }

    pub(crate) fn mcp_mercenary_op(&mut self, op: MercenaryOp) -> Result<Value, String> {
        let queue = |client: &mut Client, input: MercenaryInput| -> Result<Value, String> {
            client.mcp_require_in_game()?;
            client.input_event_buffer.push(InputEvent::Mercenary(input));
            Ok(json!({ "queued": true }))
        };
        match op {
            MercenaryOp::State => Ok(self.mcp_mercenary_json()),
            MercenaryOp::Elemental => {
                let m = self.client_state.follow(client_state().mercenary());
                Ok(json!({
                    "active": m.elemental_active, "id": m.elemental_id,
                    "hp": m.elemental_health_points, "max_hp": m.elemental_maximum_health_points,
                    "sp": m.elemental_spell_points, "max_sp": m.elemental_maximum_spell_points,
                }))
            }
            MercenaryOp::Window => queue(self, MercenaryInput::ToggleWindow),
            MercenaryOp::Skills => queue(self, MercenaryInput::ToggleSkills),
            MercenaryOp::Info => queue(self, MercenaryInput::RequestInfo),
            MercenaryOp::SelectSkill { index } => queue(self, MercenaryInput::SelectSkill(index)),
            MercenaryOp::SkillLevel { delta } => {
                let Some(index) = self.client_state.follow(client_state().mercenary()).skill_selected else {
                    return Err("no skill is selected".to_owned());
                };
                queue(self, MercenaryInput::SkillLevel { index, delta })
            }
            MercenaryOp::UseSkill => queue(self, MercenaryInput::UseSkill),
            MercenaryOp::SkillClick { entity, cancel } => queue(self, MercenaryInput::SkillClick { entity: Some(entity), tile: None, cancel }),
            MercenaryOp::Dismiss { confirm } => queue(self, if confirm { MercenaryInput::ConfirmDismiss } else { MercenaryInput::AskDismiss }),
        }
    }
}
