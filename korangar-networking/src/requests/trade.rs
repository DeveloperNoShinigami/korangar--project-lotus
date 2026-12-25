//! Player trade requests.

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{
    AccountId, RequestTradePacket, TradeAddItemPacket, TradeAnswerPacket, TradeCancelPacket, TradeCommitPacket, TradeLockPacket,
};

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    pub fn request_trade(&mut self, account_id: AccountId) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(RequestTradePacket::new(account_id)),
        }
    }

    /// `accept`: result 3, else 4.
    pub fn answer_trade(&mut self, accept: bool) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(TradeAnswerPacket::new(if accept { 3 } else { 4 })),
        }
    }

    /// `index`: the raw wire index (0 = zeny, else inventory index + 2).
    pub fn trade_add_item(&mut self, index: u16, amount: i32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(TradeAddItemPacket::new(index, amount)),
        }
    }

    pub fn trade_lock(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(TradeLockPacket::default()),
        }
    }

    pub fn trade_cancel(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(TradeCancelPacket::default()),
        }
    }

    pub fn trade_commit(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(TradeCommitPacket::default()),
        }
    }
}
