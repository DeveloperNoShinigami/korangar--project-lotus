//! Store search packets (Universal Catalog, w3-r14-cart-vending). Lengths from the kro_c1.exe packet length table.

use crate::*;

/// CZ_SEARCH_STORE_INFO (sent at 0x5DBEA0): length 4 (items + cards) + 0xF; `kind` 0 sell, 1 buy ([esi+0xC4]),
/// prices from the two price edits (atoi), then the item ids and the card ids.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0835)]
#[variable_length]
pub struct SearchStorePacket {
    pub kind: u8,
    pub maximum_price: u32,
    pub minimum_price: u32,
    pub item_count: u8,
    pub card_count: u8,
    #[repeating_remaining]
    pub ids: Vec<u32>,
}

/// ZC_SEARCH_STORE_INFO_FAILED (handler 0x7D2560).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0837)]
pub struct SearchStoreFailedPacket {
    pub reason: u8,
}

/// CZ_SEARCH_STORE_INFO_NEXT_PAGE (sent at 0x5DB7B2).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0838)]
pub struct SearchStoreNextPagePacket {}

/// ZC_OPEN_SEARCH_STORE_INFO (handler 0x7CD590): [0x1139462] = effect (word +2), [0x113945C] = remaining uses
/// (byte +4), MakeWindow 0xB5.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x083A)]
pub struct SearchStoreOpenPacket {
    pub effect: u16,
    pub uses: u8,
}

/// CZ_CLOSE_SEARCH_STORE_INFO (sent at 0x5DBA53).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x083B)]
pub struct SearchStoreClosePacket {}

/// CZ_SSILIST_ITEM_CLICK (sent at 0x5D168F).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x083C)]
pub struct SearchStoreClickPacket {
    pub account_id: AccountId,
    pub store_id: u32,
    pub item_id: ItemId,
}

/// ZC_SSILIST_ITEM_CLICK_ACK (handler 0x7A916C): x / y -> [0x1139464] / [0x1139468].
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x083D)]
pub struct SearchStoreClickAckPacket {
    pub x: i16,
    pub y: i16,
}

/// One result row of 0x0B64 (142 bytes, handler 0x7D1F00 stride 0x8E).
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct SearchStoreResult {
    pub store_id: u32,
    pub account_id: AccountId,
    #[length(80)]
    pub shop_name: String,
    pub item_id: ItemId,
    pub item_type: u8,
    pub price: u32,
    pub amount: u16,
    pub cards: [u32; 4],
    pub options: [ItemOptions; 5],
    pub refine: u8,
    pub grade: u8,
}

/// ZC_SEARCH_STORE_INFO_ACK (handler 0x7D1F00).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B64)]
#[variable_length]
pub struct SearchStoreResultPacket {
    pub first_page: u8,
    pub next_page: u8,
    pub uses: u8,
    #[repeating_remaining]
    pub results: Vec<SearchStoreResult>,
}
