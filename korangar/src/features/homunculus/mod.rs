//! Homunculus (w4-r20-homunculus, kro_c1.exe): the homunculus record (0x0BA4 / 0x0BA5 / 0x0230), feeding (0x022D /
//! 0x022F), skills (0x0235 / 0x0239 and the level up 0x0112), rename (0x0231), move (0x0232), attack (0x0233) and move to
//! master (0x0234), the info window (`homuninfo_bg`, 280 x 180) and the skill list window. Packets in
//! `ragnarok-packets/src/feature_packets/homunculus.rs`, MCP tool `kg_homunculus`. The state and the input events stay
//! free of window code so that the mercenary and the elemental can reuse them.

mod input;
mod network;
pub mod state;
pub mod windows;

pub use self::input::{HomunculusInput, HomunculusQuestion};
#[allow(unused_imports)]
pub use self::state::{HomunculusSkill, HomunculusState, HomunculusStatePathExt};
