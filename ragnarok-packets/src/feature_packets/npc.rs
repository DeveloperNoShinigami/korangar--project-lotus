//! NPC script packets: input boxes, cutins, progress bars, markets, barters and misc
//! script commands (w2-r07-npc). Layouts follow rAthena for PACKETVER_MAIN_NUM 20220406.

use crate::*;

/// The NPC asks for a number (`ZC_OPEN_EDITDLG`, script `input .@n;`).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0142)]
pub struct OpenNumberInputPacket {
    pub npc_id: EntityId,
}

/// Answer to [`OpenNumberInputPacket`] (`CZ_INPUT_EDITDLG`).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0143)]
pub struct NumberInputPacket {
    pub npc_id: EntityId,
    pub value: i32,
}

/// The NPC asks for a text (`ZC_OPEN_EDITDLGSTR`, script `input .@s$;`).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01D4)]
pub struct OpenTextInputPacket {
    pub npc_id: EntityId,
}

/// Answer to [`OpenTextInputPacket`] (`CZ_INPUT_EDITDLGSTR`), zero terminated text.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01D5)]
#[variable_length]
pub struct TextInputPacket {
    pub npc_id: EntityId,
    #[length_remaining_off_by_one]
    pub text: String,
}

/// Talkie box text (`ZC_TALKBOX_CHATCONTENTS`).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0191)]
pub struct TalkboxPacket {
    pub entity_id: EntityId,
    #[length(21)]
    pub message: String,
}

/// Changes the look of an NPC (`ZC_NPCSPRITE_CHANGE`, script `setnpcdisplay`); type 0 = class.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01B0)]
pub struct NpcSpriteChangePacket {
    pub entity_id: EntityId,
    pub change_type: u8,
    pub class: u32,
}

/// Digit display (`clif_showdigit`, script `showdigit`).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01B1)]
pub struct ShowDigitPacket {
    pub digit_type: u8,
    pub value: i32,
}

/// Casting bar of the own character (`ZC_PROGRESS`, script `progressbar`).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02F0)]
pub struct ProgressBarPacket {
    pub color: u32,
    pub seconds: u32,
}

/// The progress bar reached 100 % (`CZ_PROGRESS`).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02F1)]
pub struct ProgressBarDonePacket {}

/// Removes the progress bar (`ZC_PROGRESS_CANCEL`).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02F2)]
pub struct ProgressBarCancelPacket {}

/// Background music requested by a script (`ZC_PLAY_NPC_BGM`, 24 byte name before 20220504).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x07FE)]
pub struct PlayNpcBgmPacket {
    #[length(24)]
    pub bgm: String,
}

/// Text over an entity (`clif_showscript`, script `showscript`).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x08B3)]
#[variable_length]
pub struct ShowScriptPacket {
    pub entity_id: EntityId,
    #[length_remaining]
    pub message: String,
}

/// Clears the dialog text (`ZC_CLEAR_DIALOG`, script `clear`).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x08D6)]
pub struct ClearDialogPacket {
    pub npc_id: EntityId,
}

/// Progress bar over an NPC (`ZC_PROGRESS_ACTOR`, script `progressbar_npc`).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09D1)]
pub struct UnitProgressBarPacket {
    pub entity_id: EntityId,
    pub color: u32,
    pub seconds: u32,
}

/// Closes the NPC market (`CZ_NPC_MARKET_CLOSE`).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09D8)]
pub struct CloseMarketPacket {}

/// Result of `@dynamicnpc` / dynamic NPC creation (`ZC_DYNAMICNPC_CREATE_RESULT`).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A17)]
pub struct DynamicNpcResultPacket {
    pub result: u32,
}

/// Asks the server to open a UI (`CZ_OPEN_UI`): 5 = attendance, 2/3 = macro.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A68)]
pub struct OpenUiRequestPacket {
    pub ui_type: u8,
}

/// The NPC moves the character to another map server (`ZC_NPCACK_SERVERMOVE` with domain).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AC7)]
pub struct NpcServerMovePacket {
    #[length(16)]
    pub map_name: String,
    pub x: u16,
    pub y: u16,
    pub ip: ServerAddress,
    pub port: u16,
    #[length(128)]
    pub domain: String,
}

