//! Battlegrounds, memorial dungeons (instances), PvP counters, family packets and GM packets (w4-r27-bg-instance-gm).
//!
//! - `state.rs`: [`BgInstanceGmState`] (`ClientState::bg_instance_gm`).
//! - `network.rs`: `Client::handle_bg_instance_gm_event`.

mod hud;
mod input;
mod macro_reporter;
mod network;
mod state;
mod widgets;
pub mod windows;

pub use self::hud::render_bg_hud;
pub use self::input::{BgInstanceGmInput, DESTROY_INSTANCE_COMMAND};

#[allow(unused_imports)]
pub use self::state::{BgInstanceGmState, BgInstanceGmStatePathExt};
