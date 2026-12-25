//! Party (R10, w3-r10-party): party window (Alt+Z), create / invite / accept / leave / kick, HP bars, share options
//! and the party chat colours. Packets in `ragnarok-packets/src/feature_packets/party.rs`.
//!
//! - `state.rs`: [`PartyState`] (`ClientState::party`); members keep the 0x0107 positions for the minimap.
//! - `network.rs`: `Client::handle_party_event` with the exe's chat lines.
//! - `input.rs`: [`PartyInput`] and `Client::handle_party_input`.
//! - `windows/`: party, setup, invitation and accept windows; `render_party_bars` for the bars over members; the
//!   booking windows (A9 list, A8 recruit, A4 own recruitment, AA job list, AD help) and the Adventurer's Agency.
//! - `booking.rs`: booking job tables and `seekparty` Lua maps, booking input / packets 0x0802 .. 0x080B.
//! - `agency.rs`: the agency web API (rAthena web server) and 0x0AE6 / 0x0AE7 / 0x0AF8 / 0x0AFA.
//! - MCP tools in `mcp/tools/party.rs` (`kg_party`).

pub mod agency;
pub mod booking;
mod input;
mod network;
pub(crate) use self::network::fill;
pub mod state;
pub mod windows;

pub use self::input::PartyInput;
#[allow(unused_imports)]
pub use self::state::{PartyMember, PartyState, PartyStatePathExt};
