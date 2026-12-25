//! Memo and warp point requests (w3-r25-minimap).

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{RememberWarpPointPacket, SelectWarpPointPacket};

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    /// 0x011D CZ_REMEMBER_WARPPOINT (/memo).
    pub fn remember_warp_point(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(RememberWarpPointPacket::default()),
        }
    }

    /// 0x011B CZ_SELECT_WARPPOINT: the chosen row of UIChooseWarpWnd (or "cancel").
    pub fn select_warp_point(&mut self, skill_id: u16, map_name: String) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(SelectWarpPointPacket::new(skill_id, map_name)),
        }
    }
}
