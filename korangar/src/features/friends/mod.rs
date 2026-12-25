//! Friends (w3-r18-friends-clan): the friend mode of UIMessengerGroupWnd (Alt+H), the request box, the delete question,
//! UIFriendOptionWnd, the friend messages of 0x0201 / 0x0206 / 0x0207 / 0x0209 / 0x020A and `/hi`.
//!
//! - `state.rs`: [`FriendsState`], the field `ClientState::friends`.
//! - `network.rs`: `Client::handle_friends_event` for `NetworkEvent::Friends`.
//! - `input.rs`: [`FriendsInput`] and `Client::handle_friends_input` for `InputEvent::Friends`.
//! - `windows/`: the window classes of `FEATURE.toml`.
//! - packets, events and requests live in the networking crates, MCP tools in `mcp/tools/friends.rs`.

pub(crate) mod data;
mod input;
mod lookalike;
mod network;
mod state;
pub mod windows;

pub use self::input::FriendsInput;
pub(crate) use self::lookalike::lookalike;
// The path extension is only used by the MCP tools (dev build).
#[allow(unused_imports)]
pub use self::state::{FriendsState, FriendsStatePathExt};
