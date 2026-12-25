//! Effect registry (w3-e1-effect-registry; facts in `work\phase2\exe-facts\effect-registry.md`): the id -> effect table of
//! CEffectMgr::Launch (kro_c1.exe 0x96ACA0). 0x01F3 launches an id on an entity: the STR switch 0x9997A0 (with the
//! `mineffect\` paths and the `min_` files while "/mineffect" is on), the hat effects of the Lua `GetHatEfResName` and the
//! 4th job effects of `ez2streffect.bson` (id = 10000 + index; delay, sound, loop). The exe-baked table is
//! `data\korangar\exe\effect_registry.ron`.
//!
//! Not drawn (reported once as `pending`): the registered classes the exe draws with other engines (sprite, throw-item,
//! prim, servant weapon), see `engine_drawn` in the .ron.

mod composite;
mod ribbon;
mod network;
mod standin;
mod state;
mod table;
mod throw;

#[allow(unused_imports)]
pub use self::state::{EffectRegistryState, EffectRegistryStatePathExt};

/// Loads the registry table and the class data (startup).
pub fn load(loader: &crate::loaders::GameFileLoader) {
    self::table::load(loader);
    self::ribbon::load(loader);
}

/// The game command that holds the /mineffect option [0x1138CBC] (also read by the old CRagEffect host).
pub(crate) fn min_command() -> &'static str {
    self::table::table().min_command()
}

/// True when the effect manager has a class registered for the id (the exe launches that class, not the old CRagEffect).
pub fn is_registered(id: u32) -> bool {
    table::table().is_registered(id)
}

/// Whether the effect a launch of `id` starts loops (`None`: the id draws no STR).
#[cfg(test)]
pub(crate) fn is_looped(id: u32) -> Option<bool> {
    table::table().launch(id, |_| 1).ok().map(|launch| launch.looped)
}
