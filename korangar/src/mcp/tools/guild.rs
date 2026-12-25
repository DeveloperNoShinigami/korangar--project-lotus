//! MCP tool for the guild (`kg_guild`) and the main-thread side of its operations.

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json, new_chat_lines, state, wait_for, wait_seconds};
use crate::Client;
use crate::features::guild::GuildInput;
use crate::features::guild::state::GuildCombo;
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// Operations of `kg_guild` that run on the main thread.
#[derive(Debug)]
pub enum GuildOp {
    State,
    Queue { op: String, args: Value },
}

pub const TOOLS: &[ToolSpec] = &[ToolSpec {
    name: "kg_guild",
    title: "Guild",
    description: "Guild actions and state. op: state (default), create {name} (needs an Emperium, same as `/guild name`), \
                  invite {name} (a player in view gets CZ_REQ_JOIN_GUILD, others CZ_REQ_JOIN_GUILD2), accept / reject (the \
                  open invitation), leave {reason}, kick {name, reason}, disband, notice {subject, body}, emblem {path: a \
                  24x24 BMP}, ally {name} / hostile {name} (a guild master in view), ally_accept / ally_reject, break \
                  {name: related guild}, position {position_id, title, mode, pay_rate}, member_position {name, \
                  position_id}, window (toggle, Alt+G), tab {tab 0..5}, skill_info {skill: a guild skill id, opens its UISkillDescribeWnd like View Skill Info}, castle_move {castle}, castle_invest {castle}. \
                  Waits until the state reflects the action (or wait_seconds) and returns the guild and the new chat lines.",
    read_only: false,
    schema: || {
        json!({ "type": "object", "properties": {
            "op": { "type": "string", "enum": ["state", "create", "invite", "accept", "reject", "leave", "kick", "disband", "notice", "emblem", "ally", "hostile", "ally_accept", "ally_reject", "break", "position", "member_position", "window", "tab", "skill_info", "castle_move", "castle_invest"] },
            "name": { "type": "string", "description": "Guild name (create, break) or character name (invite, kick, ally, hostile, member_position)." },
            "reason": { "type": "string" },
            "subject": { "type": "string" },
            "body": { "type": "string" },
            "path": { "type": "string", "description": "BMP file for emblem." },
            "position_id": { "type": "integer" },
            "title": { "type": "string" },
            "mode": { "type": "integer" },
            "pay_rate": { "type": "integer" },
            "tab": { "type": "integer" },
            "skill": { "type": "integer" },
            "castle": { "type": "integer" },
            "wait_seconds": { "type": "integer", "description": "How long to wait for the result (default 4)." }
        }})
    },
}];

fn guild_id(state: &Value) -> u64 {
    state.pointer("/guild/id").and_then(Value::as_u64).unwrap_or(0)
}

fn has_member(state: &Value, name: &str) -> bool {
    state
        .pointer("/guild/members")
        .and_then(Value::as_array)
        .is_some_and(|members| members.iter().any(|member| member["name"].as_str().is_some_and(|other| other.eq_ignore_ascii_case(name))))
}

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    Some(match name {
        "kg_guild" => guild(args, context),
        _ => return None,
    })
}

