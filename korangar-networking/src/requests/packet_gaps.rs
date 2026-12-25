//! Quit and reset requests (w3-f15-packet-gaps).

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{QuitGamePacket, ResetPacket, ResetSkillPacket};

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    /// 0x018A (mode message 0x80, sent by the Esc menu "Exit"): the answer 0x018B closes the program or refuses.
    pub fn quit_game(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(QuitGamePacket::default()),
        }
    }

    /// 0x0197 (mode message 0x8D, 0x791DF5): `reset_type` 0 resets the stats (type 1, the skills, is answered by rAthena only
    /// for clients before 20220216).
    pub fn reset(&mut self, reset_type: u16) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(ResetPacket::new(reset_type)),
        }
    }

    /// 0x0BB1 (mode message 0x145, 0x794AA3): `/resetskill [number]` (the byte is ignored by rAthena).
    pub fn reset_skill(&mut self, number: u8) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(ResetSkillPacket::new(number)),
        }
    }
}
