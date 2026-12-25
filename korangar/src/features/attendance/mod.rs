//! Attendance and the private airship (w4-r23-cash-bank-misc): CZ_REQ_CHECK_ATTENDANCE 0x0AEF / ZC_ACK_CHECK_ATTENDANCE
//! 0x0AF0, CZ_PRIVATE_AIRSHIP_REQUEST 0x0A49 / 0x0A4A. Packets in `ragnarok-packets/src/feature_packets/attendance.rs`,
//! MCP tool `kg_attendance`.

mod input;
mod network;
pub mod state;
pub mod windows;

pub use self::input::AttendanceInput;
#[allow(unused_imports)]
pub use self::state::{AttendanceState, AttendanceStatePathExt};