//! State of the achievement store (the player-info map at +0x5D20, the title list at +0x5D3C) and of UIAchievementWnd.

use korangar_interface::element::StateElement;
use ragnarok_packets::{AchievementData, AchievementListPacket, AchievementUpdatePacket};
use rust_state::RustState;

use super::data::{AchievementData as Table, AchievementInfo};

/// One stored record (0x873B00; the 0x32-byte entry of 0x0A23).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Record {
    pub id: u32,
    pub completed: bool,
    pub counts: [u32; 10],
    pub completed_at: u32,
    pub rewarded: bool,
}

impl From<&AchievementData> for Record {
    fn from(data: &AchievementData) -> Self {
        Self {
            id: data.acheivement_id,
            completed: data.is_completed == 1,
            counts: data.objectives,
            completed_at: data.completion_timestamp,
            rewarded: data.got_rewarded == 1,
        }
    }
}

/// The last 0x0AF6 per ranking type (0 blacksmith, 1 alchemist, 2 taekwon, 3 killer).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ranking {
    pub kind: u16,
    pub entries: Vec<(u32, u32)>,
    pub own_points: u32,
}

/// Rows of the list page that fit in the 405 px view (81 px per row).
pub const LIST_ROWS: usize = 5;

#[derive(RustState, StateElement)]
pub struct AchievementsState {
    /// 0x0A23 seen (the window shows nothing before).
    pub loaded: bool,
    /// Globals 0x1139978 / 0x113997C / 0x1139980 / 0x1139984.
    pub score: u32,
    pub level: u16,
    pub exp: u32,
    pub exp_to_next: u32,
    #[hidden_element]
    pub records: Vec<Record>,
    /// Titles owned: the reward title of every rewarded record (0x873230), kept in the order the records came.
    #[hidden_element]
    pub titles: Vec<u32>,
    /// 0x1139988: the title worn by the own character.
    pub own_title: u32,
    /// 0x0A30: title id per account id of the players seen.
    #[hidden_element]
    pub player_titles: Vec<(u32, u32)>,
    /// 0 Summary, 1..=6 the `major` tabs.
    pub tab: usize,
    /// The sub tab (`minor`) of the shown major tab (Feat has none).
    pub minor: u8,
    /// The record shown in the detail page, 0 = none.
    pub selected: u32,
    /// First shown row of the list.
    pub scroll: usize,
    /// First shown sub tab (the tab column shows at most 3 sub tabs, exe 0xA27D40 `[tab + 0xC4] = 3`).
    pub sub_scroll: usize,
    /// A reward request is waiting for its ack (0x0A25 -> 0x0A26).
    pub waiting: bool,
    #[hidden_element]
    pub rankings: Vec<Ranking>,
    /// UIAchUpperWnd radio (UIRadioBtn 0x522400, value at +0xB4): 0 Complete, 1 Incomplete.
    pub radio: u8,
    /// First shown row of the title list of the Equip window (UIListBoxTitle, rows of 15 px).
    pub title_scroll: usize,
    /// msgstringtable 2686, the first row of the title list.
    pub disable_title: String,
    /// The completion notice (0x7F56F0: msg 2681, white, size 20 at (0, 50)) and the tick it appeared.
    #[hidden_element]
    pub notice: Option<(String, u32)>,
    /// Reward titles taken since the Equip window was last shown (drawn in the "new title" colour).
    #[hidden_element]
    pub new_titles: Vec<u32>,
}

impl Default for AchievementsState {
    fn default() -> Self {
        Self {
            loaded: false,
            score: 0,
            level: 0,
            exp: 0,
            exp_to_next: 0,
            records: Vec::new(),
            titles: Vec::new(),
            own_title: 0,
            player_titles: Vec::new(),
            tab: 0,
            minor: 0,
            selected: 0,
            scroll: 0,
            sub_scroll: 0,
            waiting: false,
            rankings: Vec::new(),
            radio: 0,
            title_scroll: 0,
            disable_title: String::new(),
            notice: None,
            new_titles: Vec::new(),
        }
    }
}

