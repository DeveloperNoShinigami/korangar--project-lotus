use korangar_interface::element::StateElement;
use ragnarok_packets::Friend;
use rust_state::RustState;

use crate::settings::MessengerRecord;

/// The friend list of the store (0x1133C50 + 0x1784) and the friend mode of UIMessengerGroupWnd.
#[derive(RustState, StateElement)]
pub struct FriendsState {
    /// The friends in store order (0x84DE80 appends, no sort).
    pub list: Vec<Friend>,
    /// Character ids of the online friends (node + 0x48 == 0); 0x0201 starts everyone offline.
    #[hidden_element]
    pub online: Vec<u32>,
    /// The open request (UIJoinFriendAcceptWnd 0x6D): a new one overwrites it (0x5A0AE0).
    #[hidden_element]
    pub pending: Option<Friend>,
    /// Selected row ([+0x100], -1 = none).
    #[hidden_element]
    pub selected: Option<usize>,
    /// First visible row ([+0xF4]).
    #[hidden_element]
    pub scroll: usize,
    /// The name colour index of every node of `list` (node + 0x4C): 0x84DE80 stores the position of the node when it is
    /// appended (and again when a record of the same name overwrites it); the table is in `data::FriendsClanData`.
    #[hidden_element]
    pub colors: Vec<u8>,
    /// "%s(%d/%d)" of msgstringtable 102, the count and 127 (0x9EA8CA).
    pub title: String,
    /// UIMessengerGroupWnd layout 1 ([+0x248], 243 wide, id 0xC2 minimize / 0x203 maximize at (w - 28, 3)).
    #[hidden_element]
    pub compact: bool,
    /// `/hi` counter [0x113BD39] (0x858E94: +1 per friend, at most 0x28): the next whisper results with 0 or 1 are not printed.
    #[hidden_element]
    pub hi_counter: u8,
    /// Whether a mode of UIMessengerGroupWnd was open at the last frame (`Client::sync_messenger_record` writes SHOW when a
    /// window closes). The mode it was last opened in ([mgr+0x704]) is `GameSettings::messenger.radio`.
    #[hidden_element]
    pub shown: bool,
}

impl Default for FriendsState {
    fn default() -> Self {
        Self::from_record(&MessengerRecord::default())
    }
}

impl FriendsState {
    /// The state at start: the layout ([+0x248]) comes from the saved record (SIZEMODE, 0x631478).
    pub fn from_record(record: &MessengerRecord) -> Self {
        Self {
            list: Vec::new(),
            online: Vec::new(),
            pending: None,
            selected: None,
            scroll: 0,
            colors: Vec::new(),
            title: String::new(),
            compact: record.size_mode == 1,
            hi_counter: 0,
            shown: false,
        }
    }
}

/// The rows a window of `height` shows ([+0xFC] = (h - 0xB4) / 23 + 5, the division truncates toward zero: 173 gives 5).
pub fn rows_of(height: f32) -> usize {
    (((height as i32 - 0xB4) / 23) + 5).max(1) as usize
}
/// The title's maximum written by the relayout (msg 0xE, 0x9EA8B5 push 0x7F, format site 0x9EA8CA): opening the window
/// (MakeWindow 0x22 -> msg 0x22 -> msg 0xE), a mode switch (msg 0x17 then 0xE) and a resize (capture social-17
/// "Friend(1/127)").
pub const RELAYOUT_MAXIMUM: usize = 127;
/// The title's maximum written by the list refresh alone (msg 0x17, 0x9E8FAC push 0x28) that 0x86C2B0 sends after
/// 0x0201 / 0x0206 / 0x0209 / 0x020A while the window is open.
pub const REFRESH_MAXIMUM: usize = 40;

impl FriendsState {
    pub fn is_online(&self, friend: &Friend) -> bool {
        self.online.contains(&friend.character_id.0)
    }

    pub fn is_friend(&self, name: &str) -> bool {
        self.list.iter().any(|friend| friend.name == name)
    }

    /// The name colour index of the node at `position` of `list` (node + 0x4C, the argument 0x855840 maps to a colour).
    pub fn color_index(&self, position: usize) -> usize {
        self.colors.get(position).map_or(0, |index| usize::from(*index))
    }
    /// The selected friend.
    pub fn selection(&self) -> Option<&Friend> {
        self.selected.and_then(|index| self.list.get(index))
    }

    /// Scrolls to `first`, clamped like 0x9E8610 (the window clamps again to its own rows when it draws).
    pub fn scroll_to(&mut self, first: isize) {
        let maximum = self.list.len().saturating_sub(1) as isize;
        self.scroll = first.clamp(0, maximum) as usize;
    }

    /// 0x84DE80 walks the whole list without an early exit: every node of the same name takes the record (its colour index
    /// becomes the node's position), and the record is always appended after the walk (colour index = the count).
    pub fn insert(&mut self, friend: Friend, online: bool) {
        let id = friend.character_id.0;
        for (position, known) in self.list.iter_mut().enumerate() {
            if known.name == friend.name {
                self.online.retain(|online| *online != known.character_id.0);
                *known = friend.clone();
                self.colors[position] = position.min(255) as u8;
            }
        }
        self.colors.push(self.list.len().min(255) as u8);
        self.list.push(friend);
        self.online.retain(|online| *online != id);
        if online {
            self.online.push(id);
        }
        self.scroll_to(self.scroll as isize);
    }

    /// 0x8515B0: removes the node of `character_id`; true when one was removed.
    pub fn remove(&mut self, character_id: u32) -> bool {
        let before = self.list.len();
        let mut position = 0;
        self.list.retain(|friend| {
            let keep = friend.character_id.0 != character_id;
            if !keep {
                self.colors.remove(position);
            } else {
                position += 1;
            }
            keep
        });
        self.online.retain(|online| *online != character_id);
        self.scroll_to(self.scroll as isize);
        self.list.len() != before
    }
}

#[cfg(test)]
mod tests {
    use ragnarok_packets::{AccountId, CharacterId, Friend};

    use super::FriendsState;

    fn friend(id: u32, name: &str) -> Friend {
        Friend {
            account_id: AccountId(id),
            character_id: CharacterId(id),
            name: name.to_owned(),
        }
    }

    #[test]
    fn same_name_record_overwrites_and_appends() {
        let mut state = FriendsState::default();
        state.insert(friend(1, "b"), false);
        state.insert(friend(2, "a"), true);
        // 0x84DE80: the node "b" takes the record and a copy is appended (the exe's walk has no early exit).
        state.insert(friend(3, "b"), true);
        assert_eq!(state.list.iter().map(|f| f.character_id.0).collect::<Vec<_>>(), [3, 2, 3]);
        // Colour index: the position of the node (0 stays 0), the appended copy the old count.
        assert_eq!(state.colors, [0, 1, 2]);
        assert!(state.is_online(&state.list[0].clone()));
        assert_eq!(state.online, [2, 3]);
        assert!(state.remove(2));
        assert!(!state.remove(2));
        assert_eq!(state.colors, [0, 2]);
        assert_eq!(state.color_index(1), 2);
        // Removing the character id removes both nodes.
        assert!(state.remove(3));
        assert!(state.list.is_empty() && state.colors.is_empty() && state.online.is_empty());
    }
}