//! Events of the item feature (`NetworkEvent::Items`, w2-r03-items).

use ragnarok_packets::{AccountId, AttackRange, EquipPosition, InventoryIndex, ItemId};

#[derive(Debug)]
pub enum ItemsEvent {
    /// `ZC_USE_ITEM_ACK2`: `amount` is what is left in the slot.
    ItemUsed {
        index: InventoryIndex,
        item_id: ItemId,
        account_id: AccountId,
        amount: u16,
        success: bool,
    },
    /// Unidentified items that the magnifier can appraise.
    IdentifyList { indices: Vec<InventoryIndex> },
    Identified { index: InventoryIndex, success: bool },
    /// Equipment that the used card can be compounded into.
    CompositionList { indices: Vec<InventoryIndex> },
    Composed {
        equip_index: InventoryIndex,
        card_index: InventoryIndex,
        success: bool,
    },
    ReadBook { book_id: u32, page: u32 },
    BoundOnEquip { index: InventoryIndex },
    ItemListWindow { window_type: u32 },
    FavoriteChanged { index: InventoryIndex, favorite: bool },
    MergeList { indices: Vec<InventoryIndex> },
    /// `index` is `None` when the merge failed.
    Merged { index: Option<InventoryIndex>, amount: u16, reason: u8 },
    EquipSwitchList { items: Vec<(InventoryIndex, u32)> },
    EquipSwitchAdded { index: InventoryIndex, position: EquipPosition, success: bool },
    EquipSwitchRemoved { index: InventoryIndex, position: EquipPosition, success: bool },
    EquipSwitchDone { success: bool },
    /// 0x0B15: result 0 = the server asks for confirmation (the expansion consumes `item_id`).
    ExtendInventoryAsk { result: u8, item_id: ItemId },
    ExtendInventoryResult { result: u8 },
    /// 0x0B18: extra inventory slots.
    InventoryExpansion { size: u16 },
    TakeOffAllDone { success: bool },
    ItemOptionChanged {
        index: InventoryIndex,
        refinement_level: u8,
        grade: u8,
        cards: [u32; 4],
    },
    AttackRange { range: AttackRange },
    AmmunitionEquipped { index: InventoryIndex },
    /// 0x0ADE: weight percentage at which natural HP/SP regeneration stops.
    WeightLimit { percent: u32 },
    /// 0x02D9: configuration value (type 0 = show equipment).
    Configuration { config_type: u32, value: u32 },
    /// 0x02DA: whether others may open the equipment window.
    ShowEquip { open: bool },
}
