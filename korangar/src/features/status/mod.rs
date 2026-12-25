//! Status effects feature slice (R5): per-entity status sets, body/health states and option bits.
//!
//! - `state.rs`: [`StatusState`] (`ClientState::status`), read by the status icon column (builder U) and `kg_status_effects`.
//! - `network.rs`: 0x0983/0x0196/0x0984 icon changes, 0x0229 states, expiry, sprite tint and over-head effects for the body/health states.
//! - The icon tables (`stateiconimginfo.lub`, `stateiconinfo.lub`) are `world::library::StateIcon`.

mod network;
mod state;

#[cfg(feature = "mcp")]
pub(crate) use self::network::{HIDDEN_OPTIONS, state_overheads};
pub(crate) use self::network::{apply_status_tints, render_status_overheads};

#[allow(unused_imports)]
pub use self::state::{
    ActiveStatus, BODY_STATE_NAMES, EntityStatus, HEALTH_STATE_NAMES, OPTION_NAMES, StatusState, StatusStatePathExt,
};
