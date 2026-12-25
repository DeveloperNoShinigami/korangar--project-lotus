//! Input events of the timed character delete.

use ragnarok_packets::CharacterId;

use crate::Client;
use crate::input::InputEvent;
use crate::interface::windows::ErrorWindow;

/// The info panel buttons of the select window (`InputEvent::CharDelete`).
#[derive(Clone, Debug)]
pub enum CharDeleteInput {
    /// "Delete reservation": 0x0827 at once, no confirmation (0x00AA548C).
    Reserve { character_id: CharacterId },
    /// "Cancel reservation": 0x082B (0x00AA54F3).
    Cancel { character_id: CharacterId },
    /// "Delete" after the deadline: yes/no box (MSI 19), then the input box whose OK sends 0x0829 (0x00AA5553).
    Delete { character_id: CharacterId },
}

impl Client {
    /// Handles one `InputEvent::CharDelete`.
    pub(crate) fn handle_char_delete_input(&mut self, event: CharDeleteInput) {
        // A blocked character (0x020D) answers the delete buttons with the box of MSI 0x337 (w4-r26-charserver).
        if let CharDeleteInput::Reserve { character_id } | CharDeleteInput::Delete { character_id } = &event
            && self.char_server_block_gate(*character_id)
        {
            return;
        }
        match event {
            CharDeleteInput::Reserve { character_id } => {
                let _ = self.networking_system.reserve_delete_character(character_id);
            }
            CharDeleteInput::Cancel { character_id } => {
                let _ = self.networking_system.cancel_delete_character(character_id);
            }
            CharDeleteInput::Delete { character_id } => self.interface.open_window(ErrorWindow::confirm(
                super::CONFIRM_DELETE.to_owned(),
                InputEvent::OpenDeleteCharacterInput { character_id },
            )),
        }
    }
}
