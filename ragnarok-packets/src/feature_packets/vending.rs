//! Player vending and buying store packets (w3-r14-cart-vending). Lengths from the kro_c1.exe packet length table
//! (registrations through 0x478A90); item and cart indices are the client index + 2 on the wire ([`InventoryIndex`]).
//! 0x0132 (shop sign removed) is registered by the sprites slice and routed to the vending event there.

use crate::*;

/// One row of 0x0B3D (64 bytes, handler 0x803E10 stride 0x40).
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct VendItem {
    pub price: u32,
    pub amount: u16,
    pub index: InventoryIndex,
    pub item_type: u8,
    pub item_id: ItemId,
    pub identified: u8,
    pub damaged: u8,
    pub cards: [u32; 4],
    pub options: [ItemOptions; 5],
    pub location: u32,
    pub view_sprite: u16,
    pub refine: u8,
    pub grade: u8,
}

/// One row of 0x0B40 (58 bytes, handler 0x804130 stride 0x3A).
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct MyVendItem {
    pub price: u32,
    pub index: InventoryIndex,
    pub amount: u16,
    pub item_type: u8,
    pub item_id: ItemId,
    pub identified: u8,
    pub damaged: u8,
    pub cards: [u32; 4],
    pub options: [ItemOptions; 5],
    pub refine: u8,
    pub grade: u8,
}

/// One row of 0x0136 (57 bytes, handler 0x7E0BF0 stride 0x39): the refine sits before the cards, no grade.
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct MyVendItemOld {
    pub price: u32,
    pub index: InventoryIndex,
    pub amount: u16,
    pub item_type: u8,
    pub item_id: ItemId,
    pub identified: u8,
    pub damaged: u8,
    pub refine: u8,
    pub cards: [u32; 4],
    pub options: [ItemOptions; 5],
}

/// ZC_PC_PURCHASE_MYITEMLIST (handler 0x7E0BF0, table entry 0x7AAE4C -> case 0x7A6CC8): the own stall,
/// n = (len - 8) / 57.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0136)]
#[variable_length]
pub struct MyVendingListOldPacket {
    pub account_id: AccountId,
    #[repeating_remaining]
    pub items: Vec<MyVendItemOld>,
}

/// ZC_OPENSTORE (handler 0x7A69EC): the stall slot count (Vending skill level + 2); 0x84FCA0 then MakeWindow 0x29.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x012D)]
pub struct OpenStorePacket {
    pub count: u16,
}

/// CZ_REQ_CLOSESTORE (mode message 0x51, 0x790A77).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x012E)]
pub struct CloseStorePacket {}

/// CZ_REQ_BUY_FROMMC (mode message 0x54, 0x790CEC): the item list of a shop sign.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0130)]
pub struct VendingListRequestPacket {
    pub account_id: AccountId,
}

/// ZC_STORE_ENTRY (handler 0x7A6C09, 86 bytes): strncpy 80 then actor SendMsg 0x37 (the shop sign).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0131)]
pub struct StoreEntryPacket {
    pub account_id: AccountId,
    #[length(80)]
    pub name: String,
}

/// ZC_PC_PURCHASE_RESULT_FROMMC (handler 0x7E0E80).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0135)]
pub struct VendingBuyResultPacket {
    pub index: u16,
    pub amount: u16,
    pub result: u8,
}

/// ZC_DELETEITEM_FROM_MCSTORE (handler 0x7A6CD9 -> 0x79FE40 with time32(), no buyer and no zeny).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0137)]
pub struct VendingSoldPacket {
    pub index: InventoryIndex,
    pub amount: u16,
}

/// ZC_DELETEITEM_FROM_MCSTORE2 (handler 0x7A6D05 -> 0x79FE40).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09E5)]
pub struct VendingSold2Packet {
    pub index: InventoryIndex,
    pub amount: u16,
    pub buyer: u32,
    pub date: u32,
    pub zeny: i32,
}

