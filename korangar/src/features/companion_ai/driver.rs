//! The client side of the companion AI: loads the scripts (`CAI::Load` 0x825F10), runs the tick (`CAI::Process` 0x826010) for
//! the homunculus and the mercenary, sends what the script asked for through the senders of r07 / r20 / r21 (0x0232, 0x0233,
//! 0x0234 and the skill packets), feeds the command queue from Alt+click (0x77A640..0x77D87D) and handles `/hoai`, `/merai`
//! and `/traceai` (handlers 0x77F43F, 0x77F489, 0x77F30E).

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use korangar_networking::MessageColor;
use ragnarok_packets::{Direction, EntityId, SkillId, SkillLevel, TilePosition, WorldPosition};
#[cfg(feature = "mcp")]
use serde_json::{Value, json};

use super::host::{Action, Actor, AiHost, Command, Kind, Queues, SkillInfo, Snapshot, TICK_INTERVAL_MS, TickOutcome, Vitals};
use crate::Client;
use crate::features::chat::ChatChannel;
use crate::state::{ClientStatePathExt, client_state, this_entity};
use crate::world::Traversable;
use crate::world::{Entity, EntityType};

/// A failed load or an erroring script is tried again after this long (the exe blocks on a message box instead).
const RETRY_AFTER: Duration = Duration::from_secs(5);
/// How many sent actions the MCP tool remembers.
const LOG_LENGTH: usize = 24;

#[derive(Default)]
#[cfg_attr(not(feature = "mcp"), allow(dead_code))]
struct Runtime {
    host: Option<AiHost>,
    last_run: Option<Instant>,
    retry_at: Option<Instant>,
    script: Option<String>,
    last_error: Option<String>,
    ticks: u64,
    dropped_ticks: u64,
    /// Sent: 0x0232, 0x0233, 0x0234, skill packets.
    sent: [u64; 4],
    log: VecDeque<String>,
}

#[derive(Default)]
struct Shared {
    runtime: [Runtime; 2],
    /// source -> destination of the last damage line of an actor ([actor+0x250], `V_TARGET`): kept until the actor is gone.
    targets: HashMap<u32, i32>,
    /// Both companions' command queues (actor+0x31C / +0x34C and the reserve slots), shared by the two hosts.
    queues: Rc<RefCell<[Queues; 2]>>,
    /// Alt+click on a monster: the first click only marks it (0x77A94A).
    pending_attack: Option<u32>,
}

thread_local! {
    static SHARED: RefCell<Shared> = RefCell::new(Shared::default());
}

fn with<R>(f: impl FnOnce(&mut Shared) -> R) -> R {
    SHARED.with(|shared| f(&mut shared.borrow_mut()))
}

fn now_ms() -> u32 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u32
}

/// The AI folder root: `KORANGAR_AI_ROOT` (a test hook), else the working directory (where the exe looks for `.\AI\AI.lua`).
pub fn ai_root() -> PathBuf {
    std::env::var_os("KORANGAR_AI_ROOT").map_or_else(|| PathBuf::from("."), PathBuf::from)
}

/// 0x825F10 for `custom`: the exe makes `.\AI\USER_AI` and copies the stock script there when the user copy is missing.
fn prepare_script(root: &Path, kind: Kind, custom: bool) -> PathBuf {
    let stock = root.join(kind.script(false).replace('\\', "/"));
    if !custom {
        return stock;
    }
    let user = root.join(kind.script(true).replace('\\', "/"));
    if !user.exists() {
        if let Some(parent) = user.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::copy(&stock, &user);
    }
    user
}

/// The damage line of the actor `source` against `destination` (the 0x08C8 handler 0x7654A0 sets [source+0x250]).
pub fn note_attack(source: u32, destination: u32) {
    with(|shared| shared.targets.insert(source, destination as i32));
}

fn color(red: u8, green: u8, blue: u8) -> MessageColor {
    MessageColor::Rgb { red, green, blue }
}

impl Client {
    fn ai_companion_ids(&self) -> [Option<u32>; 2] {
        let homunculus = self.client_state.follow(client_state().homunculus());
        let mercenary = self.client_state.follow(client_state().mercenary());
        [
            homunculus.present.then_some(homunculus.entity_id),
            mercenary.active.then_some(mercenary.entity_id),
        ]
    }

