//! Attendance and private airship requests (w4-r23-cash-bank-misc).

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{AttendanceClaimRequestPacket, PrivateAirshipRequestPacket};

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    /// 0x0AEF.
    pub fn attendance_claim(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_logged(AttendanceClaimRequestPacket::default()),
        }
    }

    /// 0x0A49.
    pub fn private_airship_request(&mut self, map_name: String, item_id: u32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(PrivateAirshipRequestPacket::new(map_name, item_id)),
        }
    }
}