/// ZC_ACK_OPENSTORE2 (handler 0x7A6AB5): 0 opened, 1 failed (box MSI 2639), 3 bad cell (chat MSI 3229).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A28)]
pub struct OpenStoreResultPacket {
    pub result: u8,
}

/// ZC_PC_PURCHASE_ITEMLIST_FROMMC2 (handlers 0x803E10 / 0x7EB060): windows 0x2B and 0x2C.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B3D)]
#[variable_length]
pub struct VendingListPacket {
    pub account_id: AccountId,
    pub vender_id: u32,
    #[repeating_remaining]
    pub items: Vec<VendItem>,
}

/// ZC_PC_PURCHASE_MYITEMLIST (handler 0x804130 -> 0x7EB330): the own stall (what rAthena 20220406 sends).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B40)]
#[variable_length]
pub struct MyVendingListPacket {
    pub account_id: AccountId,
    #[repeating_remaining]
    pub items: Vec<MyVendItem>,
}

/// One stall row of 0x01B2 (0x790B43: cart index, amount, price).
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct OpenStoreItem {
    pub index: InventoryIndex,
    pub amount: u16,
    pub price: u32,
}

/// CZ_REQ_OPENSTORE2 (mode message 0x52, 0x790AA7): length 8 n + 0x55, name strncpy 0x4F, `open` 1 with items.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01B2)]
#[variable_length]
pub struct OpenStoreRequestPacket {
    #[length(80)]
    pub name: String,
    pub open: u8,
    #[repeating_remaining]
    pub items: Vec<OpenStoreItem>,
}

/// One row of 0x0801 (0x790C43: amount, then the vend index).
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct VendingBuyItem {
    pub amount: u16,
    pub index: InventoryIndex,
}

/// CZ_PC_PURCHASE_ITEMLIST_FROMMC2 (mode message 0x53, 0x790BCB): length 4 n + 12.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0801)]
#[variable_length]
pub struct VendingBuyPacket {
    pub account_id: AccountId,
    pub vender_id: u32,
    #[repeating_remaining]
    pub items: Vec<VendingBuyItem>,
}

/// One row of 0x0813 / 0x0818 (11 bytes).
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct BuyingStoreItem {
    pub price: u32,
    pub amount: u16,
    pub item_type: u8,
    pub item_id: ItemId,
}

/// ZC_BUYING_STORE_OPEN (handler 0x7CD450): slots clamp(count, 2, 5) -> [0x1134B48], MakeWindow 0xAE.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0810)]
pub struct BuyingStoreOpenPacket {
    pub count: u8,
}

/// One row of 0x0811 (0x793194: item id = atoi of the item name key, amount, price).
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct BuyingStoreRequestItem {
    pub item_id: ItemId,
    pub amount: u16,
    pub price: u32,
}

/// CZ_REQ_OPEN_BUYING_STORE (mode message 0x104, 0x7930CA): length 10 n + 0x59.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0811)]
#[variable_length]
pub struct BuyingStoreRequestPacket {
    pub zeny_limit: u32,
    pub open: u8,
    #[length(80)]
    pub name: String,
    #[repeating_remaining]
    pub items: Vec<BuyingStoreRequestItem>,
}

/// ZC_FAILED_OPEN_BUYING_STORE_TO_BUYER (handler 0x7BD4E0).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0812)]
pub struct BuyingStoreOpenFailedPacket {
    pub result: u16,
    pub weight: u32,
}

/// ZC_MYITEMLIST_BUYING_STORE (handler 0x7C5B60): MakeWindow 0xB0.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0813)]
#[variable_length]
pub struct MyBuyingStorePacket {
    pub account_id: AccountId,
    pub zeny_limit: u32,
    #[repeating_remaining]
    pub items: Vec<BuyingStoreItem>,
}

/// ZC_BUYING_STORE_ENTRY (handler 0x7B8300, 86 bytes): actor SendMsg 0x8D (the buying shop sign).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0814)]
pub struct BuyingStoreEntryPacket {
    pub account_id: AccountId,
    #[length(80)]
    pub name: String,
}

