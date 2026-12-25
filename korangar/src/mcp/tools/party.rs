//! MCP tool for the party (`kg_party`) and the main-thread side of its operations.

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json, new_chat_lines, state, wait_for, wait_seconds};
use crate::Client;
use crate::features::party::agency::AgencyEntry;
use crate::features::party::booking;
use crate::features::party::state::SetupMode;
use crate::features::party::PartyInput;
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// Operations of `kg_party` that run on the main thread.
#[derive(Debug)]
pub enum PartyOp {
    State,
    Queue { op: String, args: Value },
}

pub const TOOLS: &[ToolSpec] = &[ToolSpec {
    name: "kg_party",
    title: "Party",
    description: "Party actions and state. op: state (default), create {name, item_pickup 0/1, item_share 0/1}, invite {name}, \
                  accept / reject (the open invitation), leave (a leader hands the party to another online member first), \
                  kick {name}, leader {name}, options {experience 0/1, item_pickup 0/1, item_share 0/1}, refuse {refuse: \
                  bool}, window (toggle the party window, Alt+Z), setup (open the leader's options dialog), invite_window \
                  (open the invitation dialog). Party booking: booking_register {level, map_id, jobs: [codes]}, \
                  booking_search {level, map_id, job}, booking_update {jobs}, booking_delete, booking_list (toggle the list \
                  window), recruit (open the recruitment window), booking_notice (toggle Notice). Adventurer's Agency: agency \
                  (toggle the board), agency_search {minimum, maximum, purpose 0..6, roles: [tank, healer, dealer, support], \
                  memo}, agency_register {minimum, maximum, purpose, roles, memo}, agency_stop, agency_apply {name} (join \
                  request to that leader), join_answer {accept: bool, block: bool}. Waits until the state reflects the action \
                  (or wait_seconds) and returns the party and the new chat lines.",
    read_only: false,
    schema: || {
        json!({ "type": "object", "properties": {
            "op": { "type": "string", "enum": ["state", "create", "invite", "accept", "reject", "leave", "kick", "leader", "options", "refuse", "window", "setup", "invite_window", "booking_register", "booking_search", "booking_update", "booking_delete", "booking_list", "recruit", "booking_notice", "agency", "agency_search", "agency_register", "agency_stop", "agency_apply", "join_answer"] },
            "name": { "type": "string", "description": "Party name (create) or character name (invite, kick, leader)." },
            "experience": { "type": "integer" },
            "item_pickup": { "type": "integer" },
            "item_share": { "type": "integer" },
            "refuse": { "type": "boolean" },
            "level": { "type": "integer" },
            "map_id": { "type": "integer", "description": "Booking map id: (lua region - 1) << 8 | (lua map - 1); 0 = all maps." },
            "job": { "type": "integer", "description": "Booking job code (65535 = any)." },
            "jobs": { "type": "array", "items": { "type": "integer" } },
            "minimum": { "type": "integer" },
            "maximum": { "type": "integer" },
            "purpose": { "type": "integer" },
            "roles": { "type": "array", "items": { "type": "boolean" } },
            "memo": { "type": "string" },
            "accept": { "type": "boolean" },
            "block": { "type": "boolean" },
            "wait_seconds": { "type": "integer", "description": "How long to wait for the result (default 4)." }
        }})
    },
}];

/// Job codes of argument `name`.
fn codes(args: &Value, name: &str) -> Vec<u16> {
    args.get(name)
        .and_then(Value::as_array)
        .map(|codes| codes.iter().filter_map(Value::as_u64).map(|code| code as u16).collect())
        .unwrap_or_default()
}

fn agency_json(entry: &AgencyEntry) -> Value {
    json!({
        "account_id": entry.account_id, "character_id": entry.character_id, "name": entry.name, "roles": entry.roles,
        "minimum_level": entry.minimum_level, "maximum_level": entry.maximum_level, "memo": entry.memo, "purpose": entry.purpose,
    })
}

fn party_name(state: &Value) -> &str {
    state.pointer("/party/name").and_then(Value::as_str).unwrap_or("")
}

