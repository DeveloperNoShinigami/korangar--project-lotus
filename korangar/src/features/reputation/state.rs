use korangar_interface::element::StateElement;
use rust_state::RustState;

use super::data::{ReputeData, ReputeInfo};

/// Entries per page (UIReputeWnd +0xA4).
pub const PER_PAGE: usize = 8;

/// CReputeMgr ([0x1131A50]) and the state of UIReputeWnd 0x15A.
#[derive(RustState, StateElement)]
pub struct ReputationState {
    /// Info node +0x48 per id: 0x0B8D only updates ids of the info table (0x8FD8E0).
    #[hidden_element]
    pub points: Vec<(u64, i64)>,
    /// mgr+0x14: 1 at the ctor, success XOR 1 after every 0x0B8D; the window shows "NOW LOADING.." while it is 1.
    pub loading: bool,
    /// Info node +0x50: set by 0x0B8E, cleared for the shown page by the page buttons, search, group change and close.
    #[hidden_element]
    pub highlights: Vec<u64>,
    /// Combo index: 0 "Entire", then the group names in key order.
    pub combo: usize,
    pub combo_open: bool,
    /// The search edit (at most 20 bytes).
    pub search: String,
    /// The listed ids (+0xC0).
    #[hidden_element]
    pub list: Vec<u64>,
    /// +0xA8 / +0xAC.
    pub page: usize,
    pub pages: usize,
    /// +0xB0 and +0xB8: the GROUP row of a chosen group.
    pub group_row: bool,
    pub group_total: i64,
    /// Opened since the start: the close buttons clear the shown page's highlights (done at the next open here).
    pub was_open: bool,
}

impl Default for ReputationState {
    fn default() -> Self {
        Self {
            points: Vec::new(),
            loading: true,
            highlights: Vec::new(),
            combo: 0,
            combo_open: false,
            search: String::new(),
            list: Vec::new(),
            page: 1,
            pages: 1,
            group_row: false,
            group_total: 0,
            was_open: false,
        }
    }
}

impl ReputationState {
    pub fn points_of(&self, id: u64) -> i64 {
        self.points.iter().find(|(known, _)| *known == id).map_or(0, |(_, points)| *points)
    }

    /// 0x8FC5E0 filter: Invisible 0 always, 2 with points, 1 never.
    fn visible(&self, info: &ReputeInfo) -> bool {
        info.invisible == 0 || (info.invisible == 2 && self.points_of(info.id) != 0)
    }

