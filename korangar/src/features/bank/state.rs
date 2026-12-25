use korangar_interface::element::StateElement;
use rust_state::RustState;

/// The bank as the client knows it: the window (open from 0x09B7 to 0x09B9), the vault balance (`[0x11394A0]`, 64 bit,
/// set by 0x09A6 / 0x09A8 / 0x09AA) and the amount edit.
#[derive(Default, RustState, StateElement)]
pub struct BankState {
    pub open: bool,
    /// The vault balance (`[0x11394A0]`, drawn through 0x505E70 as "%s z" at 0xA55A5D).
    pub balance: i64,
    /// A 0x09A6 / 0x09A8 / 0x09AA was received.
    pub balance_known: bool,
    /// The amount edit (99 x 17 at (78, 90), 0xA4E84C / 0xA4E861).
    pub amount: String,
    /// The reason of the last 0x09A8 / 0x09AA / 0x09A6 and which one it was ("deposit", "withdraw", "check").
    #[hidden_element]
    pub last_result: Option<(&'static str, u16)>,
}
