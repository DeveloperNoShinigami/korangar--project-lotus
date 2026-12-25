//! Pushcart packets (w3-r14-cart-vending). Cart indices on the wire are the cart index + 2, like inventory indices, so
//! they use [`InventoryIndex`]. The cart item lists are 0x0B08..0x0B0B with inventory type 1 (routed in
//! `version_20220406.rs`).

use crate::*;

/// ZC_NOTIFY_CARTITEM_COUNTINFO (handler 0x7A61DE): count, maximum, weight and maximum weight of the cart; the exe
/// stores weight / 10 and maximum weight / 10 ([0x1134B34..0x1134B40]) and refreshes the cart window (SendMsg 0x37).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0121)]
pub struct CartCountPacket {
    pub count: u16,
    pub maximum: u16,
    pub weight: u32,
    pub maximum_weight: u32,
}

/// ZC_DELETE_ITEM_FROM_CART (handler 0x7A674F -> 0x850CC0).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0125)]
pub struct CartItemRemovedPacket {
    pub index: InventoryIndex,
    pub amount: u32,
}

/// ZC_CARTOFF (handler 0x7A6622): the cart is cleared (0x84FCC0) and its window deleted (0x28).
#[derive(Debug, Clone, Default, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x012B)]
pub struct CartOffPacket {}

/// ZC_ACK_ADDITEM_TO_CART (handler 0x7A663D): 0 overweight (msgstringtable 56), 1 too many items (221).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x012C)]
pub struct CartAddFailedPacket {
    pub result: u8,
}

/// ZC_ADD_ITEM_TO_CART (2020+ layout, handler 0x7B5190 -> 0x84E390), the layout of 0x0B44.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B45)]
pub struct CartItemAddedPacket {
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

/// CZ_MOVE_ITEM_FROM_BODY_TO_CART (mode message 0x4C, 0x78F60A).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0126)]
pub struct MoveToCartPacket {
    pub index: InventoryIndex,
    pub amount: u32,
}

/// CZ_MOVE_ITEM_FROM_CART_TO_BODY (mode message 0x4D, 0x78F65F); `index` is the cart index.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0127)]
pub struct MoveFromCartPacket {
    pub index: InventoryIndex,
    pub amount: u32,
}

/// CZ_MOVE_ITEM_FROM_STORE_TO_CART (mode message 0x4E, 0x78F6F3); `index` is the storage index + 1.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0128)]
pub struct MoveStorageToCartPacket {
    pub index: u16,
    pub amount: u32,
}

/// CZ_MOVE_ITEM_FROM_CART_TO_STORE (mode message 0x4F, 0x78F787); `index` is the cart index.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0129)]
pub struct MoveCartToStoragePacket {
    pub index: InventoryIndex,
    pub amount: u32,
}

/// Mode message 0x4E with guild storage mode [0x11394B0] (0x78F695): 0x0128's layout.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09E4)]
pub struct MoveGuildStorageToCartPacket {
    pub index: u16,
    pub amount: u32,
}

/// Mode message 0x4F with guild storage mode [0x11394B0] (0x78F729): 0x0129's layout.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09E3)]
pub struct MoveCartToGuildStoragePacket {
    pub index: InventoryIndex,
    pub amount: u32,
}

/// The guild storage answer (case 0x7A9A36 -> 0x7B2570): result 1 sets [0x11394B0] (0x7B2609) and the permission
/// [0x11394B4] (0x7B2616).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09BB)]
pub struct GuildStorageOpenPacket {
    pub result: u16,
    pub permission: u16,
}

/// The guild storage close (case 0x7A9A69 -> 0x7B1180): clears [0x11394B0] (0x7B120C).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09BF)]
pub struct GuildStorageClosePacket {
    pub result: u16,
}

/// CZ_REQ_CHANGECART (mode message 0x9A without an identity, 0x792284): the cart look.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01AF)]
pub struct ChangeCartPacket {
    pub number: u16,
}

/// ZC_SELECTCART (handler 0x7A977E -> 0x7F5190): a non-empty list opens window 0x5F `UISelectCartWnd` (SendMsg 0x22\n/// with the list, its length and the identity).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x097F)]
#[variable_length]
pub struct SelectCartPacket {
    pub identity: u32,
    #[repeating_remaining]
    pub carts: Vec<u8>,
}

/// CZ_SELECTCART (mode message 0x9A with an identity, 0x79225B).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0980)]
pub struct SelectCartAnswerPacket {
    pub identity: u32,
    pub kind: u8,
}
