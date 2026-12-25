use korangar_interface::element::StateElement;
use rust_state::RustState;

/// The attendance counter of the last 0x0AF0 and the last private airship answer (0x0A4A).
#[derive(Default, RustState, StateElement)]
pub struct AttendanceState {
    pub open: bool,
    pub counter: u32,
    pub claimed: bool,
    #[hidden_element]
    pub airship_response: Option<u32>,
    /// `(day, item id, count)` of `Reward` in the client's `System\CheckAttendance.lub` (the exe's 0x927250 table).
    #[hidden_element]
    pub rewards: Vec<(u32, u32, u32)>,
    /// `(StartDate, EndDate)` of `Config` in the same file (yyyymmdd).
    #[hidden_element]
    pub period: Option<(u32, u32)>,
}