/// CZ_REQ_CLOSE_BUYING_STORE (mode message 0x10E, 0x79320C).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0815)]
pub struct BuyingStoreClosePacket {}

/// ZC_DISAPPEAR_BUYING_STORE_ENTRY (handler 0x7BABE0): actor SendMsg 0x8E.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0816)]
pub struct BuyingStoreDisappearPacket {
    pub account_id: AccountId,
}

/// CZ_REQ_CLICK_TO_BUYING_STORE (mode message 0x110, 0x79326C).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0817)]
pub struct BuyingStoreListRequestPacket {
    pub account_id: AccountId,
}

/// ZC_ACK_ITEMLIST_BUYING_STORE (handler 0x7B2110): windows 0xB1, 0xB2 and 0xB3.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0818)]
#[variable_length]
pub struct BuyingStoreListPacket {
    pub account_id: AccountId,
    pub store_id: u32,
    pub zeny_limit: u32,
    #[repeating_remaining]
    pub items: Vec<BuyingStoreItem>,
}

/// One row of 0x0819 (0x793333: inventory index, item id, amount).
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct BuyingStoreSellItem {
    pub index: InventoryIndex,
    pub item_id: ItemId,
    pub amount: u16,
}

/// CZ_REQ_TRADE_BUYING_STORE (mode message 0x111, 0x7932AB): length 8 n + 12.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0819)]
#[variable_length]
pub struct BuyingStoreSellPacket {
    pub account_id: AccountId,
    pub store_id: u32,
    #[repeating_remaining]
    pub items: Vec<BuyingStoreSellItem>,
}

/// ZC_FAILED_TRADE_BUYING_STORE_TO_BUYER (handler 0x7BD6A0): 3 MSI 1743, 4 MSI 1744, then window 0xB0 deleted.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x081A)]
pub struct BuyingStoreBuyerFailedPacket {
    pub result: u16,
}

/// ZC_ITEM_DELETE_BUYING_STORE (handler 0x7C0AD0): the seller's inventory item sold (chat MSI 1746, 0xFFFF64).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x081C)]
pub struct BuyingStoreItemDeletePacket {
    pub index: InventoryIndex,
    pub amount: u16,
    pub price: u32,
}

/// ZC_FAILED_TRADE_BUYING_STORE_TO_SELLER (handler 0x7BD740): 5 MSI 57, 6 MSI 1747 (item name), 7 MSI 1745.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0824)]
pub struct BuyingStoreSellerFailedPacket {
    pub result: u16,
    pub item_id: ItemId,
}

/// ZC_UPDATE_ITEM_FROM_BUYING_STORE2 (handler 0x7A9117 -> 0x7A02E0, 24 bytes).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09E6)]
pub struct BuyingStoreUpdatePacket {
    pub item_id: ItemId,
    pub amount: u16,
    pub zeny: u32,
    pub zeny_limit: u32,
    pub seller: u32,
    pub date: u32,
}

// The reopened and timed stalls of kRO (rAthena never sends them; dispatcher cases 0x7A9EEA, 0x7AA0CB, 0x7AA074,
// 0x7AA0BA, 0x7AA0DF, 0x7AA062 and the 0x7F6B50 result).

/// The stall to reopen (handler 0x803D30): slots clamp(3, 13) -> [0x1134B44]; MakeWindow 0x29 and 0x620420 with
/// the inventory indices the mirror then lists (0x89A500).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A7E)]
#[variable_length]
pub struct ReopenStorePacket {
    pub slots: u8,
    #[repeating_remaining]
    pub indices: Vec<InventoryIndex>,
}

/// The buying store to reopen (handler 0x803C50): slots clamp(2, 5) -> [0x1134B48], MakeWindow 0xAE + 0x620420(0, 0).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A93)]
pub struct ReopenBuyingStorePacket {
    pub slots: u8,
}

/// The result of a reopen (handler 0x7F6B50): `kind` 0x64 vending, 0x65 buying store.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A81)]
pub struct ReopenResultPacket {
    pub kind: u8,
    pub result: u8,
}

