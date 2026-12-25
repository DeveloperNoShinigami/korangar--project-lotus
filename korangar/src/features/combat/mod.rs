//! Combat feature slice (R4, w2-r04-combat).
//!
//! - `state.rs`: [`CombatState`] (`ClientState::combat`): cast bars, cooldowns, spirit spheres, own sit state, last exp.
//! - `network.rs`: `Client::handle_combat_event` for `NetworkEvent::Combat`.
//! - `input.rs`: [`CombatInput`] (sit/stand, stop attack, face, reset cooldowns).
//! - `windows/`: UI builder (cast bar / HUD pieces).

mod cast_effect;
mod input;
mod network;
pub(crate) use self::network::HIT_INTERVAL;
mod state;
pub mod windows;

pub use self::cast_effect::load as load_cast_effects;
pub use self::input::CombatInput;
#[allow(unused_imports)]
pub use self::state::{CastBar, CombatState, CombatStatePathExt, Cooldown};
