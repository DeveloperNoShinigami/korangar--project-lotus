//! MCP tool for the quest windows (`kg_quest`) and the main-thread side of its operations. Every action queues the
//! input event of the matching window control.

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::quest::data;
use crate::features::quest::windows::{self, Bar, Laid, RECOMMENDED_BOXES, box_range, lay_out};
use crate::features::quest::tipbox::TipboxInput;
use crate::features::quest::{QuestInput, QuestStatePathExt, ROWS, hunt_text};
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// Operations of the quest tool that run on the main thread.
#[derive(Debug)]
pub enum QuestOp {
    State,
    Input(QuestInput),
    /// The small window's menu of a quest (as a right button release on its title).
    Menu { quest_id: u32 },
    /// Reads the two save files again (the load of the first quest packet / window open, 0x921655).
    LoadSaves,
    /// Test scaffolding: a quest record of the OngoingQuestInfoList data that the server's quest db lacks (active,
    /// no objectives), as an add packet would make it; `remove` takes it out again.
    DebugRecord { quest_id: u32, remove: bool },
}

const DESCRIPTION: &str = "The quest list through the original windows. action: state (default) | toggle (Alt+U) | open (the new \
                           quest button) | close | tab (tab 0..3: Active, New Quests, Pending, Cooldown) | press / check / lock (row \
                           0..8 of the shown page: select + detail, the small window check, the eye) | show (the Show Quest box) | \
                           scroll (delta rows; bar list, detail or box0..box2 (the New Quest boxes, px)) | detail (quest_id, recommended) | detail_close | menu (quest_id: \
                           the small window's menu) | menu_info | menu_delete | active / inactive (quest_id: 0x02B6 show or hide) | load_saves (read the SaveData lists again) | link (tag, info: a text box link click, msg 0x62) | debug_add / debug_remove (quest_id: a client-side record for data the server lacks; tests only) | tipbox_open (tip_id) | tipbox_page (direction next / prev) | tipbox_search (text) | tipbox_close | url_hook (debug: from now on URL link opens are recorded in url_opens instead of reaching the OS). \
                           Returns the quest state.";

fn schema() -> Value {
    json!({ "type": "object", "properties": {
        "action": { "type": "string", "enum": ["state", "toggle", "open", "close", "tab", "press", "check", "lock", "show", "scroll", "detail", "detail_close", "menu", "menu_info", "menu_delete", "active", "inactive", "load_saves", "link", "debug_add", "debug_remove", "tipbox_open", "tipbox_page", "tipbox_search", "tipbox_close", "url_hook"] },
        "tip_id": { "type": "integer" },
        "direction": { "type": "string", "enum": ["next", "prev"] },
        "text": { "type": "string" },
        "tag": { "type": "string" },
        "info": { "type": "string" },
        "tab": { "type": "integer" },
        "row": { "type": "integer" },
        "delta": { "type": "integer" },
        "bar": { "type": "string", "enum": ["list", "detail", "box0", "box1", "box2"] },
        "quest_id": { "type": "integer" },
        "recommended": { "type": "boolean" }
    }})
}

