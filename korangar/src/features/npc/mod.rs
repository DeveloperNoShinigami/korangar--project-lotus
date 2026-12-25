//! NPC script feature slice (w2-r07-npc): input boxes, cutins, progress bars, NPC market, barter, misc script packets.
//!
//! - `state.rs`: [`NpcState`] (`ClientState::npc`).
//! - `network.rs`: `Client::handle_npc_event` and `Client::npc_tick` (0x02F1 when the progress bar is full).
//! - `input.rs`: [`NpcInput`] and `Client::handle_npc_input`.
//! - `windows/`: the NPC windows (builder U), opened by `Client::npc_windows_sync`.

mod input;
mod network;
mod state;
pub mod windows;

pub use self::input::NpcInput;
#[allow(unused_imports)]
pub use self::state::{NpcCutin, NpcInputKind, NpcInputRequest, NpcProgress, NpcState, NpcStatePathExt};
