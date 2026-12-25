//! Kafra storage packets (w3-r13-storage). Storage indices on the wire are the storage index + 1 (rAthena
//! `client_storage_index`), so they are plain `u16` here; inventory indices keep [`InventoryIndex`] (+2).

use crate::*;

/// CZ_MOVE_ITEM_FROM_BODY_TO_STORE2 (0x78F4EC): deposit `amount` of an inventory item.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0364)]
pub struct MoveToStoragePacket {
    pub index: InventoryIndex,
    pub amount: u32,
}

/// CZ_MOVE_ITEM_FROM_STORE_TO_BODY2 (0x78F572): withdraw `amount` of a storage item (raw storage index).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0365)]
pub struct MoveFromStoragePacket {
    pub index: u16,
    pub amount: u32,
}

/// CZ_CLOSE_STORE (0x78F5CE, close button 0xC1 through mode message 0x39).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0193)]
pub struct CloseStoragePacket {}

/// ZC_NOTIFY_STOREITEM_COUNTINFO (0x7A48FA): opens the storage window and sets the count footer.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00F2)]
pub struct StorageCountPacket {
    pub current: u16,
    pub maximum: u16,
}

/// ZC_DELETE_ITEM_FROM_STORE (0x7A4874).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00F6)]
pub struct StorageItemRemovedPacket {
    pub index: u16,
    pub amount: u32,
}

/// ZC_CLOSE_STORE (0x7A48DF): the window closes and the store is cleared.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00F8)]
pub struct StorageClosedPacket {}

/// ZC_ADD_ITEM_TO_STORE (2020+ layout, 0x7B56D0), 58 bytes.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B44)]
pub struct StorageItemAddedPacket {
    pub index: u16,
    pub amount: u32,
    pub item_id: ItemId,
    pub item_type: u8,
    pub identified: u8,
    pub damaged: u8,
    pub cards: [u32; 4],
    pub options: [ItemOptions; 5],
    pub refine: u8,
    pub grade: u8,
}

/// ZC_REQ_STORE_PASSWORD (ignored by the exe: no case in the dispatcher 0x7A0570).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x023A)]
pub struct StoragePasswordPacket {
    pub info: u16,
}

/// CZ_ACK_STORE_PASSWORD. The exe never builds it; defined so the opcode is known.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x023B)]
pub struct StoragePasswordAnswerPacket {
    pub kind: u16,
    pub password: [u8; 16],
    pub new_password: [u8; 16],
}

/// ZC_RESULT_STORE_PASSWORD (ignored by the exe: no case in the dispatcher 0x7A0570).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x023C)]
pub struct StoragePasswordResultPacket {
    pub result: u16,
    pub error_count: u16,
}

/// One row of ZC_ACK_GUILDSTORAGE_LOG.
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct GuildStorageLogEntry {
    pub id: u32,
    pub item_id: ItemId,
    pub amount: i32,
    pub action: u8,
    pub refine: i32,
    pub unique_id: i64,
    pub identified: u8,
    pub item_type: u16,
    pub cards: [u32; 4],
    #[length(24)]
    pub name: String,
    #[length(24)]
    pub time: String,
    pub attribute: u8,
}

/// ZC_ACK_GUILDSTORAGE_LOG (handler 0x7A9A7A / 0x7B1730; window 0xFD `UIMerchantItemLogWnd`).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09DA)]
#[variable_length]
pub struct GuildStorageLogPacket {
    pub result: u16,
    pub amount: u16,
    #[repeating_remaining]
    pub entries: Vec<GuildStorageLogEntry>,
}

// CZ_REQNAME_BYGID (0x0369, sent at 0x8F21E3) and ZC_ACK_REQNAME_BYGID (0x0194) live in the shared item_name.rs.
