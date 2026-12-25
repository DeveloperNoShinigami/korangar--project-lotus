//! MCP tools of the achievement slice: `kg_achievements`, `kg_title`, `kg_ranking`, and the main-thread side of them.

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::achievements::{AchievementsInput, data};
use crate::features::item_name::ItemNameStatePathExt;
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// Operations of the achievement tools that run on the main thread.
#[derive(Debug)]
pub enum AchievementsOp {
    /// `kg_achievements`: the store; with an id, that record and its table row.
    State { id: Option<u32> },
    /// `kg_achievements` op window / tab / select / reward.
    Window,
    Tab(usize),
    /// The Complete (0) / Incomplete (1) radio button of the upper bar.
    Radio(u8),
    /// The title line the name card drew in the last second (hover the own character first).
    Card,
    /// Another player's title as the 0x0A30 answer stores it (account id, title id): the own character is no hover target.
    PeerTitle(u32, u32),
    Select(u32),
    Reward(u32),
    /// `kg_title`: the owned titles and the worn one; `set` wears a title (0 takes it off).
    Title { set: Option<u32> },
    /// `kg_ranking`: ask for a ranking, or read the last one.
    Ranking { kind: u16, request: bool },
}

pub const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "kg_achievements",
        title: "Achievements",
        description: "Achievement list: op state (default: score, level, exp, counts, the records; with id one record and its table row), \
                      window (toggle the window like the tray button), tab (tab 0..6), select (id), radio (radio 0|1), reward (id: 0x0A25 for a completed record), card (the title line the name card drew under the mouse), peer (id = account, title: store another player's title like the 0x0A30 answer); state also lists the shown rows (`listed`) and the notice.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "op": { "type": "string", "enum": ["state", "window", "tab", "select", "radio", "reward", "card", "peer"] }, "radio": { "type": "integer" }, "title": { "type": "integer" },
                "id": { "type": "integer" }, "tab": { "type": "integer" }, "completed_only": { "type": "boolean" } } })
        },
    },
    ToolSpec {
        name: "kg_title",
        title: "Title",
        description: "Titles: without `set` the owned titles (reward titles of rewarded achievements) and the worn one; set=<id> sends \
                      0x0A2E to wear a title, set=0 takes it off.",
        read_only: false,
        schema: || json!({ "type": "object", "properties": { "set": { "type": "integer" } } }),
    },
    ToolSpec {
        name: "kg_ranking",
        title: "Ranking",
        description: "Top-10 ranking: kind blacksmith | alchemist | taekwon | killer sends 0x097C and returns the last list received \
                      (call again, or use op state, once the 0x0AF6 answer is in).",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "kind": { "type": "string", "enum": ["blacksmith", "alchemist", "taekwon", "killer"] },
                "op": { "type": "string", "enum": ["request", "state"] } }, "required": ["kind"] })
        },
    },
];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    let op = match name {
        "kg_achievements" => {
            let id = match args.int("id") {
                Ok(id) => id.and_then(|id| u32::try_from(id).ok()),
                Err(error) => return Some(Err(error)),
            };
            let need_id = |id: Option<u32>| id.ok_or_else(|| "Missing required argument 'id'.".to_owned());
            match args.string("op").as_deref().unwrap_or("state") {
                "state" => AchievementsOp::State { id },
                "window" => AchievementsOp::Window,
                "tab" => match args.int("tab") {
                    Ok(Some(tab)) => AchievementsOp::Tab(tab.clamp(0, 6) as usize),
                    Ok(None) => return Some(Err("Missing required argument 'tab'.".to_owned())),
                    Err(error) => return Some(Err(error)),
                },
                "radio" => match args.int("radio") {
                    Ok(Some(radio)) => AchievementsOp::Radio(radio.clamp(0, 1) as u8),
                    Ok(None) => return Some(Err("Missing required argument 'radio'.".to_owned())),
                    Err(error) => return Some(Err(error)),
                },
                "card" => AchievementsOp::Card,
                "peer" => match (need_id(id), args.int("title")) {
                    (Ok(account), Ok(Some(title))) => AchievementsOp::PeerTitle(account, title.max(0) as u32),
                    (Err(error), _) | (_, Err(error)) => return Some(Err(error)),
                    (_, Ok(None)) => return Some(Err("Missing required argument 'title'.".to_owned())),
                },
                "select" => match need_id(id) {
                    Ok(id) => AchievementsOp::Select(id),
                    Err(error) => return Some(Err(error)),
                },
                "reward" => match need_id(id) {
                    Ok(id) => AchievementsOp::Reward(id),
                    Err(error) => return Some(Err(error)),
                },
                other => return Some(Err(format!("unknown op {other}"))),
            }
        }
        "kg_title" => match args.int("set") {
            Ok(set) => AchievementsOp::Title { set: set.and_then(|set| u32::try_from(set).ok()) },
            Err(error) => return Some(Err(error)),
        },
        "kg_ranking" => {
            let kind = match args.required_string("kind") {
                Ok(kind) => match kind.to_lowercase().as_str() {
                    "blacksmith" | "0" => 0,
                    "alchemist" | "1" => 1,
                    "taekwon" | "2" => 2,
                    "killer" | "3" => 3,
                    other => return Some(Err(format!("unknown ranking kind {other}"))),
                },
                Err(error) => return Some(Err(error)),
            };
            AchievementsOp::Ranking { kind, request: args.string("op").as_deref() != Some("state") }
        }
        _ => return None,
    };
    Some(call_json(context, Op::Achievements(op)).map(ToolResult::json))
}

