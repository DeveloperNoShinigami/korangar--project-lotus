//! Vending and the buying store (R14/F-09..F-11, w3-r14-cart-vending), after kro_c1.exe: the setup window
//! `UIMerchantShopMakeWnd` (0x29 / 0xAE), the item list `UIMerchantMirrorItemWnd` (0x2A / 0xAF / 0xB3), another
//! player's shop `UIMerchantItemShopWnd` (0x2B / 0xB1), the purchase list `UIMerchantItemPurchaseWnd` (0x2C / 0xB2), the
//! own shop `UIMerchantItemMyShopWnd` (0x2D / 0xB0), the deal confirmation (0xE6), the history (0x101 / 0x102) and the
//! shop signs `UIMerchantShopTitleWnd`.
//!
//! - `state.rs`: [`VendingState`] (`ClientState::vending`).
//! - `network.rs`: `Client::handle_vending_event` for `NetworkEvent::Vending`.
//! - `input.rs`: [`VendingInput`] and `Client::handle_vending_input`.
//! - `process.rs`: the setup window's price edits (OnProcess 0x6145A0, 0x5FF830) and the location mode of a reopened
//!   stall.
//! - `store.rs`: Import / save of the merchant store web service (0x8EE710 / 0x8EE7E0).
//! - `sign.rs`: the shop signs and their click test.
//! - `windows/`: the windows. MCP tools in `mcp/tools/vending.rs`.

mod input;
mod network;
mod process;
mod sign;
mod store;
mod state;
pub mod windows;

pub use self::input::VendingInput;
pub(crate) use self::input::is_vending_move;
pub(crate) use self::sign::hit;
pub use self::sign::render_signs;
#[allow(unused_imports)]
pub use self::state::{VendRow, VendingState, VendingStatePathExt};
