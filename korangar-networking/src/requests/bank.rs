//! Bank requests (w4-r23-cash-bank-misc). Sent through `send_logged` so the MCP `sent` op (kg_cash_shop) shows the exact bytes (w5-fix-10).

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{BankCheckRequestPacket, BankCloseRequestPacket, BankDepositRequestPacket, BankOpenRequestPacket, BankWithdrawRequestPacket};

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    /// 0x09B6.
    pub fn bank_open(&mut self, account_id: u32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_logged(BankOpenRequestPacket::new(account_id)),
        }
    }

    /// 0x09B8.
    pub fn bank_close(&mut self, account_id: u32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_logged(BankCloseRequestPacket::new(account_id)),
        }
    }

    /// 0x09AB.
    pub fn bank_check(&mut self, account_id: u32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_logged(BankCheckRequestPacket::new(account_id)),
        }
    }

    /// 0x09A7.
    pub fn bank_deposit(&mut self, account_id: u32, money: i32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_logged(BankDepositRequestPacket::new(account_id, money)),
        }
    }

    /// 0x09A9.
    pub fn bank_withdraw(&mut self, account_id: u32, money: i32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_logged(BankWithdrawRequestPacket::new(account_id, money)),
        }
    }
}

