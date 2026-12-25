//! 0x0828 / 0x082C / 0x082A answers and the deadlines of the character list.

use std::time::{Duration, Instant};

use korangar_networking::CharDeleteEvent;
use ragnarok_packets::{CharacterInformation, ClientTick};

use crate::Client;
use crate::interface::windows::ErrorWindow;
use crate::state::{ClientStatePathExt, client_state};

/// `seconds` from now (negative: already passed).
fn deadline_in(seconds: i64) -> Instant {
    let now = Instant::now();
    match seconds >= 0 {
        true => now + Duration::from_secs(seconds as u64),
        false => now.checked_sub(Duration::from_secs(seconds.unsigned_abs())).unwrap_or(now),
    }
}

impl Client {
    /// Handles one `NetworkEvent::CharDelete`.
    pub(crate) fn handle_char_delete_event(&mut self, event: CharDeleteEvent, _client_tick: ClientTick) {
        let (packet, result) = match event {
            CharDeleteEvent::Reserved {
                character_id,
                result,
                seconds,
            } => {
                if result == 1 {
                    let state = self.client_state.follow_mut(client_state().char_delete());
                    state.set(character_id.0, Some(deadline_in(seconds as i64)));
                    state.list_rebuilds += 1;
                }
                (0x0828, result)
            }
            CharDeleteEvent::Cancelled { character_id, result } => {
                if result == 1 {
                    // 0x00821B60 clears the deadline, 0x00821B6B sets login sub-mode 7 like an accepted reserve.
                    let state = self.client_state.follow_mut(client_state().char_delete());
                    state.set(character_id.0, None);
                    state.list_rebuilds += 1;
                }
                (0x082C, result)
            }
            CharDeleteEvent::Deleted { character_id, result } => {
                *self.client_state.follow_mut(client_state().currently_deleting()) = None;
                if result == 1 {
                    self.client_state.follow_mut(client_state().char_delete()).set(character_id.0, None);
                    self.client_state
                        .follow_mut(client_state().character_slots())
                        .remove_with_id(character_id);
                }
                (0x082A, result)
            }
        };
        if let Some(text) = super::failure_text(packet, result) {
            self.interface.open_window(ErrorWindow::new(text.to_owned()));
        }
    }

    /// Deadlines from a character list: `deletion_reverse_date` is the seconds left (rAthena `DelRevDate`), 0 = none.
    pub(crate) fn char_delete_list(&mut self, characters: &[CharacterInformation]) {
        let state = self.client_state.follow_mut(client_state().char_delete());
        for character in characters {
            let deadline = (character.deletion_reverse_date != 0).then(|| deadline_in(character.deletion_reverse_date as i64));
            state.set(character.character_id.0, deadline);
        }
    }
}
