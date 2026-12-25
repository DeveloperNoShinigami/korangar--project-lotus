//! Pushcart requests. Cart and inventory indices are zero based ([`InventoryIndex`] adds 2 on the wire).

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{
    ChangeCartPacket, InventoryIndex, MoveCartToGuildStoragePacket, MoveCartToStoragePacket, MoveFromCartPacket, MoveGuildStorageToCartPacket,
    MoveStorageToCartPacket, MoveToCartPacket, SelectCartAnswerPacket,
};

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    /// 0x0126: inventory -> cart.
    pub fn cart_put(&mut self, index: InventoryIndex, amount: u32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(MoveToCartPacket::new(index, amount)),
        }
    }

    /// 0x0127: cart -> inventory (`index` the zero based cart index).
    pub fn cart_take(&mut self, index: u16, amount: u32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(MoveFromCartPacket::new(InventoryIndex(index), amount)),
        }
    }

    /// 0x0128, or 0x09E4 in guild storage mode (0x78F695): storage -> cart (`index` the zero based storage index).
    pub fn cart_from_storage(&mut self, index: u16, amount: u32, guild: bool) -> Result<(), NotConnectedError> {
        match (self.map_server_packet_version()?, guild) {
            (SupportedPacketVersion::_20220406, false) => self.send_map_server_packet(MoveStorageToCartPacket::new(index + 1, amount)),
            (SupportedPacketVersion::_20220406, true) => self.send_map_server_packet(MoveGuildStorageToCartPacket::new(index + 1, amount)),
        }
    }

    /// 0x0129, or 0x09E3 in guild storage mode (0x78F729): cart -> storage (`index` the zero based cart index).
    pub fn cart_to_storage(&mut self, index: u16, amount: u32, guild: bool) -> Result<(), NotConnectedError> {
        match (self.map_server_packet_version()?, guild) {
            (SupportedPacketVersion::_20220406, false) => self.send_map_server_packet(MoveCartToStoragePacket::new(InventoryIndex(index), amount)),
            (SupportedPacketVersion::_20220406, true) => {
                self.send_map_server_packet(MoveCartToGuildStoragePacket::new(InventoryIndex(index), amount))
            }
        }
    }

    /// 0x01AF.
    pub fn cart_change(&mut self, number: u16) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(ChangeCartPacket::new(number)),
        }
    }

    /// 0x0980.
    pub fn cart_select(&mut self, identity: u32, kind: u8) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(SelectCartAnswerPacket::new(identity, kind)),
        }
    }
}
