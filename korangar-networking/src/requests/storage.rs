//! Kafra storage requests.

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{CloseStoragePacket, InventoryIndex, MoveFromStoragePacket, MoveToStoragePacket};

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    /// 0x0364.
    pub fn storage_deposit(&mut self, index: InventoryIndex, amount: u32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(MoveToStoragePacket::new(index, amount)),
        }
    }

    /// 0x0365; `index` is the zero based storage index.
    pub fn storage_withdraw(&mut self, index: u16, amount: u32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(MoveFromStoragePacket::new(index + 1, amount)),
        }
    }

    /// 0x0193.
    pub fn storage_close(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(CloseStoragePacket::default()),
        }
    }
}