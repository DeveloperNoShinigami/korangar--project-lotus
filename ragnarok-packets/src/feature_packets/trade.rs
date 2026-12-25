//! Player trade packets (w3-r12-trade). The item index of 0x00E8 / 0x00EA is the raw wire value: 0 is the zeny,
//! anything else is the inventory index + 2 (so it is a plain `u16`, not an [`InventoryIndex`]).

use crate::*;

/// CZ_REQ_EXCHANGE_ITEM: ask another player for a deal.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00E4)]
pub struct RequestTradePacket {
    pub account_id: AccountId,
}

/// CZ_ACK_EXCHANGE_ITEM: answer to a deal request (3 accept, 4 reject).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00E6)]
pub struct TradeAnswerPacket {
    pub result: u8,
}

/// CZ_ADD_EXCHANGE_ITEM: put an item (raw index) or the zeny (index 0, absolute amount) into the deal.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00E8)]
pub struct TradeAddItemPacket {
    pub index: u16,
    pub amount: i32,
}

/// CZ_CONCLUDE_EXCHANGE_ITEM: the OK button (lock).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00EB)]
pub struct TradeLockPacket {}

/// CZ_CANCEL_EXCHANGE_ITEM.
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00ED)]
pub struct TradeCancelPacket {}

/// CZ_EXEC_EXCHANGE_ITEM: the Trade button.
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00EF)]
pub struct TradeCommitPacket {}

/// ZC_REQ_EXCHANGE_ITEM2: another player asks for a deal.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01F4)]
pub struct TradeRequestPacket {
    #[length(24)]
    pub name: String,
    pub character_id: u32,
    pub level: u16,
}

/// ZC_ACK_EXCHANGE_ITEM2: result of a deal request (3 = the trade window opens).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01F5)]
pub struct TradeRequestResultPacket {
    pub result: u8,
    pub character_id: u32,
    pub level: u16,
}

/// ZC_ACK_ADD_EXCHANGE_ITEM.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00EA)]
pub struct TradeAddItemResultPacket {
    pub index: u16,
    pub result: u8,
}

/// ZC_CONCLUDE_EXCHANGE_ITEM: 0 = own side locked, 1 = the partner locked.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00EC)]
pub struct TradeLockedPacket {
    pub who: u8,
}

/// ZC_CANCEL_EXCHANGE_ITEM.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00EE)]
pub struct TradeCancelledPacket {}

/// ZC_EXEC_EXCHANGE_ITEM: 0 = success, 1 = failure.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00F0)]
pub struct TradeCompletedPacket {
    pub result: u8,
}

/// ZC_EXCHANGEITEM_UNDO (ignored by the exe: its handler is gated by a flag that is never set).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00F1)]
pub struct TradeUndoPacket {}

/// ZC_ADD_EXCHANGE_ITEM (2020+ layout): an item (or the zeny when `item_id` is 0) the partner put into the deal.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B42)]
pub struct TradeItemAddedPacket {
    pub item_id: ItemId,
    pub item_type: u8,
    pub amount: i32,
    pub identified: u8,
    pub damaged: u8,
    pub cards: [u32; 4],
    pub options: [ItemOptions; 5],
    pub location: u32,
    pub look: u16,
    pub refine: u8,
    pub grade: u8,
}
