//! Network events of the quest list (kro_c1.exe dispatcher 0x7A0570, table 0x7AAB40).

use korangar_networking::{MessageColor, QuestData, QuestEvent};
use ragnarok_packets::ClientTick;

use super::data::{self, parse_save_list};
use super::state::{Objective, QuestRecord};
use super::windows::QuestNotifyWindow;
use super::{QuestStatePathExt, condition_name, deadline, objective_name};
use crate::Client;
use crate::features::chat::ChatChannel;
use crate::graphics::ScreenPosition;
use crate::interface::windows::WindowClass;
use crate::settings::InterfaceSettingsPathExt;
use crate::state::{ClientStatePathExt, client_state};

/// The quest lines go to the chat in COLORREF 0xFFFF (yellow), category 0x12.
const YELLOW: MessageColor = MessageColor::Rgb { red: 255, green: 255, blue: 0 };
/// `SaveData\OngoingSimpleViewList.lua` (0x921130) and `SaveData\RecommendedActiveList.lua` (0x921540).
pub(super) const SIMPLE_VIEW_FILE: &str = "client/SaveData/OngoingSimpleViewList.lua";
pub(super) const RECOMMENDED_FILE: &str = "client/SaveData/RecommendedActiveList.lua";

/// Reports an MCP event (dev build only).
macro_rules! quest_event {
    ($client:expr, $name:expr, ($($json:tt)+)) => {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = $client.mcp.as_ref() {
            mcp.push_event($name, serde_json::json!($($json)+));
        }
    };
}
pub(super) use quest_event;

impl Client {
    /// The title of a quest (`QuestInfoList[id].Title`), empty when the data has none.
    pub(super) fn quest_title(&self, quest_id: u32) -> String {
        data::texts(&self.game_file_loader)
            .ongoing
            .get(&quest_id)
            .map(|info| info.title.clone())
            .unwrap_or_default()
    }

    /// Reads the two save files and the recommended list once (the manager loads them before the first quest or the
    /// first open of the quest window, whichever comes first).
    pub(crate) fn quest_load_saves(&mut self) {
        if *self.client_state.follow(client_state().quest().saves_loaded()) {
            return;
        }
        let texts = data::texts(&self.game_file_loader);
        let read = |file: &str| std::fs::read_to_string(file).map(|text| parse_save_list(&text)).unwrap_or_default();
        let (hidden_simple, hidden_recommended) = (read(SIMPLE_VIEW_FILE), read(RECOMMENDED_FILE));
        let quest = self.client_state.follow_mut(client_state().quest());
        quest.saves_loaded = true;
        quest.hidden_simple = hidden_simple;
        // 0x921655: byte 0 defaults to 1 (shown); the saved ids are the hidden ones.
        quest.recommended = texts
            .recommended
            .keys()
            .map(|id| (*id, !hidden_recommended.contains(id)))
            .collect();
    }

    /// One record of 0x7F9160 / 0x7B5EB0 / 0x7F95E0 / 0x7B5BC0 (add 0x920100: `simpleView` 0 for a cool time quest or a
    /// saved id).
    fn quest_record(&self, quest: QuestData, hidden_simple: &[u32]) -> QuestRecord {
        let cool_time = data::texts(&self.game_file_loader).ongoing.get(&quest.quest_id).is_some_and(|info| info.cool_time);
        let objectives = quest
            .objectives
            .into_iter()
            .take(3)
            .map(|objective| Objective {
                hunt_id: objective.hunt_id,
                objective_type: objective.objective_type,
                mob_id: objective.mob_id,
                minimum_level: objective.minimum_level,
                maximum_level: objective.maximum_level,
                count: objective.count,
                total: objective.total,
                name: objective_name(
                    objective.mob_id,
                    &objective.mob_name,
                    || self.quest_mob_name(objective.mob_id, &objective.mob_name),
                    |id| self.msg_text(id),
                    crate::interface::skin::strings::map_table_name,
                ),
                condition: condition_name(objective.objective_type, objective.minimum_level, objective.maximum_level, |id| {
                    self.msg_text(id)
                }),
            })
            .collect();
        QuestRecord {
            quest_id: quest.quest_id,
            active: quest.active,
            simple_view: !cool_time && !hidden_simple.contains(&quest.quest_id),
            deadline: deadline(quest.expire_time),
            objectives,
        }
    }

    /// The client's monster name (0x853FB0); the packet name when the client has none.
    fn quest_mob_name(&self, mob_id: u32, packet_name: &str) -> String {
        let name = self.library.get::<crate::world::JobIdentity>(ragnarok_packets::JobId(mob_id as u16)).to_string();
        match name.is_empty() {
            true => packet_name.to_owned(),
            false => name,
        }
    }

    /// 0x920AC0: the small quest window and the quest window show the new state; textures of new quests load.
    pub(super) fn quest_refresh(&mut self) {
        self.quest_load_art();
        let quest = self.client_state.follow_mut(client_state().quest());
        let lists = super::tab_lists(quest, |id| {
            data::loaded().is_some_and(|texts| texts.ongoing.get(&id).is_some_and(|info| info.cool_time))
        });
        let count = lists[quest.tab].len();
        quest.scroll = quest.scroll.min(count.saturating_sub(super::ROWS));
        if !quest.tracker_hidden {
            self.quest_open_tracker();
        }
    }