fn has_member(state: &Value, name: &str) -> bool {
    state
        .pointer("/party/members")
        .and_then(Value::as_array)
        .is_some_and(|members| members.iter().any(|member| member["name"].as_str().is_some_and(|other| other.eq_ignore_ascii_case(name))))
}

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    Some(match name {
        "kg_party" => party(args, context),
        _ => return None,
    })
}

fn party(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let op = args.string("op").unwrap_or_else(|| "state".to_owned());
    if op == "state" {
        return call_json(context, Op::Party(PartyOp::State)).map(ToolResult::json);
    }
    let wait = wait_seconds(args, 4)?;
    let before = state(context, 0)?;
    let total_before = before.get("chat_total").and_then(Value::as_u64).unwrap_or(0);
    let queued = call_json(context, Op::Party(PartyOp::Queue { op: op.clone(), args: args.0.clone() }))?;
    let target = args.string("name").unwrap_or_default();
    let options = (args.int("experience")?, args.int("item_pickup")?, args.int("item_share")?);
    let (after, done, _) = wait_for(context, wait, u64::MAX, |current| match op.as_str() {
        "create" | "accept" => !party_name(current).is_empty(),
        "leave" => party_name(current).is_empty(),
        "kick" => !has_member(current, &target),
        "leader" => current
            .pointer("/party/members")
            .and_then(Value::as_array)
            .is_some_and(|members| members.iter().any(|member| member["leader"] == true && member["name"].as_str().is_some_and(|other| other.eq_ignore_ascii_case(&target)))),
        "booking_register" => !current.pointer("/party/booking/own").is_none_or(Value::is_null),
        "booking_delete" => current.pointer("/party/booking/own").is_none_or(Value::is_null),
        "agency_register" => !current.pointer("/party/agency/own").is_none_or(Value::is_null),
        "agency_stop" => current.pointer("/party/agency/own").is_none_or(Value::is_null),
        "options" => {
            let party = &current["party"];
            options.0.is_none_or(|value| party["experience"] == value)
                && options.1.is_none_or(|value| party["item_pickup"] == value)
                && options.2.is_none_or(|value| party["item_share"] == value)
        }
        _ => false,
    })?;
    let after = if done { state(context, 200)? } else { after };
    Ok(ToolResult::json(json!({
        "done": done,
        "queued": queued,
        "party": after.get("party"),
        "new_chat": new_chat_lines(&after, total_before),
    })))
}

