//! Character server extras (w4-r26-charserver): the rename answers, the block list, the refused entry and the
//! second password (pincode) states.
//!
//! - `state.rs`: [`CharServerState`] (`ClientState::char_server`).
//! - `network.rs`: 0x028E / 0x08FD / 0x020D / 0x08B9 / 0x0074 answers.
//! - `input.rs`: [`CharServerInput`] (rename with the confirm box, the pincode packets).
//! - MCP tools in `mcp/tools/char_server.rs`.

mod input;
mod network;
mod state;
pub mod windows;

pub use self::input::CharServerInput;
#[allow(unused_imports)]
pub use self::state::{CharServerState, CharServerStatePathExt, PinAction};

/// msgstringtable texts of the exe (English client table, id = row) used here.
/// MSI 9 (0x00821300, packet 0x0074).
pub const REJECTED_FROM_SERVER: &str = "Rejected from Server.";
/// MSI 10 (0x008216B8, 0x028E with result 0).
pub const NAME_EXISTS: &str = "Character Name already exists.";
/// MSI 0x4BD (0x00821616 and the rename window): `%s` = the new name.
pub const CONFIRM_RENAME: &str = "Do you want to change your name to '%s'?";
/// MSI 0x337 (823): `%s` = the unblock time of 0x020D.
pub const BLOCKED_UNTIL: &str = "This character will be blocked to use until %s.";
/// MSI 0x768 / 0x769 (states 5 and 6 of 0x08B9).
pub const PIN_RESTRICTED: &str = "Unable to use restricted number in 2nd password.";
pub const PIN_KSSN: &str = "Unable to use your KSSN number.";
/// MSI 0x764 (wrong pin, fewer than three) and 0x773 (the third wrong pin shuts the client down).
pub const PIN_INCORRECT: &str = "Password is incorrect.";
pub const PIN_SHUTDOWN: &str = "Typing an incorrect password 3 times will shut down the client.";
/// MSI 0xC81 (states 9 to 11 of 0x08B9, format `%s(%d)` with the state).
pub const SYSTEM_ERROR: &str = "System error";
/// Pincode window texts: MSI 0x75F (a pin of the wrong length), 0x3F8 (the repeated pin differs), 0x11 (Cancel asks
/// before it leaves), 0x771 and 0x772 (the two lines of the pad).
pub const PIN_LENGTH_TEXT: &str = "Pin number should be 4~6 characters.";
pub const PIN_MISMATCH: &str = "Password does not match.";
/// MSI 0x713: 0x0840 without a usable map.
pub const MAP_NOT_AVAILABLE: &str = "The map is not available.";
pub const PIN_QUIT: &str = "Are you sure that you want to quit?";
pub const PIN_LINE_1: &str = "Added to the security of your account password is set.";
pub const PIN_LINE_2: &str = "Use the mouse to enter the 4-digit password below.";

/// The box of a 0x0840 whose size is no multiple of 20 (string 0xD35428, 0x00821962; `%d` is 20, the entry size that the
/// exe still has in the register).
pub const MAP_MISMATCH: &str = "mismatch MapState size(size = %d)";

pub fn mismatch_text(size: usize) -> String {
    MAP_MISMATCH.replace("%d", &size.to_string())
}

/// The mouse of the last frame (the UIMenuWnd of the select window opens at it, 0x0081D8D7: `[0xE9AB7C] + 1`,
/// `[0xE9AB80] + 1`).
static MOUSE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn note_mouse(left: f32, top: f32) {
    MOUSE.store(u64::from(left.to_bits()) << 32 | u64::from(top.to_bits()), std::sync::atomic::Ordering::Relaxed);
}

pub fn mouse() -> (f32, f32) {
    let bits = MOUSE.load(std::sync::atomic::Ordering::Relaxed);
    (f32::from_bits((bits >> 32) as u32), f32::from_bits(bits as u32))
}

/// The text of the "change name" question (MSI 0x4BD).
pub fn confirm_rename_text(name: &str) -> String {
    CONFIRM_RENAME.replace("%s", name)
}

/// The text of the blocked character box (MSI 0x337).
pub fn blocked_text(until: &str) -> String {
    BLOCKED_UNTIL.replace("%s", until)
}