impl AchievementsState {
    pub fn record(&self, id: u32) -> Option<&Record> {
        self.records.iter().find(|record| record.id == id)
    }

    /// 0x873B00: replaces the record of the id or adds it.
    fn store(&mut self, table: &Table, record: Record) {
        if record.rewarded {
            self.add_title(table, record.id);
        }
        match self.records.iter_mut().find(|known| known.id == record.id) {
            Some(known) => *known = record,
            None => self.records.push(record),
        }
    }

    /// 0x873230: achievement id -> its reward title, into the owned list.
    pub fn add_title(&mut self, table: &Table, achievement: u32) -> bool {
        let title = table.info(achievement).map_or(0, |info| info.reward_title);
        let added = title != 0 && !self.titles.contains(&title);
        if added {
            self.titles.push(title);
        }
        added
    }

    /// 0x0A23 (0x7F90B0): the globals, then every entry.
    pub fn receive_list(&mut self, table: &Table, packet: &AchievementListPacket) {
        self.loaded = true;
        self.score = packet.total_score;
        self.level = packet.level;
        self.exp = packet.acheivement_experience;
        self.exp_to_next = packet.acheivement_experience_to_next_level;
        for data in &packet.acheivement_data {
            self.store(table, Record::from(data));
        }
    }

    /// 0x0A24 (0x7F56F0): the globals, then the one entry. True when the record became complete with this packet.
    pub fn receive_update(&mut self, table: &Table, packet: &AchievementUpdatePacket) -> bool {
        let record = Record::from(&packet.acheivement_data);
        let newly = record.completed && !self.record(record.id).is_some_and(|known| known.completed);
        self.score = packet.total_score;
        self.level = packet.level;
        self.exp = packet.acheivement_experience;
        self.exp_to_next = packet.acheivement_experience_to_next_level;
        self.store(table, record);
        newly
    }

    /// 0x0A26 result 0 (0x7F5AD0): the reward is taken, its title (when it has one) joins the owned list.
    pub fn reward_taken(&mut self, table: &Table, id: u32) {
        self.waiting = false;
        if let Some(record) = self.records.iter_mut().find(|record| record.id == id) {
            record.rewarded = true;
        }
        if self.add_title(table, id) {
            self.new_titles.push(table.info(id).map_or(0, |info| info.reward_title));
        }
    }

    /// The title of a player: the own title for the own account.
    pub fn player_title(&self, account_id: u32) -> Option<u32> {
        self.player_titles.iter().find(|(known, _)| *known == account_id).map(|(_, title)| *title).filter(|title| *title != 0)
    }

    pub fn set_player_title(&mut self, account_id: u32, title: u32) {
        match self.player_titles.iter_mut().find(|(known, _)| *known == account_id) {
            Some(slot) => slot.1 = title,
            None => self.player_titles.push((account_id, title)),
        }
    }

