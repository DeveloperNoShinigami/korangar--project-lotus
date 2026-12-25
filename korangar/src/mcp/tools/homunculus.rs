//! MCP tool for the homunculus (`kg_homunculus`) and the main-thread side of its operations. Every action queues the
//! same `InputEvent::Homunculus` the window, the hotkey or the question box emits, so the tool drives the original
//! window path: open / toggle (Alt+R), skills (the skill button), feed (the Feed button, 0x022D 1), rename (Enter in the
//! name edit, then confirm), delete (the delete button, then confirm), auto_feed (the check box), skill_up (the "+" of a
//! row, 0x0112), follow (Alt+V, 0x0234), move (0x0232), attack (0x0233), info (0x022D 0).

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::homunculus::{HomunculusInput, HomunculusStatePathExt};
use crate::features::homunculus::state::HomunculusState;
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// Operations of the homunculus tool that run on the main thread.
#[derive(Debug)]
pub enum HomunculusOp {
    State,
    Input(HomunculusInput),
    /// Types the name into the rename edit, then queues the Enter.
    Rename { name: String },
}

pub const TOOLS: &[ToolSpec] = &[ToolSpec {
    name: "kg_homunculus",
    title: "Homunculus",
    description: "Homunculus through the original windows. action: state (default) | open (Alt+R toggle of the info \
                  window) | skills (the skill list window) | info (0x022D 0) | feed (the Feed button: 0x022D 1) | rename \
                  (name: typed into the edit, Enter, then confirm) | delete (the delete button, then confirm) | confirm / \
                  cancel (the question box) | auto_feed (the check box) | skill_up (skill_id: 0x0112) | follow (0x0234) | \
                  move (x, y: 0x0232) | attack (target: entity id, 0x0233). Rest and call are the normal skills (kg_skill). \
                  Returns the homunculus state.",
    read_only: false,
    schema: || {
        json!({ "type": "object", "properties": {
            "action": { "type": "string", "enum": [
                "state", "open", "skills", "info", "feed", "rename", "delete", "confirm", "cancel", "auto_feed", "skill_up",
                "follow", "move", "attack"
            ] },
            "name": { "type": "string", "description": "rename: the new name (at most 23 letters)." },
            "skill_id": { "type": "integer", "description": "skill_up: the homunculus skill id." },
            "x": { "type": "integer", "description": "move: the cell x." },
            "y": { "type": "integer", "description": "move: the cell y." },
            "target": { "type": "integer", "description": "attack: the entity id of the target." }
        }})
    },
}];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    if name != "kg_homunculus" {
        return None;
    }
    Some((|| {
        let op = match args.string("action").as_deref().unwrap_or("state") {
            "state" => HomunculusOp::State,
            "open" => HomunculusOp::Input(HomunculusInput::ToggleWindow),
            "skills" => HomunculusOp::Input(HomunculusInput::ToggleSkillWindow),
            "info" => HomunculusOp::Input(HomunculusInput::Info),
            "feed" => HomunculusOp::Input(HomunculusInput::Feed),
            "rename" => HomunculusOp::Rename {
                name: args.string("name").ok_or("rename needs name")?,
            },
            "delete" => HomunculusOp::Input(HomunculusInput::Delete),
            // The question box decides which question it asks; confirm / cancel answer the open one.
            "confirm" => HomunculusOp::Input(HomunculusInput::Answer { ok: true }),
            "cancel" => HomunculusOp::Input(HomunculusInput::Answer { ok: false }),
            "auto_feed" => HomunculusOp::Input(HomunculusInput::ToggleAutoFeed),
            "skill_up" => HomunculusOp::Input(HomunculusInput::SkillUp {
                skill_id: args.int("skill_id")?.ok_or("skill_up needs skill_id")?.clamp(0, i64::from(u16::MAX)) as u16,
            }),
            "follow" => HomunculusOp::Input(HomunculusInput::Follow),
            "move" => HomunculusOp::Input(HomunculusInput::Move {
                x: args.int("x")?.ok_or("move needs x")?.clamp(0, i64::from(u16::MAX)) as u16,
                y: args.int("y")?.ok_or("move needs y")?.clamp(0, i64::from(u16::MAX)) as u16,
            }),
            "attack" => HomunculusOp::Input(HomunculusInput::Attack {
                target: args.int("target")?.ok_or("attack needs target")?.clamp(0, i64::from(u32::MAX)) as u32,
            }),
            other => return Err(format!("Unknown action '{other}'.")),
        };
        call_json(context, Op::Homunculus(op)).map(ToolResult::json)
    })())
}

fn state_json(homunculus: &HomunculusState) -> Value {
    json!({
        "present": homunculus.present,
        "entity_id": homunculus.entity_id,
        "name": homunculus.name,
        "flags": homunculus.flags,
        "renamed": homunculus.flags & 1 != 0,
        "alive": homunculus.flags & 4 != 0,
        "level": homunculus.level,
        "hunger": homunculus.hunger,
        "intimacy": homunculus.intimacy,
        "attack": homunculus.attack,
        "magic_attack": homunculus.magic_attack,
        "hit": homunculus.hit,
        "critical": homunculus.critical,
        "defense": homunculus.defense,
        "magic_defense": homunculus.magic_defense,
        "flee": homunculus.flee,
        "attack_motion": homunculus.attack_motion,
        "health_points": homunculus.health_points,
        "maximum_health_points": homunculus.maximum_health_points,
        "spell_points": homunculus.spell_points,
        "maximum_spell_points": homunculus.maximum_spell_points,
        "experience": homunculus.experience,
        "experience_next": homunculus.experience_next,
        "skill_points": homunculus.skill_points,
        "attack_range": homunculus.attack_range,
        "accessory": homunculus.accessory,
        "auto_feed": homunculus.auto_feed,
        "question": homunculus.question.map(|question| format!("{question:?}")),
        "name_edit": homunculus.name_edit,
        "skills": homunculus.skills.iter().map(|skill| json!({
            "id": skill.id,
            "level": skill.level,
            "spell_points": skill.spell_points,
            "name": skill.name,
            "upgradable": skill.upgradable,
        })).collect::<Vec<_>>(),
    })
}

impl Client {
    /// The homunculus as the windows show it (`kg_get_state.homunculus`).
    pub(crate) fn mcp_homunculus_json(&self) -> Value {
        let mut value = state_json(self.client_state.follow(client_state().homunculus()));
        if let Some(object) = value.as_object_mut() {
            object.insert("window_open".to_owned(), json!(self.interface.is_window_with_class_open(WindowClass::Homunculus)));
            object.insert("skill_window_open".to_owned(), json!(self.interface.is_window_with_class_open(WindowClass::HomunculusSkill)));
            object.insert("question_open".to_owned(), json!(self.interface.is_window_with_class_open(WindowClass::HomunculusConfirm)));
        }
        value
    }

    pub(crate) fn mcp_homunculus_op(&mut self, op: HomunculusOp) -> Result<Value, String> {
        match op {
            HomunculusOp::State => return Ok(self.mcp_homunculus_json()),
            HomunculusOp::Input(input) => self.input_event_buffer.push(InputEvent::Homunculus(input)),
            HomunculusOp::Rename { name } => {
                self.client_state.follow_mut(client_state().homunculus().name_edit()).clone_from(&name);
                self.input_event_buffer.push(InputEvent::Homunculus(HomunculusInput::Rename));
            }
        }
        Ok(json!({ "queued": true, "homunculus": self.mcp_homunculus_json() }))
    }
}
