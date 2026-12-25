//! Item feature slice (w2-r03-items, plan.md 3.3 R3): item use, drop, identify, cards, merge, equip switch,
//! inventory expansion, weight limit, attack range, ammunition. The inventory list itself stays in `state/inventory.rs`.
//!
//! - `state.rs`: [`ItemsState`] (`ClientState::items`) and [`InventoryTab`].
//! - `network.rs`: `Client::handle_items_event` and `Client::items_on_stat` (weight).
//! - `input.rs`: [`ItemsInput`] and `Client::handle_items_input`.
//! - `windows/`: the item windows in the original look (builder U).

mod input;
mod network;
mod state;
pub mod windows;

pub use self::input::{ItemsInput, needs_bind_confirm};
#[allow(unused_imports)]
pub use self::state::{InventoryTab, ItemUse, ItemsState, ItemsStatePathExt, ParamArrow};