fn guild(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let op = args.string("op").unwrap_or_else(|| "state".to_owned());
    if op == "state" {
        return call_json(context, Op::Guild(GuildOp::State)).map(ToolResult::json);
    }
    let wait = wait_seconds(args, 4)?;
    let before = state(context, 0)?;
    let total_before = before.get("chat_total").and_then(Value::as_u64).unwrap_or(0);
    let emblem_before = before.pointer("/guild/emblem/version").cloned();
    let queued = call_json(context, Op::Guild(GuildOp::Queue { op: op.clone(), args: args.0.clone() }))?;
    let target = args.string("name").unwrap_or_default();
    let subject = args.string("subject").unwrap_or_default();
    let tab = args.int("tab")?;
    let skill = args.int("skill")?;
    let (after, done, _) = wait_for(context, wait, u64::MAX, |current| match op.as_str() {
        "create" | "accept" => guild_id(current) != 0 && current.pointer("/guild/members/0").is_some(),
        "leave" | "disband" => guild_id(current) == 0,
        "kick" => !has_member(current, &target),
        "notice" => current.pointer("/guild/notice/subject").and_then(Value::as_str) == Some(subject.as_str()),
        "emblem" => current.pointer("/guild/emblem/version").is_some_and(|version| Some(version) != emblem_before.as_ref()),
        "window" => true,
        "tab" => current.pointer("/guild/tab").and_then(Value::as_i64) == tab,
        "skill_info" => current.pointer("/guild/skill_info").and_then(Value::as_i64) == skill,
        _ => false,
    })?;
    let after = if done { state(context, 200)? } else { after };
    Ok(ToolResult::json(json!({
        "done": done,
        "queued": queued,
        "guild": after.get("guild"),
        "new_chat": new_chat_lines(&after, total_before),
    })))
}

impl Client {
    /// The guild, for `kg_guild` and `kg_get_state.guild`.
    pub(crate) fn mcp_guild_json(&self) -> Value {
        let guild = self.client_state.follow(client_state().guild());
        let members: Vec<Value> = guild
            .members
            .iter()
            .map(|member| {
                json!({
                    "account_id": member.account_id,
                    "character_id": member.character_id,
                    "name": member.name,
                    "job": member.job,
                    "level": member.level,
                    "position_id": member.position_id,
                    "position": guild.position_name(member.position_id),
                    "contribution": member.contribution,
                    "online": member.online,
                    "last_login": member.last_login,
                    "map_position": member.map_position.map(|(x, y)| json!([x, y])),
                })
            })
            .collect();
        let positions: Vec<Value> = guild
            .positions
            .iter()
            .map(|position| {
                json!({ "position_id": position.position_id, "name": position.name, "mode": position.mode, "ranking": position.ranking, "pay_rate": position.pay_rate, "listed": position.listed })
            })
            .collect();
        let relations: Vec<Value> = guild
            .relations
            .iter()
            .map(|relation| json!({ "relation": relation.relation, "guild_id": relation.guild_id, "name": relation.name }))
            .collect();
        let expelled: Vec<Value> = guild
            .expelled
            .iter()
            .map(|entry| json!({ "name": entry.name, "reason": entry.reason }))
            .collect();
        let skills: Vec<Value> = guild
            .skills
            .iter()
            .map(|skill| json!({ "id": skill.skill_id, "level": skill.level, "kind": skill.kind, "sp": skill.sp, "upgradable": skill.upgradable, "name": skill.name, "icon": skill.icon.is_some() }))
            .collect();
        let combo = guild.combo.as_ref().map(|combo| match combo {
            GuildCombo::Emblem(files) => json!({ "kind": "emblem", "items": files }),
            GuildCombo::Position { row } => json!({ "kind": "position", "row": row }),
            GuildCombo::Relation { relation, row, at } => json!({ "kind": "relation", "relation": relation, "row": row, "at": [at.0, at.1] }),
            GuildCombo::Skill { at } => json!({ "kind": "skill", "at": [at.0, at.1] }),
        });
        let players: serde_json::Map<String, Value> = guild
            .players
            .iter()
            .map(|(account_id, player)| {
                let value = json!({ "guild_id": player.guild_id, "emblem_version": player.emblem_version, "guild_name": player.guild_name, "position": player.position, "hover": guild.hover_line(*account_id) });
                (account_id.to_string(), value)
            })
            .collect();
        let mut map_types: Vec<u16> = guild.emblem_map_types.iter().copied().collect();
        map_types.sort();
        let mut emblems: Vec<u32> = guild.emblems.keys().copied().collect();
        emblems.sort();
        let titles: serde_json::Map<String, Value> = guild
            .titles
            .iter()
            .map(|(account_id, title)| (account_id.to_string(), json!(title)))
            .collect();
        json!({
            "id": guild.id,
            "name": guild.name,
            "master": guild.master_name,
            "is_master": guild.is_master,
            "menu_flags": guild.menu_flags,
            "level": guild.level,
            "member_count": guild.member_count,
            "maximum_members": guild.maximum_members,
            "average_level": guild.average_level,
            "experience": guild.experience,
            "tax_points": guild.tax_points,
            "emblem_version": guild.emblem_version,
            "emblem": guild.emblem.as_ref().map(|emblem| json!({ "version": emblem.version, "width": emblem.width, "height": emblem.height })),
            "members": members,
            "positions": positions,
            "relations": relations,
            "expelled": expelled,
            "skills": skills,
            "skill_point": guild.skill_point,
            "skill_rows": guild.skill_rows().iter().map(|skill| skill.skill_id).collect::<Vec<_>>(),
            "skill_selected": guild.skill_selected,
            "skill_scroll": guild.skill_scroll,
            "skill_target": guild.skill_target.map(|(id, level, kind)| json!({ "id": id, "level": level, "kind": kind })),
            "skill_info": guild.skill_info,
            "notice": { "subject": guild.notice_subject, "body": guild.notice_body },
            "castles": guild.castles,
            "invite": guild.invite.as_ref().map(|(id, name)| json!({ "guild_id": id, "guild_name": name })),
            "ally_invite": guild.ally_invite.as_ref().map(|(id, name)| json!({ "account_id": id, "guild_name": name })),
            "tab": guild.tab,
            "emblem_cache": emblems,
            "emblem_map": guild.emblem_map,
            "emblem_map_types": map_types,
            "players": players,
            "emblem_folder": crate::features::guild::emblem_folder().to_string_lossy(),
            "titles": titles,
            "combo": combo,
            "pending_positions": guild.pending_positions.iter().map(|(account_id, _, position_id)| json!({ "account_id": account_id, "position_id": position_id })).collect::<Vec<_>>(),
            "login_sort": guild.login_sort,
            "notice_edit": { "subject": guild.notice_subject_edit, "body": guild.notice_body_edit },
            "windows": {
                "guild": self.interface.is_window_with_class_open(WindowClass::Guild),
                "accept": self.interface.is_window_with_class_open(WindowClass::GuildAccept),
                "ally_accept": self.interface.is_window_with_class_open(WindowClass::GuildAllyAccept),
                "helper": self.interface.is_window_with_class_open(WindowClass::GuildHelper),
                "tip": self.interface.is_window_with_class_open(WindowClass::GuildTip),
                "create": self.interface.is_window_with_class_open(WindowClass::GuildCreate),
                "disband": self.interface.is_window_with_class_open(WindowClass::GuildDisband),
                "message": self.interface.is_window_with_class_open(WindowClass::GuildMessage),
                "skill_info": self.interface.is_window_with_class_open(WindowClass::GuildSkillInfo),
            },
        })
    }

