use korangar_interface::element::StateElement;
use rust_state::RustState;

/// Nothing to keep globally: the trait values live in `Player::traits`.
#[derive(Default, RustState, StateElement)]
pub struct TraitsState {}
