//! Requests of the shared item name slice.

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{CharacterId, RequestCharacterNamePacket};

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    /// 0x0369: the name of a character id (answered by 0x0194).
    pub fn request_character_name(&mut self, character_id: u32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(RequestCharacterNamePacket::new(CharacterId(character_id))),
        }
    }
}
