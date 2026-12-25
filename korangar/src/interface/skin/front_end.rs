//! State shared by the original front end windows (kept in `ClientState::front_end`).

use korangar_interface::element::StateElement;
use ragnarok_packets::CharacterId;
use rust_state::RustState;

#[derive(RustState, StateElement)]
pub struct FrontEndState {
    /// Text of the input box.
    pub input_box_text: String,
    /// The character the input box confirms deleting.
    pub delete_target: Option<CharacterId>,
    /// Character creation: female instead of male.
    pub create_female: bool,
    /// Character creation: doram instead of human.
    pub create_doram: bool,
    /// Character creation: hair style, 1 based.
    pub create_hair_style: usize,
    /// Character creation: hair colour, 0 to 8.
    pub create_hair_color: usize,
    /// The character creation window is open (the select window is hidden behind it).
    pub creation_open: bool,
    /// A message or wait box is open (the login window is hidden behind it).
    pub box_open: bool,
}

impl Default for FrontEndState {
    fn default() -> Self {
        Self {
            input_box_text: String::new(),
            delete_target: None,
            create_female: false,
            create_doram: false,
            create_hair_style: 2,
            create_hair_color: 0,
            creation_open: false,
            box_open: false,
        }
    }
}
