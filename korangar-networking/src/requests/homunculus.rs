//! Homunculus requests (w4-r20-homunculus). Move uses `request_move_npc` (0x0232), skill up `level_up_skill`.

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{
    EntityId, HomunculusAttackPacket, HomunculusFollowPacket, HomunculusMenuPacket, HomunculusRenamePacket, RequestConfigurationPacket,
};

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    /// 0x022D: 0 info, 1 feed, 2 delete.
    pub fn homunculus_menu(&mut self, command: u8) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(HomunculusMenuPacket::new(command)),
        }
    }

    /// 0x02D8 type 3 (CONFIG_HOMUNCULUS_AUTOFEED): the check box (0x8995D0); the server answers with 0x02D9 type 3.
    pub fn homunculus_auto_feed(&mut self, enabled: bool) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(RequestConfigurationPacket::new(3, u32::from(enabled))),
        }
    }

    pub fn homunculus_rename(&mut self, name: String) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(HomunculusRenamePacket::new(name)),
        }
    }

    pub fn homunculus_attack(&mut self, homunculus: EntityId, target: EntityId) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(HomunculusAttackPacket::new(homunculus, target)),
        }
    }

    pub fn homunculus_follow(&mut self, homunculus: EntityId) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(HomunculusFollowPacket::new(homunculus)),
        }
    }
}
