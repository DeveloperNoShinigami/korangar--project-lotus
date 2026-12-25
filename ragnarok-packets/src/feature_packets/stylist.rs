//! Stylist (styling shop) and dress room packets (w4-r23-cash-bank-misc). Layouts: rathena_2026 `packets_struct.hpp`
//! (PACKET_CZ_REQ_STYLE_CHANGE / 2, PACKET_ZC_STYLE_CHANGE_RES) and `clif.cpp` clif_parse_stylist_buy /
//! clif_stylist_response / clif_parse_changedress.

use crate::*;

/// CZ_REQ_STYLE_CHANGE (0x0A46, 14 bytes): the pre-20180516 buy (no body style).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A46)]
pub struct StyleChangeRequestPacket {
    pub head_palette: i16,
    pub head_style: i16,
    pub body_palette: i16,
    pub top_accessory: i16,
    pub mid_accessory: i16,
    pub bottom_accessory: i16,
}

/// CZ_REQ_STYLE_CHANGE2 (0x0AFC, 16 bytes): the buy with the body style (rathena parses this one from 20180516).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AFC)]
pub struct StyleChange2RequestPacket {
    pub head_palette: i16,
    pub head_style: i16,
    pub body_palette: i16,
    pub top_accessory: i16,
    pub mid_accessory: i16,
    pub bottom_accessory: i16,
    pub body_style: i16,
}

/// ZC_STYLE_CHANGE_RES (0x0A47, 3 bytes): `flag` 0 success, 1 failed.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A47)]
pub struct StyleChangeResultPacket {
    pub flag: u8,
}

/// CZ_REQ_STYLE_CLOSE (0x0A48, 2 bytes).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A48)]
pub struct StyleCloseRequestPacket {}

/// CZ_REQ_CHANGE_DRESS (0x0AE8, 2 bytes): the dress room button sends `@changedress`.
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AE8)]
pub struct ChangeDressRequestPacket {}

/// ZC_DRESSROOM_OPEN (0x0A02, 4 bytes): `view` 1 opens the dress room, 0 closes it.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A02)]
pub struct DressRoomOpenPacket {
    pub view: u16,
}
