use korangar_interface::element::StateElement;
use rust_state::RustState;

/// The roulette as the server last described it (0x0A1A / 0x0A1C / 0x0A20 / 0x0A22).
#[derive(Default, RustState, StateElement)]
pub struct RouletteState {
    pub open: bool,
    pub serial: u32,
    pub step: u16,
    pub index: u16,
    pub bonus_item_id: u32,
    pub gold: i32,
    pub silver: i32,
    pub bronze: i32,
    /// `(row, position, item id, count)` of every prize (0x0A1C).
    #[hidden_element]
    pub prizes: Vec<(u16, u16, u32, u16)>,
    /// Result of the last 0x0A20 (0 success, 1 failed, 2 not enough points, 3 losing).
    #[hidden_element]
    pub last_spin: Option<u8>,
    /// Result of the last 0x0A22 (0 success, 1 failed, 2 over count, 3 overweight).
    #[hidden_element]
    pub last_claim: Option<u8>,
}