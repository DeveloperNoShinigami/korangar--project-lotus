//! Slash commands that send 0x0197 / 0x0BB1 (kro_c1.exe command parser 0x856590: `/resetstate` -> command 0x3D, `/resetskill`
//! -> 0x3E; the senders are mode messages 0x8D at 0x791DF5 and 0x145 at 0x794AA3). rAthena builds for PACKETVER >= 20220216
//! answer 0x0197 only with type 0 and use 0x0BB1 for the skill reset.

use crate::Client;

impl Client {
    /// `/resetstate` sends 0x0197 type 0; `/resetskill [n]` sends 0x0BB1 with the number (default "1": the parser 0x857388 stores
    /// the string at 0xD21380 when the line has no argument). Returns true when the line was one of them.
    pub(crate) fn packet_gaps_chat_command(&mut self, text: &str) -> bool {
        let mut words = text.split_whitespace();
        match (words.next(), words.next()) {
            (Some("/resetstate"), None) => {
                let _ = self.networking_system.reset(0);
                true
            }
            (Some("/resetskill"), argument) => {
                // ponytail: an argument that is not a number 0..=255 sends nothing (the exe's conversion of the argument is not traced).
                if let Ok(number) = argument.unwrap_or("1").parse::<u8>() {
                    let _ = self.networking_system.reset_skill(number);
                }
                true
            }
            _ => false,
        }
    }
}
