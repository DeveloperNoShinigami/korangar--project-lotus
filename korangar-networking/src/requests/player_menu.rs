//! Requests of the player right-click menu.

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{
    AccountId, AdoptionRequestPacket, GmCloseShopPacket, GmKickPacket, GmMannerPointPacket, GmRemoveEquipmentPacket,
    RequestEquipmentViewPacket,
};

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    /// 0x02D6.
    pub fn request_equipment_view(&mut self, account_id: AccountId) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(RequestEquipmentViewPacket::new(account_id)),
        }
    }

    /// 0x00CC.
    pub fn gm_kick(&mut self, account_id: AccountId) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(GmKickPacket::new(account_id)),
        }
    }

    /// 0x07F5.
    pub fn gm_remove_equipment(&mut self, account_id: AccountId) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(GmRemoveEquipmentPacket::new(account_id)),
        }
    }

    /// 0x0149: `kind` 0 good, 1 bad.
    pub fn gm_manner_point(&mut self, account_id: AccountId, kind: u8, value: u16) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(GmMannerPointPacket::new(account_id, kind, value)),
        }
    }

    /// 0x01F9.
    pub fn request_adoption(&mut self, account_id: AccountId) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(AdoptionRequestPacket::new(account_id)),
        }
    }

    /// 0x0AF9.
    pub fn gm_close_shop(&mut self, account_id: AccountId) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(GmCloseShopPacket::new(account_id)),
        }
    }
}
