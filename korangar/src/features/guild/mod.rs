//! Guild (R11, w3-r11-guild): create (`/guild Name`), the guild window (Alt+G) with its six tabs, invite / join /
//! leave / expel, positions, notice, emblem, alliances and antagonists, guild chat. Packets in
//! `ragnarok-packets/src/feature_packets/guild.rs`.
//!
//! - `state.rs`: [`GuildState`] (`ClientState::guild`).
//! - `network.rs`: `Client::handle_guild_event` with the exe's chat lines.
//! - `input.rs`: [`GuildInput`] and `Client::handle_guild_input`.
//! - `manner.rs`: the notice's bad-word filter over `data\manner.txt`.
//! - `windows/`: UIGuildTotalInfoWnd and the two accept dialogs.
//! - MCP tools in `mcp/tools/guild.rs` (`kg_guild`).

mod input;
// w3-r15-chatroom: the chat room uses the same filter (0x66EBE0) and its censor (0x66DED0).
pub(crate) mod manner;
mod network;
pub mod state;
pub mod windows;

#[allow(unused_imports)]
pub(crate) use self::input::emblem_folder;
pub use self::input::GuildInput;
pub(crate) use self::network::emblem_overhead_area;
#[allow(unused_imports)]
pub use self::state::{GuildState, GuildStatePathExt, guild_skill_type, map_info_types};
