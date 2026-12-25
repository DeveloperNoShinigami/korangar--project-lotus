//! Timed character delete (w2-r26a-char-delete).
//!
//! - `state.rs`: [`CharDeleteState`] (`ClientState::char_delete`): deletion deadline per character.
//! - `network.rs`: 0x0828 / 0x082C / 0x082A answers, deadlines from the character list.
//! - `input.rs`: [`CharDeleteInput`] (reserve 0x0827, cancel 0x082B, delete: confirm box, input box, 0x0829).
//! - The buttons and the countdown are drawn by `interface/windows/character_selection.rs`.

mod input;
mod network;
mod state;

use std::time::Instant;

pub use self::input::CharDeleteInput;
#[allow(unused_imports)]
pub use self::state::{CharDeleteState, CharDeleteStatePathExt};

/// msgstringtable texts the exe uses here (English client table, id = row).
/// MSI 3340 (button 0x00AA37A1).
pub const CANCEL_RESERVATION: &str = "Cancel reservation";
/// MSI 3342 (button at 830,351, 0x00AA3B75).
pub const DELETE: &str = "Delete";
/// MSI 19 (yes/no box of the Delete button, 0x00AA55B9).
pub const CONFIRM_DELETE: &str = "Are you sure that you want to delete this character?";

/// Countdown of the slot card (0x0055CBA1..0x0055CCE9): MSI 3349 `%d hour %d min %d sec` with the time left
/// (0x004F9700: zero once the deadline passed), red `RGB(255,0,0)` while running, blue `RGB(0,0,255)` after it
/// (0x004F9800 -> 0x0055CBDF).
pub fn countdown(deadline: Instant, now: Instant) -> (String, bool) {
    let left = deadline.saturating_duration_since(now).as_secs();
    let text = format!("{} hour {} min {} sec", left / 3600, left / 60 % 60, left % 60);
    (text, now > deadline)
}

/// The message box text of a failed reserve (0x0828 handler 0x0081B480), cancel (0x082C, 0x00821AA4) or delete
/// (0x082A, 0x0081B0C0); `None` for success and for reserve result 2 (no box).
pub fn failure_text(packet: u16, result: u32) -> Option<&'static str> {
    const NOW_LOGGING_OUT: &str = "Now Logging Out."; // MSI 0x718, the exe's default
    const DATABASE: &str = "A database error has occurred."; // MSI 0x719
    Some(match (packet, result) {
        (_, 1) | (0x0828, 2) => return None,
        (0x0828, 3) | (0x082C, 2) | (0x082A, 3) => DATABASE,
        (0x0828, 4) => "Please leave your guild first in order to remove your character.", // 0x71A
        (0x0828, 5) => "Please leave your party first in order to remove your character.", // 0x71B
        (0x0828, 6) => "This character is currently opening a shop and can't be deleted", // 0xBA5
        (0x0828, 7) => "Unable to delete lottery ticket",                                // 0xC14
        (0x082A, 2) => "You cannot delete this character because the delete time has not expired yet.", // 0x71C
        (0x082A, 4) => "You cannot delete this character at the moment.",                // 0x71D
        (0x082A, 5) => "Your entered birthday does not match.",                          // 0x71E
        (0x082A, 6) => "Name does not match",                                            // 0x941
        (0x082A, 7) => "Character Deletion has failed because you have entered an incorrect e-mail address.", // 0x12D
        (0x082A, 8) => "ID card is incorrect",                                           // 0xBE4
        _ => NOW_LOGGING_OUT,
    })
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    #[test]
    fn countdown_and_failures() {
        let now = Instant::now();
        let (text, expired) = super::countdown(now + Duration::from_secs(86399), now);
        assert_eq!(text, "23 hour 59 min 59 sec");
        assert!(!expired);
        let (text, expired) = super::countdown(now, now + Duration::from_secs(5));
        assert_eq!(text, "0 hour 0 min 0 sec");
        assert!(expired);
        assert_eq!(super::failure_text(0x0828, 1), None);
        assert_eq!(super::failure_text(0x0828, 2), None);
        assert_eq!(super::failure_text(0x082A, 4), Some("You cannot delete this character at the moment."));
        assert_eq!(super::failure_text(0x082C, 9), Some("Now Logging Out."));
    }
}
