//! Cash shop packets (w4-r23-cash-bank-misc). Layouts: rathena_2026 `clif.cpp` (clif_cashshop_*, clif_sale_*,
//! clif_parse_cashshop_*, clif_parse_npccashshop_buy) and `packets.hpp` / `packets_struct.hpp`, PACKETVER 20220406
//! (item ids are 32 bit from 20181121; the 0x0B6E/0x0B6D tab field from 20200129). Lengths: `packet_lengths_20220406.rs`.

use crate::*;

// ---- cash shop window (UICashShop*, opened by the tray button / 0x0B6D) ----

/// CZ_SE_CASHSHOP_OPEN2 (0x0B6D, 6 bytes): the cash shop button asks to open on `tab`.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B6D)]
pub struct CashShopOpenRequestPacket {
    pub tab: u32,
}

/// CZ_SE_CASHSHOP_OPEN1 (0x0844, 2 bytes): the pre-20200129 open request (rathena parses both with one handler).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0844)]
pub struct CashShopOpenRequest1Packet {}

/// ZC_SE_CASHSHOP_OPEN (0x0B6E, 14 bytes): the cash shop opens with the account's points and the tab to show.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B6E)]
pub struct CashShopOpenedPacket {
    pub cash_points: u32,
    pub kafra_points: u32,
    pub tab: u32,
}

/// CZ_SE_CASHSHOP_CLOSE (0x084A, 2 bytes).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x084A)]
pub struct CashShopCloseRequestPacket {}

/// CZ_REQ_SE_CASH_TAB_CODE (0x0846, 4 bytes). rathena only answers it for PACKETVER 20110222..20120000.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0846)]
pub struct CashShopTabRequestPacket {
    pub tab: u16,
}

/// CZ_REQ_SE_CASH_ITEM_LIST (0x08C9, 2 bytes): asks for the whole item list once per login.
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x08C9)]
pub struct CashShopListRequestPacket {}

/// One row of 0x08CA.
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct CashShopTabItem {
    pub item_id: u32,
    pub price: u32,
}

/// ZC_ACK_SCHEDULER_CASHITEM (0x08CA, variable): the items of one tab (`tab`: 0 new, 1 popular, 2 limited, 3 rental,
/// 4 permanent, 5 scroll, 6 sale, 7 etc).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x08CA)]
#[variable_length]
pub struct CashShopTabItemsPacket {
    pub count: u16,
    pub tab: u16,
    #[repeating_remaining]
    pub items: Vec<CashShopTabItem>,
}

/// One row of 0x0848.
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct CashShopBuyItem {
    pub item_id: u32,
    pub amount: u32,
    pub tab: u16,
}

/// CZ_SE_PC_BUY_CASHITEM_LIST (0x0848, variable): `kafra_points` is the client's view of the points to spend.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0848)]
#[variable_length]
pub struct CashShopBuyPacket {
    pub count: u16,
    pub kafra_points: u32,
    #[repeating_remaining]
    pub items: Vec<CashShopBuyItem>,
}

/// ZC_SE_PC_BUY_CASHITEM_RESULT (0x0849, 16 bytes): `result` 0 success, 1 system error, 2 not enough cash, 3 unknown item,
/// 4 weight, 5 item count, 6 state, 7 over product total, 8 some failed, 9 rune overcount, 10 each item overcount,
/// 11 unknown, 12 busy.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0849)]
pub struct CashShopBuyResultPacket {
    pub item_id: u32,
    pub result: u16,
    pub cash_points: u32,
    pub kafra_points: u32,
}

/// ZC_CASH_TIME_COUNTER (0x0298, 10 bytes): a timed cash item's remaining seconds.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0298)]
pub struct CashItemTimePacket {
    pub item_id: u32,
    pub seconds: u32,
}

/// ZC_CASH_ITEM_DELETE (0x0299, 8 bytes): a timed cash item expired.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0299)]
pub struct CashItemExpiredPacket {
    pub index: u16,
    pub item_id: u32,
}

// ---- NPC cash shop (`-1` sprite shop type: the Kafra credit points shop) ----

/// One row of 0x0287 (13 bytes).
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct NpcCashShopItem {
    pub price: u32,
    pub discount_price: u32,
    pub item_type: u8,
    pub item_id: u32,
}

/// ZC_PC_CASH_POINT_ITEMLIST (0x0287, variable): the NPC cash shop list.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0287)]
#[variable_length]
pub struct NpcCashShopListPacket {
    pub cash_points: u32,
    pub kafra_points: u32,
    #[repeating_remaining]
    pub items: Vec<NpcCashShopItem>,
}

