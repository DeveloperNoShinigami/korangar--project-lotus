//! Roulette requests (w4-r23-cash-bank-misc).

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{RouletteClaimRequestPacket, RouletteCloseRequestPacket, RouletteInfoRequestPacket, RouletteOpenRequestPacket, RouletteSpinRequestPacket};

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    /// 0x0A19.
    pub fn roulette_open(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(RouletteOpenRequestPacket::default()),
        }
    }

    /// 0x0A1B.
    pub fn roulette_info(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(RouletteInfoRequestPacket::default()),
        }
    }

    /// 0x0A1D.
    pub fn roulette_close(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(RouletteCloseRequestPacket::default()),
        }
    }

    /// 0x0A1F.
    pub fn roulette_spin(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(RouletteSpinRequestPacket::default()),
        }
    }

    /// 0x0A21.
    pub fn roulette_claim(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(RouletteClaimRequestPacket::new(1)),
        }
    }
}