    fn ai_build_snapshot(&self, ids: [Option<u32>; 2]) -> Option<Snapshot> {
        let own = self.client_state.try_follow(this_entity())?;
        let own_id = own.get_entity_id().0;
        let owner = match own {
            Entity::Player(player) => Vitals {
                hp: player.get_common().health_points as i32,
                sp: player.spell_points as i32,
                max_hp: player.get_common().maximum_health_points as i32,
                max_sp: player.maximum_spell_points as i32,
            },
            Entity::Npc(_) => Vitals::default(),
        };
        let player = {
            let common = own.get_common();
            (i32::from(common.tile_position.x), i32::from(common.tile_position.y))
        };
        // A target outlives the attack but not its attacker: drop the entries of actors that are gone.
        let targets = with(|shared| {
            let entities = self.client_state.follow(client_state().entities());
            let live: Vec<u32> = entities.iter().map(|entity| entity.get_entity_id().0).collect();
            shared.targets.retain(|id, _| live.contains(id));
            shared.targets.clone()
        });
        let actors = self
            .client_state
            .follow(client_state().entities())
            .iter()
            .map(|entity| {
                let common = entity.get_common();
                let id = common.entity_id.0;
                let hidden = common.entity_type == EntityType::Hidden || (common.look.options as u32) & 0x46 != 0;
                Actor {
                    id,
                    job: i32::from(common.job_id.0),
                    x: i32::from(common.tile_position.x),
                    y: i32::from(common.tile_position.y),
                    motion: common.ai_motion(),
                    // [actor+0x250] is 0 until the actor attacks something.
                    target: targets.get(&id).copied().unwrap_or(0),
                    hidden,
                    monster: common.entity_type == EntityType::Monster,
                    // 0x883F00: homunculus, mercenary and elemental bodies (neither NPC, monster nor player to the exe).
                    companion: common.entity_type == EntityType::Other,
                }
            })
            .collect();
        let homunculus = self.client_state.follow(client_state().homunculus());
        let mercenary = self.client_state.follow(client_state().mercenary());
        let rows = |rows: &[crate::features::mercenary::skill_list::SkillRow]| {
            rows.iter().map(|row| SkillInfo { id: i32::from(row.id), range: i32::from(row.range) }).collect()
        };
        let (cell_map, path_map) = (self.map.clone(), self.map.clone());
        Some(Snapshot {
            now_ms: now_ms(),
            own_id,
            homunculus_id: ids[0],
            mercenary_id: ids[1],
            actors,
            owner,
            companion: [
                Vitals {
                    hp: homunculus.health_points as i32,
                    sp: homunculus.spell_points as i32,
                    max_hp: homunculus.maximum_health_points as i32,
                    max_sp: homunculus.maximum_spell_points as i32,
                },
                Vitals {
                    hp: mercenary.health_points as i32,
                    sp: mercenary.spell_points as i32,
                    max_hp: mercenary.maximum_health_points as i32,
                    max_sp: mercenary.maximum_spell_points as i32,
                },
            ],
            attack_range: [i32::from(homunculus.attack_range), i32::from(mercenary.attack_range)],
            // ponytail: the exe's delay fields ([0x1138E2C], [0x1138EDC]) come from attack-motion packets; the attack motion /
            // attack speed of the records stands in for them.
            attack_delay_ms: [u32::from(homunculus.attack_motion), u32::from(mercenary.attack_speed)],
            skills: [rows(&homunculus.skills), rows(&mercenary.skills)],
            trace: self.client_state.follow(client_state().companion_ai()).trace,
            player,
            cell_ok: Rc::new(move |x, y| match (&cell_map, u16::try_from(x), u16::try_from(y)) {
                (Some(map), Ok(x), Ok(y)) => map.is_walkable(TilePosition { x, y }),
                _ => false,
            }),
            // 0x76C1B0: the A* of the client (the same finder the player uses) from the first cell to the second.
            path_ok: Rc::new(move |from, to| {
                let cell = |(x, y): (i32, i32)| Some(TilePosition { x: u16::try_from(x).ok()?, y: u16::try_from(y).ok()? });
                match (&path_map, cell(from), cell(to)) {
                    (Some(map), Some(from), Some(to)) => {
                        crate::world::PathFinder::default().find_walkable_path(map.as_ref(), from, to).is_some()
                    }
                    _ => false,
                }
            }),
        })
    }