/// One row of 0x0288.
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct NpcCashShopBuyItem {
    pub amount: u16,
    pub item_id: u32,
}

/// CZ_PC_BUY_CASH_POINT_ITEM (0x0288, variable): buy from the NPC cash shop.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0288)]
#[variable_length]
pub struct NpcCashShopBuyPacket {
    pub kafra_points: u32,
    pub count: u16,
    #[repeating_remaining]
    pub items: Vec<NpcCashShopBuyItem>,
}

/// ZC_PC_CASH_POINT_UPDATE (0x0289, 12 bytes): `error` 0 ok, 1 no NPC, 2 system, 3 weight, 4 trade, 5 item, 6 money,
/// 7 amount, 8 some failed.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0289)]
pub struct NpcCashShopResultPacket {
    pub cash_points: u32,
    pub kafra_points: u32,
    pub error: u16,
}

// ---- limited sale (bargain sale) ----

/// CZ_REQ_OPEN_BARGAIN_SALE_TOOL (0x09B4, 6 bytes).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09B4)]
pub struct SaleOpenRequestPacket {
    pub account_id: u32,
}

/// ZC_OPEN_BARGAIN_SALE_TOOL (0x09B5, 2 bytes).
#[derive(Debug, Clone, Default, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09B5)]
pub struct SaleOpenedPacket {}

/// CZ_REQ_CLOSE_BARGAIN_SALE_TOOL (0x09BC, 6 bytes).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09BC)]
pub struct SaleCloseRequestPacket {
    pub account_id: u32,
}

/// ZC_CLOSE_BARGAIN_SALE_TOOL (0x09BD, 2 bytes).
#[derive(Debug, Clone, Default, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09BD)]
pub struct SaleClosedPacket {}

/// CZ_REQ_CASH_BARGAIN_SALE_ITEM_INFO (0x09AC, variable): search the sale tab for an item name.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09AC)]
#[variable_length]
pub struct SaleSearchPacket {
    pub account_id: u32,
    #[length_remaining]
    pub name: String,
}

/// ZC_ACK_CASH_BARGAIN_SALE_ITEM_INFO (0x09AD, 12 bytes): `result` 0 found.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09AD)]
pub struct SaleSearchResultPacket {
    pub result: u16,
    pub item_id: u32,
    pub price: u32,
}

/// CZ_REQ_APPLY_BARGAIN_SALE_ITEM (0x09AE, 20 bytes; 0x0A3D has the same layout).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09AE)]
pub struct SaleAddRequestPacket {
    pub account_id: u32,
    pub item_id: u32,
    pub amount: u32,
    pub start_time: u32,
    pub hours: u16,
}

/// CZ_REQ_APPLY_BARGAIN_SALE_ITEM2 (0x0A3D, 20 bytes).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A3D)]
pub struct SaleAddRequest2Packet {
    pub account_id: u32,
    pub item_id: u32,
    pub amount: u32,
    pub start_time: u32,
    pub hours: u16,
}

/// ZC_ACK_APPLY_BARGAIN_SALE_ITEM (0x09AF, 4 bytes): 0 success, 1 failed, 2 duplicate.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09AF)]
pub struct SaleAddResultPacket {
    pub result: u16,
}

/// CZ_REQ_REMOVE_BARGAIN_SALE_ITEM (0x09B0, 10 bytes).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09B0)]
pub struct SaleRemoveRequestPacket {
    pub account_id: u32,
    pub item_id: u32,
}

/// ZC_ACK_REMOVE_BARGAIN_SALE_ITEM (0x09B1, 4 bytes): 0 removed, 1 failed.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09B1)]
pub struct SaleRemoveResultPacket {
    pub failed: u16,
}

/// ZC_NOTIFY_BARGAIN_SALE_SELLING (0x09B2, 10 bytes): an item went on sale for `remaining_time` seconds.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09B2)]
pub struct SaleStartedPacket {
    pub item_id: u32,
    pub remaining_time: u32,
}

/// ZC_NOTIFY_BARGAIN_SALE_CLOSE (0x09B3, 6 bytes): an item's sale ended.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09B3)]
pub struct SaleEndedPacket {
    pub item_id: u32,
}

/// CZ_REQ_COUNT_BARGAIN_SALE_ITEM (0x09C3, 8 bytes): refresh the remaining amount of a sale item (rathena reads the
/// account id at +2 and the 16 bit item id at +6).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09C3)]
pub struct SaleRefreshRequestPacket {
    pub account_id: u32,
    pub item_id: u16,
}

/// ZC_ACK_COUNT_BARGAIN_SALE_ITEM (0x09C4, 10 bytes).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09C4)]
pub struct SaleAmountPacket {
    pub item_id: u32,
    pub amount: u32,
}
