//! Cash shop requests (w4-r23-cash-bank-misc).

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{CashShopBuyItem, CashShopBuyPacket, CashShopCloseRequestPacket, CashShopListRequestPacket, CashShopOpenRequest1Packet, CashShopOpenRequestPacket, CashShopTabRequestPacket, NpcCashShopBuyItem, NpcCashShopBuyPacket, SaleAddRequest2Packet, SaleAddRequestPacket, SaleCloseRequestPacket, SaleOpenRequestPacket, SaleRefreshRequestPacket, SaleRemoveRequestPacket, SaleSearchPacket};

use std::sync::Mutex;

use ragnarok_bytes::ByteWriter;
use ragnarok_bytes::encoding::UTF_8;
use ragnarok_packets::*;

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

/// The exact bytes of the packets of this feature package that were sent (last 64), for the MCP `sent` op.
static SENT_LOG: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    /// The recorded bytes of the 0x0848 / 0x0AEF / 0x0AFC packets sent so far.
    pub fn sent_packets() -> Vec<Vec<u8>> {
        SENT_LOG.lock().map(|log| log.clone()).unwrap_or_default()
    }

    /// Sends a map server packet and records its bytes.
    pub(crate) fn send_logged(&mut self, packet: impl MapServerPacket) -> Result<(), NotConnectedError> {
        let mut writer = ByteWriter::with_encoding(UTF_8);
        if packet.packet_to_bytes(&mut writer).is_ok()
            && let Ok(mut log) = SENT_LOG.lock()
        {
            if log.len() >= 64 {
                log.remove(0);
            }
            log.push(writer.into_inner());
        }
        self.send_map_server_packet(packet)
    }

    /// 0x0B6D: open the cash shop on `tab`.
    pub fn cash_shop_open(&mut self, tab: u32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(CashShopOpenRequestPacket::new(tab)),
        }
    }

    /// 0x0844: the pre-20200129 open request.
    pub fn cash_shop_open_old(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(CashShopOpenRequest1Packet::default()),
        }
    }

    /// 0x084A.
    pub fn cash_shop_close(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(CashShopCloseRequestPacket::default()),
        }
    }

    /// 0x08C9: asks for every tab list (once per login).
    pub fn cash_shop_list(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(CashShopListRequestPacket::default()),
        }
    }

    /// 0x0846.
    pub fn cash_shop_tab(&mut self, tab: u16) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(CashShopTabRequestPacket::new(tab)),
        }
    }

    /// 0x0848: buy `(item id, amount, tab)` rows with `kafra_points` as the client-side points.
    pub fn cash_shop_buy(&mut self, kafra_points: u32, items: Vec<(u32, u32, u16)>) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_logged(CashShopBuyPacket::new(items.len() as u16, kafra_points, items.into_iter().map(|(item_id, amount, tab)| CashShopBuyItem { item_id, amount, tab }).collect())),
        }
    }

    /// 0x0288: buy `(item id, amount)` rows from an NPC cash shop.
    pub fn npc_cash_shop_buy(&mut self, kafra_points: u32, items: Vec<(u32, u16)>) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(NpcCashShopBuyPacket::new(kafra_points, items.len() as u16, items.into_iter().map(|(item_id, amount)| NpcCashShopBuyItem { amount, item_id }).collect())),
        }
    }

    /// 0x09B4.
    pub fn sale_open(&mut self, account_id: u32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(SaleOpenRequestPacket::new(account_id)),
        }
    }

    /// 0x09BC.
    pub fn sale_close(&mut self, account_id: u32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(SaleCloseRequestPacket::new(account_id)),
        }
    }

    /// 0x09AC.
    pub fn sale_search(&mut self, account_id: u32, name: String) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(SaleSearchPacket::new(account_id, name)),
        }
    }

    /// 0x09AE (0x0A3D with `second`).
    pub fn sale_add(&mut self, account_id: u32, item_id: u32, amount: u32, start_time: u32, hours: u16, second: bool) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => if second { self.send_map_server_packet(SaleAddRequest2Packet::new(account_id, item_id, amount, start_time, hours)) } else { self.send_map_server_packet(SaleAddRequestPacket::new(account_id, item_id, amount, start_time, hours)) },
        }
    }

    /// 0x09B0.
    pub fn sale_remove(&mut self, account_id: u32, item_id: u32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(SaleRemoveRequestPacket::new(account_id, item_id)),
        }
    }

    /// 0x09C3.
    pub fn sale_refresh(&mut self, account_id: u32, item_id: u16) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(SaleRefreshRequestPacket::new(account_id, item_id)),
        }
    }
}