    /// Once per frame (`CActor::Process` 0x82A5xx): drops the state of a companion that is gone, loads a missing one and runs
    /// the tick when 140 ms passed.
    pub(crate) fn companion_ai_frame(&mut self) {
        let ids = self.ai_companion_ids();
        let now = Instant::now();
        let mut due = [false; 2];
        with(|shared| {
            for kind in Kind::ALL {
                let runtime = &mut shared.runtime[kind.index()];
                if ids[kind.index()].is_none() {
                    *runtime = Runtime { sent: runtime.sent, log: std::mem::take(&mut runtime.log), ..Runtime::default() };
                    shared.queues.borrow_mut()[kind.index()] = Queues::default();
                    continue;
                }
                let waiting = runtime.last_run.is_some_and(|last| now.duration_since(last) < Duration::from_millis(TICK_INTERVAL_MS));
                let blocked = runtime.host.is_none() && runtime.retry_at.is_some_and(|at| now < at);
                due[kind.index()] = !waiting && !blocked;
            }
        });
        if !due.iter().any(|due| *due) {
            return;
        }
        let Some(snapshot) = self.ai_build_snapshot(ids) else { return };
        let snapshot = Rc::new(snapshot);
        for kind in Kind::ALL {
            let (Some(id), true) = (ids[kind.index()], due[kind.index()]) else { continue };
            let state = self.client_state.follow(client_state().companion_ai());
            let custom = match kind {
                Kind::Homunculus => state.homunculus_custom,
                Kind::Mercenary => state.mercenary_custom,
            };
            let outcome = with(|shared| {
                let runtime = &mut shared.runtime[kind.index()];
                runtime.last_run = Some(now);
                if runtime.host.is_none() {
                    let root = ai_root();
                    let path = prepare_script(&root, kind, custom);
                    let chunk = format!(".\\{}", kind.script(custom));
                    match AiHost::load(kind, &root, &path, &chunk, &snapshot, shared.queues.clone()) {
                        Ok(host) => {
                            runtime.host = Some(host);
                            runtime.script = Some(chunk);
                            runtime.last_error = None;
                        }
                        Err(error) => {
                            runtime.retry_at = Some(now + RETRY_AFTER);
                            runtime.last_error = Some(error.clone());
                            return Some(TickOutcome::Error(format!("AI.lua error: {error}")));
                        }
                    }
                }
                let host = runtime.host.as_ref()?;
                let outcome = host.tick(id, snapshot.clone());
                match &outcome {
                    TickOutcome::Ok(_) => runtime.ticks += 1,
                    TickOutcome::OverBudget => runtime.dropped_ticks += 1,
                    TickOutcome::Error(error) => {
                        // 0x826192: the exe shows the message box, closes the state and loads the script again next frame.
                        runtime.host = None;
                        runtime.retry_at = Some(now + RETRY_AFTER);
                        runtime.last_error = Some(error.clone());
                    }
                }
                Some(outcome)
            });
            match outcome {
                Some(TickOutcome::Ok(actions)) => {
                    for action in actions {
                        self.companion_ai_dispatch(kind, action);
                    }
                }
                Some(TickOutcome::Error(error)) => {
                    // ponytail: the exe shows a message box and blocks; a chat line plus the 5 s retry stands in for it.
                    self.talk_line(error, MessageColor::Error, ChatChannel::System, 0);
                }
                Some(TickOutcome::OverBudget) => {
                    // The exe has no time limit: this guard only stops a runaway script, so it says so once.
                    if with(|shared| shared.runtime[kind.index()].dropped_ticks == 1) {
                        let line = "AI.lua error: the script ran too long, the tick was dropped".to_owned();
                        self.talk_line(line, MessageColor::Error, ChatChannel::System, 0);
                    }
                }
                None => {}
            }
        }
    }

    fn companion_ai_dispatch(&mut self, kind: Kind, action: Action) {
        let (slot, text) = match action {
            Action::Move { id, x, y } => {
                let _ = self
                    .networking_system
                    .request_move_npc(EntityId(id), WorldPosition { x: x as u16, y: y as u16, direction: Direction::North });
                (Some(0), format!("Move {id} {x} {y}"))
            }
            Action::Attack { id, target } => {
                let _ = self.networking_system.homunculus_attack(EntityId(id), EntityId(target));
                (Some(1), format!("Attack {id} {target}"))
            }
            Action::MoveToOwner { id } => {
                let _ = self.networking_system.homunculus_follow(EntityId(id));
                (Some(2), format!("MoveToOwner {id}"))
            }
            Action::SkillObject { id, level, skill, target } => {
                let _ = self.networking_system.cast_skill(SkillId(skill as u16), SkillLevel(level as u16), EntityId(target));
                (Some(3), format!("SkillObject {id} {level} {skill} {target}"))
            }
            Action::SkillGround { id, level, skill, x, y } => {
                let _ = self
                    .networking_system
                    .cast_ground_skill(SkillId(skill as u16), SkillLevel(level as u16), TilePosition { x: x as u16, y: y as u16 });
                (Some(3), format!("SkillGround {id} {level} {skill} {x} {y}"))
            }
            Action::Chat(text) => {
                self.talk_line(text.clone(), color(255, 255, 0), ChatChannel::System, 0);
                (None, format!("TraceValue {text}"))
            }
            Action::TraceAi(text) => {
                write_trace_line(&text);
                (None, format!("TraceAI {text}"))
            }
        };
        with(|shared| {
            let runtime = &mut shared.runtime[kind.index()];
            if let Some(slot) = slot {
                runtime.sent[slot] += 1;
            }
            if runtime.log.len() >= LOG_LENGTH {
                runtime.log.pop_front();
            }
            runtime.log.push_back(text);
        });
    }

