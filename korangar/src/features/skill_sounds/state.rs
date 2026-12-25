use korangar_interface::element::StateElement;
use rust_state::RustState;

use super::SkillSoundQueue;

/// The sounds that wait for their effect step.
#[derive(Default, RustState, StateElement)]
pub struct SkillSoundsState {
    #[hidden_element]
    pub queue: SkillSoundQueue,
}