/// `kg_quests` is an alias of `kg_quest`.
pub const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "kg_quest",
        title: "Quest windows",
        description: DESCRIPTION,
        read_only: false,
        schema,
    },
    ToolSpec {
        name: "kg_quests",
        title: "Quest windows",
        description: DESCRIPTION,
        read_only: false,
        schema,
    },
];
pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    if name != "kg_quest" && name != "kg_quests" {
        return None;
    }
    Some((|| {
        let row = || -> Result<usize, String> { Ok(args.int("row")?.ok_or("needs row")?.clamp(0, ROWS as i64 - 1) as usize) };
        let quest_id = || -> Result<u32, String> { Ok(args.int("quest_id")?.ok_or("needs quest_id")? as u32) };
        let input = |input| QuestOp::Input(input);
        let op = match args.string("action").as_deref().unwrap_or("state") {
            "state" => QuestOp::State,
            "toggle" => input(QuestInput::Toggle),
            "open" => input(QuestInput::Open),
            "close" => input(QuestInput::Close),
            "tab" => input(QuestInput::Tab(args.int("tab")?.ok_or("tab needs tab")?.clamp(0, 3) as usize)),
            "press" => input(QuestInput::Press(row()?)),
            "check" => input(QuestInput::Check(row()?)),
            "lock" => input(QuestInput::Lock(row()?)),
            "show" => input(QuestInput::ShowTracker),
            "scroll" => input(QuestInput::Scroll {
                bar: match args.string("bar").as_deref() {
                    Some("detail") => Bar::Detail,
                    Some("box0") => Bar::Box(0),
                    Some("box1") => Bar::Box(1),
                    Some("box2") => Bar::Box(2),
                    _ => Bar::List,
                },
                delta: args.int("delta")?.unwrap_or(1) as isize,
            }),
            "detail" => input(QuestInput::Detail {
                quest_id: quest_id()?,
                recommended: args.bool("recommended", false),
            }),
            "detail_close" => input(QuestInput::DetailClose),
            "menu" => QuestOp::Menu { quest_id: quest_id()? },
            "menu_info" => input(QuestInput::MenuInfo),
            "menu_delete" => input(QuestInput::MenuDelete),
            "load_saves" => QuestOp::LoadSaves,
            "link" => input(QuestInput::Link {
                tag: args.string("tag").ok_or("link needs tag")?,
                info: args.string("info").unwrap_or_default(),
            }),
            "debug_add" => QuestOp::DebugRecord { quest_id: quest_id()?, remove: false },
            "debug_remove" => QuestOp::DebugRecord { quest_id: quest_id()?, remove: true },
            "tipbox_open" => input(QuestInput::Tipbox(TipboxInput::Open(args.int("tip_id")?.ok_or("tipbox_open needs tip_id")? as u32))),
            "tipbox_page" => input(QuestInput::Tipbox(match args.string("direction").as_deref() {
                Some("prev") => TipboxInput::Prev,
                _ => TipboxInput::Next,
            })),
            "tipbox_search" => input(QuestInput::Tipbox(TipboxInput::SearchText(args.string("text").ok_or("tipbox_search needs text")?))),
            "tipbox_close" => input(QuestInput::Tipbox(TipboxInput::Close)),
            "url_hook" => {
                *crate::features::quest::URL_HOOK.lock().unwrap() = Some(Vec::new());
                QuestOp::State
            }
            "active" => input(QuestInput::SetActive { quest_id: quest_id()?, active: true }),
            "inactive" => input(QuestInput::SetActive { quest_id: quest_id()?, active: false }),
            other => return Err(format!("Unknown action '{other}'.")),
        };
        call_json(context, Op::Quest(op)).map(ToolResult::json)
    })())
}

/// A laid out text box at window (`x`, `y`) scrolled by `scroll` (clamped to its range, 0xAF6FC0).
fn box_json(index: usize, (x, y, width, height): (f32, f32, f32, f32), laid: &Laid, scroll: usize) -> Value {
    let scroll = scroll.min(box_range(laid.height, height));
    json!({
        "index": index, "x": x, "y": y, "width": width, "height": height, "content": laid.height, "scroll": scroll,
        "bar": box_range(laid.height, height) > 0,
        "children": laid.children.iter().map(|child| json!({
            "text": child.text, "link": child.link, "color": format!("{:?}", child.color),
            "x": x + child.x, "y": y + child.y - scroll as f32, "width": child.width, "height": child.height,
        })).collect::<Vec<_>>(),
    })
}

