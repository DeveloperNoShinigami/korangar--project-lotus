//! Sprite layering feature slice (R2). The look data model and the part-file logic are in `world/entity/look.rs`,
//! this slice only owns the 0x01D7 event handler (`network.rs`).

mod network;
mod picking;
mod state;

pub use self::state::SpritesState;
