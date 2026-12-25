//! Vending and buying store requests. Cart, inventory and vend indices are zero based ([`InventoryIndex`] adds 2).

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{
    AccountId, BuyingStoreClosePacket, BuyingStoreListRequestPacket, BuyingStoreRequestItem, BuyingStoreRequestPacket,
    BuyingStoreSellItem, BuyingStoreSellPacket, CloseStorePacket, InventoryIndex, ItemId, OpenStoreItem, OpenStoreRequestPacket,
    ReopenBuyingStoreCancelPacket, ReopenBuyingStoreRequestPacket, ReopenStoreCancelPacket, ReopenStoreRequestPacket,
    TimedStoreCloseRequestPacket, VendingBuyItem, VendingBuyPacket, VendingListRequestPacket,
};

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    /// 0x012E.
    pub fn vending_close(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(CloseStorePacket::default()),
        }
    }

    /// 0x0130: the item list of a shop sign.
    pub fn vending_list(&mut self, account_id: AccountId) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(VendingListRequestPacket::new(account_id)),
        }
    }

    /// 0x01B2 (0x790AA7): `items` are (cart index, amount, price); `open` false sends an empty name and no items.
    pub fn vending_open(&mut self, name: String, open: bool, items: &[(u16, u16, u32)]) -> Result<(), NotConnectedError> {
        let (name, items) = match open {
            true => (
                name,
                items
                    .iter()
                    .map(|&(index, amount, price)| OpenStoreItem {
                        index: InventoryIndex(index),
                        amount,
                        price,
                    })
                    .collect(),
            ),
            false => (String::new(), Vec::new()),
        };
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(OpenStoreRequestPacket::new(name, open as u8, items)),
        }
    }

    /// 0x0801: `items` are (vend index, amount).
    pub fn vending_buy(&mut self, account_id: AccountId, vender_id: u32, items: &[(u16, u16)]) -> Result<(), NotConnectedError> {
        let items = items
            .iter()
            .map(|&(index, amount)| VendingBuyItem {
                amount,
                index: InventoryIndex(index),
            })
            .collect();
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(VendingBuyPacket::new(account_id, vender_id, items)),
        }
    }

    /// 0x0811 (mode message 0x10F, 0x7930B7): `items` are (item id, amount, price); `open` false (the setup's cancel)
    /// sends limit 0, result 0 and an empty name with the rows.
    pub fn buying_store_open(&mut self, zeny_limit: u32, open: bool, name: String, items: &[(ItemId, u16, u32)]) -> Result<(), NotConnectedError> {
        let items = items
            .iter()
            .map(|&(item_id, amount, price)| BuyingStoreRequestItem { item_id, amount, price })
            .collect();
        let (zeny_limit, name) = match open {
            true => (zeny_limit, name),
            false => (0, String::new()),
        };
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(BuyingStoreRequestPacket::new(zeny_limit, open as u8, name, items)),
        }
    }

    /// 0x0815.
    pub fn buying_store_close(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(BuyingStoreClosePacket::default()),
        }
    }

    /// 0x0817: the wanted list of a buying shop sign.
    pub fn buying_store_list(&mut self, account_id: AccountId) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(BuyingStoreListRequestPacket::new(account_id)),
        }
    }

    /// 0x0819: `items` are (inventory index, item id, amount).
    pub fn buying_store_sell(&mut self, account_id: AccountId, store_id: u32, items: &[(u16, ItemId, u16)]) -> Result<(), NotConnectedError> {
        let items = items
            .iter()
            .map(|&(index, item_id, amount)| BuyingStoreSellItem {
                index: InventoryIndex(index),
                item_id,
                amount,
            })
            .collect();
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(BuyingStoreSellPacket::new(account_id, store_id, items)),
        }
    }

    /// 0x0A7F (mode message 0x128, 0x793F47): the reopened stall at cell (`x`, `y`); `items` are (inventory index,
    /// amount, price).
    pub fn vending_reopen(&mut self, name: String, x: u16, y: u16, items: &[(u16, u16, u32)]) -> Result<(), NotConnectedError> {
        let items = items
            .iter()
            .map(|&(index, amount, price)| OpenStoreItem {
                index: InventoryIndex(index),
                amount,
                price,
            })
            .collect();
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(ReopenStoreRequestPacket::new(name, x, y, items)),
        }
    }

    /// 0x0A92 (mode message 0x12A, 0x794077): `items` are (item id, amount, price).
    pub fn buying_store_reopen(&mut self, zeny_limit: u32, name: String, x: u16, y: u16, items: &[(ItemId, u16, u32)]) -> Result<(), NotConnectedError> {
        let items = items
            .iter()
            .map(|&(item_id, amount, price)| BuyingStoreRequestItem { item_id, amount, price })
            .collect();
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => {
                self.send_map_server_packet(ReopenBuyingStoreRequestPacket::new(zeny_limit, 0, name, x, y, items))
            }
        }
    }

    /// 0x0A8C (mode message 0x129).
    pub fn vending_reopen_cancel(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(ReopenStoreCancelPacket::default()),
        }
    }

    /// 0x0A94 (mode message 0x12B).
    pub fn buying_store_reopen_cancel(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(ReopenBuyingStoreCancelPacket::default()),
        }
    }

    /// 0x0A80 (mode message 0x12D, 0x7941EB): the timed store `store_id` closed.
    pub fn timed_store_close(&mut self, store_id: u32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(TimedStoreCloseRequestPacket::new(store_id)),
        }
    }
}
