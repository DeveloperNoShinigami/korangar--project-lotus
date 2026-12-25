//! Mercenary requests (w4-r21-merc-elemental).

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::MercenaryCommandPacket;

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    /// 0x029F: 1 = info (View Status), 2 = dismiss.
    pub fn mercenary_command(&mut self, command: u8) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(MercenaryCommandPacket::new(command)),
        }
    }

}
