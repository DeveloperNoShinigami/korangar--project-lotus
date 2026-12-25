//! Roulette (w4-r23-cash-bank-misc): CZ_REQ_OPEN_ROULETTE 0x0A19 .. ZC_RECV_ROULETTE_ITEM 0x0A22. Packets in
//! `ragnarok-packets/src/feature_packets/roulette.rs`, MCP tool `kg_roulette`. The exe has no `유저인터페이스` texture folder for
//! it, so the window is text only (unproven layout).

mod input;
mod network;
pub mod state;
pub mod windows;

pub use self::input::RouletteInput;
#[allow(unused_imports)]
pub use self::state::{RouletteState, RouletteStatePathExt};