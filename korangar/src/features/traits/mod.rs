//! Trait status slice (w4-r28-traits): the values and the stat-up arrows are in `world/entity/player_traits.rs` and the Status
//! window, this slice owns the chat commands `/pow+ /sta+ /wis+ /spl+ /con+ /crt+ <n>` and `/str+ /agi+ /vit+ /int+ /dex+ /luk+ <n>`.

mod input;
mod state;

pub use self::state::TraitsState;
