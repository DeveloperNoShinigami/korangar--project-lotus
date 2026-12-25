//! Events of the Kafra storage (`NetworkEvent::Storage`). Storage indices are zero based (wire value - 1).

use ragnarok_packets::GuildStorageLogEntry;

use crate::{InventoryItem, NoMetadata};

#[derive(Debug)]
pub enum StorageEvent {
    /// 0x00F2: the window opens with this count footer.
    Count { current: u16, maximum: u16 },
    /// 0x0B08..0x0B0B with inventory type 2 or 3: the stored items. Their `index` is the wire index - 2, so the
    /// storage index is `index.0.wrapping_add(1)`.
    Items { items: Vec<InventoryItem<NoMetadata>> },
    /// 0x0B44: an item entered the storage (`index` zero based).
    ItemAdded { index: u16, item: InventoryItem<NoMetadata> },
    /// 0x00F6.
    ItemRemoved { index: u16, amount: u32 },
    /// 0x00F8.
    Closed,
    /// 0x09DA (the guild storage log window 0xFD).
    GuildLog { result: u16, entries: Vec<GuildStorageLogEntry> },
}