/// A store actor gone (handler 0x806190): the actor with [actor+0x110] == `id` is removed (mode message 0xD).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A8A)]
pub struct StoreActorRemovedPacket {
    pub id: u32,
}

/// One row of 0x0A8D (63 bytes, 0x7FC390 stride 0x3F).
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct TimedVendItem {
    pub price: u32,
    pub amount: u16,
    pub index: InventoryIndex,
    pub item_type: u8,
    pub item_id: ItemId,
    pub identified: u8,
    pub damaged: u8,
    pub refine: u8,
    pub cards: [u32; 4],
    pub options: [ItemOptions; 5],
    pub location: u32,
    pub view_sprite: u16,
}

/// The timed stall (handler 0x7FC390): `own` 1 fills the own shop 0x2D (0x620310, 0x622CF0(`milliseconds`)), else the
/// shop 0x2B (0x622D10) and the purchase list 0x2C.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A8D)]
#[variable_length]
pub struct TimedVendingListPacket {
    pub account_id: AccountId,
    pub store_id: u32,
    pub own: u8,
    pub milliseconds: u32,
    #[repeating_remaining]
    pub items: Vec<TimedVendItem>,
}

/// One row of 0x0B62 (64 bytes, 0x7EAB20 stride 0x40): cards at +0xF, options at +0x1F, refine +0x3E, grade +0x3F.
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct TimedVendItem2 {
    pub price: u32,
    pub amount: u16,
    pub index: InventoryIndex,
    pub item_type: u8,
    pub item_id: ItemId,
    pub identified: u8,
    pub damaged: u8,
    pub cards: [u32; 4],
    pub options: [ItemOptions; 5],
    pub location: u32,
    pub view_sprite: u16,
    pub refine: u8,
    pub grade: u8,
}

/// 0x0A8D with 64-byte rows (0x7FC050 -> 0x7EAB20).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B62)]
#[variable_length]
pub struct TimedVendingList2Packet {
    pub account_id: AccountId,
    pub store_id: u32,
    pub own: u8,
    pub milliseconds: u32,
    #[repeating_remaining]
    pub items: Vec<TimedVendItem2>,
}

/// The timed buying store (handler 0x7FBCC0): `own` 1 -> 0xB0 (0x620310, SendMsg 0x77 limit, 0x622CF0), else 0xB1
/// (0x622D10) / 0xB2 / 0xB3. The item index of a row is its 1-based row number.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A91)]
#[variable_length]
pub struct TimedBuyingListPacket {
    pub account_id: AccountId,
    pub store_id: u32,
    pub own: u8,
    pub milliseconds: u32,
    pub zeny_limit: u32,
    pub unread: u32,
    #[repeating_remaining]
    pub items: Vec<BuyingStoreItem>,
}

/// The reopened stall's setup (mode message 0x128, 0x793F47): length 8 n + 0x58, the chosen cell.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A7F)]
#[variable_length]
pub struct ReopenStoreRequestPacket {
    #[length(80)]
    pub name: String,
    pub x: u16,
    pub y: u16,
    #[repeating_remaining]
    pub items: Vec<OpenStoreItem>,
}

/// The reopened buying store's setup (mode message 0x12A, 0x794077): length 10 n + 0x60.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A92)]
#[variable_length]
pub struct ReopenBuyingStoreRequestPacket {
    pub zeny_limit: u32,
    pub unused: u32,
    #[length(80)]
    pub name: String,
    pub x: u16,
    pub y: u16,
    #[repeating_remaining]
    pub items: Vec<BuyingStoreRequestItem>,
}

/// The reopen cancelled (mode message 0x129, 0x79405A).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A8C)]
pub struct ReopenStoreCancelPacket {}

/// The buying store reopen cancelled (mode message 0x12B, 0x7941CE).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A94)]
pub struct ReopenBuyingStoreCancelPacket {}

/// The timed stall closed by its owner (mode message 0x12D, 0x7941EB): the store id [+0xEC].
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A80)]
pub struct TimedStoreCloseRequestPacket {
    pub store_id: u32,
}