impl Client {
    /// The quest list and what the windows show.
    pub(crate) fn mcp_quest_json(&self) -> Value {
        let quest = self.client_state.follow(client_state().quest());
        let texts = data::loaded();
        let complete = self.msg_text(2030);
        let lists = self.quest_lists();
        let title = |id: u32, recommended: bool| -> (String, String) {
            texts
                .and_then(|texts| match recommended {
                    true => texts.recommended.get(&id).map(|info| (info.title.clone(), info.summary.clone())),
                    false => texts.ongoing.get(&id).map(|info| (info.title.clone(), info.summary.clone())),
                })
                .unwrap_or_default()
        };
        let quests: Vec<Value> = quest
            .quests
            .values()
            .map(|record| {
                let (title, summary) = title(record.quest_id, false);
                json!({
                    "quest_id": record.quest_id,
                    "title": title,
                    "summary": summary,
                    "active": record.active,
                    "simple_view": record.simple_view,
                    "deadline": record.deadline,
                    "objectives": record.objectives.iter().map(|objective| json!({
                        "hunt_id": objective.hunt_id, "mob_id": objective.mob_id, "name": objective.name,
                        "objective_type": objective.objective_type, "condition": objective.condition,
                        "count": objective.count, "total": objective.total, "text": hunt_text(objective, &complete),
                    })).collect::<Vec<_>>(),
                })
            })
            .collect();
        let list = &lists[quest.tab];
        let rows: Vec<Value> = (0..ROWS)
            .filter_map(|row| list.get(quest.scroll + row).map(|entry| (row, *entry)))
            .map(|(row, (id, recommended))| {
                let (title, summary) = title(id, recommended);
                let record = quest.quests.get(&id);
                json!({
                    "row": row, "quest_id": id, "recommended": recommended, "title": title, "summary": summary,
                    "selected": quest.scroll + row == quest.selected,
                    "eye": match recommended {
                        true => quest.recommended.get(&id).copied(),
                        false => record.map(|record| record.active),
                    },
                    "check": record.map(|record| record.simple_view),
                })
            })
            .collect();
        let tracker: Vec<u32> = quest.quests.values().filter(|record| record.active && record.simple_view).map(|record| record.quest_id).collect();
        json!({
            "window_open": self.interface.is_window_with_class_open(WindowClass::Quest),
            "detail_open": self.interface.is_window_with_class_open(WindowClass::QuestDetail),
            "tracker_open": self.interface.is_window_with_class_open(WindowClass::QuestDisplay),
            "notify_open": self.interface.is_window_with_class_open(WindowClass::QuestNotify),
            "menu_open": self.interface.is_window_with_class_open(WindowClass::PartyMenu) && quest.menu_quest.is_some(),
            "tab": quest.tab,
            "scroll": quest.scroll,
            "selected": quest.selected,
            "pressed": quest.pressed,
            "show_quest": !quest.tracker_hidden,
            "tab_counts": lists.iter().map(Vec::len).collect::<Vec<_>>(),
            "rows": rows,
            "quests": quests,
            "recommended_hidden": quest.recommended.iter().filter(|(_, shown)| !**shown).map(|(id, _)| *id).collect::<Vec<_>>(),
            "tracker_quests": tracker,
            // The NPC navigation target of the detail (0xAC4B30 hands it to the navigation of w3-r25-minimap).
            "detail": quest.detail.map(|(id, recommended)| {
                let navi = texts.and_then(|texts| match recommended {
                    true => texts.recommended.get(&id).map(|info| (info.npc_navi.clone(), info.npc_x, info.npc_y)),
                    false => texts.ongoing.get(&id).map(|info| (info.npc_navi.clone(), info.npc_x, info.npc_y)),
                });
                // The text boxes as laid out (window points of the detail): the three New Quest boxes (0..2) or the
                // description (3) at content y 30 of the view at (0, 62).
                let top = 62.0 - quest.detail_scroll as f32;
                let boxes: Vec<Value> = texts
                    .map(|texts| match recommended {
                        true => texts
                            .recommended
                            .get(&id)
                            .map(|info| {
                                RECOMMENDED_BOXES
                                    .iter()
                                    .zip(info.info.iter())
                                    .enumerate()
                                    .map(|(index, (((x, y, width, height), style), lines))| {
                                        let laid = lay_out(lines, *width, *style);
                                        box_json(index, (*x, top + y, *width, *height), &laid, quest.box_scroll[index])
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                        false => texts
                            .ongoing
                            .get(&id)
                            .map(|info| {
                                let laid = lay_out(&info.description, 290.0, windows::DESCRIPTION_BOX);
                                let height = if info.description.is_empty() { windows::DESCRIPTION_GAP } else { laid.height };
                                vec![box_json(3, (32.0, top + 30.0, 290.0, height), &laid, 0)]
                            })
                            .unwrap_or_default(),
                    })
                    .unwrap_or_default();
                let links: Vec<Value> = boxes
                    .iter()
                    .flat_map(|value| value["children"].as_array().cloned().unwrap_or_default())
                    .filter(|child| !child["link"].is_null())
                    .map(|child| json!({
                        "tag": child["link"][0], "info": child["link"][1], "text": child["text"],
                        "x": child["x"], "y": child["y"], "width": child["width"], "height": child["height"],
                    }))
                    .collect();
                json!({
                    "quest_id": id, "recommended": recommended, "scroll": quest.detail_scroll, "npc_navi": navi, "links": links,
                    "boxes": boxes,
                    "content_height": windows::detail_height(),
                    // The NPC view: its Create size (placement), its OnDraw size (drawn and hit) and the layers kept.
                    "npc_size": quest.npc.as_ref().map(|npc| npc.size),
                    "npc_create": quest.npc.as_ref().map(|npc| npc.create),
                    "npc_layers": quest.npc.as_ref().map(|npc| npc.actions.actions[0].motions[0].sprite_clips.len()),
                    "npc_cursor": windows::npc_cursor(),
                })
            }),
            "link": quest.link,
            "hidden_simple": quest.hidden_simple,
            "auto_detail_pending": crate::features::quest::auto_detail_pending(),
            "texts_loaded": texts.is_some(),
            "text_counts": texts.map(|texts| [texts.ongoing.len(), texts.recommended.len()]),
            "tipbox": self.mcp_tipbox_json(),
            "url_opens": crate::features::quest::URL_HOOK.lock().unwrap().clone(),
        })
    }

    pub(crate) fn mcp_quest_op(&mut self, op: QuestOp) -> Result<Value, String> {
        let input = match op {
            QuestOp::State => return Ok(self.mcp_quest_json()),
            QuestOp::Input(input) => input,
            QuestOp::DebugRecord { quest_id, remove } => {
                let quests = self.client_state.follow_mut(client_state().quest().quests());
                match remove {
                    true => {
                        quests.remove(&quest_id);
                    }
                    false => {
                        quests.insert(quest_id, crate::features::quest::QuestRecord {
                            quest_id,
                            active: true,
                            simple_view: false,
                            ..Default::default()
                        });
                    }
                }
                return Ok(self.mcp_quest_json());
            }
            QuestOp::LoadSaves => {
                self.client_state.follow_mut(client_state().quest()).saves_loaded = false;
                self.quest_load_saves();
                return Ok(self.mcp_quest_json());
            }
            QuestOp::Menu { quest_id } => {
                if !self.client_state.follow(client_state().quest().quests()).contains_key(&quest_id) {
                    return Err(format!("No quest {quest_id}."));
                }
                let (width, _) = self.quest_screen();
                QuestInput::TrackerMenu { quest_id, left: width - 320.0 + 1.0, top: 151.0 }
            }
        };
        self.input_event_buffer.push(InputEvent::Quest(input));
        Ok(json!({ "queued": true, "quest": self.mcp_quest_json() }))
    }
}