    /// Handles one `NetworkEvent::Quest`.
    pub(crate) fn handle_quest_event(&mut self, event: QuestEvent, _client_tick: ClientTick) {
        self.quest_load_saves();
        match event {
            #[cfg_attr(not(feature = "mcp"), allow(unused_variables))]
            QuestEvent::List { quests, header } => {
                let hidden = self.client_state.follow(client_state().quest().hidden_simple()).clone();
                #[cfg_attr(not(feature = "mcp"), allow(unused_variables))] let count = quests.len();
                for quest in quests {
                    // 0x7F9160: a known quest only takes the active byte.
                    if let Some(record) = self.client_state.follow_mut(client_state().quest().quests()).get_mut(&quest.quest_id) {
                        record.active = quest.active;
                        continue;
                    }
                    let record = self.quest_record(quest, &hidden);
                    self.client_state.follow_mut(client_state().quest().quests()).insert(record.quest_id, record);
                }
                self.quest_refresh();
                quest_event!(self, "quest_list", ({ "count": count, "header": header }));
            }
            QuestEvent::Added { quest, header } => {
                let quest_id = quest.quest_id;
                if let Some(record) = self.client_state.follow_mut(client_state().quest().quests()).get_mut(&quest_id) {
                    record.active = quest.active;
                    self.quest_refresh();
                    return;
                }
                let hidden = self.client_state.follow(client_state().quest().hidden_simple()).clone();
                let record = self.quest_record(quest, &hidden);
                self.client_state.follow_mut(client_state().quest().quests()).insert(quest_id, record);
                self.quest_refresh();
                // 0x7B6102 (0x09F9) / 0x7B5E14 (0x0B0C): the new quest button (window 0x8F, 43x43 at (W - 43, H - 43)).
                self.quest_open_notify();
                let text = self.msg_text(1374);
                self.talk_line(text, YELLOW, ChatChannel::System, header);
                quest_event!(self, "quest_added", ({ "quest_id": quest_id, "header": header }));
            }
            QuestEvent::Hunt { counters, chat, header } => {
                quest_event!(self, "quest_hunt_packet", ({ "header": header, "chat": chat, "counters": counters.iter().map(|counter| serde_json::json!([counter.quest_id, counter.key, counter.total, counter.count])).collect::<Vec<_>>() }));
                for counter in counters {
                    let quests = self.client_state.follow_mut(client_state().quest().quests());
                    let Some(record) = quests.get_mut(&counter.quest_id) else { continue };
                    // 0x09FA / 0x0AFE match the hunt id (0x7D96D0), 0x08FE the mob id (0x7BF5F0).
                    let matches = |objective: &&mut Objective| match chat {
                        true => objective.hunt_id == counter.key,
                        false => u64::from(objective.mob_id) == counter.key,
                    };
                    let Some(objective) = record.objectives.iter_mut().find(matches) else {
                        continue;
                    };
                    objective.total = counter.total;
                    objective.count = counter.count;
                    let name = super::chat_name(objective).to_owned();
                    if chat {
                        // 0x7D998E: MSI 1610 with the title, the monster (0x7D971F / 0x7D9824), the count and the total.
                        let title = self.quest_title(counter.quest_id);
                        let text = self
                            .msg_text(1610)
                            .replacen("%s", &title, 1)
                            .replacen("%s", &name, 1)
                            .replacen("%d", &counter.count.to_string(), 1)
                            .replacen("%d", &counter.total.to_string(), 1);
                        self.talk_line(text, YELLOW, ChatChannel::System, header);
                    }
                    quest_event!(self, "quest_hunt", ({ "quest_id": counter.quest_id, "key": counter.key, "count": counter.count, "total": counter.total, "chat": chat, "header": header }));
                }
                self.quest_refresh();
            }
            QuestEvent::Removed { quest_id } => {
                let title = self.quest_title(quest_id);
                self.client_state.follow_mut(client_state().quest().quests()).remove(&quest_id);
                self.quest_refresh();
                let text = self.msg_text(1611).replacen("%s", &title, 1);
                self.talk_line(text, YELLOW, ChatChannel::System, 0x02B4);
                quest_event!(self, "quest_removed", ({ "quest_id": quest_id }));
            }
            QuestEvent::Active { quest_id, active } => {
                if let Some(record) = self.client_state.follow_mut(client_state().quest().quests()).get_mut(&quest_id) {
                    record.active = active;
                }
                self.quest_refresh();
                quest_event!(self, "quest_active", ({ "quest_id": quest_id, "active": active }));
            }
        }
    }

    /// `UINotifyQuestWnd` (MakeWindow 0x8F, 0x638079): 43x43 at the bottom right corner.
    pub(super) fn quest_open_notify(&mut self) {
        if self.interface.is_window_with_class_open(WindowClass::QuestNotify) {
            return;
        }
        let (width, height) = self.quest_screen();
        self.interface.open_window_at(QuestNotifyWindow, ScreenPosition {
            left: width - 43.0,
            top: height - 43.0,
        });
    }

    /// The screen in interface units.
    pub(crate) fn quest_screen(&self) -> (f32, f32) {
        let size = self.client_state.follow(client_state().window_size());
        let factor = self.interface_factor();
        (size.width / factor, size.height / factor)
    }

    /// The interface scaling: the screen pixels of one interface pixel (the windows are opened and measured in interface
    /// pixels, the mouse is in screen pixels).
    pub(crate) fn interface_factor(&self) -> f32 {
        self.client_state.follow(client_state().interface_settings().scaling()).get_factor()
    }
}
