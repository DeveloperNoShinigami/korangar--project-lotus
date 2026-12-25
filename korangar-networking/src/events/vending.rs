//! Events of player vending and the buying store (`NetworkEvent::Vending`). Item indices are zero based (wire - 2).

use ragnarok_packets::ItemId;

use crate::{InventoryItem, NoMetadata};

/// A priced row of a stall or a buying store: `item.index` is the vend index (vending) or the row (buying store);
/// `amount` is the stock (vending) or the wanted amount (buying store).
#[derive(Debug, Clone)]
pub struct ShopRow {
    pub item: InventoryItem<NoMetadata>,
    pub amount: u32,
    pub price: u32,
}

#[derive(Debug)]
pub enum VendingEvent {
    /// 0x012D: the stall setup may open with `count` slots.
    OpenStore { count: u16 },
    /// 0x0131 / 0x0814: a shop sign above `account_id`.
    Sign { account_id: u32, name: String, buying: bool },
    /// 0x0132 / 0x0816: the shop sign of `account_id` goes away (the entity stays).
    SignRemoved { account_id: u32, buying: bool },
    /// 0x0135.
    BuyResult { index: u16, amount: u16, result: u8 },
    /// 0x0137 / 0x09E5: a stall item sold (`index` the zero based cart index).
    Sold { index: u16, amount: u16, buyer: u32, date: u32, zeny: i32 },
    /// 0x0A28.
    OpenResult { result: u8 },
    /// 0x0B3D: the items of another player's stall.
    List { account_id: u32, vender_id: u32, rows: Vec<ShopRow> },
    /// 0x0B40 / 0x0136: the own stall; `packet` is the opcode it came in.
    MyList { account_id: u32, rows: Vec<ShopRow>, packet: u16 },
    /// 0x0810.
    BuyingOpen { count: u8 },
    /// 0x0812.
    BuyingOpenFailed { result: u16, weight: u32 },
    /// 0x0813: the own buying store.
    MyBuyingList { account_id: u32, zeny_limit: u32, rows: Vec<ShopRow> },
    /// 0x0818: another player's buying store.
    BuyingList { account_id: u32, store_id: u32, zeny_limit: u32, rows: Vec<ShopRow> },
    /// 0x081A.
    BuyingBuyerFailed { result: u16 },
    /// 0x081C (`index` the zero based inventory index).
    BuyingItemDelete { index: u16, amount: u16, price: u32 },
    /// 0x0824.
    BuyingSellerFailed { result: u16, item_id: ItemId },
    /// 0x09E6.
    BuyingUpdate { item_id: ItemId, amount: u16, zeny: u32, zeny_limit: u32, seller: u32, date: u32 },
    /// 0x0A7E (kRO): a stall to reopen with `slots`, the mirror lists the inventory items at `indices`.
    Reopen { slots: u8, indices: Vec<u16> },
    /// 0x0A93 (kRO): a buying store to reopen.
    ReopenBuying { slots: u8 },
    /// 0x0A81 (kRO): the reopen result of a stall (`buying` false, type 0x64) or a buying store (0x65).
    ReopenResult { buying: bool, result: u8 },
    /// 0x0A8A (kRO): the store actor `id` goes away.
    StoreActorRemoved { id: u32 },
    /// 0x0A8D / 0x0B62 (kRO): a timed stall; `own` the player's own.
    TimedList { account_id: u32, store_id: u32, own: bool, milliseconds: u32, rows: Vec<ShopRow>, packet: u16 },
    /// 0x0A91 (kRO): a timed buying store.
    TimedBuyingList { account_id: u32, store_id: u32, own: bool, milliseconds: u32, zeny_limit: u32, rows: Vec<ShopRow> },
}
