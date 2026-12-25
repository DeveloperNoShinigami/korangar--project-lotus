//! Events of the pushcart (`NetworkEvent::Cart`). Cart indices are zero based (wire value - 2).

use crate::{InventoryItem, NoMetadata};

#[derive(Debug)]
pub enum CartEvent {
    /// 0x0121: count, maximum, weight and maximum weight (the exe keeps the weights / 10).
    Count { count: u16, maximum: u16, weight: u32, maximum_weight: u32 },
    /// 0x0B08..0x0B0B with inventory type 1: the cart items (`index` zero based).
    Items { items: Vec<InventoryItem<NoMetadata>> },
    /// 0x0B45: an item entered the cart (`item.index` zero based).
    ItemAdded { item: InventoryItem<NoMetadata> },
    /// 0x0125.
    ItemRemoved { index: u16, amount: u32 },
    /// 0x012B.
    Off,
    /// 0x012C.
    AddFailed { result: u8 },
    /// 0x097F: the cart looks to pick from.
    SelectCart { identity: u32, carts: Vec<u8> },
    /// 0x09BB: result 1 turns guild storage mode on.
    GuildStorageOpen { result: u16, permission: u16 },
    /// 0x09BF: guild storage mode off.
    GuildStorageClose { result: u16 },
}
