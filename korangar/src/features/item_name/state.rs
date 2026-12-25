use korangar_interface::element::StateElement;
use rust_state::RustState;

use super::NameSources;

/// The global name sources of the item names (the exe's name cache 0x8F1BE0 outlives every window).
#[derive(Default, RustState, StateElement)]
pub struct ItemNameState {
    #[hidden_element]
    pub sources: NameSources,
}
