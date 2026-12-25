//! MCP tools for combat (`kg_sit`, `kg_stand`, `kg_stop_attack`, `kg_face`, `kg_combat`) and their main-thread side.

use std::time::Instant;

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json, wait_for, wait_seconds};
use crate::Client;
use crate::features::combat::CombatInput;
use crate::input::InputEvent;
use crate::state::{ClientStatePathExt, client_state, this_entity};

/// Operations of the combat tools that run on the main thread.
#[derive(Debug)]
pub enum CombatOp {
    State,
    Sit { sit: bool },
    StopAttack,
    Face { direction: u8, head_direction: u16 },
    ResetCooldowns,
    Send { action: String, skill_id: u16 },
}

pub const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "kg_combat",
        title: "Combat state",
        description: "Combat state of the client: own sitting flag and facing, running cast bars (entity, skill, remaining ms, \
                      progress), skill cooldowns from 0x043D (remaining ms), spirit spheres and the 0x0ACC exp totals. The same \
                      object is kg_get_state.combat.",
        read_only: true,
        schema: || json!({ "type": "object", "properties": {} }),
    },
    ToolSpec {
        name: "kg_sit",
        title: "Sit down",
        description: "Sits down (the original Insert key, CZ_REQUEST_ACT2 SitDown) and waits until the server confirms it \
                      (kg_combat.sitting = true).",
        read_only: false,
        schema: || json!({ "type": "object", "properties": { "wait_seconds": { "type": "integer", "description": "Default 4." } } }),
    },
    ToolSpec {
        name: "kg_stand",
        title: "Stand up",
        description: "Stands up (CZ_REQUEST_ACT2 StandUp) and waits until the server confirms it (kg_combat.sitting = false).",
        read_only: false,
        schema: || json!({ "type": "object", "properties": { "wait_seconds": { "type": "integer", "description": "Default 4." } } }),
    },
    ToolSpec {
        name: "kg_stop_attack",
        title: "Stop attacking",
        description: "Stops the continuous attack (CZ_CANCEL_LOCKON 0x0118) and clears the buffered attack.",
        read_only: false,
        schema: || json!({ "type": "object", "properties": {} }),
    },
    ToolSpec {
        name: "kg_face",
        title: "Face a direction",
        description: "Turns the character (CZ_CHANGE_DIRECTION2 0x0361). direction 0..7 as the server numbers it (0 north, \
                      1 north-west, 2 west, 3 south-west, 4 south, 5 south-east, 6 east, 7 north-east); head 0 straight, 1 right, 2 left.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "direction": { "type": "integer", "minimum": 0, "maximum": 7 },
                "head": { "type": "integer", "minimum": 0, "maximum": 2 }
            }, "required": ["direction"] })
        },
    },
    ToolSpec {
        name: "kg_reset_cooldowns",
        title: "Reset cooldowns (GM)",
        description: "GM only: CZ_CMD_RESETCOOLTIME 0x0A88 resets every skill cooldown.",
        read_only: false,
        schema: || json!({ "type": "object", "properties": {} }),
    },
    ToolSpec {
        name: "kg_combat_action",
        title: "Combat action",
        description: "Sends one combat request: select_skill (answers the open 0x0442 choice with 0x0443 or the 0x0AFB autospell \
                      list with 0x01CE; needs skill_id), toggle_sit (the Insert key), doridori (0x01E7), explosion_spirits \
                      (0x01ED), auto_revive (0x0292), blocking_play_cancel (0x0447).",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "action": { "type": "string", "enum": ["select_skill", "toggle_sit", "doridori", "explosion_spirits", "auto_revive", "blocking_play_cancel"] },
                "skill_id": { "type": "integer" }
            }, "required": ["action"] })
        },
    },
];

fn sitting(state: &Value) -> Option<bool> {
    state.pointer("/combat/sitting").and_then(Value::as_bool)
}

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    Some(match name {
        "kg_combat" => call_json(context, Op::Combat(CombatOp::State)).map(ToolResult::json),
        "kg_sit" | "kg_stand" => sit(name == "kg_sit", args, context),
        "kg_stop_attack" => call_json(context, Op::Combat(CombatOp::StopAttack)).map(ToolResult::json),
        "kg_reset_cooldowns" => call_json(context, Op::Combat(CombatOp::ResetCooldowns)).map(ToolResult::json),
        "kg_combat_action" => (|| {
            let action = args.required_string("action")?;
            let skill_id = args.int("skill_id")?.unwrap_or(0) as u16;
            call_json(context, Op::Combat(CombatOp::Send { action, skill_id })).map(ToolResult::json)
        })(),
        "kg_face" => (|| {
            let direction = args.int("direction")?.ok_or("direction is required")?;
            if !(0..=7).contains(&direction) {
                return Err("direction must be 0..7".to_owned());
            }
            let head = args.int("head")?.unwrap_or(0).clamp(0, 2);
            call_json(
                context,
                Op::Combat(CombatOp::Face {
                    direction: direction as u8,
                    head_direction: head as u16,
                }),
            )
            .map(ToolResult::json)
        })(),
        _ => return None,
    })
}