    /// `/hoai` (0x77F43F), `/merai` (0x77F489), `/traceai` (0x77F30E) and the Korean aliases; lines in colour 0x64FFFF.
    pub(crate) fn companion_ai_chat_command(&mut self, text: &str) -> bool {
        let Some(command) = text.split_whitespace().next() else { return false };
        // "/\u{d638}\u{bb38}\u{c9c0}\u{b2a5}" and "/\u{c6a9}\u{bcd1}\u{c9c0}\u{b2a5}" are the Korean aliases (EUC-KR c8a3b9aec1f6b4c9, bfebbab4c1f6b4c9).
        let (which, on, off) = match command {
            "/hoai" | "/\u{d638}\u{bb38}\u{c9c0}\u{b2a5}" => (0, 0x3FF, 0x400),
            "/merai" | "/\u{c6a9}\u{bcd1}\u{c9c0}\u{b2a5}" => (1, 0x4F9, 0x4FA),
            "/traceai" => (2, 0x3BC, 0x3BD),
            _ => return false,
        };
        let state = self.client_state.follow_mut(client_state().companion_ai());
        let flag = match which {
            0 => &mut state.homunculus_custom,
            1 => &mut state.mercenary_custom,
            _ => &mut state.trace,
        };
        *flag = !*flag;
        let value = *flag;
        if which == 2 && value {
            // 0x827C00 opens TraceAI.txt with the truncate flag when the trace is switched on (open mode 0x1001).
            let _ = std::fs::File::create(trace_path());
        }
        let line = self.msg_text(if value { on } else { off });
        self.talk_line(line, color(255, 255, 100), ChatChannel::System, 0);
        true
    }

    /// Alt + right click (mouse handler 0x77A640..): a ground click queues MOVE_CMD, a click on a monster ATTACK_OBJECT_CMD
    /// (the second click on the same one commits it); Shift puts it into the reserve queue.
    pub(crate) fn companion_ai_alt_click(&mut self, entity: Option<u32>, tile: Option<(u16, u16)>) -> bool {
        if !self.input_system.alt_down() {
            return false;
        }
        let ids = self.ai_companion_ids();
        if ids.iter().all(Option::is_none) {
            return false;
        }
        let reserve = self.input_system.shift_down();
        let command = match (entity, tile) {
            (Some(target), _) => {
                let monster = self
                    .client_state
                    .follow(client_state().entities())
                    .iter()
                    .any(|entity| entity.get_entity_id().0 == target && entity.get_entity_type() == EntityType::Monster);
                if !monster {
                    return false;
                }
                let commit = with(|shared| {
                    let commit = reserve || shared.pending_attack == Some(target);
                    shared.pending_attack = if commit { None } else { Some(target) };
                    commit
                });
                if !commit {
                    return true;
                }
                Command { kind: 3, target: target as i32, ..Command::default() }
            }
            (None, Some((x, y))) => Command { kind: 1, x: i32::from(x), y: i32::from(y), ..Command::default() },
            _ => return false,
        };
        self.companion_ai_push_command(None, command, reserve);
        true
    }

    /// Writes a command into the queue of one companion (or all present ones): `SetMsg` (+0xCC) / `SetResMsg` (+0xD4).
    pub(crate) fn companion_ai_push_command(&mut self, only: Option<Kind>, command: Command, reserve: bool) -> usize {
        let ids = self.ai_companion_ids();
        with(|shared| {
            let mut pushed = 0;
            for kind in Kind::ALL {
                if ids[kind.index()].is_none() || only.is_some_and(|only| only != kind) {
                    continue;
                }
                if shared.runtime[kind.index()].host.is_some() {
                    let mut queues = shared.queues.borrow_mut();
                    let queue = &mut queues[kind.index()];
                    *(if reserve { &mut queue.res } else { &mut queue.msg }) = command;
                    pushed += 1;
                }
            }
            pushed
        })
    }