    /// Account id of a player in view by name.
    fn mcp_guild_player(&self, name: &str) -> Option<u32> {
        self.client_state
            .follow(client_state().entities())
            .iter()
            .skip(1)
            .find(|entity| entity.get_details().is_some_and(|details| details.eq_ignore_ascii_case(name)))
            .map(|entity| entity.get_entity_id().0)
    }

    pub(crate) fn mcp_guild_op(&mut self, op: GuildOp) -> Result<Value, String> {
        let GuildOp::Queue { op, args } = op else {
            return Ok(self.mcp_guild_json());
        };
        self.mcp_require_in_game()?;
        let text = |name: &str| args.get(name).and_then(Value::as_str).map(|text| text.trim().to_owned());
        let number = |name: &str| args.get(name).and_then(Value::as_u64);
        let required = |name: &str| text(name).filter(|value| !value.is_empty()).ok_or(format!("Argument '{name}' is required."));
        let guild = self.client_state.follow(client_state().guild());
        let member = |name: &str| {
            guild
                .members
                .iter()
                .find(|member| member.name.eq_ignore_ascii_case(name))
                .cloned()
                .ok_or_else(|| format!("{name} is not in the guild."))
        };
        let input = match op.as_str() {
            "create" => GuildInput::Create {
                name: required("name").and_then(|name| match name.len() <= 23 {
                    true => Ok(name),
                    false => Err("The guild name must be 1 to 23 bytes long.".to_owned()),
                })?,
            },
            "invite" => {
                let name = required("name")?;
                match self.mcp_guild_player(&name) {
                    Some(account_id) => GuildInput::InviteAccount { account_id },
                    None => GuildInput::Invite { name },
                }
            }
            "accept" | "reject" => {
                if guild.invite.is_none() {
                    return Err("There is no open guild invitation.".to_owned());
                }
                GuildInput::Answer { accept: op == "accept" }
            }
            "ally_accept" | "ally_reject" => {
                if guild.ally_invite.is_none() {
                    return Err("There is no open alliance request.".to_owned());
                }
                GuildInput::AnswerAlly { accept: op == "ally_accept" }
            }
            "leave" => GuildInput::Leave {
                reason: text("reason").unwrap_or_default(),
            },
            "kick" => {
                let member = member(&required("name")?)?;
                GuildInput::Expel {
                    account_id: member.account_id,
                    character_id: member.character_id,
                    reason: text("reason").unwrap_or_default(),
                }
            }
            // The disband window's OK with the guild name typed in.
            "disband" => GuildInput::DisbandNamed { name: guild.name.clone() },
            "notice" => GuildInput::Notice {
                subject: text("subject").unwrap_or_default(),
                body: text("body").unwrap_or_default(),
            },
            "emblem" => {
                let path = required("path")?;
                let bitmap = std::fs::read(&path).map_err(|error| format!("Cannot read {path}: {error}"))?;
                GuildInput::Emblem { bitmap }
            }
            "ally" | "hostile" => {
                let name = required("name")?;
                let account_id = self.mcp_guild_player(&name).ok_or_else(|| format!("{name} is not in view."))?;
                match op == "ally" {
                    true => GuildInput::Ally { account_id },
                    false => GuildInput::Hostile { account_id },
                }
            }
            "break" => {
                let name = required("name")?;
                let relation = guild
                    .relations
                    .iter()
                    .find(|relation| relation.name.eq_ignore_ascii_case(&name))
                    .ok_or_else(|| format!("{name} is not a related guild."))?;
                GuildInput::DeleteRelation {
                    guild_id: relation.guild_id,
                    relation: relation.relation,
                }
            }
            "position" => {
                let position_id = number("position_id").ok_or("Argument 'position_id' is required.")? as u32;
                let current = guild.positions.iter().find(|position| position.position_id == position_id);
                GuildInput::SetPosition {
                    position_id,
                    name: text("title").or_else(|| current.map(|position| position.name.clone())).unwrap_or_default(),
                    mode: number("mode").map_or(current.map_or(0, |position| position.mode), |mode| mode as u32),
                    pay_rate: number("pay_rate").map_or(current.map_or(0, |position| position.pay_rate), |rate| rate.min(50) as u32),
                }
            }
            "member_position" => {
                let member = member(&required("name")?)?;
                GuildInput::SetMemberPosition {
                    account_id: member.account_id,
                    character_id: member.character_id,
                    position_id: number("position_id").ok_or("Argument 'position_id' is required.")? as u32,
                }
            }
            "window" => GuildInput::ToggleWindow,
            "tab" => GuildInput::SelectTab {
                tab: number("tab").ok_or("Argument 'tab' is required.")?.min(5) as u8,
            },
            "skill_info" => GuildInput::SkillInfo {
                skill_id: number("skill").ok_or("Argument 'skill' is required.")?.min(u64::from(u16::MAX)) as u16,
            },
            "castle_move" | "castle_invest" => {
                let castle_id = number("castle").ok_or("Argument 'castle' is required.")?.min(255) as u8;
                match op == "castle_move" {
                    true => GuildInput::CastleMove { castle_id },
                    false => GuildInput::CastleInvestment { castle_id },
                }
            }
            other => return Err(format!("Unknown op '{other}'.")),
        };
        self.input_event_buffer.push(InputEvent::Guild(input));
        Ok(json!({ "queued": op }))
    }
}