/// What the exe does after the box of a 0x08FD answer (handler 0x00819810, jump table 0x00819A6C).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenameAfter {
    /// Result 0: the window gets command 0x158 (0x00819871).
    Done,
    /// The box only (results 1, 3, 5, 6, 10; 0x00819897 closes window 0x80 when `[0xEE8B68]` is set).
    Nothing,
    /// Result 2: command 0xB1 (0x00819921).
    Command,
    /// Results 4, 7, 8, 9: command 0x157, the rename window opens again (0x00819997).
    Reopen,
}

/// The box text and the follow-up of a 0x08FD result; `None` for a result the exe's table (0..=10) does not have.
pub fn rename_result(result: u32) -> Option<(&'static str, RenameAfter)> {
    use RenameAfter::*;
    Some(match result {
        0 => ("Character Name has been changed successfully.", Done), // 0x4BE
        1 => ("This character's name has already been changed. You cannot change a character's name more than once.", Nothing), // 0x4C2
        2 => ("User Information is not correct.", Command),                                                                    // 0x4C3
        3 => ("You have failed to change this character's name.", Nothing),                                                     // 0x4BF
        4 => ("Another user is using this character name, so please select another one.", Reopen),                              // 0x4C4
        5 => ("In order to change the character name, you must leave the guild.", Nothing),                                     // 0x7E6
        6 => ("In order to change the character name, you must leave the party.", Nothing),                                     // 0x7E7
        7 => ("Length exceeds the maximum size of the character name you want to change.", Reopen),                             // 0x7EB
        8 => ("Name contains invalid characters. Character name change failed.", Reopen),                                       // 0x7EC
        9 => ("The name change is prohibited. Character name change failed.", Reopen),                                          // 0x7ED
        10 => ("Character name change failed, due an unknown error.", Nothing),                                                 // 0x7E8
        _ => return None,
    })
}

/// The keypad of the pincode window: the digit shown on each of the ten key positions (rAthena `char_pincode_decrypt`
/// shuffles `0..=9` with the seed of 0x08B9; the packets carry key positions).
pub fn keypad(seed: u32) -> [u8; 10] {
    let mut seed = seed;
    let mut table = [0u8, 1, 2, 3, 4, 5, 6, 7, 8, 9];
    for index in 1..10usize {
        seed = 0x881234u32.wrapping_add(seed.wrapping_mul(0x3498));
        let position = seed as usize % (index + 1);
        table.swap(index, position);
    }
    table
}

/// The four bytes of 0x08B8 / 0x08BA / 0x08BE for a pin of four digits: the position of the key that shows each digit.
pub fn pin_positions(seed: u32, pin: &str) -> Option<[u8; 4]> {
    let digits: Vec<u8> = pin.bytes().collect();
    if digits.len() != 4 || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let keypad = keypad(seed);
    let mut positions = [0u8; 4];
    for (slot, digit) in positions.iter_mut().zip(digits) {
        *slot = b'0' + keypad.iter().position(|shown| *shown == digit - b'0')? as u8;
    }
    Some(positions)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The server maps the positions back to the pin with `tab[position]`.
    fn server_decrypt(seed: u32, positions: [u8; 4]) -> String {
        let table = keypad(seed);
        positions.iter().map(|position| (b'0' + table[(position - b'0') as usize]) as char).collect()
    }

    #[test]
    fn pin_round_trip() {
        for seed in [0u32, 1, 0xDEAD_BEEF, 123_456_789] {
            let mut sorted = keypad(seed);
            sorted.sort_unstable();
            assert_eq!(sorted, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9], "a permutation");
            for pin in ["0000", "1234", "9876", "4096"] {
                assert_eq!(server_decrypt(seed, pin_positions(seed, pin).unwrap()), pin);
            }
        }
        assert_eq!(pin_positions(1, "12a4"), None);
        assert_eq!(pin_positions(1, "123"), None);
    }

    #[test]
    fn rename_results() {
        assert_eq!(rename_result(0).unwrap().1, RenameAfter::Done);
        assert_eq!(rename_result(4).unwrap().1, RenameAfter::Reopen);
        assert_eq!(rename_result(2).unwrap().1, RenameAfter::Command);
        assert!(rename_result(11).is_none());
        assert_eq!(confirm_rename_text("Abc"), "Do you want to change your name to 'Abc'?");
        assert_eq!(blocked_text("2030-01-01"), "This character will be blocked to use until 2030-01-01.");
    }
}
