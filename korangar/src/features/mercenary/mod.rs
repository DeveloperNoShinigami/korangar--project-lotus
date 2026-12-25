//! Mercenary and elemental (w4-r21-merc-elemental): the mercenary record (0x029B / 0x02A2 / 0x029D), the command
//! 0x029F, the elemental record (0x081D / 0x081E) and UIMerInfoWnd (Ctrl+R). Packets in
//! `ragnarok-packets/src/feature_packets/mercenary.rs`, MCP tools `kg_mercenary` and `kg_elemental`.

mod input;
mod network;
pub(crate) mod skill_list;
pub mod state;
pub mod windows;

pub use self::input::MercenaryInput;
#[allow(unused_imports)]
pub use self::state::{MercenaryState, MercenaryStatePathExt};