impl Client {
    /// The party, for `kg_party` and `kg_get_state.party`.
    pub(crate) fn mcp_party_json(&self) -> Value {
        let party = self.client_state.follow(client_state().party());
        let members: Vec<Value> = party
            .members
            .iter()
            .map(|member| {
                json!({
                    "account_id": member.account_id,
                    "character_id": member.character_id,
                    "name": member.name,
                    "map": member.map_name,
                    "leader": member.leader,
                    "online": member.online,
                    "job": member.job,
                    "level": member.level,
                    "hp": member.hp,
                    "max_hp": member.max_hp,
                    "dead": member.dead,
                    "position": member.position.map(|(x, y)| json!([x, y])),
                })
            })
            .collect();
        json!({
            "name": party.name,
            "title": party.title,
            "members": members,
            "experience": party.experience,
            "item_pickup": party.item_pickup,
            "item_share": party.item_share,
            "invite": party.invite.as_ref().map(|(id, name)| json!({ "party_id": id, "party_name": name })),
            "refuse_invites": party.refuse_invites,
            "locked": party.locked,
            "selected": party.selected.and_then(|id| party.member(id)).map(|member| member.name.clone()),
            "booking": {
                "notice": party.booking.notice,
                "searched": party.booking.searched,
                "criteria": party.booking.criteria.map(|(level, map_id, job)| json!({ "level": level, "map_id": map_id, "job": job })),
                "results": party.booking.results.iter().map(|entry| json!({
                    "index": entry.index, "name": entry.name, "expire_time": entry.expire_time, "level": entry.level,
                    "map_id": entry.map_id, "jobs": entry.jobs,
                })).collect::<Vec<_>>(),
                "more": party.booking.more,
                "title": party.booking_title,
                "maximum_level": crate::features::party::booking::maximum_level(),
                "own": party.booking.own.as_ref().map(|own| json!({ "level": own.level, "map_id": own.map_id, "jobs": own.jobs, "kind": own.kind })),
                "windows": {
                    "list": self.interface.is_window_with_class_open(WindowClass::PartyBookingList),
                    "recruit": self.interface.is_window_with_class_open(WindowClass::PartyRecruit),
                    "own": self.interface.is_window_with_class_open(WindowClass::PartyBooking),
                    "edit": self.interface.is_window_with_class_open(WindowClass::PartyBookingEdit),
                    "help": self.interface.is_window_with_class_open(WindowClass::PartyBookingHelp),
                },
            },
            "agency": {
                "page": party.agency.page,
                "searching": party.agency.searching,
                "entries": party.agency.entries.iter().map(agency_json).collect::<Vec<_>>(),
                "own": party.agency.own.as_ref().map(agency_json),
                "requests": party.agency.requests.iter().map(|request| json!({
                    "account_id": request.account_id, "character_id": request.character_id, "name": request.name,
                    "job": request.job, "level": request.level,
                })).collect::<Vec<_>>(),
                "blocked": party.agency.blocked,
                "windows": {
                    "board": self.interface.is_window_with_class_open(WindowClass::PartyAgency),
                    "register": self.interface.is_window_with_class_open(WindowClass::PartyRegister),
                    "apply": self.interface.is_window_with_class_open(WindowClass::PartyApply),
                    "request": self.interface.is_window_with_class_open(WindowClass::PartyJoinRequest),
                },
            },
            "windows": {
                "menu": self.interface.is_window_with_class_open(WindowClass::PartyMenu),
                "confirm": self.interface.is_window_with_class_open(WindowClass::PartyConfirm),
                "party": self.interface.is_window_with_class_open(WindowClass::Party),
                "setup": self.interface.is_window_with_class_open(WindowClass::PartySetup),
                "invite": self.interface.is_window_with_class_open(WindowClass::PartyInvite),
                "accept": self.interface.is_window_with_class_open(WindowClass::PartyAccept),
            },
        })
    }

