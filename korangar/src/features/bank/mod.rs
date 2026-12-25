//! Bank (w4-r23-cash-bank-misc): UIBank_NewWnd (window id 0x113, ctor 0xA46D10, Create(280, 153) at 0x63A4C4, OnCreate
//! 0xA4E6D0, OnDraw 0xA55980). Packets in `ragnarok-packets/src/feature_packets/bank.rs`, MCP tool `kg_bank`.

mod input;
mod network;
pub mod state;
pub mod windows;

pub use self::input::BankInput;
#[allow(unused_imports)]
pub use self::state::{BankState, BankStatePathExt};
