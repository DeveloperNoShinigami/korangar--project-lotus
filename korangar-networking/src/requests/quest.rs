//! Quest requests.

use ragnarok_packets::QuestActivatePacket;
use ragnarok_packets::handler::PacketCallback;

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    /// 0x02B6: show (`active`) or hide a quest.
    pub fn quest_set_active(&mut self, quest_id: u32, active: bool) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(QuestActivatePacket::new(quest_id, active as u8)),
        }
    }
}