    pub(crate) fn mcp_party_op(&mut self, op: PartyOp) -> Result<Value, String> {
        let PartyOp::Queue { op, args } = op else {
            return Ok(self.mcp_party_json());
        };
        self.mcp_require_in_game()?;
        let text = |name: &str| args.get(name).and_then(Value::as_str).map(|text| text.trim().to_owned());
        let number = |name: &str| args.get(name).and_then(Value::as_u64);
        let member = |name: &Option<String>| -> Result<(u32, String), String> {
            let name = name.as_deref().ok_or("Argument 'name' is required.")?;
            self.client_state
                .follow(client_state().party())
                .members
                .iter()
                .find(|member| member.name.eq_ignore_ascii_case(name))
                .map(|member| (member.account_id, member.name.clone()))
                .ok_or_else(|| format!("{name} is not in the party."))
        };
        let party = self.client_state.follow(client_state().party());
        let input = match op.as_str() {
            "create" => {
                let name = text("name").filter(|name| !name.is_empty() && name.len() <= 24).ok_or("The party name must be 1 to 24 bytes long.")?;
                PartyInput::CreateNamed {
                    name,
                    item_pickup: number("item_pickup").unwrap_or(0).min(1) as u8,
                    item_share: number("item_share").unwrap_or(0).min(1) as u8,
                }
            }
            "invite" => PartyInput::Invite {
                name: text("name").filter(|name| !name.is_empty()).ok_or("Argument 'name' is required.")?,
            },
            "accept" | "reject" => {
                if party.invite.is_none() {
                    return Err("There is no open party invitation.".to_owned());
                }
                PartyInput::Answer { accept: op == "accept" }
            }
            "leave" => PartyInput::Leave,
            "kick" => {
                let (account_id, name) = member(&text("name"))?;
                PartyInput::Expel { account_id, name }
            }
            "leader" => PartyInput::ChangeLeader {
                account_id: member(&text("name"))?.0,
            },
            "options" => PartyInput::SetOptions {
                experience: number("experience").map_or(party.experience, |value| value.min(1) as u32),
                item_pickup: number("item_pickup").map_or(party.item_pickup, |value| value.min(1) as u8),
                item_share: number("item_share").map_or(party.item_share, |value| value.min(1) as u8),
            },
            "refuse" => PartyInput::RefuseInvites {
                refuse: args.get("refuse").and_then(Value::as_bool).unwrap_or(true),
            },
            "window" => PartyInput::ToggleWindow,
            "setup" => PartyInput::OpenSetup { mode: SetupMode::Options },
            "invite_window" => PartyInput::OpenInvite,
            "booking_register" => PartyInput::BookingRegister {
                level: number("level").ok_or("Argument 'level' is required.")? as u16,
                map_id: number("map_id").unwrap_or(0) as u16,
                jobs: booking::job_slots(&codes(&args, "jobs")),
            },
            "booking_search" => PartyInput::BookingQuery {
                level: number("level").unwrap_or(0) as u16,
                map_id: number("map_id").unwrap_or(0) as u16,
                job: number("job").map_or(booking::NO_JOB, |job| job as u16),
            },
            "booking_update" => PartyInput::BookingUpdate {
                jobs: booking::job_slots(&codes(&args, "jobs")),
            },
            "booking_delete" => PartyInput::CancelBooking,
            "booking_list" => PartyInput::ToggleBookingList,
            "recruit" => PartyInput::OpenRecruit,
            "booking_notice" => PartyInput::ToggleNotice,
            "agency" => PartyInput::ToggleAgency,
            "agency_search" | "agency_register" => {
                let search = op == "agency_search";
                let roles = args.get("roles").and_then(Value::as_array).map(|roles| {
                    let mut flags = [false; 4];
                    for (flag, role) in flags.iter_mut().zip(roles) {
                        *flag = role.as_bool().unwrap_or(false);
                    }
                    flags
                });
                let (minimum_value, maximum_value, memo_value) = (number("minimum"), number("maximum"), text("memo"));
                let purpose = number("purpose").map(|value| value.min(6) as u8);
                let party = self.client_state.follow_mut(client_state().party());
                let (minimum, maximum, memo) = match search {
                    true => (&mut party.agency_minimum, &mut party.agency_maximum, &mut party.agency_search),
                    false => (&mut party.register_minimum, &mut party.register_maximum, &mut party.register_memo),
                };
                if let Some(value) = minimum_value {
                    *minimum = value.to_string();
                }
                if let Some(value) = maximum_value {
                    *maximum = value.to_string();
                }
                if let Some(value) = memo_value {
                    *memo = value;
                }
                match search {
                    true => {
                        party.agency.purpose = purpose.unwrap_or(party.agency.purpose);
                        party.agency.roles = roles.unwrap_or(party.agency.roles);
                        PartyInput::AgencySearch
                    }
                    false => {
                        party.agency.register_purpose = purpose.unwrap_or(party.agency.register_purpose);
                        party.agency.register_roles = roles.unwrap_or(party.agency.register_roles);
                        PartyInput::AgencyRegister
                    }
                }
            }
            "agency_stop" => PartyInput::AgencyStop,
            "agency_apply" => {
                let name = text("name").ok_or("Argument 'name' is required.")?;
                let agency = &mut self.client_state.follow_mut(client_state().party()).agency;
                let entry = agency
                    .entries
                    .iter()
                    .find(|entry| entry.name.eq_ignore_ascii_case(&name))
                    .cloned()
                    .ok_or_else(|| format!("{name} has no recruitment on the board."))?;
                agency.apply = Some(entry);
                PartyInput::ApplyJoin
            }
            "join_answer" => {
                let block = args.get("block").and_then(Value::as_bool).unwrap_or(false);
                let agency = &mut self.client_state.follow_mut(client_state().party()).agency;
                if agency.requests.is_empty() {
                    return Err("There is no open join request.".to_owned());
                }
                agency.block = block;
                PartyInput::JoinAnswer {
                    accept: args.get("accept").and_then(Value::as_bool).unwrap_or(false),
                }
            }
            other => return Err(format!("Unknown op '{other}'.")),
        };
        self.input_event_buffer.push(InputEvent::Party(input));
        Ok(json!({ "queued": op }))
    }
}
