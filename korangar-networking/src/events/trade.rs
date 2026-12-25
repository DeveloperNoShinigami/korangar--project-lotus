//! Events of the player trade (`NetworkEvent::Trade`).

use ragnarok_packets::ItemId;

#[derive(Debug)]
pub enum TradeEvent {
    /// 0x01F4: another player asks for a deal.
    Requested { name: String, character_id: u32, level: u16 },
    /// 0x01F5: answer to a deal request (3 opens the trade window).
    RequestResult { result: u8, character_id: u32, level: u16 },
    /// 0x00EA: answer to an added item (index 0 = the zeny, else the inventory index + 2).
    AddItemResult { index: u16, result: u8 },
    /// 0x00EC: 0 = own side locked, 1 = the partner locked.
    Locked { who: u8 },
    /// 0x00EE.
    Cancelled,
    /// 0x00F0: 0 = success.
    Completed { result: u8 },
    /// 0x0B42: the partner put an item (or the zeny when `item_id` is 0) into the deal.
    ItemAdded {
        item_id: ItemId,
        item_type: u8,
        amount: i32,
        identified: bool,
        damaged: bool,
        refine: u8,
        cards: [u32; 4],
    },
}