    /// The list of the shown tab like the exe builds it (0xA2B990): the records of the major / sub tab, the completed
    /// ones first by completion time (radio 0), or only those whose reward is still to take (radio 1), then every
    /// record that is not complete.
    pub fn listed<'a>(&self, table: &'a Table) -> Vec<&'a AchievementInfo> {
        let tab = |info: &&AchievementInfo| usize::from(info.major) == self.tab && (self.tab == super::data::MAJORS || info.minor == self.minor);
        let mut done: Vec<(u32, &AchievementInfo)> = table
            .achievements
            .iter()
            .filter(tab)
            .filter_map(|info| {
                let record = self.record(info.id).filter(|record| record.completed)?;
                let has_reward = info.reward_item + info.reward_title + info.reward_buff != 0;
                (self.radio == 0 || (has_reward && !record.rewarded)).then_some((record.completed_at, info))
            })
            .collect();
        done.sort_by_key(|(at, _)| *at);
        let open = table.achievements.iter().filter(tab).filter(|info| !self.record(info.id).is_some_and(|record| record.completed));
        done.into_iter().map(|(_, info)| info).chain(open).collect()
    }

    /// 0xA2B990: a new list shows from the top with its first row chosen.
    pub fn reset_list(&mut self, table: &Table) {
        self.scroll = 0;
        self.selected = self.listed(table).first().map_or(0, |info| info.id);
    }
    /// (completed, total) of one major (0 = all).
    pub fn progress(&self, table: &Table, major: usize) -> (usize, usize) {
        let entries = table.achievements.iter().filter(|info| major == 0 || usize::from(info.major) == major);
        entries.fold((0, 0), |(done, total), info| {
            (done + usize::from(self.record(info.id).is_some_and(|record| record.completed)), total + 1)
        })
    }

    /// The two most recent completions (summary page cards), newest first.
    pub fn recent(&self) -> Vec<&Record> {
        let mut done: Vec<&Record> = self.records.iter().filter(|record| record.completed).collect();
        done.sort_by(|left, right| right.completed_at.cmp(&left.completed_at).then(right.id.cmp(&left.id)));
        done.truncate(2);
        done
    }

    pub fn select_tab(&mut self, tab: usize) {
        self.tab = tab.min(super::data::MAJORS);
        self.minor = 0;
        self.scroll = 0;
        self.sub_scroll = 0;
        self.selected = 0;
    }

    pub fn scroll_by(&mut self, table: &Table, delta: isize) {
        let rows = self.listed(table).len();
        let maximum = rows.saturating_sub(LIST_ROWS);
        self.scroll = self.scroll.saturating_add_signed(delta).min(maximum);
    }
}

/// A completion time as the window prints it (`"%4d.%2d.%2d"`, exe 0xD6B684: `2026. 9.30`).
pub fn date(timestamp: u32) -> String {
    // Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm), UTC.
    let days = i64::from(timestamp / 86_400) + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_part + 2) / 5 + 1;
    let month = if month_part < 10 { month_part + 3 } else { month_part - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:4}.{month:2}.{day:2}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_records() {
        assert_eq!(date(0), "1970. 1. 1");
        assert_eq!(date(1_790_000_000), "2026. 9.21");
        let table = Table {
            achievements: vec![AchievementInfo { id: 5, major: 2, reward_title: 1001, ..Default::default() }],
            titles: Default::default(),
        };
        let mut state = AchievementsState::default();
        state.store(&table, Record { id: 5, completed: true, rewarded: true, ..Default::default() });
        assert_eq!(state.titles, vec![1001]);
        state.select_tab(2);
        assert_eq!(state.listed(&table).len(), 1);
        assert_eq!(state.progress(&table, 0), (1, 1));
    }

    #[test]
    fn radio_filters_and_orders_the_list() {
        let info = |id, reward_title| AchievementInfo { id, major: 2, reward_title, ..Default::default() };
        let table = Table { achievements: vec![info(1, 1001), info(2, 0), info(3, 1002)], titles: Default::default() };
        let mut state = AchievementsState::default();
        state.store(&table, Record { id: 1, completed: true, completed_at: 200, ..Default::default() });
        state.store(&table, Record { id: 2, completed: true, completed_at: 100, ..Default::default() });
        state.select_tab(2);
        let ids = |state: &AchievementsState| state.listed(&table).iter().map(|info| info.id).collect::<Vec<_>>();
        // Complete: by completion time, then the open ones.
        assert_eq!(ids(&state), vec![2, 1, 3]);
        state.reset_list(&table);
        assert_eq!(state.selected, 2);
        // Incomplete: only the completed records with a reward still to take, then the open ones.
        state.radio = 1;
        assert_eq!(ids(&state), vec![1, 3]);
        state.reward_taken(&table, 1);
        assert_eq!(ids(&state), vec![3]);
        assert_eq!(state.new_titles, vec![1001]);
    }
}