/// Opens a client UI (`ZC_UI_OPEN`): 0 bank, 1 stylist, 2 captcha, 3 macro, 5 tip, 6 quest, 7 attendance, 8 enchant grade, 10 enchant.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AE2)]
pub struct UiOpenPacket {
    pub ui_type: u8,
    pub data: u32,
}

/// [`UiOpenPacket`] with 64 bit data (`ZC_UI_OPEN2`).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B9A)]
pub struct UiOpen2Packet {
    pub ui_type: u8,
    pub data: u64,
}

/// Text alignment of the dialog (`ZC_DIALOG_TEXT_ALIGN`, script `setdialogalign`).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0BA1)]
pub struct DialogTextAlignPacket {
    pub align: u8,
}

/// One barter offer (`PACKET_ZC_NPC_BARTER_MARKET_ITEMINFO_sub`).
#[derive(Debug, Clone, FixedByteSize, ByteConvertable)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct BarterItemInformation {
    pub item_id: ItemId,
    pub item_type: u8,
    pub amount: u32,
    pub currency_item_id: ItemId,
    pub currency_amount: u32,
    pub weight: u32,
    pub shop_index: u32,
    pub view_sprite: u16,
    pub location: u32,
}

/// Barter shop item list (`ZC_NPC_BARTER_MARKET_ITEMINFO`).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B78)]
#[variable_length]
pub struct BarterItemListPacket {
    #[repeating_remaining]
    pub items: Vec<BarterItemInformation>,
}

/// One bought barter offer (`PACKET_CZ_NPC_BARTER_MARKET_PURCHASE_sub`).
#[derive(Debug, Clone, FixedByteSize, ByteConvertable)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct BarterPurchaseInformation {
    pub item_id: ItemId,
    pub amount: u32,
    pub inventory_index: u16,
    pub shop_index: u32,
}

/// Buys barter offers (`CZ_NPC_BARTER_MARKET_PURCHASE`).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B0F)]
#[variable_length]
pub struct BarterPurchasePacket {
    #[repeating_remaining]
    pub items: Vec<BarterPurchaseInformation>,
}

/// Closes the barter shop (`CZ_NPC_BARTER_MARKET_CLOSE`).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B12)]
pub struct CloseBarterPacket {}

/// One currency of an extended barter offer.
#[derive(Debug, Clone, FixedByteSize, ByteConvertable)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct ExpandedBarterCurrency {
    pub item_id: ItemId,
    pub refine_level: u16,
    pub amount: u32,
    pub item_type: u16,
}

/// One extended barter offer (`PACKET_ZC_NPC_EXPANDED_BARTER_MARKET_ITEMINFO_sub`, 20210203 layout).
#[derive(Debug, Clone, ByteConvertable)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct ExpandedBarterItemInformation {
    pub item_id: ItemId,
    pub item_type: u16,
    pub amount: u32,
    pub weight: u32,
    pub shop_index: u32,
    pub zeny: u32,
    pub view_sprite: u16,
    pub location: u32,
    #[new_derive]
    pub currency_count: u32,
    #[repeating(currency_count)]
    pub currencies: Vec<ExpandedBarterCurrency>,
}

/// Extended barter shop item list (`ZC_NPC_EXPANDED_BARTER_MARKET_ITEMINFO`).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B79)]
#[variable_length]
pub struct ExpandedBarterItemListPacket {
    #[new_derive]
    pub item_count: u32,
    #[repeating(item_count)]
    pub items: Vec<ExpandedBarterItemInformation>,
}

/// One bought extended barter offer.
#[derive(Debug, Clone, FixedByteSize, ByteConvertable)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct ExpandedBarterPurchaseInformation {
    pub item_id: ItemId,
    pub shop_index: u32,
    pub amount: u32,
}

/// Buys extended barter offers (`CZ_NPC_EXPANDED_BARTER_MARKET_PURCHASE`).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B57)]
#[variable_length]
pub struct ExpandedBarterPurchasePacket {
    #[repeating_remaining]
    pub items: Vec<ExpandedBarterPurchaseInformation>,
}

/// Closes the extended barter shop (`CZ_NPC_EXPANDED_BARTER_MARKET_CLOSE`).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B58)]
pub struct CloseExpandedBarterPacket {}

/// Moves a homunculus / mercenary (`CZ_REQUEST_MOVENPC`).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0232)]
pub struct RequestMoveNpcPacket {
    pub entity_id: EntityId,
    pub position: WorldPosition,
}
