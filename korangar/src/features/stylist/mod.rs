//! Stylist (styling shop) and dress room (w4-r23-cash-bank-misc): CZ_REQ_STYLE_CHANGE(2) 0x0A46 / 0x0AFC, ZC_STYLE_CHANGE_RES
//! 0x0A47, CZ_REQ_STYLE_CLOSE 0x0A48, CZ_REQ_CHANGE_DRESS 0x0AE8, ZC_DRESSROOM_OPEN 0x0A02. Packets in
//! `ragnarok-packets/src/feature_packets/stylist.rs`, MCP tool `kg_stylist`.

mod input;
mod network;
pub mod state;
pub mod windows;

pub use self::input::StylistInput;
#[allow(unused_imports)]
pub use self::state::{StylistState, StylistStatePathExt};