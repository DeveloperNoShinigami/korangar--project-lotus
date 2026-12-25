//! Status requests (R5): remove cart / riding option (0x012A, 0x0B35).

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{RemoveOptionPacket, UninstallationPacket};

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    /// 0x012A: remove the cart, or first the riding/falcon/dragon/madogear option.
    pub fn remove_option(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(RemoveOptionPacket::new()),
        }
    }

    /// 0x0B35 `CZ_UNINSTALLATION` (same server handler as 0x012A).
    pub fn uninstall_option(&mut self, installation_kind: u8) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(UninstallationPacket::new(installation_kind)),
        }
    }
}
