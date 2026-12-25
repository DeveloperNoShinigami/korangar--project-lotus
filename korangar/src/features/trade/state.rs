use std::sync::Arc;

use korangar_interface::element::StateElement;
use ragnarok_packets::ItemId;
use rust_state::RustState;

use crate::features::item_name::NameItem;
use crate::graphics::Texture;

/// One row of a trade list (`UIExchangeWnd` keeps at most 10 per side).
#[derive(Clone)]
pub struct TradeItem {
    pub item_id: ItemId,
    /// `+0x10`: signed (0x0B42 can carry a negative amount).
    pub amount: i32,
    /// What 0x579D00 composes the row name from (composed when drawn: a creator name can arrive later).
    pub item: NameItem,
    pub texture: Option<Arc<Texture>>,
}

/// The deal request that is waiting for an answer (0x01F4).
#[derive(Clone, Default)]
pub struct TradeRequest {
    pub name: String,
    pub character_id: u32,
    pub level: u16,
}

/// Everything the client knows about the current deal (the fields of the exe's trade mode and `UIExchangeWnd`).
#[derive(Default, RustState, StateElement)]
pub struct TradeState {
    /// The trade window is open (0x01F5 result 3 until 0x00EE / 0x00F0).
    pub open: bool,
    pub partner_name: String,
    pub partner_id: u32,
    pub partner_level: u16,
    /// The pending incoming request (`UIExchangeAcceptWnd`).
    #[hidden_element]
    pub request: Option<TradeRequest>,
    #[hidden_element]
    pub my_items: Vec<TradeItem>,
    #[hidden_element]
    pub other_items: Vec<TradeItem>,
    pub my_zeny: u32,
    pub other_zeny: u32,
    /// `+0xAC`: own side locked (0x00EC who 0).
    pub my_locked: bool,
    /// `+0xB0`: the partner locked (0x00EC who 1).
    pub other_locked: bool,
    /// `+0xB8`: the Trade button was pressed.
    pub committed: bool,
    /// Item put in the deal and waiting for its 0x00EA (`mode+0x110` amount): raw index, amount.
    #[hidden_element]
    pub pending: Option<(u16, u32)>,
    /// The zeny edit box (default "0").
    pub zeny_text: String,
    /// "Screenshot Trade" check box (id 0xCD).
    pub screenshot: bool,
    /// Stamp of the screenshot the Trade button asked for (mode message 0x44), until the next frame is saved.
    #[hidden_element]
    pub screenshot_stamp: Option<String>,
    /// Text of the drop quantity box and the item it is for (raw index).
    pub quantity_text: String,
    #[hidden_element]
    pub quantity_index: Option<u16>,
}
