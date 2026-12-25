//! Trait status packets of the 4th jobs (w4-r28-traits), after kro_c1.exe (2022) and rAthena `clif.cpp` at PACKETVER
//! 20220406 (`PACKETVER_MAIN_NUM >= 20200916`).
//!
//! Only the sender is new here: the values arrive through the existing stat packets (0x00B0 / 0x0141 / 0x00BE) and the
//! ack through 0x00BC.

use crate::*;

/// `CZ_ADVANCED_STATUS_CHANGE` 0x0B24 (length 6, exe length table entry 0x47FCF0; rAthena `clif_parse_traitstatus_up`):
/// raise a trait status. `stat_type` is POW 219 .. CRT 224 (`SP_POW ~ SP_CRT`), `amount` the points to raise it by.
/// The exe builds it at 0x78B908 (type word at +2, amount word at +4) next to the 0x00BB builder of the primary stats.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B24)]
pub struct RequestTraitStatUpPacket {
    pub stat_type: u16,
    pub amount: u16,
}
