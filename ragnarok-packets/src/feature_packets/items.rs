//! Item packets that were not part of the original flat packet list (feature slice `items`, w2-r03-items).

use crate::*;

/// An inventory item was dropped or deleted (`ZC_ITEM_THROW_ACK`): the server sends it for `@dropall`, item
/// drops and similar. Without a handler the inventory keeps showing the item.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00AF)]
pub struct ThrowItemAckPacket {
    pub index: InventoryIndex,
    pub amount: u16,
}

/// `CZ_USE_ITEM2`: use an inventory item (potions, scrolls, boxes).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0439)]
pub struct UseItemPacket {
    pub index: InventoryIndex,
    pub account_id: AccountId,
}

/// `ZC_USE_ITEM_ACK2`: result of using an item; `amount` is the amount left in that inventory slot.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01C8)]
pub struct UseItemAckPacket {
    pub index: InventoryIndex,
    pub item_id: ItemId,
    pub account_id: AccountId,
    pub amount: u16,
    pub success: u8,
}

/// `CZ_ITEM_THROW`: drop an amount of an inventory item on the ground.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0363)]
pub struct DropItemPacket {
    pub index: InventoryIndex,
    pub amount: u16,
}

/// List of unidentified items that can be appraised (Magnifier / Item Appraisal).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0177)]
#[variable_length]
pub struct IdentifyListPacket {
    #[repeating_remaining]
    pub indices: Vec<InventoryIndex>,
}

/// `CZ_REQ_ITEMIDENTIFY`: identify one item of the list.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0178)]
pub struct RequestIdentifyPacket {
    pub index: InventoryIndex,
}

/// `CZ_REQ_ITEMIDENTIFY` with the raw index 0xFFFF: closes the list without using the magnifier.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0178)]
pub struct IdentifyCancelPacket {
    #[new_value(0xFFFF)]
    pub raw_index: u16,
}

/// `ZC_ACK_ITEMIDENTIFY`: result 0 = identified.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0179)]
pub struct IdentifyAckPacket {
    pub index: InventoryIndex,
    pub result: u8,
}

/// `CZ_REQ_ONECLICK_ITEMIDENTIFY`: identify an item with a magnifier from the inventory in one step.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A35)]
pub struct OneClickIdentifyPacket {
    pub index: InventoryIndex,
}

/// `CZ_REQ_ITEMCOMPOSITION_LIST`: which equipment can take this card.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x017A)]
pub struct RequestCompositionListPacket {
    pub card_index: InventoryIndex,
}

/// Equipment that can take the card (sent after using a card or after [`RequestCompositionListPacket`]).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x017B)]
#[variable_length]
pub struct CompositionListPacket {
    #[repeating_remaining]
    pub indices: Vec<InventoryIndex>,
}

/// `CZ_REQ_ITEMCOMPOSITION`: insert the card into the equipment.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x017C)]
pub struct RequestCompositionPacket {
    pub card_index: InventoryIndex,
    pub equip_index: InventoryIndex,
}

/// `ZC_ACK_ITEMCOMPOSITION`: result 0 = success.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x017D)]
pub struct CompositionAckPacket {
    pub equip_index: InventoryIndex,
    pub card_index: InventoryIndex,
    pub result: u8,
}

/// `ZC_READ_BOOK`: open a book item at a page.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0294)]
pub struct ReadBookPacket {
    pub book_id: u32,
    pub page: u32,
}

/// `ZC_NOTIFY_BIND_ON_EQUIP`: the item became bound to the character.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02D3)]
pub struct BindOnEquipPacket {
    pub index: InventoryIndex,
}

/// `CZ_CONFIG`: client configuration (type 0 = show equipment to others).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02D8)]
pub struct RequestConfigurationPacket {
    pub config_type: u32,
    pub value: u32,
}

/// `ZC_ITEMLISTWIN_OPEN`: open the item selection window (1 = Change Material, 2 = Elemental Analysis, 3 = Poison).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x07E3)]
pub struct ItemListWindowOpenPacket {
    pub window_type: u32,
}

#[derive(Debug, Clone, FixedByteSize, ByteConvertable)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct ItemListWindowMaterial {
    pub index: InventoryIndex,
    pub amount: u16,
}

/// `CZ_ITEMLISTWIN_RES`: answer of the item selection window (action 0 = cancel, 1 = ok).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x07E4)]
#[variable_length]
pub struct ItemListWindowSelectPacket {
    pub window_type: u32,
    pub action: u32,
    #[repeating_remaining]
    pub materials: Vec<ItemListWindowMaterial>,
}

/// `CZ_INVENTORY_TAB`: move an item to (or out of) the favorite tab.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0907)]
pub struct RequestInventoryTabPacket {
    pub index: InventoryIndex,
    pub favorite: u8,
}

