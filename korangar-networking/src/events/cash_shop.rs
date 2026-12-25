//! Events of the cash shop, the NPC cash shop and the limited sale (`NetworkEvent::CashShop`).

use ragnarok_packets::{CashShopTabItem, NpcCashShopItem};

#[derive(Debug)]
pub enum CashShopEvent {
    /// 0x0B6E: the cash shop window opens on `tab` with these points.
    Opened { cash_points: u32, kafra_points: u32, tab: u32 },
    /// 0x08CA: the items of one tab.
    TabItems { tab: u16, items: Vec<CashShopTabItem> },
    /// 0x0849: the result of a purchase (`result` 0 = success).
    BuyResult { item_id: u32, result: u16, cash_points: u32, kafra_points: u32 },
    /// 0x0298: remaining seconds of a timed cash item.
    ItemTime { item_id: u32, seconds: u32 },
    /// 0x0299: a timed cash item expired.
    ItemExpired { index: u16, item_id: u32 },
    /// 0x0287: the list of an NPC cash shop.
    NpcList { cash_points: u32, kafra_points: u32, items: Vec<NpcCashShopItem> },
    /// 0x0289: the result of an NPC cash shop purchase (`error` 0 = success).
    NpcResult { cash_points: u32, kafra_points: u32, error: u16 },
    /// 0x09B5 / 0x09BD: the limited sale tool opened / closed.
    SaleTool { open: bool },
    /// 0x09AD.
    SaleSearch { result: u16, item_id: u32, price: u32 },
    /// 0x09AF.
    SaleAdd { result: u16 },
    /// 0x09B1.
    SaleRemove { failed: bool },
    /// 0x09B2: an item went on sale.
    SaleStarted { item_id: u32, remaining_time: u32 },
    /// 0x09B3: a sale ended.
    SaleEnded { item_id: u32 },
    /// 0x09C4: the remaining amount of a sale item.
    SaleAmount { item_id: u32, amount: u32 },
}
