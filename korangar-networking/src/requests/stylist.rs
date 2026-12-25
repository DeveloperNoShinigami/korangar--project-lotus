//! Styling shop and dress room requests (w4-r23-cash-bank-misc).

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{ChangeDressRequestPacket, StyleChange2RequestPacket, StyleChangeRequestPacket, StyleCloseRequestPacket};

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    /// 0x0AFC: buy a style (zero = unchanged); the exe sends the 7 field form.
    pub fn stylist_buy(&mut self, styles: [i16; 7]) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_logged(StyleChange2RequestPacket::new(styles[0], styles[1], styles[2], styles[3], styles[4], styles[5], styles[6])),
        }
    }

    /// 0x0A46: the 6 field form.
    pub fn stylist_buy_old(&mut self, styles: [i16; 6]) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(StyleChangeRequestPacket::new(styles[0], styles[1], styles[2], styles[3], styles[4], styles[5])),
        }
    }

    /// 0x0A48.
    pub fn stylist_close(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(StyleCloseRequestPacket::default()),
        }
    }

    /// 0x0AE8.
    pub fn change_dress(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(ChangeDressRequestPacket::default()),
        }
    }
}

