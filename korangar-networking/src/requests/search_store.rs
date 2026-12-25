//! Store search requests (Universal Catalog).

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{AccountId, ItemId, SearchStoreClickPacket, SearchStoreClosePacket, SearchStoreNextPagePacket, SearchStorePacket};

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    /// 0x0835 (0x5DBEA0): `kind` 0 sell, 1 buy; the item ids then the card ids.
    pub fn search_store(&mut self, kind: u8, maximum_price: u32, minimum_price: u32, items: &[u32], cards: &[u32]) -> Result<(), NotConnectedError> {
        let ids = items.iter().chain(cards).copied().collect();
        let packet = SearchStorePacket::new(kind, maximum_price, minimum_price, items.len() as u8, cards.len() as u8, ids);
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(packet),
        }
    }

    /// 0x0838.
    pub fn search_store_next_page(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(SearchStoreNextPagePacket::default()),
        }
    }

    /// 0x083B.
    pub fn search_store_close(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(SearchStoreClosePacket::default()),
        }
    }

    /// 0x083C.
    pub fn search_store_click(&mut self, account_id: AccountId, store_id: u32, item_id: ItemId) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(SearchStoreClickPacket::new(account_id, store_id, item_id)),
        }
    }
}