fn sit(sit: bool, args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let wait = wait_seconds(args, 4)?;
    let queued = call_json(context, Op::Combat(CombatOp::Sit { sit }))?;
    let (current, finished, _) = wait_for(context, wait, u64::MAX, |state| sitting(state) == Some(sit))?;
    Ok(ToolResult::json(json!({ "done": finished, "queued": queued, "combat": current.get("combat") })))
}

impl Client {
    /// `kg_combat` / `kg_get_state.combat`.
    pub(crate) fn mcp_combat_json(&self) -> Value {
        let now = Instant::now();
        let combat = self.client_state.follow(client_state().combat());
        let player = self.client_state.try_follow(this_entity());
        json!({
            "sitting": combat.sitting,
            "player_sit_pose": player.map(|player| player.is_sitting()),
            "direction": player.map(|player| player.get_facing().0),
            "head_direction": player.map(|player| player.get_facing().1),
            "casts": combat.casts.iter().filter(|cast| !cast.finished(now)).map(|cast| json!({
                "entity_id": cast.entity_id.0,
                "target_id": cast.target_id.0,
                "skill_id": cast.skill_id.0,
                "position": { "x": cast.position.x, "y": cast.position.y },
                "duration_ms": cast.duration.as_millis() as u64,
                "remaining_ms": (cast.started + cast.duration).saturating_duration_since(now).as_millis() as u64,
                "progress": cast.progress(now),
            })).collect::<Vec<_>>(),
            "cooldowns": combat.cooldowns.iter().filter(|cooldown| !cooldown.remaining(now).is_zero()).map(|cooldown| json!({
                "skill_id": cooldown.skill_id.0,
                "duration_ms": cooldown.duration.as_millis() as u64,
                "remaining_ms": cooldown.remaining(now).as_millis() as u64,
            })).collect::<Vec<_>>(),
            "cast_effects": self.effect_holder.mcp_cast_effects(),
            "spirits": combat.spirits.iter().map(|(entity_id, count)| json!({ "entity_id": entity_id.0, "count": count })).collect::<Vec<_>>(),
            "combo_remaining_ms": combat.combo_until.map(|until| until.saturating_duration_since(now).as_millis() as u64),
            "exp_gained": { "base": combat.exp_gained.0, "job": combat.exp_gained.1 },
            "counters": combat.counters.iter().map(|(entity_id, kind, count)| json!({ "entity_id": entity_id.0, "kind": kind, "count": count })).collect::<Vec<_>>(),
            "skill_select": combat.skill_select.as_ref().map(|(why, skills)| json!({ "why": why, "skills": skills.iter().map(|id| id.0).collect::<Vec<_>>() })),
            "autorun_skill": combat.autorun_skill.map(|(skill_id, level)| json!({ "skill_id": skill_id.0, "level": level.0 })),
            "damage_bitmaps": crate::world::DRAWN_DAMAGE_BITMAPS.lock().map(|drawn| drawn.iter().cloned().collect::<Vec<_>>()).unwrap_or_default(),
        })
    }

    pub(crate) fn mcp_combat_op(&mut self, op: CombatOp) -> Result<Value, String> {
        let input = match op {
            CombatOp::State => return Ok(self.mcp_combat_json()),
            CombatOp::Sit { sit } => CombatInput::Sit { sit },
            CombatOp::StopAttack => CombatInput::StopAttack,
            CombatOp::Face { direction, head_direction } => CombatInput::Face { direction, head_direction },
            CombatOp::ResetCooldowns => CombatInput::ResetCooldowns,
            CombatOp::Send { action, skill_id } => match action.as_str() {
                "select_skill" => CombatInput::SelectSkill {
                    skill_id: ragnarok_packets::SkillId(skill_id),
                },
                "toggle_sit" => CombatInput::ToggleSit,
                "doridori" => CombatInput::DoriDori,
                "explosion_spirits" => CombatInput::ExplosionSpirits,
                "auto_revive" => CombatInput::AutoRevive,
                "blocking_play_cancel" => CombatInput::BlockingPlayCancel,
                other => return Err(format!("unknown action {other}")),
            },
        };
        self.mcp_require_in_game()?;
        let queued = format!("{input:?}");
        self.input_event_buffer.push(InputEvent::Combat(input));
        Ok(json!({ "queued": queued }))
    }
}
