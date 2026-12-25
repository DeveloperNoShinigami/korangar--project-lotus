//! Reputation (w3-r18-friends-clan): CReputeMgr (the two bson tables, 0x0B8D points) and UIReputeWnd 0x15A (tray
//! button mi_repute, MSI_HK_REPUTE, 0x0B8E). Packets in `ragnarok-packets/src/feature_packets/reputation.rs` and
//! `lib.rs` (0x0B8D), MCP tool `kg_reputation`.

pub mod data;
mod input;
mod network;
pub mod state;
pub mod windows;

pub use self::input::ReputationInput;
#[allow(unused_imports)]
pub use self::state::{ReputationState, ReputationStatePathExt};
