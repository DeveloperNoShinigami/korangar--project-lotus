//! Roulette packets (w4-r23-cash-bank-misc). Layouts: rathena_2026 `packets_struct.hpp` (packet_roulette_*) and
//! `clif.cpp` clif_roulette_* / clif_parse_roulette_*, PACKETVER 20220406 (32 bit item ids; lengths from
//! `packet_lengths_20220406.rs`: 0x0A1A = 25, 0x0A20 = 23, 0x0A22 = 7).

use crate::*;

/// CZ_REQ_OPEN_ROULETTE (0x0A19, 2 bytes).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A19)]
pub struct RouletteOpenRequestPacket {}

/// ZC_ACK_OPEN_ROULETTE (0x0A1A, 25 bytes).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A1A)]
pub struct RouletteOpenedPacket {
    pub result: u8,
    pub serial: u32,
    pub step: u8,
    pub index: u8,
    pub bonus_item_id: u32,
    pub gold_points: i32,
    pub silver_points: i32,
    pub bronze_points: i32,
}

/// CZ_REQ_ROULETTE_INFO (0x0A1B, 2 bytes).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A1B)]
pub struct RouletteInfoRequestPacket {}

/// One prize of 0x0A1C (12 bytes at 20180511+).
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct RoulettePrize {
    pub row: u16,
    pub position: u16,
    pub item_id: u32,
    pub count: u16,
    pub unused: u16,
}

/// ZC_ACK_ROULETTE_INFO (0x0A1C, variable): every prize of the wheel.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A1C)]
#[variable_length]
pub struct RouletteInfoPacket {
    pub serial: u32,
    #[repeating_remaining]
    pub prizes: Vec<RoulettePrize>,
}

/// CZ_REQ_CLOSE_ROULETTE (0x0A1D, 2 bytes).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A1D)]
pub struct RouletteCloseRequestPacket {}

/// CZ_REQ_GENERATE_ROULETTE (0x0A1F, 2 bytes): spin.
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A1F)]
pub struct RouletteSpinRequestPacket {}

/// ZC_ACK_GENERATE_ROULETTE (0x0A20, 23 bytes): `result` 0 success, 1 failed, 2 not enough points, 3 losing (rathena GENERATE_ROULETTE_*).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A20)]
pub struct RouletteSpinResultPacket {
    pub result: u8,
    pub step: u16,
    pub index: u16,
    pub bonus_item_id: u32,
    pub gold_points: i32,
    pub silver_points: i32,
    pub bronze_points: i32,
}

/// CZ_RECV_ROULETTE_ITEM (0x0A21, 3 bytes): claim the prize.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A21)]
pub struct RouletteClaimRequestPacket {
    pub condition: u8,
}

/// ZC_RECV_ROULETTE_ITEM (0x0A22, 7 bytes): `result` 0 success, 1 failed, 2 over count, 3 overweight (rathena RECV_ITEM_*).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A22)]
pub struct RouletteClaimResultPacket {
    pub result: u8,
    pub bonus_item_id: u32,
}
