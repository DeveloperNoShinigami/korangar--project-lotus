//! Input events of UIAchievementWnd 0x10E and the chat commands of the rankings.

use super::data;
use ragnarok_packets::ItemId;

use super::windows::{AchievementWindow, RewardNames, TEXT_IDS};
use crate::Client;
use crate::world::{ItemName, ItemNameKey};
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state, this_entity};

/// An event of the achievement window (`InputEvent::Achievements`).
#[derive(Clone, Debug)]
pub enum AchievementsInput {
    /// The tray's Achievement Challenges button (menu_icon bt_achievement): close when open, else open.
    ToggleWindow,
    Close,
    /// A tab of the tab column: 0 Summary, 1..=6 the majors.
    Tab(usize),
    /// A sub tab (`minor`) of the shown tab.
    Minor(u8),
    /// A list row (UIAchListWnd).
    Select(u32),
    /// The reward button of the detail page: 0x0A25.
    Reward(u32),
    /// Wheel / scroll bar of the list.
    Scroll(isize),
    /// Wheel over the tab column: first shown sub tab.
    SubScroll(isize),
    /// UIAchUpperWnd radio button: 0 Complete, 1 Incomplete (msg 0x16 to the parent, 0xA2B4E9).
    Radio(u8),
    /// 0x0A2E from the title list of the Equip window (UIEquipWnd 0x59D585): wear a title, 0 takes it off.
    WearTitle(u32),
    /// Wheel / scroll of the title list of the Equip window.
    TitleScroll(isize),
    /// 0x097C: ask for a ranking (0 blacksmith, 1 alchemist, 2 taekwon, 3 killer).
    Rank(u16),
}

impl Client {
    /// Handles one `InputEvent::Achievements`.
    pub(crate) fn handle_achievements_input(&mut self, event: AchievementsInput) {
        let table = data::data(&self.game_file_loader);
        let state = self.client_state.follow_mut(client_state().achievements());
        match event {
            AchievementsInput::ToggleWindow => match self.interface.is_window_with_class_open(WindowClass::Achievement) {
                true => self.interface.close_window_with_class(WindowClass::Achievement),
                false => self.open_achievement_window(),
            },
            AchievementsInput::Close => self.interface.close_window_with_class(WindowClass::Achievement),
            AchievementsInput::Tab(tab) => {
                state.select_tab(tab);
                state.reset_list(table);
            }
            AchievementsInput::Minor(minor) => {
                state.minor = minor;
                state.reset_list(table);
            }
            AchievementsInput::Radio(radio) => {
                state.radio = radio.min(1);
                state.reset_list(table);
            }
            AchievementsInput::Select(id) => state.selected = id,
            AchievementsInput::Reward(id) => {
                // The button only exists for a completed, not yet rewarded record.
                if state.record(id).is_some_and(|record| record.completed && !record.rewarded) && !state.waiting {
                    state.waiting = true;
                    let _ = self.networking_system.achievement_request_reward(id);
                }
            }
            AchievementsInput::Scroll(delta) => state.scroll_by(table, delta),
            AchievementsInput::SubScroll(delta) => state.sub_scroll = state.sub_scroll.saturating_add_signed(delta).min(3),
            AchievementsInput::TitleScroll(delta) => {
                let maximum = state.titles.len().saturating_sub(crate::features::achievements::windows::TITLE_ROWS);
                state.title_scroll = state.title_scroll.saturating_add_signed(delta).min(maximum);
            }
            AchievementsInput::WearTitle(id) => {
                let _ = self.networking_system.change_title(id);
            }
            AchievementsInput::Rank(kind) => {
                let _ = self.networking_system.request_ranking(kind);
            }
        }
    }

    /// MakeWindow 0x10E (opens it, or keeps the open one).
    pub(crate) fn open_achievement_window(&mut self) {
        if self.client_state.try_follow(this_entity()).is_none() {
            return;
        }
        if !self.interface.is_window_with_class_open(WindowClass::Achievement) {
            let table = data::data(&self.game_file_loader);
            let texts = TEXT_IDS.map(|id| self.msg_text(id));
            let mut names = RewardNames::default();
            for info in &table.achievements {
                if info.reward_item != 0 {
                    let key = ItemNameKey { item_id: ItemId(info.reward_item), is_identified: true };
                    names.items.insert(info.reward_item, self.library.get::<ItemName>(key).to_string());
                }
                // GetStateIconDescript (stateiconinfo.lub): the description lines of the EFST.
                if let Some(icon) = u16::try_from(info.reward_buff).ok().and_then(|efst| self.library.state_icons().icons.get(&efst)) {
                    let lines: Vec<&str> = icon.description.iter().map(|(line, _)| line.as_str()).collect();
                    names.buffs.insert(info.reward_buff, lines.join(" "));
                }
            }
            self.interface.open_window(AchievementWindow { texts, table, names });
        }
    }

    /// `/achievement` (msgstringtable 3093) and the rank commands of the chat box (help strings 0xCEA76C "/blacksmith", 0xCEA7A8 "/alchemist"; "/taekwon" by the
    /// same pattern). Returns `true` when the line was consumed.
    pub(crate) fn achievements_chat_command(&mut self, text: &str) -> bool {
        let kind = match text.trim_end() {
            "/achievement" => {
                self.handle_achievements_input(AchievementsInput::ToggleWindow);
                return true;
            }
            "/blacksmith" => 0,
            "/alchemist" => 1,
            "/taekwon" => 2,
            _ => return false,
        };
        self.handle_achievements_input(AchievementsInput::Rank(kind));
        true
    }
}