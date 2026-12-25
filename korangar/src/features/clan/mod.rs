//! Clan (w3-r18-friends-clan): the clan record (0x098A / 0x0988 / 0x0989), clan chat (0x098D / 0x098E, `/cl`,
//! `/clanchat`, the chat window's clan target) and UIClanInfoManageWnd (Ctrl+G). Packets in
//! `ragnarok-packets/src/feature_packets/clan.rs`, MCP tool `kg_clan`.

mod input;
mod network;
pub mod state;
pub mod windows;

pub use self::input::ClanInput;
#[allow(unused_imports)]
pub use self::state::{ClanState, ClanStatePathExt};
