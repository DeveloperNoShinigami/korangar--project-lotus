//! Input events of UIReputeWnd 0x15A (SendMsg 0x9035D0).

use super::data;
use super::windows::ReputationWindow;
use crate::Client;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state, this_entity};

/// An event of the reputation window (`InputEvent::Reputation`).
#[derive(Clone, Debug)]
pub enum ReputationInput {
    /// The tray's Reputation Status button (id 0x22F) and MSI_HK_REPUTE: close when open, else open.
    ToggleWindow,
    /// The Close button and the title close (id 0xC1).
    Close,
    /// The arrows (ids 0x134 / 0x135).
    Page { next: bool },
    /// The Search button (id 0x139).
    Search,
    /// Open or close the group combo's list.
    ToggleCombo,
    /// A combo row (SendMsg 0x27).
    PickCombo(usize),
}

impl Client {
    /// Handles one `InputEvent::Reputation`.
    pub(crate) fn handle_reputation_input(&mut self, event: ReputationInput) {
        let data = data::data(&self.game_file_loader);
        let reputation = self.client_state.follow_mut(client_state().reputation());
        match event {
            ReputationInput::ToggleWindow => match self.interface.is_window_with_class_open(WindowClass::Reputation) {
                true => self.interface.close_window_with_class(WindowClass::Reputation),
                false => self.open_reputation_window(None),
            },
            ReputationInput::Close => self.interface.close_window_with_class(WindowClass::Reputation),
            ReputationInput::Page { next } => {
                reputation.clear_page_highlights();
                let page = match next {
                    true => reputation.page + 1,
                    false => reputation.page.saturating_sub(1),
                };
                reputation.set_page(page);
            }
            ReputationInput::Search => {
                reputation.combo_open = false;
                reputation.search(data);
            }
            ReputationInput::ToggleCombo => reputation.combo_open = !reputation.combo_open,
            ReputationInput::PickCombo(index) => {
                reputation.combo_open = false;
                reputation.combo = index.min(data.groups.len());
                reputation.combo_changed(data);
            }
        }
    }

    /// MakeWindow 0x15A (opens it, or keeps the open one); `target` = (group id, reputation id) of 0x0B8E (0x8FD7F0).
    pub(crate) fn open_reputation_window(&mut self, target: Option<(u64, u64)>) {
        if self.client_state.try_follow(this_entity()).is_none() {
            return;
        }
        let data = data::data(&self.game_file_loader);
        if !self.interface.is_window_with_class_open(WindowClass::Reputation) {
            self.client_state.follow_mut(client_state().reputation()).create(data);
            let texts = [3827, 3828, 3829, 3830, 3777, 1053, 1054, 3045].map(|id| self.msg_text(id));
            self.interface.open_window(ReputationWindow { texts, data });
        }
        let Some((group, id)) = target else {
            return;
        };
        let reputation = self.client_state.follow_mut(client_state().reputation());
        // SendMsg 0x16: "Entire" for group 0, else the group's name; a name not in the combo is ignored.
        let index = match group {
            0 => Some(0),
            _ => data
                .groups
                .iter()
                .find(|known| known.id == group)
                .and_then(|known| data.groups.iter().position(|other| other.name == known.name))
                .map(|position| position + 1),
        };
        if let Some(index) = index {
            reputation.combo = index;
            reputation.combo_changed(data);
        }
        if data.info(id).is_some() && !reputation.highlights.contains(&id) {
            reputation.highlights.push(id);
        }
    }
}
