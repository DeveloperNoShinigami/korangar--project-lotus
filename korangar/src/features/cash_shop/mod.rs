//! Cash shop, NPC cash shop and limited sale (w4-r23-cash-bank-misc): CZ_REQ_OPEN_CASHSHOP 0x0B6D / 0x0B6E, tab items
//! 0x08C9 / 0x08CA, buy 0x0848 / 0x0849, NPC shop 0x0287 .. 0x0289, bargain sale 0x09AC .. 0x09C4. Packets in
//! `ragnarok-packets/src/feature_packets/cash_shop.rs`, MCP tool `kg_cash_shop`.

mod input;
mod network;
pub mod state;
pub mod windows;

pub use self::input::CashShopInput;
#[allow(unused_imports)]
pub use self::state::{CashShopState, CashShopStatePathExt};
