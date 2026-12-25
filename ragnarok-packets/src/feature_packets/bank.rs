//! Bank packets (w4-r23-cash-bank-misc). Layouts: rathena_2026 `packets_struct.hpp` (packet_banking_*) and `clif.cpp`
//! clif_parse_Bank* / clif_bank_*, PACKETVER >= 20130717.

use crate::*;

/// CZ_REQ_OPEN_BANKING (0x09B6, 6 bytes).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09B6)]
pub struct BankOpenRequestPacket {
    pub account_id: u32,
}

/// ZC_ACK_OPEN_BANKING (0x09B7, 4 bytes): the answer that opens the bank window.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09B7)]
pub struct BankOpenedPacket {
    pub unknown: u16,
}

/// CZ_REQ_CLOSE_BANKING (0x09B8, 6 bytes).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09B8)]
pub struct BankCloseRequestPacket {
    pub account_id: u32,
}

/// ZC_ACK_CLOSE_BANKING (0x09B9, 4 bytes).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09B9)]
pub struct BankClosedPacket {
    pub unknown: u16,
}

/// CZ_REQ_BANKING_CHECK (0x09AB, 6 bytes).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09AB)]
pub struct BankCheckRequestPacket {
    pub account_id: u32,
}

/// ZC_BANKING_CHECK (0x09A6, 12 bytes): the bank balance.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09A6)]
pub struct BankBalancePacket {
    pub money: i64,
    pub reason: u16,
}

/// CZ_REQ_BANKING_DEPOSIT (0x09A7, 10 bytes).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09A7)]
pub struct BankDepositRequestPacket {
    pub account_id: u32,
    pub money: i32,
}

/// ZC_ACK_BANKING_DEPOSIT (0x09A8, 16 bytes): `reason` 0 success, 1 account/char error, 2 not enough zeny, 3 over the
/// vault limit, 4 other; `balance` is the zeny left on the character.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09A8)]
pub struct BankDepositResultPacket {
    pub reason: u16,
    pub money: i64,
    pub balance: i32,
}

/// CZ_REQ_BANKING_WITHDRAW (0x09A9, 10 bytes).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09A9)]
pub struct BankWithdrawRequestPacket {
    pub account_id: u32,
    pub money: i32,
}

/// ZC_ACK_BANKING_WITHDRAW (0x09AA, 16 bytes): `reason` 0 success, 1 account/char error, 2 not enough bank money,
/// 3 over the zeny limit, 4 other.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09AA)]
pub struct BankWithdrawResultPacket {
    pub reason: u16,
    pub money: i64,
    pub balance: i32,
}