#[cfg(test)]
mod tests {
    use ragnarok_bytes::{ByteReader, FixedByteSize};

    use super::*;

    #[test]
    fn own_stall_0136() {
        // 0x7E0BF0: rows of 0x39 bytes after an 8 byte header; 0x0B40 (0x7EB330) rows are 0x3A.
        assert_eq!(MyVendItemOld::size_in_bytes(), 57);
        assert_eq!(MyVendItem::size_in_bytes(), 58);
        let mut bytes = vec![0x36, 0x01, 65, 0, 0x78, 0x56, 0x34, 0x12];
        let mut row = [0u8; 57];
        row[0..4].copy_from_slice(&120u32.to_le_bytes());
        row[4..6].copy_from_slice(&5u16.to_le_bytes());
        row[6..8].copy_from_slice(&7u16.to_le_bytes());
        row[9..13].copy_from_slice(&909u32.to_le_bytes());
        row[13] = 1;
        row[15] = 4;
        row[16..20].copy_from_slice(&4001u32.to_le_bytes());
        bytes.extend_from_slice(&row);
        let packet = MyVendingListOldPacket::packet_from_bytes(&mut ByteReader::without_metadata(&bytes)).unwrap();
        assert_eq!(packet.account_id.0, 0x12345678);
        assert_eq!(packet.items.len(), 1);
        let item = &packet.items[0];
        assert_eq!((item.price, item.index.0, item.amount, item.item_id.0), (120, 3, 7, 909));
        assert_eq!((item.identified, item.refine, item.cards[0]), (1, 4, 4001));
    }

    #[test]
    fn timed_and_reopen_layouts() {
        use ragnarok_bytes::ByteWriter;
        // 0x7FC390 rows 0x3F, 0x7EAB20 rows 0x40, 0x7FBCC0 rows 11 after a 25 byte header.
        assert_eq!(TimedVendItem::size_in_bytes(), 63);
        assert_eq!(TimedVendItem2::size_in_bytes(), 64);
        assert_eq!(BuyingStoreItem::size_in_bytes(), 11);
        let mut bytes = vec![0x7E, 0x0A, 9, 0, 5, 4, 0, 7, 0];
        let packet = ReopenStorePacket::packet_from_bytes(&mut ByteReader::without_metadata(&bytes)).unwrap();
        assert_eq!((packet.slots, packet.indices.iter().map(|index| index.0).collect::<Vec<_>>()), (5, vec![2, 5]));
        bytes = vec![0x91, 0x0A, 36, 0, 1, 0, 0, 0, 2, 0, 0, 0, 1, 0x10, 0x27, 0, 0, 100, 0, 0, 0, 0, 0, 0, 0];
        bytes.extend_from_slice(&[50, 0, 0, 0, 3, 0, 3, 0xF5, 2, 0, 0]);
        let packet = TimedBuyingListPacket::packet_from_bytes(&mut ByteReader::without_metadata(&bytes)).unwrap();
        assert_eq!((packet.own, packet.milliseconds, packet.zeny_limit, packet.items[0].item_id.0), (1, 10000, 100, 757));
        // 0x0A7F: 0x58 + 8 n.
        let mut writer = ByteWriter::new();
        ReopenStoreRequestPacket {
            name: "shop".to_owned(),
            x: 150,
            y: 160,
            items: vec![OpenStoreItem {
                index: InventoryIndex(3),
                amount: 2,
                price: 10,
            }],
        }
        .packet_to_bytes(&mut writer)
        .unwrap();
        assert_eq!(writer.as_slice().len(), 0x58 + 8);
        assert_eq!(&writer.as_slice()[84..90], &[150, 0, 160, 0, 5, 0]);
        let mut writer = ByteWriter::new();
        ReopenBuyingStoreRequestPacket {
            zeny_limit: 1000,
            unused: 0,
            name: "buy".to_owned(),
            x: 1,
            y: 2,
            items: vec![],
        }
        .packet_to_bytes(&mut writer)
        .unwrap();
        assert_eq!(writer.as_slice().len(), 0x60);
    }
}
