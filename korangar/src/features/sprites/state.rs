use korangar_interface::element::StateElement;
use rust_state::RustState;

/// Nothing to keep globally: the look lives in `Common::look` of every entity.
#[derive(Default, RustState, StateElement)]
pub struct SpritesState {}
