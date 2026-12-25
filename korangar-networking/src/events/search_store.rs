//! Events of the store search (`NetworkEvent::SearchStore`).

use ragnarok_packets::AccountId;

use crate::{InventoryItem, NoMetadata};

/// One row of 0x0B64 (stride 0x8E) with its item converted like a storage add.
#[derive(Debug, Clone)]
pub struct SearchStoreRow {
    pub store_id: u32,
    pub account_id: AccountId,
    pub shop_name: String,
    pub item: InventoryItem<NoMetadata>,
    pub amount: u16,
    pub price: u32,
}

#[derive(Debug)]
pub enum SearchStoreEvent {
    /// 0x083A: window 0xB5 opens.
    Open { effect: u16, uses: u8 },
    /// 0x0837.
    Failed { reason: u8 },
    /// 0x0B64: one page of results.
    Results {
        first_page: bool,
        next_page: bool,
        uses: u8,
        rows: Vec<SearchStoreRow>,
    },
    /// 0x083D: the shop position of a clicked row.
    ClickAck { x: i16, y: i16 },
}