    /// The targeted skill click of the homunculus / mercenary window (0x77B3B5 / 0x77B5A9): with the AI loaded the exe does not
    /// cast, it writes SKILL_OBJECT_CMD (type 7: level, skill, target) into the queue of the companion and the script casts.
    /// Returns false when nothing was queued (the exe does nothing then).
    pub(crate) fn companion_ai_skill_object(&mut self, kind: Kind, skill: u16, level: u16, target: u32) -> bool {
        let command = Command { kind: 7, level: i32::from(level), skill: i32::from(skill), target: target as i32, ..Command::default() };
        self.companion_ai_push_command(Some(kind), command, false) > 0
    }

    /// The ground click of a mercenary skill (0x77A8CA..0x77A958): with the AI loaded and the mercenary standing, moving or
    /// hurt (motion 0 / 1 / 4) the exe writes SKILL_AREA_CMD (type 8: x, y, level, skill) into its queue; the only producer of
    /// type 8 is this mercenary branch. Returns false when the click is not consumed.
    pub(crate) fn companion_ai_skill_area(&mut self, kind: Kind, skill: u16, level: u16, tile: (u16, u16)) -> bool {
        if kind != Kind::Mercenary {
            return false;
        }
        let ids = self.ai_companion_ids();
        let Some(id) = ids[kind.index()] else { return false };
        let motion = self
            .client_state
            .follow(client_state().entities())
            .iter()
            .find(|entity| entity.get_entity_id().0 == id)
            .map(|entity| entity.get_common().ai_motion());
        if !matches!(motion, Some(0 | 1 | 4)) {
            return false;
        }
        let command = Command {
            kind: 8,
            x: i32::from(tile.0),
            y: i32::from(tile.1),
            level: i32::from(level),
            skill: i32::from(skill),
            ..Command::default()
        };
        self.companion_ai_push_command(Some(kind), command, false) > 0
    }

    /// Drops the Lua state of one companion so that the next tick loads the script again (what an error does in the exe).
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub(crate) fn companion_ai_reload(&mut self, kind: Kind) {
        with(|shared| {
            let runtime = &mut shared.runtime[kind.index()];
            runtime.host = None;
            runtime.last_run = None;
            runtime.retry_at = None;
        });
    }

    #[cfg(feature = "mcp")]
    pub(crate) fn companion_ai_json(&self) -> Value {
        let state = self.client_state.follow(client_state().companion_ai());
        let (homunculus_custom, mercenary_custom, trace) = (state.homunculus_custom, state.mercenary_custom, state.trace);
        let kinds: Vec<Value> = with(|shared| {
            Kind::ALL
                .iter()
                .map(|kind| {
                    let runtime = &shared.runtime[kind.index()];
                    json!({
                        "kind": kind.name(),
                        "loaded": runtime.host.is_some(),
                        "script": runtime.script,
                        "last_error": runtime.last_error,
                        "ticks": runtime.ticks,
                        "dropped_ticks": runtime.dropped_ticks,
                        "sent": { "move": runtime.sent[0], "attack": runtime.sent[1], "follow": runtime.sent[2], "skill": runtime.sent[3] },
                        "log": runtime.log.iter().collect::<Vec<_>>(),
                    })
                })
                .collect()
        });
        let root = std::fs::canonicalize(ai_root()).unwrap_or_else(|_| ai_root()).display().to_string();
        json!({
            "ai_root": root.trim_start_matches(r"\\?\"),
            "homunculus_custom": homunculus_custom,
            "mercenary_custom": mercenary_custom,
            "trace": trace,
            "companions": kinds,
            "api": super::host::API.iter().map(|api| api.name).collect::<Vec<_>>(),
            "v_ids": super::host::V_TABLE.iter().map(|entry| json!({ "id": entry.id, "name": entry.name })).collect::<Vec<_>>(),
            "messages": super::host::MSG_TABLE.iter().map(|entry| json!({ "id": entry.id, "name": entry.name })).collect::<Vec<_>>(),
        })
    }
}

fn trace_path() -> PathBuf {
    ai_root().join("TraceAI.txt")
}

/// 0x827C00: `<AI root>\TraceAI.txt`, a line `d/m/y - h:m:s` then the text.
fn write_trace_line(text: &str) {
    use chrono::{Datelike, Local, Timelike};
    use std::io::Write;
    let now = Local::now();
    let stamp = format!("{}/{}/{} - {}:{}:{}", now.day(), now.month(), now.year(), now.hour(), now.minute(), now.second());
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(trace_path()) {
        let _ = write!(file, "{stamp}\r\n{text}\r\n");
    }
}
