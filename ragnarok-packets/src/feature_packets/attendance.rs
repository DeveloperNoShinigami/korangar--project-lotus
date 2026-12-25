//! Attendance and private airship packets (w4-r23-cash-bank-misc). Layouts: rathena_2026 `clif.cpp`
//! clif_attendence_response / clif_parse_attendance_request / clif_private_airship_response /
//! clif_parse_private_airship_request, `packets_struct.hpp` (PACKET_CZ_PRIVATE_AIRSHIP_REQUEST).

use crate::*;

/// CZ_REQ_CHECK_ATTENDANCE (0x0AEF, 2 bytes): claim today's attendance reward.
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AEF)]
pub struct AttendanceClaimRequestPacket {}

/// ZC_ACK_CHECK_ATTENDANCE (0x0AF0, 10 bytes): `data` is the new attendance counter.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AF0)]
pub struct AttendanceClaimedPacket {
    pub unknown: u32,
    pub data: u32,
}

/// CZ_PRIVATE_AIRSHIP_REQUEST (0x0A49, 22 bytes): fly to `map_name` using `item_id`.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A49)]
pub struct PrivateAirshipRequestPacket {
    #[length(16)]
    pub map_name: String,
    pub item_id: u32,
}

/// ZC_PRIVATE_AIRSHIP_RESPONSE (0x0A4A, 6 bytes): 0 ok, 1 retry, 2 not enough items, 3 destination invalid,
/// 4 source invalid, 5 item unavailable.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A4A)]
pub struct PrivateAirshipResponsePacket {
    pub response: u32,
}
