use std::time::Instant;

use korangar_interface::element::StateElement;
use rust_state::RustState;

/// Deletion deadlines of the characters of the account (the exe keeps `_time32() + seconds` at character +0x9E).
#[derive(Default, RustState, StateElement)]
pub struct CharDeleteState {
    /// (character id, moment the deletion becomes possible).
    #[hidden_element]
    pub deadlines: Vec<(u32, Instant)>,
    /// Counts list rebuilds (accepted reserve 0x0081B55B and accepted cancel 0x00821B6B set login sub-mode 7): the
    /// select window jumps to the first slot on each.
    pub list_rebuilds: usize,
}

impl CharDeleteState {
    pub fn deadline(&self, character_id: u32) -> Option<Instant> {
        self.deadlines.iter().find(|(id, _)| *id == character_id).map(|(_, deadline)| *deadline)
    }

    pub fn set(&mut self, character_id: u32, deadline: Option<Instant>) {
        self.deadlines.retain(|(id, _)| *id != character_id);
        if let Some(deadline) = deadline {
            self.deadlines.push((character_id, deadline));
        }
    }
}