/// `ZC_INVENTORY_TAB`: the favorite flag of an item changed.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0908)]
pub struct InventoryTabPacket {
    pub index: InventoryIndex,
    pub favorite: u8,
}

/// `ZC_MERGE_ITEM_OPEN`: items that can be merged.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x096D)]
#[variable_length]
pub struct MergeItemOpenPacket {
    #[repeating_remaining]
    pub indices: Vec<InventoryIndex>,
}

/// `CZ_REQ_MERGE_ITEM`: merge these stacks.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x096E)]
#[variable_length]
pub struct RequestMergeItemPacket {
    #[repeating_remaining]
    pub indices: Vec<InventoryIndex>,
}

/// `ZC_ACK_MERGE_ITEM`: reason 0 = success (raw index `raw_index` holds `amount` now; 0 on failure).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x096F)]
pub struct MergeItemAckPacket {
    pub raw_index: u16,
    pub amount: u16,
    pub reason: u8,
}

/// `CZ_CANCEL_MERGE_ITEM`.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0974)]
pub struct CancelMergeItemPacket {}

/// `CZ_ADD_ITEM_TO_SWITCH_WINDOW`.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A97)]
pub struct EquipSwitchAddPacket {
    pub index: InventoryIndex,
    pub position: EquipPosition,
}

/// `ZC_ADD_ITEM_TO_SWITCH_WINDOW`: failed 0 = added.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A98)]
pub struct EquipSwitchAddAckPacket {
    pub index: InventoryIndex,
    pub position: EquipPosition,
    pub failed: u16,
}

/// `CZ_REMOVE_ITEM_FROM_SWITCH_WINDOW`.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A99)]
pub struct EquipSwitchRemovePacket {
    pub index: InventoryIndex,
}

/// `ZC_REMOVE_ITEM_FROM_SWITCH_WINDOW`.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A9A)]
pub struct EquipSwitchRemoveAckPacket {
    pub index: InventoryIndex,
    pub position: EquipPosition,
    pub failed: u16,
}

/// `CZ_REQ_FULLSWITCH`: swap all switch-window items with the worn ones.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A9C)]
pub struct EquipSwitchRequestPacket {}

/// `ZC_ACK_FULLSWITCH`: failed 0 = switched.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A9D)]
pub struct EquipSwitchReplyPacket {
    pub failed: u16,
}

/// `CZ_REQ_ONE_SWITCH`: swap one item of the switch window.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0ACE)]
pub struct EquipSwitchSinglePacket {
    pub index: InventoryIndex,
}

/// `CZ_REQ_OPEN_MSGBOX_EXTEND_BODYITEM_SIZE`.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B14)]
pub struct RequestOpenExtendInventoryPacket {}

/// `ZC_ACK_OPEN_MSGBOX_EXTEND_BODYITEM_SIZE`: result 0 = ask (consumes `item_id`), 1 = failed, 2 = busy, 3 = missing item,
/// 4 = already at the maximum.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B15)]
pub struct OpenExtendInventoryAckPacket {
    pub result: u8,
    pub item_id: ItemId,
}

/// `CZ_REQ_EXTEND_BODYITEM_SIZE`.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B16)]
pub struct RequestExtendInventoryPacket {}

/// `ZC_ACK_EXTEND_BODYITEM_SIZE`: result 0 = extended.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B17)]
pub struct ExtendInventoryAckPacket {
    pub result: u8,
}

/// `CZ_CLOSE_MSGBOX_EXTEND_BODYITEM_SIZE`.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B19)]
pub struct CloseExtendInventoryPacket {}

/// `CZ_REQ_TAKEOFF_EQUIP_ALL`.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0BAD)]
pub struct RequestTakeOffAllPacket {}

/// `ZC_ACK_TAKEOFF_EQUIP_ALL`: result 0 = done.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0BAE)]
pub struct TakeOffAllAckPacket {
    pub result: u8,
}

/// `ZC_CHANGE_ITEM_OPTION`: refine, cards and random options of an equipment changed.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B43)]
pub struct ChangeItemOptionPacket {
    pub index: InventoryIndex,
    pub is_damaged: u8,
    pub slot: [u32; 4],
    pub option_data: [ItemOptions; 5],
    pub refinement_level: u8,
    pub grade: u8,
}

/// `CZ_USE_PACKAGEITEM`: open a selectable package item and take entry `box_index`.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0BAF)]
pub struct UsePackageItemPacket {
    pub index: InventoryIndex,
    pub account_id: AccountId,
    pub item_id: ItemId,
    pub box_index: u32,
}

/// `ZC_EXTEND_BODYITEM_SIZE` on the map server: extra inventory slots (the character server copy stays `Packet0b18`).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B18)]
pub struct InventoryExpansionSizePacket {
    pub size: u16,
}