impl Client {
    pub(crate) fn mcp_achievements_op(&mut self, op: AchievementsOp) -> Result<Value, String> {
        let table = data::data(&self.game_file_loader);
        match op {
            AchievementsOp::State { id } => {
                let state = self.client_state.follow(client_state().achievements());
                let record = |record: &crate::features::achievements::state::Record| {
                    let info = table.info(record.id);
                    json!({
                        "id": record.id, "completed": record.completed, "rewarded": record.rewarded,
                        "counts": record.counts, "completed_at": record.completed_at,
                        "title": info.map(|info| info.title.as_str()), "major": info.map(|info| info.major), "minor": info.map(|info| info.minor),
                        "score": info.map(|info| info.score),
                        "reward": info.map(|info| json!({ "item": info.reward_item, "title": info.reward_title, "buff": info.reward_buff })),
                    })
                };
                if let Some(id) = id {
                    return Ok(json!({ "record": state.record(id).map(record), "known": table.info(id).is_some() }));
                }
                let records: Vec<Value> = state.records.iter().map(record).collect();
                Ok(json!({
                    "loaded": state.loaded, "score": state.score, "level": state.level, "exp": state.exp,
                    "exp_to_next": state.exp_to_next, "total": table.achievements.len(),
                    "completed": state.records.iter().filter(|record| record.completed).count(),
                    "tab": state.tab, "minor": state.minor, "selected": state.selected, "waiting": state.waiting, "radio": state.radio,
                    "listed": state.listed(table).iter().map(|info| info.id).collect::<Vec<_>>(),
                    "notice": state.notice.as_ref().map(|(text, _)| text.as_str()),
                    "own_title": state.own_title, "titles": state.titles,
                    "window_open": self.interface.is_window_with_class_open(WindowClass::Achievement),
                    "records": records,
                }))
            }
            AchievementsOp::Window => self.queue_achievements(AchievementsInput::ToggleWindow, "window"),
            AchievementsOp::Tab(tab) => self.queue_achievements(AchievementsInput::Tab(tab), "tab"),
            AchievementsOp::Radio(radio) => self.queue_achievements(AchievementsInput::Radio(radio), "radio"),
            AchievementsOp::Card => Ok(json!({ "card_title": crate::features::achievements::card_title() })),
            AchievementsOp::PeerTitle(account, title) => {
                self.client_state.follow_mut(client_state().achievements()).set_player_title(account, title);
                Ok(json!({ "peer": account, "title": title }))
            }
            AchievementsOp::Select(id) => self.queue_achievements(AchievementsInput::Select(id), "select"),
            AchievementsOp::Reward(id) => self.queue_achievements(AchievementsInput::Reward(id), "reward"),
            AchievementsOp::Title { set } => {
                if let Some(set) = set {
                    return self.queue_achievements(AchievementsInput::WearTitle(set), "title");
                }
                let state = self.client_state.follow(client_state().achievements());
                let titles: Vec<Value> = state
                    .titles
                    .iter()
                    .map(|id| json!({ "id": id, "name": table.title(*id) }))
                    .collect();
                Ok(json!({ "own_title": state.own_title, "own_title_name": table.title(state.own_title), "titles": titles }))
            }
            AchievementsOp::Ranking { kind, request } => {
                if request {
                    self.mcp_require_in_game()?;
                    self.input_event_buffer.push(InputEvent::Achievements(AchievementsInput::Rank(kind)));
                }
                let ranking = self.client_state.follow(client_state().achievements()).rankings.iter().find(|ranking| ranking.kind == kind).cloned();
                let names = &self.client_state.follow(client_state().item_name().sources()).creators;
                Ok(match ranking {
                    Some(ranking) => json!({
                        "kind": kind, "requested": request, "own_points": ranking.own_points,
                        "entries": ranking.entries.iter().enumerate().map(|(index, (character_id, points))| json!({
                            "rank": index + 1, "character_id": character_id, "name": names.get(character_id), "points": points })).collect::<Vec<_>>(),
                    }),
                    None => json!({ "kind": kind, "requested": request, "entries": null }),
                })
            }
        }
    }

    fn queue_achievements(&mut self, input: AchievementsInput, what: &str) -> Result<Value, String> {
        self.mcp_require_in_game()?;
        self.input_event_buffer.push(InputEvent::Achievements(input));
        Ok(json!({ "queued": what }))
    }
}