    /// The ids of the groups' lists in key order (no de-duplication), only ids of the info table.
    fn grouped<'a>(&self, data: &ReputeData, groups: impl Iterator<Item = &'a super::data::ReputeGroup>) -> Vec<u64> {
        groups
            .flat_map(|group| group.list.iter())
            .filter(|id| data.info(**id).is_some_and(|info| self.visible(info)))
            .copied()
            .collect()
    }

    /// 0x8FD920: every info entry in id order whose name contains `query` (byte-exact).
    fn searched(&self, data: &ReputeData, query: &str) -> Vec<u64> {
        data.infos
            .iter()
            .filter(|info| info.name.contains(query) && self.visible(info))
            .map(|info| info.id)
            .collect()
    }

    /// 0x903AB0 for the combo's current item: "Entire" (index 0) or the group of that name.
    pub fn apply_combo(&mut self, data: &ReputeData) {
        match self.combo.checked_sub(1).and_then(|index| data.groups.get(index)) {
            None => {
                self.list = self.grouped(data, data.groups.iter());
                self.group_row = false;
            }
            Some(group) => {
                // 0x8FC450 compares names: the first group of that name.
                self.list = self.grouped(data, data.groups.iter().filter(|other| other.name == group.name).take(1));
                self.group_row = true;
                self.group_total = self.list.iter().map(|id| self.points_of(*id)).sum();
            }
        }
    }

    /// 0x903CE0.
    pub fn set_page(&mut self, page: usize) {
        self.pages = match self.list.is_empty() {
            true => 1,
            false => (self.list.len() - 1) / PER_PAGE + 1,
        };
        self.page = page.clamp(1, self.pages);
    }

    /// The ids on the shown page.
    pub fn page_ids(&self) -> &[u64] {
        let start = ((self.page.max(1) - 1) * PER_PAGE).min(self.list.len());
        &self.list[start..(start + PER_PAGE).min(self.list.len())]
    }

    /// 0x903D80.
    pub fn clear_page_highlights(&mut self) {
        let page: Vec<u64> = self.page_ids().to_vec();
        self.highlights.retain(|id| !page.contains(id));
    }

    /// SendMsg 0x27 (combo changed): the edit is cleared, page highlights cleared, the group applied, page 1.
    pub fn combo_changed(&mut self, data: &ReputeData) {
        self.search.clear();
        self.clear_page_highlights();
        self.apply_combo(data);
        self.set_page(1);
    }

    /// The Search button (id 0x139); `GROUP` row and total stay as they were.
    pub fn search(&mut self, data: &ReputeData) {
        if self.search.is_empty() {
            self.combo_changed(data);
            return;
        }
        self.clear_page_highlights();
        self.list = self.searched(data, &self.search.clone());
        self.set_page(1);
    }

    /// SendMsg 0x88 after a successful 0x0B8D: the search, else the combo, again; the page is kept.
    pub fn refresh(&mut self, data: &ReputeData) {
        match self.search.is_empty() {
            false => self.list = self.searched(data, &self.search.clone()),
            true => self.apply_combo(data),
        }
        self.set_page(self.page);
    }

    /// OnCreate 0x9024D0: "Entire", empty edit, page 1.
    pub fn create(&mut self, data: &ReputeData) {
        if self.was_open {
            self.clear_page_highlights();
        }
        self.was_open = true;
        self.combo = 0;
        self.combo_open = false;
        self.search.clear();
        self.apply_combo(data);
        self.set_page(1);
    }

    /// 0x0B8D entries (0x8FD8E0) and the flag (0x8FDB00).
    pub fn receive(&mut self, data: &ReputeData, success: u8, entries: impl Iterator<Item = (u64, i64)>) {
        for (id, points) in entries {
            if data.info(id).is_none() {
                continue;
            }
            match self.points.iter_mut().find(|(known, _)| *known == id) {
                Some(slot) => slot.1 = points,
                None => self.points.push((id, points)),
            }
        }
        self.loading = success ^ 1 == 1;
    }
}

#[cfg(test)]
mod tests {
    use super::super::data::{ReputeData, ReputeGroup, ReputeInfo};
    use super::*;

    fn shipped() -> ReputeData {
        let info = |id, name: &str, max, invisible| ReputeInfo {
            id,
            name: name.into(),
            max_positive: max,
            max_negative: max,
            invisible,
        };
        ReputeData {
            infos: vec![
                info(1, "Orc Village", 3000, 0),
                info(2, "Goblin Village", 3000, 0),
                info(3, "Gray Wolf Town", 5000, 2),
                info(4, "Ice Castle", 3000, 2),
                info(5, "White Cat Alliance", 3000, 2),
            ],
            groups: vec![
                ReputeGroup { id: 1, name: "Friends".into(), list: vec![1, 2] },
                ReputeGroup { id: 2, name: "Arunafeltz".into(), list: vec![3] },
                ReputeGroup { id: 3, name: "Isgard".into(), list: vec![4, 5] },
            ],
        }
    }

    #[test]
    fn lists_like_the_exe() {
        let data = shipped();
        let mut state = ReputationState::default();
        assert!(state.loading);
        state.create(&data);
        assert_eq!(state.list, vec![1, 2]);
        assert_eq!((state.page, state.pages), (1, 1));

        // Unknown ids are ignored; VISIBLE_EXIST shows once it has points.
        state.receive(&data, 1, [(4, -1500), (99, 7)].into_iter());
        assert!(!state.loading);
        assert_eq!(state.points, vec![(4, -1500)]);
        state.refresh(&data);
        assert_eq!(state.list, vec![1, 2, 4]);

        state.combo = 3;
        state.highlights = vec![4];
        state.combo_changed(&data);
        assert_eq!(state.list, vec![4]);
        assert!(state.group_row);
        assert_eq!(state.group_total, -1500);

        state.search = "Village".into();
        state.search(&data);
        assert_eq!(state.list, vec![1, 2]);
        // The group row stays after a search.
        assert!(state.group_row);
        state.search = "village".into();
        state.search(&data);
        assert!(state.list.is_empty());
        assert_eq!((state.page, state.pages), (1, 1));

        state.receive(&data, 0, std::iter::empty());
        assert!(state.loading);
    }
}
